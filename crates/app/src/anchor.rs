//! Desktop z-order anchoring and "Show desktop" survival (plan §5.1, §5.2).

use crate::commands::WM_APP_SET_VISIBLE;
use pecofence_platform::desktop::{self, Generation, IconHost};
use pecofence_platform::window::{
    self, ClassOptions, MessageHandler, Window, WindowBuilder, WindowClass, style,
};
use pecofence_platform::winevent::{self, WinEventHook};
use pecofence_platform::{HWND, POINT, RECT, Result, msg, rawinput, shell_icons};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

pub const FENCE_CLASS: &str = "PecoFence.Fence";
pub const SENTINEL_CLASS: &str = "PecoFence.Sentinel";

const TIMER_ANCHOR_CHECK: usize = 10;
const TIMER_RETRY: usize = 11;
const TIMER_QUICKHIDE: usize = 13;
/// To the sentinel window: Explorer's answer which of Windows' desktop icons is under the
/// pointer (`shell_icons::ask_desktop_icon_hovered`; wParam the question's number, lParam the
/// icon's index, -1 for none, -2 for no answer).
const WM_ICON_HOVERED: u32 = msg::WM_APP + 2;
/// How long a press waits for that answer at most: the thread that asks gives up after 200 ms
/// and says so.
const PRESS_ANSWER_LIMIT: Duration = Duration::from_millis(500);
/// How long a window of another program inside the desktop that did not answer is left
/// unasked (`note_foreign_desktop_window`): each question waits a tenth of a second.
const FOREIGN_ASK_AGAIN: Duration = Duration::from_secs(10);
/// To the sentinel window: Explorer's answer how many of Windows' desktop icons are selected
/// (`shell_icons::ask_desktop_selected_count`; wParam the question's number, lParam the count
/// or -1).
const WM_ICONS_SELECTED: u32 = msg::WM_APP + 1;
/// A foreground event came while the anchor was busy (`on_foreground` after all, see the hook).
const TIMER_FOREGROUND_LATER: usize = 14;
/// Windows does not always report the desktop coming to the front: on Windows 10 a click on it
/// after closing a window, on every version a click on it while nothing or the taskbar was in
/// front (sign-in, the end of a process whose window was in front). A light poll catches it.
const TIMER_FOREGROUND_POLL: usize = 15;
const FOREGROUND_POLL_MS: u32 = 250;
/// Win+Ctrl+←/→ puts Windows' switcher window in front, and when it goes the desktop gets the
/// foreground back without an event: the double-click (quick hide) went unseen after every
/// virtual-desktop switch. A few looks at the foreground catch it.
const TIMER_FOREGROUND_AFTER_SWITCH: usize = 18;
const AFTER_SWITCH_LOOK_MS: u32 = 300;
const AFTER_SWITCH_LOOKS: u8 = 6;
const SWITCHER_CLASS: &str = "VirtualDesktopHotkeySwitcher";
/// Top-level window class of Start, search and the notification centre (an app's core window is
/// a child of its frame window).
const SHELL_CORE_WINDOW: &str = "Windows.UI.Core.CoreWindow";
/// Windows 10: the desktop's clicks followed after a switch (`follow_desktop_after_switch`)
/// stop being followed this long after it unless the desktop came to the front meanwhile: the
/// sink gets every mouse move while it is on.
const TIMER_SWITCH_FOLLOW_END: usize = 19;
const SWITCH_FOLLOW_MS: u32 = 10_000;
/// Explorer reordered windows while the anchor was busy (`on_shell_reorder` after all).
const TIMER_REORDER_LATER: usize = 16;
/// A hidden list of Explorer's reported a selection change: when no other has come for this
/// long, the desktop's hidden icons lose their selection (`sync_reorder_hook`). A drop of many
/// files selects them one by one.
const TIMER_HIDDEN_SELECTION: usize = 21;
const HIDDEN_SELECTION_MS: u32 = 100;
/// Explorer's z-order changes are checked while the desktop is in front and this long after a
/// foreground change: show desktop raises the desktop over the fences and lowers it again then.
const SHELL_REORDER_WATCH_MS: u128 = 1000;
/// How long `own_window_opened` waits for Explorer to lower the desktop: 1 to 9 ms on the test
/// boxes (Server 2025). Past it, the z-order event and the 2 s check put the fences back.
const PARKED_LOWER_WAIT: Duration = Duration::from_millis(250);
/// How long after a start from a fence a window that asks for the foreground under show desktop
/// is taken for that program's (`hand_front_over`).
const STARTED_FRONT_FOR: Duration = Duration::from_secs(60);
const QUICKHIDE_DELAY_MS: u32 = 300;
/// While a rectangle is drawn on the desktop: Esc is looked for this often (the desktop has
/// the keyboard, not PecoFence).
const TIMER_MARQUEE_WATCH: usize = 20;
/// While a window that asked for the foreground and did not get it has not shown yet
/// (`refused_front`): it is looked for this often, for `REFUSED_FRONT_WATCH` at most.
const TIMER_REFUSED_FRONT: usize = 22;
const REFUSED_FRONT_LOOK_MS: u32 = 30;
const REFUSED_FRONT_WATCH: Duration = Duration::from_secs(10);
const MARQUEE_WATCH_MS: u32 = 16;
/// The rectangle is reported at most this often while it is drawn: once per frame of a 144 Hz
/// screen. Every report redraws it and looks for the fences and icons under it.
const MARQUEE_REPORT_EVERY: Duration = Duration::from_millis(6);

const RETRY_DELAYS_MS: [u32; 6] = [50, 150, 350, 750, 1500, 1200];
/// The icons' window alone above our windows (`desktop_passes_over_us`) is Windows' own short
/// raise for this long at most (2 to 7 ms measured); one that lasts is handled as any raise.
const DESKTOP_PASS_LIMIT: Duration = Duration::from_millis(300);
/// How long the checks look for Explorer's wallpaper layer after the icon view left Progman
/// (`watch_wallpaper_layer`).
const WALLPAPER_LAYER_WATCH: Duration = Duration::from_secs(10);
/// The layer is not looked for before the watch is this old: show desktop moves the icon view
/// too and is recognised a moment after the move.
const WALLPAPER_LAYER_SETTLE: Duration = Duration::from_millis(150);
/// How long Explorer has to show the layer after it was asked, before the log says it did not.
const WALLPAPER_LAYER_ANSWER: Duration = Duration::from_secs(3);
/// Retries of a failed "hide desktop icons" request (logon: Explorer's desktop not ready yet),
/// one per TIMER_ANCHOR_CHECK tick (~30 s at the 2 s cadence) before giving up. Ticks on which
/// Explorer has yet to answer a toggle are no retries: it was busy for over a minute with
/// 1,400 new files, and the icons stayed beside the fences until the next start.
const HIDE_ICONS_MAX_ATTEMPTS: u32 = 15;
/// How long startup and the retries wait for Explorer to hide or show the icons. It needs
/// about 0.3 s for 1400 icons when idle, 20 s right after sign-in: the toggle goes on without
/// us, and the next check finds the icons hidden (`hide_desktop_icons`).
/// A click in Settings or the tray, 退出 and 「临时显示 Windows 桌面」 wait no longer either:
/// what they do with the answer follows when it comes (`App::after_icons_answer`). They held
/// the UI thread for it, 1.5 s for a hide and 4 s for a show.
pub(crate) const ICONS_QUICK_WAIT: Duration = Duration::from_millis(100);
/// How long a hide of the Windows desktop icons waits on this thread for its marker to be
/// written (`DesktopAnchor::marker_written`): a write takes under a millisecond on a disk at
/// rest.
const MARKER_WAIT: Duration = Duration::from_millis(30);

thread_local! {
    static ANCHORING: Cell<bool> = const { Cell::new(false) };
}

/// Shows / hides a fence through its own window (`WM_APP_SET_VISIBLE`): the fence fades and
/// shows / hides its shadow itself. A window that does not answer (not ours, or gone) gets the
/// plain `ShowWindow` for itself and its shadow.
fn set_fence_visible(fence: HWND, shadow: Option<HWND>, show: bool) {
    if window::send_message(fence, WM_APP_SET_VISIBLE, show as usize, 0) == 1 {
        return;
    }
    for h in std::iter::once(fence).chain(shadow) {
        if show {
            desktop::show_no_activate(h);
        } else {
            desktop::hide_window(h);
        }
    }
}

/// Puts `hwnd` right behind `under`, a window that is always on top, as an always-on-top window
/// itself. Windows makes a window always on top when it is placed in front of one that is, so
/// with a fence or shadow of ours behind `under` already, this is one move. The first one has
/// only ordinary windows behind it and stays ordinary: it goes by the front of the band
/// (HWND_TOPMOST) and back, about a millisecond in front of the taskbar.
fn sink_behind(hwnd: HWND, under: HWND) -> Result<()> {
    desktop::insert_after(hwnd, under)?;
    if !desktop::is_topmost(hwnd) {
        desktop::set_topmost(hwnd, true)?;
        desktop::insert_after(hwnd, under)?;
    }
    Ok(())
}

/// `live` (the fences from the lowest to the one on top) with each window a hover peek raised
/// (`raised`: the window and the place it returns to) back at that place.
fn lasting_order_of(live: &[HWND], raised: &[(HWND, usize)]) -> Vec<HWND> {
    let mut order = live.to_vec();
    for &(h, at) in raised.iter().rev() {
        order.retain(|o| *o != h);
        order.insert(at.min(order.len()), h);
    }
    order
}

/// The fences with their shadows from the top one down, each shadow after its fence: sent to
/// the bottom one after the other in this order, they lie as before.
fn from_the_top(fences: &[(HWND, Option<HWND>)]) -> Vec<HWND> {
    (fences.iter().rev())
        .flat_map(|(fence, shadow)| std::iter::once(*fence).chain(*shadow))
        .collect()
}

/// Sorts `fences` as `order` names them, lowest first. A window `order` does not name stays
/// above the named ones, in the order it has; a hover-raised one stays on top, and the place it
/// returns to becomes its place in `order`.
fn stack_as(fences: &mut [(HWND, Option<HWND>)], raised: &mut [(HWND, usize)], order: &[HWND]) {
    let rank = |h: HWND| order.iter().position(|o| *o == h).unwrap_or(usize::MAX);
    let up: Vec<HWND> = raised.iter().map(|(h, _)| *h).collect();
    fences.sort_by_key(|(h, _)| (up.contains(h), rank(*h)));
    let lasting = fences.iter().filter(|(h, _)| !up.contains(h));
    let ranks: Vec<usize> = lasting.map(|(h, _)| rank(*h)).collect();
    for (h, at) in raised.iter_mut() {
        *at = ranks.iter().filter(|r| **r < rank(*h)).count();
    }
}

/// The taskbar (it keeps the foreground after a Windows 10 virtual-desktop switch).
fn is_taskbar(class: &str) -> bool {
    class == "Shell_TrayWnd" || class == "Shell_SecondaryTrayWnd"
}

/// Our own click-through drag feedback (the drop outline sits directly below the dragged fence,
/// the desktop marquee band directly above the icon host, both inside the block): not a
/// foreign window that broke the anchoring.
fn is_drag_overlay(hwnd: HWND) -> bool {
    let cls = desktop::class_name(hwnd);
    (cls == crate::drop_preview::DROP_PREVIEW_CLASS
        || cls == crate::drag_guides::DRAG_GUIDE_CLASS
        || cls == crate::shadow::GRAB_EDGE_CLASS
        || cls.starts_with(crate::marquee_band::MARQUEE_BAND_CLASS))
        && desktop::window_pid(hwnd) == std::process::id()
}

/// Whether `outer` holds all of `inner` (an empty `inner` is held by nothing).
fn rect_holds(outer: &RECT, inner: &RECT) -> bool {
    inner.right > inner.left
        && inner.bottom > inner.top
        && outer.left <= inner.left
        && outer.top <= inner.top
        && outer.right >= inner.right
        && outer.bottom >= inner.bottom
}

/// 像桌面一样排列: the fence windows arranged like the desktop (「桌面」, and one per other
/// monitor that has loose icons). They stay under the other fences, and their snapping,
/// overlap and push rules leave them out.
static DESKTOP_FENCES: std::sync::Mutex<Vec<isize>> = std::sync::Mutex::new(Vec::new());

/// Marks or unmarks `hwnd` as a fence arranged like the desktop.
pub fn set_desktop_fence(hwnd: HWND, on: bool) {
    let id = hwnd.0 as isize;
    let mut all = DESKTOP_FENCES.lock().unwrap_or_else(|e| e.into_inner());
    all.retain(|h| *h != id);
    if on {
        all.push(id);
    }
}

pub fn is_desktop_fence(hwnd: HWND) -> bool {
    let all = DESKTOP_FENCES.lock().unwrap_or_else(|e| e.into_inner());
    all.contains(&(hwnd.0 as isize))
}

/// True while this module is repositioning windows; fence handlers let z-order changes through
/// only in that case.
pub fn is_anchoring() -> bool {
    ANCHORING.with(|a| a.get())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZMode {
    /// Insert every fence directly above the icon host (default).
    InsertAboveHost,
    /// Push every fence to HWND_BOTTOM.
    HwndBottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShowDesktopBehavior {
    /// Keep fences visible on top of the raised desktop (Stardock default).
    KeepVisible,
    /// Let Win+D hide fences together with everything else.
    HideWithDesktop,
}

pub type AnchorCell = Rc<RefCell<Option<DesktopAnchor>>>;

/// Double-click-on-empty-desktop quick hide (plan §5.4).
/// A left press whose place Explorer is asked about (`QuickHide::press_out`).
struct HeldPress {
    ask: usize,
    pt: POINT,
    at: Instant,
    /// `DesktopAnchor::press_at`.
    marquee_only: bool,
}

/// A button report that waits behind a `HeldPress`: what it said, where the pointer was and
/// when it came.
struct HeldReport {
    left_down: bool,
    left_up: bool,
    right_up: bool,
    pt: POINT,
    at: Instant,
}

#[derive(Default)]
struct QuickHide {
    fences_hidden: bool,
    sink_registered: bool,
    /// First click candidate: when and where.
    pending_click: Option<(Instant, POINT)>,
    /// Double-click confirmed; the toggle fires after a short delay unless a drag starts.
    pending_toggle: Option<POINT>,
    /// A press on Explorer's desktop list while Windows' icons show: whether it is on an icon
    /// is asked of Explorer on a thread (`ask_press_on_icon`); the press is carried out when
    /// the answer is in. The button reports that come meanwhile wait behind it, in order.
    press_out: Option<HeldPress>,
    press_asks: usize,
    held_reports: Vec<HeldReport>,
    /// The number of the last question to Explorer whether one of Windows' icons is selected
    /// (`ask_icon_selected`), and that its answer is still out.
    icon_ask: usize,
    icon_ask_out: bool,
    /// The double-click's release (or its fallback timer) came while that answer was out:
    /// the toggle is made when the answer says no icon is selected.
    toggle_held: bool,
    /// Left button went down on the bare desktop here (marquee candidate).
    marquee_origin: Option<POINT>,
    /// The pointer left the drag threshold since that press: the marquee is being drawn.
    marquee_live: bool,
    /// Cursor position last reported with `MarqueeEvent::Moved`, and when.
    marquee_last: Option<POINT>,
    marquee_reported: Option<Instant>,
    /// What raw input reported while the desktop was in front (logged when it leaves).
    seen: SinkCounts,
    /// When the right button last came up while its clicks were followed
    /// (`on_desktop_menu_button_up`): the menu that opens right after it is that click's.
    menu_click: Option<Instant>,
    /// When Windows 11's desktop menu came up since: its 「显示更多选项」 opens the classic menu
    /// for the same click (`on_menu_started`).
    windows11_menu: Option<Instant>,
}

/// Raw input while the desktop is in front, counted for the log line written when it leaves
/// the front: no `inputs` at all means Windows delivered none (it keeps the input of an
/// Explorer that runs elevated from us), and presses that were not `taken` say why.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct SinkCounts {
    /// `WM_INPUT` messages, moves included.
    inputs: u64,
    /// Messages whose mouse data could not be read.
    unreadable: u32,
    /// Presses of the primary button.
    presses: u32,
    /// Presses on the bare desktop (a marquee or a double-click may follow), with the one that
    /// brought the desktop to the front.
    taken: u32,
    /// Presses refused because they were on one of our windows...
    on_ours: u32,
    /// ...on a window that is not the desktop...
    not_desktop: u32,
    /// ...or on one of Windows' own desktop icons.
    on_icon: u32,
}

/// Why a press was not taken as one on the bare desktop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PressRefused {
    OnOurs,
    NotDesktop,
    OnIcon,
}

impl QuickHide {
    /// The desktop came to the front with the pointer at `pt`, the primary button `held` down
    /// or not. A press on the desktop that brought it there while the raw input sink was off
    /// reached Explorer unseen, so it counts as the first click here. Nothing else does: with
    /// the sink on, raw input reports that press itself (just before or just after this event),
    /// and a click on an item of Explorer's menu (刷新) brings the desktop back on its release.
    fn desktop_activated(&mut self, sink_was_on: bool, held: bool, now: Instant, pt: POINT) {
        if !sink_was_on && held {
            self.pending_click = Some((now, pt));
        }
    }

    /// A press on the bare desktop at `pt`. The second click of a double-click (within
    /// `limit_ms` and `slop` pixels of the first one) returns the time since the first click and
    /// where it was; any other press becomes the first click.
    fn desktop_press(
        &mut self,
        now: Instant,
        pt: POINT,
        limit_ms: u128,
        slop: (i32, i32),
    ) -> Option<(u128, POINT)> {
        if let Some((t0, p0)) = self.pending_click.take() {
            let interval_ms = now.duration_since(t0).as_millis();
            if interval_ms <= limit_ms
                && (pt.x - p0.x).abs() <= slop.0.max(4)
                && (pt.y - p0.y).abs() <= slop.1.max(4)
            {
                return Some((interval_ms, p0));
            }
        }
        self.pending_click = Some((now, pt));
        None
    }
}

/// Where the pointer set off on the drag it is on, from its last reports (newest first, each
/// with its time in ms): the place it rested at before it began to move, since a press comes
/// with the pointer at rest. Only what a foreground poll can have missed counts: of several
/// rests in that time the earliest, and without one the oldest report of that time (a mouse
/// that reports 1000 times a second fills the 64 reports in 64 ms). None without reports.
fn drag_start(history: &[(u32, POINT)], now: u32) -> Option<POINT> {
    /// Reports of a pointer on the move come 1 to 16 ms apart.
    const REST_MS: u32 = 50;
    /// The poll's interval and its tolerance.
    const BACK_MS: u32 = FOREGROUND_POLL_MS + 100;
    let mut newer = now;
    let mut start = None;
    let mut rested = false;
    for &(time, pt) in history {
        if now.wrapping_sub(newer) > BACK_MS {
            break;
        }
        if newer.wrapping_sub(time) > REST_MS {
            start = Some(pt);
            rested = true;
        } else if !rested {
            start = Some(pt);
        }
        newer = time;
    }
    start
}

/// A marquee at least this large (device pixels, either axis) that began with the second click
/// of a double-click is a drag, not a quick hide.
const MARQUEE_MIN_PX: i32 = 48;

/// A drag on the bare desktop as it happens (Explorer's own marquee selects nothing while the
/// icons are hidden): the fences it touches are selected, and one that touches no fence offers
/// a new fence there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MarqueeEvent {
    /// The left button went down on the empty desktop (or the desktop was just activated);
    /// `additive` = Ctrl or Shift held, which keeps the current selection; `invert` = it is
    /// Ctrl: the loose icons the rectangle touches change sides, as on Windows' desktop.
    Pressed { additive: bool, invert: bool },
    /// The marquee now spans this screen rectangle (past the drag threshold).
    Moved(RECT),
    /// Released: the final marquee.
    Released(RECT),
    /// Another window took the foreground mid-drag: the marquee ends where it was.
    Cancelled,
    /// Esc while the rectangle was drawn, as on Windows' own desktop: the rectangle goes, the
    /// selection is what it was at the press, and the rest of this drag draws nothing.
    Escaped,
    /// The double-click that hides and shows the fences came during 「临时显示 Windows 桌面」:
    /// the App, which owns that mode, ends it (the anchor showing the fences by itself left
    /// them over Windows' own icons, with the fences kept on quick hide still away).
    DoubleClickInWindowsDesktop,
    /// The double-click on the bare desktop has hidden the fences (the card that says how they
    /// come back, the first time: `App::offer_hide_tip`).
    HiddenByDoubleClick,
    /// Fences that were hidden show again, whoever asked.
    FencesShown,
    /// The right button came up on the bare desktop, at this point: Windows' desktop menu opens
    /// there.
    MenuAt(POINT),
}

fn marquee_rect(a: POINT, b: POINT) -> RECT {
    RECT {
        left: a.x.min(b.x),
        top: a.y.min(b.y),
        right: a.x.max(b.x),
        bottom: a.y.max(b.y),
    }
}

/// A press on one of Windows' own desktop icons (they show while 「Windows 桌面图标」 is not 隐藏)
/// selects, opens or drags that icon: it starts no marquee and counts for no quick hide.
fn on_icon(hit: HWND) -> bool {
    shell_icons::desktop_icon_hovered(hit)
}

/// Ctrl or Shift is down (physical state; the desktop, not us, has the keyboard focus).
fn additive_modifier() -> bool {
    invert_modifier() || window::key_down_async(msg::VK_SHIFT)
}

/// Ctrl is down: the rectangle takes out the loose icons it touches that were selected.
fn invert_modifier() -> bool {
    window::key_down_async(msg::VK_CONTROL)
}

/// Real desktop icon visibility management (plan §5.3).
struct DesktopIcons {
    we_hid_them: bool,
    marker: PathBuf,
    /// Exit left the icons hidden on purpose (`keep_icons_hidden`). Always in our own folder,
    /// where the next start and the uninstaller look, also when `marker` is the legacy one.
    kept: PathBuf,
    /// `release_desktop_icons` left the icons hidden; ensure_anchored takes them back if this
    /// process goes on after all (a cancelled sign-out).
    left_hidden: bool,
    /// A hide was requested (setting on) but has not succeeded yet; retried from ensure_anchored.
    pending: bool,
    pending_attempts: u32,
    /// The watchdog started this run (one at most); it waits for this process to exit.
    watchdogs: Vec<u32>,
    /// The watchdog is being started on a thread of its own (`spawn_watchdog_in_background`):
    /// its process id, or None when the start failed, comes here.
    watchdog_starting: Option<std::sync::mpsc::Receiver<Option<u32>>>,
    /// The marker of a hide is being written on a thread of its own (`marker_written`): its
    /// word comes here, and the flag tells the thread that this thread no longer waits.
    marker_write: Option<(
        std::sync::mpsc::Receiver<()>,
        std::sync::Arc<std::sync::atomic::AtomicBool>,
    )>,
    /// The last removal of a marker, on a thread of its own (`remove_marker_later`): the next
    /// removal and the marker's next write go after it.
    marker_removal: Option<std::thread::JoinHandle<()>>,
}

impl DesktopIcons {
    fn new() -> Self {
        // In the temporary folder only when Windows names no local application data folder at
        // all: a marker there still brings the icons back after a crash, none would not.
        let base = pecofence_platform::shell::local_app_data()
            .map_or_else(|_| std::env::temp_dir(), |(dir, _)| dir)
            .join("PecoFence");
        // A second (test) instance keeps its own marker so it never adopts the main one's.
        let marker = match pecofence_core::brand::var("PECOFENCE_INSTANCE") {
            Ok(n) if !n.trim().is_empty() => format!("icons-hidden.{}.marker", n.trim()),
            _ => "icons-hidden.marker".to_string(),
        };
        Self::in_dir(&base, &marker)
    }

    /// The marker named `name` in `base`, or in the legacy folder next to it if only that one
    /// has it.
    fn in_dir(base: &Path, name: &str) -> Self {
        let current = base.join(name);
        let legacy = base
            .with_file_name(pecofence_core::brand::LEGACY_DATA_DIR)
            .join(name);
        let kept = current.with_extension("kept");
        let marker = if !current.exists() && legacy.exists() {
            legacy
        } else {
            current
        };
        Self {
            we_hid_them: false,
            marker,
            kept,
            left_hidden: false,
            pending: false,
            pending_attempts: 0,
            watchdogs: Vec::new(),
            watchdog_starting: None,
            marker_write: None,
            marker_removal: None,
        }
    }
}

pub struct DesktopAnchor {
    pub generation: Generation,
    pub mode: ZMode,
    pub behavior: ShowDesktopBehavior,
    host: Option<IconHost>,
    sentinel: Window,
    fences: Vec<(HWND, Option<HWND>)>,
    /// 允许栅栏重叠 is on: where Explorer has no desktop to stand on, the fences keep their
    /// stack (`reanchor`'s fallback).
    pub keep_stack: bool,
    /// Fences a hover peek brought to the top (`raise_for_hover`), with the place in `fences` they
    /// go back to when the peek ends.
    hover_raised: Vec<(HWND, usize)>,
    /// A fence that a hover opened, and its shadow, temporarily at the bottom of the topmost
    /// band (「悬停展开时显示在窗口前面」).
    hover_front: Vec<(HWND, Option<HWND>)>,
    /// The docked fences that stay there rolled up too (「收起时保持置顶」).
    rolled_front: Vec<HWND>,
    show_desktop_active: bool,
    /// When show desktop began (how long it lasted goes into the log when it ends).
    show_desktop_since: Option<Instant>,
    /// During show desktop: the program's window that shows over the raised desktop where a
    /// fence is (`program_window_over_raised_desktop`). The fences lie under it, above the
    /// desktop, and float again when it is gone.
    show_desktop_under: Option<isize>,
    retry_step: usize,
    _hook: Option<WinEventHook>,
    quick: QuickHide,
    icons: DesktopIcons,
    /// `Settings::keep_icons_hidden`: exit leaves the icons hidden (`release_desktop_icons`).
    pub keep_icons_hidden: bool,
    pub quick_hide_enabled: bool,
    /// 「临时显示 Windows 桌面」 is on (the App sets it with its own flag): every fence is away
    /// and Windows' icons show.
    pub windows_desktop: bool,
    /// Presses, drags and releases on the empty desktop (fence selection / new fence).
    pub on_marquee: Option<Box<dyn Fn(MarqueeEvent)>>,
    /// Fence windows (as raw handles) that stay visible during quick hide.
    quick_hide_excluded: std::collections::HashSet<isize>,
    /// Fence windows of other virtual desktops than the current one: hidden, and not shown
    /// again by the anchor's own checks.
    off_desktop: std::collections::HashSet<isize>,
    /// Peek in progress: fences are topmost and anchoring is suspended.
    peeking: bool,
    /// Fences (hidden by quick hide) that Peek showed and must hide again afterwards.
    peek_shown: Vec<HWND>,
    /// Fences the Peek raises a moment later (`hold_for_peek`): another program's window hides
    /// them, and they must be transparent on screen before they come over it.
    peek_held: Vec<HWND>,
    /// A Peek of this fence alone (a plugin command's shortcut): the others stay where they are.
    pub peek_only: Option<HWND>,
    /// Called when another application takes the foreground during a peek.
    pub on_peek_interrupted: Option<Box<dyn Fn()>>,
    /// Foreground transitions also signal virtual-desktop switches before registry writes
    /// (called with the new foreground window).
    pub on_foreground_changed: Option<Box<dyn Fn(HWND)>>,
    /// The desktop came to the front: clicked, or shown with Win+D (which Windows 10 does not
    /// always report as a foreground change).
    pub on_desktop_front: Option<Box<dyn Fn()>>,
    /// The fence window (0: none) a window of process `pid` belongs to when that process is
    /// the shell helper or runs 属性 or 以管理员身份运行 for a fence (`ShellHost::fence_of`);
    /// `None` for any other process.
    pub helper_fence: Option<Box<dyn Fn(u32) -> Option<isize>>>,
    /// The last refused placement above the host (window above it, HRESULT), logged once until
    /// the cause changes or the placement works again.
    anchor_refused: Option<(isize, i32)>,
    /// A topmost-band placement failed during this peek / show desktop (logged once).
    topmost_refused: bool,
    /// This show desktop has logged which window the fences float under (`place_topmost_band`).
    band_logged: bool,
    /// The window (of an elevated program) the fences go above because they may not go under
    /// it; logged when it starts and when it ends.
    placed_above: Option<isize>,
    /// The last window found covering the fences (`note_covered`), logged once.
    covered_by: Option<isize>,
    /// Since when the icons' window alone stands above our windows (`desktop_passes_over_us`).
    pass_seen: Option<Instant>,
    /// The window in front that a fence was found standing above (`note_fence_over_front`),
    /// since when, and whether the log has said so.
    over_front: Option<(isize, Instant, bool)>,
    /// The desktop stands above the fences without having the foreground
    /// (`check_show_desktop`): logged once until that ends.
    raised_not_front: bool,
    /// Show desktop ended for us because a window of Explorer's came to the front (the
    /// taskbar: a click on the tray icon, its overflow, the tray menu) while Explorer keeps
    /// the desktop raised: the fences stand at the top of the normal band, over it. Explorer
    /// lowers the desktop when a window opens, and for a window of ours (Settings from the
    /// tray icon) no foreground event says so. Until another program's window is in front or
    /// show desktop begins again, Explorer's z-order changes are checked at once
    /// (`on_shell_reorder`): the windows show desktop cannot minimize came back under the
    /// fences and stayed there until the 2 s check (feedback #300). A window of ours whose
    /// browser starts next waits for the lowering itself (`own_window_opened`).
    parked_over_raised: bool,
    /// The window the last `on_foreground` was about (the poll compares with it).
    last_foreground: isize,
    /// When an icon was last started from a fence (`note_started`).
    started_at: Option<Instant>,
    /// A window of another program that asked for the foreground under show desktop while a
    /// fence had it (`hand_front_over`).
    asked_front: Option<isize>,
    /// A window of another program that asked for the foreground while a window of ours had
    /// it, and when. Windows grants the request a moment later, or refuses it: someone opened
    /// a folder or started a program from a fence and pressed on a fence once more before its
    /// window came (a second click because nothing seemed to happen). Windows reports the
    /// request as a foreground event either way, and shows a refused window later at the
    /// bottom of the windows: under every fence, with no event, until the next anchor check
    /// found it there, 0.3 to 1.2 s later in the trials and 2 s at most (GitHub #273: "a
    /// folder opens a window that may appear behind the fences"; measured on build 26100 with
    /// folder windows in a process of their own, which ask while the window is still hidden;
    /// 0.5.6). Looked for every `REFUSED_FRONT_LOOK_MS` until it shows; the fences then go
    /// under it at once.
    refused_front: Option<(isize, Instant)>,
    /// Looks at the foreground left after a virtual-desktop switch (`TIMER_FOREGROUND_AFTER_SWITCH`).
    switch_looks: u8,
    /// Windows 10 (the legacy desktop): the virtual desktop the foreground poll saw last (see
    /// `follow_desktop_after_switch`).
    poll_desktop: Option<[u8; 16]>,
    /// That window was the desktop (its comings and goings are logged, and the poll catches the
    /// ones Windows does not report).
    desktop_front: bool,
    /// A fence opened a shell dialog (Properties, a delete confirmation): see
    /// `dialog_opened_from`.
    dialog_from: Option<DialogFrom>,
    /// When the last `on_foreground` ran (`on_shell_reorder` watches Explorer's z-order changes
    /// for a while after it).
    last_foreground_at: Instant,
    /// The hook on Explorer's z-order changes and the process it is for (a new one after an
    /// Explorer restart).
    reorder_hook: Option<(u32, WinEventHook)>,
    /// The hook on the selection changes in Explorer's lists, installed with `reorder_hook`.
    selection_hook: Option<WinEventHook>,
    /// This anchor's own cell, for the callback of a reorder hook installed later.
    cell: std::rc::Weak<RefCell<Option<DesktopAnchor>>>,
    /// The classes of other programs' windows inside Explorer's desktop window that a click on
    /// the desktop went to (`note_foreign_desktop_window`), each with whether its program
    /// answered when it was last asked, and when that was: logged once, and at every change.
    foreign_desktop_hits: Vec<(String, bool, Instant)>,
    /// A click went to Windows' stand-in for a desktop that does not answer
    /// (`note_desktop_stand_in`): logged once a run.
    desktop_stand_in_told: bool,
    /// When the icon view left Progman (`watch_wallpaper_layer`): the checks look for
    /// Explorer's wallpaper layer for a while from then on.
    wallpaper_layer_watch: Option<Instant>,
    /// The layer showed at a check of this watch.
    wallpaper_layer_seen: bool,
    /// When Explorer was asked to show its wallpaper layer again; the outcome goes into the log.
    wallpaper_layer_asked: Option<Instant>,
}

/// The fence a shell dialog of this process was opened from, and the dialog once the poll saw
/// it in front. When it closes, Windows activates the desktop (or the window below), since a
/// fence cannot be activated by the system: the fence takes the foreground back instead, and
/// its selection stays.
#[derive(Clone, Copy, Debug)]
struct DialogFrom {
    fence: HWND,
    dialog: Option<HWND>,
}

/// The fences' windows as a feedback report describes them.
pub struct WindowReport {
    pub fences: usize,
    pub visible: usize,
    pub cloaked: usize,
    pub topmost: usize,
    /// Below the icon host in the z-order: covered by the desktop.
    pub below_host: usize,
    /// Above a window of another program that is not the desktop (an app, Settings, a dialog):
    /// the fence covers it.
    pub above_windows: usize,
    /// The classes of those windows (three at most).
    pub covered_classes: Vec<String>,
    /// The frames just outside the fences' edges (`shadow::GRAB_EDGE_CLASS`) that stand above
    /// such a window: nothing of them shows, and they take the pointer there as a fence's
    /// resize edge (feedback #316 and #318, where the fences themselves counted 0).
    pub strips_above_windows: usize,
    /// On no monitor at all.
    pub off_screen: usize,
    pub quick_hidden: bool,
    pub peeking: bool,
    pub show_desktop: bool,
    pub host: Option<desktop::HostKind>,
}

/// A window of Explorer's own process: the taskbar, the tray's overflow, the desktop.
fn is_explorer_window(root: HWND) -> bool {
    !root.0.is_null() && desktop::window_pid(root) == desktop::window_pid(desktop::shell_window())
}

/// Windows 11's shell popups (snap layouts after Win+Up, the task switcher) take the foreground
/// for a moment and hand it back without another foreground event. Taken for an app, they ended
/// a Peek, turned the desktop's double-click off, or ended show desktop.
fn is_shell_popup(class: &str) -> bool {
    class == "XamlExplorerHostIslandWindow"
}

/// The window of Explorer's that has the foreground while Windows 11's desktop menu is open
/// (build 26100; it has no size).
const DESKTOP_MENU_HOST: &str = "XamlExplorerHostIslandWindow_WASDK";

/// Is `hwnd` that window?
pub fn is_desktop_menu_host(hwnd: HWND) -> bool {
    is_explorer_window(hwnd) && desktop::class_name(hwnd) == DESKTOP_MENU_HOST
}

/// A menu that opens this soon after a right-click that was seen is that click's menu.
const MENU_OF_CLICK: Duration = Duration::from_millis(500);

/// How long after Windows 11's desktop menu came up a classic menu on the desktop is the one
/// behind its 「显示更多选项」.
const MENU_STAYS: Duration = Duration::from_secs(30);

/// The band of ordinary windows (`desktop::window_band`).
const ORDINARY_BAND: u32 = 1;

thread_local! {
    /// The fences that are ordinary windows for now (`follow_shell_flyout`).
    static ORDINARY_FENCES: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
}

/// The fences follow the windows of the shell's own bands: while the Start menu, Search, Quick
/// settings or another window above the ordinary band has the foreground, the `fences` given
/// (and the frames outside their edges, `shadow::GRAB_EDGE_CLASS`) become ordinary windows to
/// Windows (no `WS_EX_NOACTIVATE`); once another window is in front, every window that was
/// made one is a no-activate window again. Returns how many windows changed.
///
/// A press on a no-activate window leaves such a window open and in front, and from there
/// Windows refuses the fence's SetForegroundWindow in every form (at the press, inside
/// WM_MOUSEACTIVATE, after an injected event, with the input queues attached): the icon was
/// selected, the Start menu stayed, and F2 and the typed name went into its search box. A
/// press on an ordinary window ends the Start menu before the press arrives, as on Windows'
/// own desktop, and the fence's usual SetForegroundWindow at the press is granted. Windows
/// reads the style as the button goes down: cleared in the hit test of the press itself it
/// comes too late. So the style follows the foreground when that changes (every fence: the
/// foreground event and the poll of `DesktopAnchor`) and at each hit test (the fence or the
/// frame under the pointer). What the fence answers to WM_MOUSEACTIVATE and its place among
/// the windows stay as they are.
pub fn follow_shell_flyout(fences: &[HWND]) -> usize {
    let flyout = desktop::window_band(desktop::foreground_window()) > ORDINARY_BAND;
    // The style calls send the window messages: no borrow is held across them.
    if !flyout {
        let back = ORDINARY_FENCES.with(|o| std::mem::take(&mut *o.borrow_mut()));
        for &fence in &back {
            let fence = HWND(fence as *mut core::ffi::c_void);
            // A fence that was deleted meanwhile is gone, or its handle another window's.
            let class = desktop::class_name(fence);
            if class == FENCE_CLASS || class == crate::shadow::GRAB_EDGE_CLASS {
                desktop::set_ex_style(fence, desktop::ex_style(fence) | style::EX_NOACTIVATE);
            }
        }
        return back.len();
    }
    let mut made = 0;
    for &fence in fences {
        let ex = desktop::ex_style(fence);
        // A debug build's fences for UI Automation are ordinary windows all the time.
        if ex & style::EX_TOOLWINDOW == 0 || ex & style::EX_NOACTIVATE == 0 {
            continue;
        }
        desktop::set_ex_style(fence, ex & !style::EX_NOACTIVATE);
        ORDINARY_FENCES.with(|o| o.borrow_mut().push(fence.0 as isize));
        made += 1;
    }
    made
}

thread_local! {
    /// The window that came to the front last, of any program (`note_front`), and the one that
    /// was there before it.
    static FRONT: std::cell::Cell<[isize; 2]> = const { std::cell::Cell::new([0; 2]) };
}

/// A window came to the front: another program's (the anchor's foreground hook) or one of
/// ours (the hook of `app::fileops`, which leaves Windows' hidden progress windows out). Both
/// hooks report on the UI thread, in the order the changes happened.
pub fn note_front(hwnd: HWND) {
    let [last, _] = FRONT.get();
    if last != hwnd.0 as isize {
        FRONT.set([hwnd.0 as isize, last]);
        tracing::debug!(class = %desktop::class_name(hwnd), "the window in front is noted");
    }
}

/// Whether the window that came to the front last did so because the one before it closed:
/// Windows then takes the next window in line.
fn front_after_a_closed_one() -> bool {
    let [_, before] = FRONT.get();
    before != 0 && !desktop::is_visible(HWND(before as *mut core::ffi::c_void))
}

/// Whether a window of another program that came to the front is one the keyboard can go back
/// to later (`note_front`). The progress window of a file operation is not, and no window that
/// does not show: Explorer makes one, hidden, for the undo that Ctrl+Z hands to it, and it is
/// gone a moment later. Noted, it was "the window in front before" at the next drop: the
/// hidden progress window of that drop found it gone and gave the keyboard to the desktop, and
/// Ctrl+Z did nothing.
pub fn counts_as_front(class: &str, shows: bool) -> bool {
    shows && class != "OperationStatusWindow"
}

/// The window that came to the front last (null: none yet).
pub fn front_before() -> HWND {
    HWND(FRONT.get()[0] as *mut core::ffi::c_void)
}

impl DesktopAnchor {
    /// Creates the anchor state, its sentinel window and the foreground hook. Returns the shared
    /// cell so window handlers can reach it.
    pub fn create(
        mode: ZMode,
        behavior: ShowDesktopBehavior,
        quick_hide_enabled: bool,
        sentinel_class: &WindowClass,
    ) -> Result<AnchorCell> {
        let cell: AnchorCell = Rc::new(RefCell::new(None));
        let generation = desktop::detect_generation();
        tracing::info!(
            ?generation,
            build = desktop::os_build(),
            ?mode,
            ?behavior,
            "desktop generation"
        );

        let handler: MessageHandler = {
            let cell = cell.clone();
            Box::new(move |_hwnd, message, wparam, _lparam| match message {
                msg::WM_MOUSEACTIVATE => Some(msg::MA_NOACTIVATE),
                msg::WM_TIMER => {
                    if let Ok(mut guard) = cell.try_borrow_mut()
                        && let Some(anchor) = guard.as_mut()
                    {
                        anchor.on_timer(wparam);
                    }
                    Some(0)
                }
                WM_ICON_HOVERED => {
                    if let Ok(mut guard) = cell.try_borrow_mut()
                        && let Some(anchor) = guard.as_mut()
                    {
                        anchor.on_press_place_answer(wparam, _lparam);
                    }
                    Some(0)
                }
                WM_ICONS_SELECTED => {
                    if let Ok(mut guard) = cell.try_borrow_mut()
                        && let Some(anchor) = guard.as_mut()
                    {
                        anchor.on_icon_selected_answer(wparam, _lparam);
                    }
                    Some(0)
                }
                msg::WM_INPUT => {
                    if let Ok(mut guard) = cell.try_borrow_mut()
                        && let Some(anchor) = guard.as_mut()
                    {
                        anchor.on_raw_input(_lparam);
                    }
                    // Per docs, WM_INPUT must still reach DefWindowProc for cleanup.
                    None
                }
                msg::WM_DESTROY => Some(0),
                _ => None,
            })
        };
        let sentinel = WindowBuilder::new(sentinel_class)
            .title("PecoFence sentinel")
            .style(style::POPUP)
            .ex_style(style::EX_NOACTIVATE | style::EX_TOOLWINDOW)
            .bounds(0, 0, 0, 0)
            .create(handler)?;
        sentinel.show_no_activate();

        let hook = {
            let cell = cell.clone();
            let sentinel_hwnd = sentinel.hwnd().0 as isize;
            WinEventHook::install(
                winevent::SYSTEM_FOREGROUND,
                winevent::SYSTEM_FOREGROUND,
                Box::new(move |_event, hwnd| {
                    if counts_as_front(&desktop::class_name(hwnd), desktop::is_visible(hwnd)) {
                        note_front(hwnd);
                    } else {
                        tracing::debug!(
                            class = %desktop::class_name(hwnd),
                            "a hidden window or a progress window of another program came to the front: not noted as the window in front"
                        );
                    }
                    if let Ok(mut guard) = cell.try_borrow_mut()
                        && let Some(anchor) = guard.as_mut()
                    {
                        anchor.on_foreground(hwnd);
                    } else {
                        // The hook can run inside a call the anchor makes (a SendMessage pumps
                        // it): dropped, the desktop coming to the front went unseen and its
                        // double-click did nothing (Windows 10). The timer handles the change
                        // once the anchor is free; it repeats until then.
                        tracing::debug!(?hwnd, "foreground event while the anchor is busy");
                        window::set_timer(
                            HWND(sentinel_hwnd as *mut core::ffi::c_void),
                            TIMER_FOREGROUND_LATER,
                            30,
                        );
                    }
                }),
            )
        };
        let hook = match hook {
            Ok(h) => Some(h),
            Err(e) => {
                tracing::error!(error = %e, "SetWinEventHook failed; show-desktop detection disabled");
                None
            }
        };

        let mut anchor = DesktopAnchor {
            generation,
            mode,
            behavior,
            host: None,
            sentinel,
            fences: Vec::new(),
            keep_stack: false,
            hover_raised: Vec::new(),
            hover_front: Vec::new(),
            rolled_front: Vec::new(),
            show_desktop_active: false,
            show_desktop_since: None,
            show_desktop_under: None,
            retry_step: 0,
            _hook: hook,
            quick: QuickHide::default(),
            icons: DesktopIcons::new(),
            keep_icons_hidden: false,
            quick_hide_enabled,
            windows_desktop: false,
            on_marquee: None,
            quick_hide_excluded: std::collections::HashSet::new(),
            off_desktop: std::collections::HashSet::new(),
            peeking: false,
            peek_shown: Vec::new(),
            peek_held: Vec::new(),
            peek_only: None,
            on_peek_interrupted: None,
            on_foreground_changed: None,
            on_desktop_front: None,
            helper_fence: None,
            anchor_refused: None,
            topmost_refused: false,
            band_logged: false,
            placed_above: None,
            covered_by: None,
            pass_seen: None,
            over_front: None,
            raised_not_front: false,
            parked_over_raised: false,
            last_foreground: 0,
            switch_looks: 0,
            poll_desktop: pecofence_platform::wallpaper::desktop_id_kept(),
            desktop_front: false,
            dialog_from: None,
            started_at: None,
            asked_front: None,
            refused_front: None,
            last_foreground_at: Instant::now(),
            reorder_hook: None,
            selection_hook: None,
            cell: Rc::downgrade(&cell),
            foreign_desktop_hits: Vec::new(),
            desktop_stand_in_told: false,
            wallpaper_layer_watch: None,
            wallpaper_layer_seen: false,
            wallpaper_layer_asked: None,
        };
        // The hook reports only changes of the foreground. With the desktop, the taskbar or no
        // window in front (a start at sign-in, a restart after the process whose fence was in
        // front ended) the desktop's clicks are followed from now on: a click there brings the
        // desktop to the front without any foreground event.
        let front = desktop::foreground_window();
        anchor.last_foreground = front.0 as isize;
        anchor.desktop_front = anchor.is_desktop_window(front);
        let cls = desktop::class_name(desktop::root_ancestor(front));
        if anchor.follows_desktop_clicks(front) {
            tracing::info!(
                class = %cls,
                "following the desktop's clicks from the start"
            );
            anchor.set_raw_input_sink(true);
        } else {
            tracing::info!(
                class = %cls,
                "another window in front at start; the desktop's clicks are followed once it is in front"
            );
        }
        anchor
            .sentinel
            .set_coalescable_timer(TIMER_ANCHOR_CHECK, 2000, 1000);
        anchor
            .sentinel
            .set_coalescable_timer(TIMER_FOREGROUND_POLL, FOREGROUND_POLL_MS, 50);
        anchor.sync_reorder_hook();
        *cell.borrow_mut() = Some(anchor);
        Ok(cell)
    }

    /// Show desktop (Win+D) raises the desktop over the fences without telling anyone, a few
    /// milliseconds after the foreground event (or with none at all when the desktop was in
    /// front already): the anchor checks found it 50 ms to 2 s later, and the fences were gone
    /// meanwhile. A hook on the z-order changes Explorer makes reports the raise itself. Installed
    /// for the Explorer that runs now; `ensure_anchored` installs it again after a restart.
    fn sync_reorder_hook(&mut self) {
        let pid = desktop::window_pid(desktop::shell_window());
        if pid == 0 || self.reorder_hook.as_ref().is_some_and(|(p, _)| *p == pid) {
            return;
        }
        let cell = self.cell.clone();
        let sentinel = self.sentinel.hwnd().0 as isize;
        let hook = WinEventHook::install_for(
            winevent::OBJECT_REORDER,
            winevent::OBJECT_REORDER,
            pid,
            Box::new(move |_event, _hwnd| {
                let Some(cell) = cell.upgrade() else { return };
                if let Ok(mut guard) = cell.try_borrow_mut()
                    && let Some(anchor) = guard.as_mut()
                {
                    anchor.on_shell_reorder();
                } else {
                    window::set_timer(
                        HWND(sentinel as *mut core::ffi::c_void),
                        TIMER_REORDER_LATER,
                        10,
                    );
                }
            }),
        );
        match hook {
            Ok(h) => {
                tracing::info!(pid, "following Explorer's z-order changes");
                self.reorder_hook = Some((pid, h));
            }
            Err(e) => {
                tracing::warn!(error = %e, pid, "hook on Explorer's z-order changes failed");
                self.reorder_hook = None;
            }
        }
        // Windows' own desktop icons can be selected while they are hidden (Explorer's desktop
        // selects a file let go on it), and Windows 11's desktop menu then makes its new items
        // inside the selected icon (`shell_icons::deselect_hidden_desktop_icons`). The hidden
        // list reports the change; a folder window's list shows and is passed over.
        self.selection_hook = WinEventHook::install_for(
            winevent::OBJECT_SELECTION,
            winevent::OBJECT_SELECTIONWITHIN,
            pid,
            Box::new(move |_event, hwnd| {
                if desktop::class_name(hwnd) == "SysListView32" && !desktop::is_visible(hwnd) {
                    window::set_timer(
                        HWND(sentinel as *mut core::ffi::c_void),
                        TIMER_HIDDEN_SELECTION,
                        HIDDEN_SELECTION_MS,
                    );
                }
            }),
        )
        .inspect_err(
            |e| tracing::warn!(error = %e, pid, "hook on Explorer's selection changes failed"),
        )
        .ok();
    }

    /// Explorer changed the z-order. While the desktop is in front and right after a foreground
    /// change, that is show desktop raising the desktop over the fences or lowering it again:
    /// checked at once, the fences are back above the desktop before the next frame.
    fn on_shell_reorder(&mut self) {
        if self.peeking {
            return;
        }
        let watching = self.show_desktop_active
            || self.last_foreground_at.elapsed().as_millis() < SHELL_REORDER_WATCH_MS
            || self.is_desktop_window(desktop::foreground_window());
        if watching {
            self.ensure_anchored("desktop reordered");
        } else if self.parked_over_raised {
            self.ensure_anchored("desktop reordered after show desktop");
        }
    }

    /// The frame of a window of ours (Settings, the smart fence editor) is in front and its
    /// browser starts next. While the fences wait over the raised desktop
    /// (`parked_over_raised`), Explorer lowers the desktop a moment later and the windows
    /// show desktop could not minimize come back under the fences. `on_shell_reorder` puts
    /// the fences back when Explorer's z-order event reaches this thread, and the first start
    /// of WebView2 in a process reads no messages for 0.1 to 0.2 s while its files are not in
    /// memory: the fences stood over those windows that long (release test of 0.5.5: 173 ms
    /// on a box that had just started). So the lowering is waited for here, without reading
    /// messages, and the fences are back in their place before the browser starts.
    pub fn own_window_opened(&mut self) {
        if !self.parked_over_raised || self.peeking {
            return;
        }
        // Explorer lowers the desktop for the window in front: a window of ours that Windows
        // kept behind (`claim_foreground` was refused) is not waited for.
        let front = desktop::window_pid(desktop::foreground_window()) == std::process::id();
        let started = Instant::now();
        let first = self.program_window_under_desktop();
        let mut under = first;
        while front && under.is_some() && started.elapsed() < PARKED_LOWER_WAIT {
            std::thread::sleep(Duration::from_millis(1));
            under = self.program_window_under_desktop();
        }
        // `hidden_window`: the raised desktop hid a program's window when this began (none: it
        // was lowered already, or every window is minimized); `lowered`: none is under it now.
        tracing::info!(
            front,
            hidden_window = first.is_some(),
            lowered = under.is_none(),
            waited_ms = started.elapsed().as_millis() as u64,
            "a window of ours opened while the fences wait over the raised desktop"
        );
        self.ensure_anchored("own window opened after show desktop");
    }

    /// A window of another program that paints and stands below the desktop window: one show
    /// desktop could not minimize, hidden by the raised desktop.
    fn program_window_under_desktop(&self) -> Option<HWND> {
        let host = self.host?.host;
        let windows = desktop::top_level_windows();
        let below = windows.iter().position(|&w| w == host)? + 1;
        let (own, explorer) = (std::process::id(), desktop::window_pid(host));
        windows[below..].iter().copied().find(|&w| {
            let pid = desktop::window_pid(w);
            pid != own && pid != explorer && desktop::has_visible_surface(w)
        })
    }

    /// The fences from the lowest to the one on top as the user left them: `fences` with each
    /// window a hover peek raised back at the place it returns to.
    pub fn lasting_order(&self) -> Vec<HWND> {
        let live: Vec<HWND> = self.fences.iter().map(|(h, _)| *h).collect();
        lasting_order_of(&live, &self.hover_raised)
    }

    /// 允许栅栏重叠: stacks the fences as `order` names them, lowest first (after a start, a
    /// change of monitors, an import: `App::restore_window_order`). A window `order` does not
    /// name keeps its place above them, a hover-raised one stays on top until its peek ends,
    /// and 像桌面一样排列 stays lowest. Returns whether the order changed; the caller anchors.
    pub fn set_order(&mut self, order: &[HWND]) -> bool {
        let before: Vec<HWND> = self.fences.iter().map(|(h, _)| *h).collect();
        stack_as(&mut self.fences, &mut self.hover_raised, order);
        self.keep_desktop_fence_lowest();
        before.iter().ne(self.fences.iter().map(|(h, _)| h))
    }

    pub fn register_fence(&mut self, hwnd: HWND, shadow: Option<HWND>) {
        if !self.fences.iter().any(|(h, _)| *h == hwnd) {
            self.fences.push((hwnd, shadow));
        }
        self.keep_desktop_fence_lowest();
    }

    /// 像桌面一样排列: those fences lie under every other one, like the desktop's own icons.
    /// Returns whether the order changed.
    fn keep_desktop_fence_lowest(&mut self) -> bool {
        let lowest = self.fences.is_sorted_by_key(|(h, _)| !is_desktop_fence(*h));
        if !lowest {
            self.fences.sort_by_key(|(h, _)| !is_desktop_fence(*h));
        }
        !lowest
    }

    /// Re-anchors when the desktop-arranged fence is not the lowest yet.
    pub fn lower_desktop_fence(&mut self) {
        if self.keep_desktop_fence_lowest() {
            self.reanchor("desktop arranged fence");
        }
    }

    pub fn unregister_fence(&mut self, hwnd: HWND) {
        set_desktop_fence(hwnd, false);
        self.fences.retain(|(h, _)| *h != hwnd);
        self.rolled_front.retain(|h| *h != hwnd);
        self.off_desktop.remove(&(hwnd.0 as isize));
        self.hover_raised.retain(|(h, _)| *h != hwnd);
        if self.in_hover_front(hwnd) {
            self.clear_hover_front();
        }
        self.hover_front.retain(|(h, _)| *h != hwnd);
    }

    /// Windows 10, a virtual-desktop switch seen by the foreground poll: the desktop's clicks are
    /// followed now (the raw-input sink, which takes only presses on the bare desktop), so the
    /// click that brings the desktop to the front counts for a double-click, until another window
    /// comes to the front (`on_foreground`).
    fn follow_desktop_after_switch(&mut self) {
        let front = desktop::foreground_window();
        let root = desktop::root_ancestor(front);
        let cls = desktop::class_name(root);
        self.last_foreground = front.0 as isize;
        // An ordinary program in front (Windows gave it the new desktop's foreground): its
        // clicks are the program's, and a click on the desktop brings the desktop to the front
        // with an event, as without a switch.
        let program = !front.0.is_null()
            && !self.is_desktop_window(front)
            && !is_taskbar(&cls)
            && desktop::window_pid(root) != std::process::id();
        tracing::info!(
            class = %cls,
            following = self.quick.sink_registered,
            program,
            "virtual desktop switch seen by the foreground poll"
        );
        if program || self.quick.sink_registered {
            return;
        }
        self.set_raw_input_sink(true);
        self.sentinel
            .set_timer(TIMER_SWITCH_FOLLOW_END, SWITCH_FOLLOW_MS);
    }

    /// Marks a fence window as belonging to other virtual desktops (`FenceWindow` hides it).
    pub fn set_off_desktop(&mut self, hwnd: HWND, off: bool) {
        if off {
            self.off_desktop.insert(hwnd.0 as isize);
            self.end_hover_front(hwnd);
        } else {
            self.off_desktop.remove(&(hwnd.0 as isize));
        }
    }

    /// Whether quick hide (or 「临时显示 Windows 桌面」, `every`) keeps this fence hidden now.
    pub fn quick_hides(&self, hwnd: HWND, every: bool) -> bool {
        self.quick.fences_hidden
            && (every || !self.quick_hide_excluded.contains(&(hwnd.0 as isize)))
    }

    /// Puts `hwnd` above the other fences (clicked / newly created), keeping all of them just
    /// above the icon host. It stays there: a hover peek that raised it no longer puts it back.
    pub fn raise_fence(&mut self, hwnd: HWND) {
        self.hover_raised.retain(|(h, _)| *h != hwnd);
        self.move_to_top(hwnd, "raise fence");
    }

    /// A hover peek (or a file drag resting on the title) opened rolled fence `hwnd`: it goes
    /// above the other fences while it is open, so a neighbour the push could not clear (it
    /// stops at the bottom of the screen) does not cover it (#197). `end_hover_raise` puts it back.
    /// `above_windows`: above every window, together with these fences (the other strips beside
    /// a docked one).
    pub fn raise_for_hover(&mut self, hwnd: HWND, above_windows: Option<&[HWND]>) {
        let Some(pos) = self.fences.iter().position(|(h, _)| *h == hwnd) else {
            return;
        };
        if !self.hover_raised.iter().any(|(h, _)| *h == hwnd) {
            self.hover_raised.push((hwnd, pos));
        }
        tracing::info!(
            from = pos,
            of = self.fences.len(),
            "fence raised for a hover peek"
        );
        self.move_to_top(hwnd, "hover peek raise");
        if let Some(beside) = above_windows {
            self.raise_hover_front(hwnd, beside);
        }
    }

    /// `hwnd` is the fence that a hover opened above the windows.
    fn in_hover_front(&self, hwnd: HWND) -> bool {
        self.hover_front.first().is_some_and(|(f, _)| *f == hwnd)
    }

    pub fn raise_hover_front(&mut self, hwnd: HWND, beside: &[HWND]) {
        if self.in_hover_front(hwnd) {
            return;
        }
        let Some(&(_, shadow)) = self.fences.iter().find(|(f, _)| *f == hwnd) else {
            return;
        };
        // From one strip of an edge to the next: all of them are in front already, and this
        // fence goes over the one whose place it takes.
        if let Some(i) = self.hover_front.iter().position(|(f, _)| *f == hwnd) {
            let before = self.hover_front[0].0;
            self.hover_front.swap(0, i);
            self.with_anchoring(|_| {
                let _ = desktop::insert_above(hwnd, before);
                if let Some(sh) = shadow {
                    let _ = desktop::insert_after(sh, hwnd);
                }
            });
            return;
        }
        let why_not = if self.peeking {
            Some("a Peek is open")
        } else if self.show_desktop_active {
            Some("Windows shows the desktop")
        } else if self.off_desktop.contains(&(hwnd.0 as isize)) {
            Some("the fence is on another virtual desktop")
        } else if self.quick_hides(hwnd, self.windows_desktop) || !desktop::is_visible(hwnd) {
            Some("the fence is hidden")
        } else if desktop::is_topmost(hwnd) || shadow.is_some_and(desktop::is_topmost) {
            Some("the fence is above the windows already")
        } else {
            None
        };
        if let Some(why) = why_not {
            tracing::info!(why, "fence not raised above the windows for a hover");
            return;
        }
        if let Some(&(previous, _)) = self.hover_front.first() {
            self.end_hover_front(previous);
        }
        let group: Vec<(HWND, Option<HWND>)> = (self.fences.iter())
            .filter(|(f, _)| beside.contains(f) && !desktop::is_topmost(*f))
            .copied()
            .collect();
        // HWND_TOP can succeed while leaving a normal window below another app's foreground
        // window. The bottom of the topmost band leaves already pinned windows above the fence.
        let started = Instant::now();
        let mut raised = Ok(());
        self.with_anchoring(|_| {
            let all: Vec<_> = group.iter().copied().chain([(hwnd, shadow)]).collect();
            let fences: Vec<HWND> = all.iter().map(|(f, _)| *f).collect();
            raised = desktop::raise_below_topmost_windows(&fences).and_then(|()| {
                // A shadow enters the band like its fence, then goes below it.
                (all.iter().filter_map(|(f, sh)| Some((*f, (*sh)?)))).try_for_each(|(f, sh)| {
                    desktop::set_topmost(sh, true).and_then(|()| desktop::insert_after(sh, f))
                })
            });
        });
        self.hover_front = [(hwnd, shadow)].into_iter().chain(group).collect();
        if let Err(error) = raised {
            tracing::warn!(%error, "fence not raised above the windows for a hover: Windows refused");
            self.clear_hover_front();
            self.reanchor("hover raise failed");
        } else if !desktop::is_topmost(hwnd) || shadow.is_some_and(|sh| !desktop::is_topmost(sh)) {
            tracing::warn!(
                fence_topmost = desktop::is_topmost(hwnd),
                shadow_topmost = shadow.map(desktop::is_topmost),
                "fence not raised above the windows for a hover: it did not enter the topmost band"
            );
            self.clear_hover_front();
            self.reanchor("hover raise not applied");
        } else {
            tracing::info!(
                shadow = shadow.is_some(),
                ms = started.elapsed().as_secs_f32() * 1000.0,
                "fence raised above the windows for a hover"
            );
        }
    }

    fn clear_hover_front(&mut self) {
        let front = std::mem::take(&mut self.hover_front);
        if !front.is_empty() {
            self.with_anchoring(|s| {
                for hwnd in front.into_iter().flat_map(|(f, sh)| [Some(f), sh]).flatten() {
                    if !s.is_rolled_front_window(hwnd)
                        && desktop::is_topmost(hwnd)
                        && let Err(error) = desktop::set_topmost(hwnd, false)
                    {
                        tracing::warn!(%error, "fence still above the windows after a hover: Windows refused");
                    }
                }
            });
            tracing::info!("fence back among the fences after a hover");
        }
    }

    pub fn end_hover_front(&mut self, hwnd: HWND) {
        if self.in_hover_front(hwnd) {
            self.clear_hover_front();
            self.reanchor("hover front end");
        }
    }

    /// The peek that raised `hwnd` rolled it up again: back to its old place among the fences
    /// (unless a click raised it for good meanwhile).
    pub fn end_hover_raise(&mut self, hwnd: HWND) {
        let was_in_front = self.in_hover_front(hwnd);
        let Some(i) = self.hover_raised.iter().position(|(h, _)| *h == hwnd) else {
            self.end_hover_front(hwnd);
            return;
        };
        let (_, at) = self.hover_raised.remove(i);
        let Some(pos) = self.fences.iter().position(|(h, _)| *h == hwnd) else {
            return;
        };
        let entry = self.fences.remove(pos);
        let at = at.min(self.fences.len());
        self.fences.insert(at, entry);
        tracing::info!(from = pos, to = at, "fence put back after a hover peek");
        if was_in_front {
            self.clear_hover_front();
        }
        if at != pos || was_in_front {
            self.keep_desktop_fence_lowest();
            self.reanchor("hover peek end");
        }
    }

    fn move_to_top(&mut self, hwnd: HWND, reason: &'static str) {
        let Some(pos) = self.fences.iter().position(|(h, _)| *h == hwnd) else {
            return;
        };
        if pos + 1 == self.fences.len() {
            return;
        }
        let entry = self.fences.remove(pos);
        self.fences.push(entry);
        self.keep_desktop_fence_lowest();
        self.reanchor(reason);
    }

    /// The fence `hwnd` is opening a shell dialog of this process (Properties, a delete
    /// confirmation): when the dialog closes and Windows activates the desktop or another
    /// window, the fence gets the foreground back and keeps its selection (`on_foreground`).
    /// Nothing happens unless the poll sees the dialog in front first.
    pub fn dialog_opened_from(&mut self, hwnd: HWND) {
        self.dialog_from = Some(DialogFrom {
            fence: hwnd,
            dialog: None,
        });
    }

    /// The foreground went to `hwnd` without a press of the button that is still held: a dialog
    /// of ours opened from a fence (and seen in front) closed, when it is gone now. Takes the
    /// pending dialog either way; returns the fence to give the foreground back to.
    fn fence_after_dialog(&mut self, held: bool) -> Option<HWND> {
        let d = self.dialog_from.take()?;
        let dialog = d.dialog?;
        let gone = !desktop::is_visible(dialog);
        let back = gone && !held && self.fences.iter().any(|(f, _)| *f == d.fence);
        tracing::info!(
            gone,
            held,
            back,
            "foreground changed after a dialog opened from a fence"
        );
        back.then_some(d.fence)
    }

    pub fn host(&self) -> Option<IconHost> {
        self.host
    }

    /// Windows shows the desktop (Win+D) right now: the desktop window is raised over every
    /// window, and no normal window can go above it (`check_show_desktop`).
    pub fn desktop_raised(&self) -> bool {
        self.show_desktop_active
    }

    fn all_windows(&self) -> Vec<HWND> {
        let mut v: Vec<HWND> = Vec::with_capacity(self.fences.len() * 2 + 1);
        for (f, s) in &self.fences {
            v.push(*f);
            if let Some(s) = s {
                v.push(*s);
            }
        }
        v.push(self.sentinel.hwnd());
        v
    }

    fn is_hover_front_window(&self, hwnd: HWND) -> bool {
        (self.hover_front.iter()).any(|&(f, shadow)| hwnd == f || shadow == Some(hwnd))
    }

    fn is_rolled_front_window(&self, hwnd: HWND) -> bool {
        self.fences.iter().any(|(f, shadow)| {
            (*f == hwnd || *shadow == Some(hwnd)) && self.rolled_front.contains(f)
        })
    }

    pub fn keeps_in_front(&self, hwnd: HWND) -> bool {
        self.rolled_front.contains(&hwnd)
    }

    pub fn set_rolled_front(&mut self, windows: Vec<HWND>) {
        if self.rolled_front == windows {
            return;
        }
        tracing::info!(
            before = self.rolled_front.len(),
            after = windows.len(),
            "rolled fences above windows changed"
        );
        self.rolled_front = windows;
        self.reanchor("rolled fence visibility changed");
    }

    fn place_rolled_front(&mut self) {
        self.with_anchoring(|s| {
            for &(f, shadow) in &s.fences {
                if !s.rolled_front.contains(&f) || s.is_hover_front_window(f) {
                    continue;
                }
                if desktop::is_topmost(f) && shadow.is_none_or(desktop::is_topmost) {
                    continue;
                }
                let result = desktop::raise_below_topmost_windows(&[f]).and_then(|()| {
                    if let Some(sh) = shadow {
                        desktop::set_topmost(sh, true)?;
                        desktop::insert_after(sh, f)?;
                    }
                    Ok(())
                });
                if let Err(error) = result {
                    tracing::debug!(%error, "could not place rolled fence above windows");
                }
            }
        });
    }

    fn desktop_block(&self) -> Vec<HWND> {
        let mut windows = self.all_windows();
        if !self.hover_front.is_empty() || !self.rolled_front.is_empty() {
            windows.retain(|&w| !self.is_hover_front_window(w) && !self.is_rolled_front_window(w));
        }
        windows
    }

    /// Peek or show desktop in progress: keep every fence (and shadow) in the topmost band,
    /// ordered like `fences` (last = on top). Used instead of host insertion while `peeking`
    /// or while the raised desktop would cover the fences (no normal window can go above it),
    /// so windows created / detached / raised meanwhile end up above the dimmer or the desktop
    /// instead of behind it.
    ///
    /// During a Peek the fences stand at the front of that band, over its dimmer. During show
    /// desktop they stand at its back, behind the taskbar and every other window that is
    /// always on top, as before the desktop was raised: at the front, a fence that reaches the
    /// bottom edge of the screen lay over a taskbar that hides itself (feedback #266), and any
    /// fence lay over another program's always-on-top window.
    fn place_topmost_band(&mut self) {
        let mut refused = None;
        // The always-on-top windows that are not ours, the one at the back first; none during
        // a Peek.
        let ours = self.all_windows();
        let mut band: Vec<HWND> = Vec::new();
        if !self.peeking {
            band.extend(
                desktop::top_level_windows()
                    .into_iter()
                    .take_while(|w| desktop::is_topmost(*w))
                    .filter(|w| !ours.contains(w)),
            );
            band.reverse();
        }
        // `band[skipped]` is the window the fences go behind: the backmost one Windows lets us
        // place a window after (one of a program run as administrator is refused, one that
        // just closed is gone).
        let mut skipped = 0;
        self.with_anchoring(|s| {
            for (f, shadow) in s.fences.clone() {
                if s.peek_held.contains(&f) || s.peek_only.is_some_and(|only| only != f) {
                    continue;
                }
                // Show desktop: the shadow, then the fence in front of it, right behind that window.
                let mut sunk = false;
                while let Some(&under) = band.get(skipped) {
                    sunk = shadow
                        .into_iter()
                        .chain(std::iter::once(f))
                        .all(|h| sink_behind(h, under).is_ok());
                    if sunk {
                        break;
                    }
                    skipped += 1;
                }
                if sunk {
                    continue;
                }
                // A Peek, or no always-on-top window to go behind: the front of the band.
                for h in std::iter::once(f).chain(shadow) {
                    // Fences created during the peek (resync_windows) are not topmost yet.
                    if let Err(e) = desktop::set_topmost(h, true) {
                        refused.get_or_insert(e);
                    }
                }
                if let Err(e) = desktop::raise_in_band(f) {
                    refused.get_or_insert(e);
                }
                if let Some(sh) = shadow {
                    let _ = desktop::insert_after(sh, f);
                }
            }
        });
        if let Some(e) = refused
            && !std::mem::replace(&mut self.topmost_refused, true)
        {
            tracing::warn!(error = %e, "topmost placement failed");
        }
        // The drag shield stays directly above the raised desktop, under the floating fences.
        if let (Some(shield), Some(host), false) = (drag_shield(), self.host, self.peeking) {
            let _ = desktop::insert_above(shield, host.host);
        }
        // Once per show desktop: what the fences float behind.
        if !self.peeking && !std::mem::replace(&mut self.band_logged, true) {
            match band.get(skipped) {
                Some(&under) => tracing::info!(
                    class = %desktop::class_name(under),
                    always_on_top = band.len(),
                    skipped,
                    "show desktop: the fences float under the other always-on-top windows"
                ),
                None => tracing::info!(
                    always_on_top = band.len(),
                    skipped,
                    "show desktop: no always-on-top window to go under, the fences float at the front"
                ),
            }
        }
    }

    /// Re-resolves the icon host and re-inserts every fence (and the sentinel) above it.
    pub fn reanchor(&mut self, reason: &'static str) {
        if self.peeking {
            // Fences live in the topmost band during Peek; insert_above / send_to_bottom would
            // strip WS_EX_TOPMOST and drop them behind the dimmer. Re-apply the peek band
            // instead. (`set_peek(false)` clears `peeking` before calling us, so the restore
            // path still does the normal desktop-band placement.)
            tracing::debug!(reason, "reanchor during peek: reordering in topmost band");
            self.place_topmost_band();
            return;
        }
        if self.show_desktop_active
            && self.behavior == ShowDesktopBehavior::KeepVisible
            && self.show_desktop_under.is_none()
        {
            tracing::debug!(
                reason,
                "reanchor during show desktop: reordering in topmost band"
            );
            self.place_topmost_band();
            return;
        }
        let resolved = desktop::resolve_icon_host(self.generation);
        if resolved != self.host {
            self.clear_hover_front();
            tracing::info!(
                reason,
                old = ?self.host,
                new = ?resolved,
                layers = %desktop::describe_desktop_windows(),
                "icon host changed"
            );
            self.host = resolved;
        }
        self.place_rolled_front();
        let raised = Self::desktop_is_raised_over_us(self.host);
        if !self.show_desktop_active && self.desktop_passes_over_us(self.host, raised, reason) {
            // Placed now, the fences would go to the top of the ordinary windows: nothing
            // stands above the desktop's window for these few ms. The retry places them.
            self.retry_soon();
            return;
        }
        let started = Instant::now();
        let Some(host) = self.host else {
            self.clear_hover_front();
            tracing::warn!("no icon host found; falling back to HWND_BOTTOM");
            self.with_anchoring(|s| {
                // Each window goes under the one sent before it. 允许栅栏重叠: from the top
                // fence down, so the stack is as it was (the other way round it turns over,
                // which shows only where fences lie on each other).
                let mut windows = s.all_windows();
                if s.keep_stack {
                    windows = from_the_top(&s.fences);
                    windows.push(s.sentinel.hwnd());
                }
                for w in windows {
                    if s.is_rolled_front_window(w) {
                        continue;
                    }
                    let _ = desktop::send_to_bottom(w);
                }
                if let Some(shield) = drag_shield() {
                    let _ = desktop::send_to_bottom(shield);
                }
            });
            return;
        };
        let mut refused = None;
        let mut failed = 0;
        let mut placed_above = None;
        self.with_anchoring(|s| {
            let mode = s.mode;
            let place = |w: HWND| -> Result<Option<HWND>> {
                match mode {
                    ZMode::InsertAboveHost => desktop::insert_above(w, host.host),
                    ZMode::HwndBottom => desktop::send_to_bottom(w).map(|()| None),
                }
            };
            let _ = place(s.sentinel.hwnd());
            // Each fence is inserted directly above the host, so the *last* one placed ends up
            // lowest. Iterate in reverse: the end of `fences` (newest / last raised) is on top.
            for (f, shadow) in s.fences.clone().into_iter().rev() {
                if s.is_hover_front_window(f) || s.is_rolled_front_window(f) {
                    continue;
                }
                match place(f) {
                    Ok(above) => placed_above = placed_above.or(above),
                    Err(e) => {
                        tracing::debug!(hwnd = ?f, error = %e, "anchor SetWindowPos failed");
                        failed += 1;
                        refused.get_or_insert((f, e));
                    }
                }
                if let Some(sh) = shadow {
                    let _ = desktop::insert_after(sh, f);
                }
            }
            // The drag shield stays under the fences: placed last, it is the lowest.
            if let Some(shield) = drag_shield() {
                let _ = place(shield);
            }
        });
        self.note_refusal(host.host, refused, failed);
        self.note_placed_above(placed_above);
        tracing::debug!(
            reason,
            fences = self.fences.len(),
            ms = started.elapsed().as_secs_f32() * 1000.0,
            "reanchor"
        );
    }

    /// Logs once when the fences start going above a window they may not go under (one of an
    /// elevated program, lowest above the desktop) and once when they are directly above the
    /// desktop again: the anchor check repeats the placement every pass.
    fn note_placed_above(&mut self, above: Option<HWND>) {
        let key = above.map(|h| h.0 as isize);
        if key == self.placed_above {
            return;
        }
        self.placed_above = key;
        match above {
            Some(h) => tracing::info!(
                above = ?h,
                class = %desktop::class_name(h),
                above_elevated = ?pecofence_platform::process::is_elevated(desktop::window_pid(h)),
                "fences placed above a window they may not go under"
            ),
            None => tracing::info!("fences directly above the desktop again"),
        }
    }

    /// Logs a refused placement once per cause (the window it had to go under, the error):
    /// the anchor check repeats it every pass. Access denied there means that window belongs
    /// to a process running as administrator.
    fn note_refusal(
        &mut self,
        host: HWND,
        refused: Option<(HWND, pecofence_platform::Error)>,
        failed: u32,
    ) {
        let Some((fence, e)) = refused else {
            if self.anchor_refused.take().is_some() {
                tracing::info!("anchoring works again");
            }
            return;
        };
        let above = desktop::surface_window_above(host, fence);
        let cause = (above.0 as isize, e.code().0);
        if self.anchor_refused == Some(cause) {
            return;
        }
        self.anchor_refused = Some(cause);
        let class = desktop::class_name(above);
        let above_elevated = (!above.0.is_null())
            .then(|| pecofence_platform::process::is_elevated(desktop::window_pid(above)))
            .flatten();
        tracing::warn!(
            error = %e,
            failed,
            above = ?above,
            class = %class,
            above_elevated = ?above_elevated,
            "anchor SetWindowPos failed"
        );
    }

    fn with_anchoring(&mut self, f: impl FnOnce(&mut Self)) {
        ANCHORING.with(|a| a.set(true));
        f(self);
        ANCHORING.with(|a| a.set(false));
    }

    /// Is `hwnd`'s root window the desktop icon host (or another Explorer desktop window)?
    pub fn is_desktop_window(&self, hwnd: HWND) -> bool {
        if hwnd.0.is_null() {
            return false;
        }
        let root = desktop::root_ancestor(hwnd);
        if let Some(h) = self.host
            && root == h.host
        {
            return true;
        }
        let cls = desktop::class_name(root);
        (cls == "Progman" || cls == "WorkerW")
            && desktop::window_pid(root) == desktop::window_pid(desktop::shell_window())
    }

    /// Is `hwnd`'s root window Explorer's taskbar (on any monitor)?
    fn is_taskbar(&self, hwnd: HWND) -> bool {
        if hwnd.0.is_null() {
            return false;
        }
        let root = desktop::root_ancestor(hwnd);
        let cls = desktop::class_name(root);
        (cls == "Shell_TrayWnd" || cls == "Shell_SecondaryTrayWnd")
            && desktop::window_pid(root) == desktop::window_pid(desktop::shell_window())
    }

    /// The desktop's clicks are followed (the raw input sink is on) while the desktop, the
    /// taskbar or no window at all is in front. From the last two a click brings the desktop to
    /// the front without a foreground event (sign-in, the end of a process whose window was in
    /// front), so waiting for that event lost the double-click. Windows 10 often reports no
    /// event for a click on the desktop from any window (an app that opened at sign-in, a
    /// virtual desktop switch): there they are followed all the time. The sink takes only
    /// presses on the bare desktop (`begin_marquee`); it costs one message per pointer report,
    /// about 22 us on Server 2022 and 1.8 us on Server 2025 (GitHub #251: 1.2 to 2.8 % of a core
    /// at 1,000 reports a second). Following them only while the desktop, the taskbar or no
    /// window is in front was tried (2026-11-22): every case in PF-Win10 worked as before but the
    /// one at sign-in, where the click on the desktop from the window that opened then (Notepad
    /// from the Startup folder, then Windows' Copilot) came without an event and the poll found
    /// the desktop in front only after that press: the first double-click was lost.
    /// The window of Windows 11's desktop menu counts as the desktop: it keeps the foreground
    /// after the menu was closed with Esc, and a click where one of Windows' own icons stands
    /// changes nothing about that, so no event came and the next right-click there went unseen
    /// (GitHub #341).
    fn follows_desktop_clicks(&self, hwnd: HWND) -> bool {
        self.generation == Generation::Legacy
            || hwnd.0.is_null()
            || self.is_desktop_window(hwnd)
            || self.is_taskbar(hwnd)
            || is_desktop_menu_host(hwnd)
    }

    /// One of our fences, popups (rename, notice) or menus: show desktop goes on while it is in
    /// front. Settings and the dialogs of this process (Explorer's Properties, a confirmation)
    /// end it like any app's window, or the floating fences would cover them.
    pub fn is_own_overlay(&self, hwnd: HWND) -> bool {
        let root = desktop::root_ancestor(hwnd);
        let cls = desktop::class_name(root);
        ((cls.starts_with("PecoFence.") && cls != crate::settings_host::SETTINGS_CLASS)
            || cls == "#32768")
            && desktop::window_pid(root) == std::process::id()
    }

    /// Have our windows ended up *below* the desktop window `host`? (Explorer raised it.)
    fn desktop_is_raised_over_us(host: Option<IconHost>) -> bool {
        let Some(h) = host else { return false };
        desktop::is_below(h.host, SENTINEL_CLASS) || desktop::is_below(h.host, FENCE_CLASS)
    }

    /// Windows 10 and Windows 11 up to 23H2, once the icon view has left Progman for a WorkerW:
    /// when the desktop is activated (a click on it, the window in front minimized or closed)
    /// Windows puts that WorkerW above every window and back again 2 to 7 ms later, while
    /// Explorer's wallpaper layer stays where it is (builds 17763 and 20348, with and without
    /// PecoFence running). Show desktop raises both at once. A check that ran in those
    /// milliseconds took the raise for show desktop: the fences floated above the other
    /// programs' windows until another window came to the front, also through a Peek opened
    /// and closed meanwhile; and a placement that ran then (the end of a Peek) put the fences
    /// at the top of the ordinary windows, since nothing stood above the desktop's window
    /// (feedback #356). True while the icons' window alone stands above our windows: nothing
    /// is decided or placed then and the checks look again a moment later. A raise that lasts
    /// longer than `DESKTOP_PASS_LIMIT` is no pass and is handled as before.
    /// `raised`: what `desktop_is_raised_over_us` says for `host`.
    fn desktop_passes_over_us(
        &mut self,
        host: Option<IconHost>,
        raised: bool,
        reason: &'static str,
    ) -> bool {
        let over_us =
            |w: HWND| desktop::is_below(w, SENTINEL_CLASS) || desktop::is_below(w, FENCE_CLASS);
        let alone = raised
            && host.is_some_and(|h| h.kind == desktop::HostKind::WorkerW)
            && desktop::wallpaper_layer().is_some_and(|layer| !over_us(layer));
        if !alone {
            self.pass_seen = None;
            return false;
        }
        let since = *self.pass_seen.get_or_insert_with(|| {
            tracing::info!(
                reason,
                layers = %desktop::describe_desktop_windows(),
                "the icons' window alone stands above the other windows, the wallpaper layer does not: Windows' own short raise when the desktop is activated, no show desktop; nothing is placed until it is back"
            );
            Instant::now()
        });
        since.elapsed() < DESKTOP_PASS_LIMIT
    }

    /// Show desktop (Win+D): Explorer raises the desktop window over every other window, the
    /// fences included, and gives it the foreground; it is over once another window comes to
    /// the front. On 24H2+ Progman itself moves up, on older builds the WorkerW the icons were
    /// moved into (`host`, as resolved now). Windows lets no normal window go above the raised
    /// desktop (SetWindowPos succeeds and changes nothing), so with 「保持栅栏可见」 the fences
    /// float in the topmost band until it ends; with 「随桌面隐藏」 they stay behind it.
    /// `reason`: which check found it (the foreground hook, its retry, the periodic check).
    fn check_show_desktop(&mut self, host: Option<IconHost>, reason: &'static str) {
        let foreground = desktop::foreground_window();
        if !self.show_desktop_active {
            let raised = Self::desktop_is_raised_over_us(host);
            // Asked at every check, raised or not: "not raised" ends a pass that was seen.
            let passing = self.desktop_passes_over_us(host, raised, reason);
            let raised = raised && !passing;
            if !raised || self.is_desktop_window(foreground) {
                self.raised_not_front = false;
            } else if reason == "periodic check" && !self.raised_not_front {
                // Not show desktop as Explorer does it (it gives the desktop the foreground
                // when it raises it): the fences stay where they are. Said once until it ends,
                // and by the periodic check only: on the way out of show desktop the desktop
                // is still raised for a moment after another window came to the front.
                // Feedback #254's log could not tell what was in front or where the fences stood.
                self.raised_not_front = true;
                self.note_raised_not_front(host, foreground, reason);
            }
            if raised && self.is_desktop_window(foreground) {
                self.clear_hover_front();
                self.show_desktop_active = true;
                self.parked_over_raised = false;
                self.show_desktop_since = Some(Instant::now());
                if let Some(callback) = self.on_desktop_front.as_ref() {
                    callback();
                }
                let host_kind = host.map(|h| h.kind);
                match self.behavior {
                    ShowDesktopBehavior::KeepVisible => tracing::info!(
                        reason,
                        ?host_kind,
                        layers = %desktop::describe_desktop_windows(),
                        "show desktop: floating the fences above the raised desktop"
                    ),
                    ShowDesktopBehavior::HideWithDesktop => tracing::info!(
                        reason,
                        ?host_kind,
                        layers = %desktop::describe_desktop_windows(),
                        "show desktop: fences stay behind the raised desktop"
                    ),
                }
            }
        } else if !foreground.0.is_null()
            && !self.is_desktop_window(foreground)
            && !self.is_own_overlay(foreground)
            && !is_shell_popup(desktop::class_name(desktop::root_ancestor(foreground)).as_str())
        {
            self.end_show_desktop("another window came to the front");
        }
    }

    /// The desktop window is above some of our windows while `foreground`, not the desktop, is
    /// in front: one line with that window's class, how many fences are below the desktop and
    /// how many are minimized (minimized windows may stand below it), and Explorer's desktop
    /// windows in their order.
    fn note_raised_not_front(
        &self,
        host: Option<IconHost>,
        foreground: HWND,
        reason: &'static str,
    ) {
        let front = desktop::root_ancestor(foreground);
        let windows = desktop::top_level_windows();
        let host_index = host.and_then(|h| windows.iter().position(|&w| w == h.host));
        let below = self
            .fences
            .iter()
            .filter(|(f, _)| windows.iter().position(|w| w == f) > host_index)
            .count();
        let minimized = self
            .fences
            .iter()
            .filter(|(f, _)| desktop::is_iconic(*f))
            .count();
        tracing::info!(
            reason,
            class = %desktop::class_name(front),
            fences = self.fences.len(),
            below,
            minimized,
            layers = %desktop::describe_desktop_windows(),
            "show desktop: not taken as one, the desktop is above the fences while another window is in front"
        );
    }

    /// A window of another program that shows over the raised desktop where a fence is, while
    /// the desktop still has the foreground: one shown without being activated. Explorer leaves
    /// it above the raised desktop, and the fences, floating in the topmost band, covered it
    /// until it came to the front (measured with a stand-in window on Windows 10 19045,
    /// Windows 11 26300 and Server 2025). A black window then looks like a wallpaper gone
    /// black with only the icons and the taskbar left, which is what #187 describes after
    /// opening a file with WPS Office; WPS itself was not tested. The fences go under such a
    /// window (`show_desktop_under`). Windows that are always on top were over the desktop
    /// before and do not count, nor do overlays, tool windows and Windows' own surfaces.
    fn program_window_over_raised_desktop(&self, host: Option<IconHost>) -> Option<HWND> {
        let host = host?;
        let windows = desktop::top_level_windows();
        let host_index = windows.iter().position(|&w| w == host.host)?;
        let own = std::process::id();
        let fences: Vec<RECT> = self
            .fences
            .iter()
            .filter(|(f, _)| desktop::is_visible(*f))
            .map(|(f, _)| window::window_rect(*f))
            .collect();
        windows[..host_index].iter().copied().find(|&w| {
            // Nearly every window above the raised desktop is always on top: that test first.
            let ex = desktop::ex_style(w);
            let overlay = ex & style::EX_LAYERED != 0 && ex & style::EX_TRANSPARENT != 0;
            if desktop::is_topmost(w)
                || overlay
                || ex & (style::EX_TOOLWINDOW | style::EX_NOACTIVATE) != 0
                || !desktop::has_visible_surface(w)
                || desktop::window_pid(w) == own
                || self.is_desktop_window(w)
            {
                return false;
            }
            let class = desktop::class_name(w);
            if class == SHELL_CORE_WINDOW || is_shell_popup(&class) {
                return false;
            }
            let rect = desktop::frame_rect(w).unwrap_or_else(|| window::window_rect(w));
            fences
                .iter()
                .any(|f| crate::layout::clearance::overlaps(&rect, f, 0))
        })
    }

    /// An icon was started from a fence just now.
    pub fn note_started(&mut self) {
        self.started_at = Some(Instant::now());
    }

    /// Show desktop goes on, a fence has the foreground, and Windows reported that a window of
    /// another program asked for it (`asked_front`): the program started from a fence, whose
    /// window came after one more press on a fence. Windows refuses a new program the foreground
    /// once the user's input went elsewhere after its start, and under show desktop it leaves
    /// that window below the raised desktop: nothing of it shows, only its taskbar button
    /// flashes, until that button is clicked (GitHub #339; build 26100, a stand-in window and
    /// Microsoft Edge: 7 and 13 s, as long as was looked; Windows alone does the same after a
    /// click on the bare desktop). PecoFence has the foreground then and passes it on: the
    /// window comes to the front and show desktop ends as with any window. While a button is
    /// held (a press or a drag on a fence) the show desktop poll asks again.
    fn hand_front_over(&mut self) {
        let Some(asked) = self.asked_front else {
            return;
        };
        let window = HWND(asked as *mut core::ffi::c_void);
        let front = desktop::root_ancestor(desktop::foreground_window());
        if !desktop::has_visible_surface(window) || desktop::class_name(front) != FENCE_CLASS {
            // That window is gone or not shown yet, or the user went on to something else (a
            // menu, a rename box, the desktop).
            self.asked_front = None;
            return;
        }
        if window::primary_button_down_async() {
            return;
        }
        self.asked_front = None;
        self.started_at = None;
        let class = desktop::class_name(window);
        window::bring_to_front(window);
        tracing::info!(
            %class,
            "show desktop: the window of a program started from a fence asked for the foreground while a fence had it; handed over"
        );
    }

    /// Leaves the topmost band straight into the fences' place above the desktop: the windows
    /// Windows restores (and the one that came to the front) stay above them. Taking the topmost
    /// flag away first put the fences over every window until the next check.
    fn end_show_desktop(&mut self, reason: &'static str) {
        self.show_desktop_active = false;
        self.show_desktop_under = None;
        self.asked_front = None;
        self.topmost_refused = false;
        self.band_logged = false;
        let front = desktop::root_ancestor(desktop::foreground_window());
        // A wallpaper that "went black" while a program opened after show desktop (#187) may be
        // Explorer rebuilding its desktop windows or the program's own window under fences
        // that still floated (the second was reproduced with a stand-in window, the report's
        // own program was not tested): how long show desktop lasted, whether that window is
        // maximized and what Explorer's desktop windows are now tell the two apart.
        let lasted_ms = self
            .show_desktop_since
            .take()
            .map_or(0, |t| t.elapsed().as_millis() as u64);
        // The taskbar in front does not make Explorer lower the desktop: `still_raised` with
        // the taskbar's class says the fences now wait over the raised desktop.
        let still_raised = Self::desktop_is_raised_over_us(self.host);
        self.parked_over_raised = still_raised && is_explorer_window(front);
        tracing::info!(
            reason,
            class = %desktop::class_name(front),
            front_zoomed = desktop::is_zoomed(front),
            lasted_ms,
            still_raised,
            layers = %desktop::describe_desktop_windows(),
            "show desktop ended"
        );
        self.reanchor(reason);
    }

    /// The window that sits between the host and our windows, or the host itself when some of
    /// ours are below it (`is_anchored` is false); `None` when they are all in place.
    fn first_intruder(&self) -> Option<HWND> {
        let h = self.host?;
        let ours = self.desktop_block();
        let windows = desktop::top_level_windows();
        let host_index = windows.iter().position(|&w| w == h.host)?;
        let mut remaining = ours.len();
        for &cursor in windows[..host_index].iter().rev() {
            if ours.contains(&cursor) {
                remaining -= 1;
                if remaining == 0 {
                    return None;
                }
            } else if !self.is_hover_front_window(cursor)
                && !self.is_rolled_front_window(cursor)
                && desktop::has_visible_surface(cursor)
                && !is_drag_overlay(cursor)
            {
                return Some(cursor);
            }
        }
        Some(h.host)
    }

    /// The fences' block above the desktop was broken (a window went between, or the desktop
    /// came over some of them): logs what did it, once per window, until it happens again
    /// with another one.
    fn note_covered(&mut self, reason: &'static str) {
        let Some(by) = self.first_intruder() else {
            return;
        };
        let key = Some(by.0 as isize);
        if key == self.covered_by {
            return;
        }
        self.covered_by = key;
        let desktop = self.host.is_some_and(|h| h.host == by);
        tracing::info!(
            reason,
            window = ?by,
            class = %desktop::class_name(by),
            desktop,
            elevated = ?pecofence_platform::process::is_elevated(desktop::window_pid(by)),
            "fences covered; placing them above the desktop again"
        );
    }

    /// A fence stands above the window in front, another program's, where both are on screen,
    /// and nothing of ours floats it there (no Peek, no show desktop, not the docked fence a
    /// hover brought to the front). GitHub #329 is a picture of that after a switch between
    /// windows, and no line of the log could tell why: every way into it that the checks know
    /// they also end at once. So each check looks before it moves anything, and one that finds
    /// it a second time for the same window says what the anchor sees: that window, where the
    /// desktop's window stands, and the lowest window of another program above the desktop,
    /// which is the one the fences are placed under. When it is over, how long it lasted.
    fn note_fence_over_front(&mut self, reason: &'static str) {
        let front = desktop::root_ancestor(desktop::foreground_window());
        let windows = desktop::top_level_windows();
        let at = |w: HWND| windows.iter().position(|&x| x == w);
        let own = std::process::id();
        // A folder window is File Explorer's, in the process of the desktop, and a program's
        // window all the same: GitHub #273 names a folder opened from a fence whose window "may
        // appear behind the fences".
        let program = desktop::window_pid(front) != own
            && (!is_explorer_window(front) || pecofence_platform::dialogs::is_explorer(front));
        let fences_above = match at(front) {
            Some(front_at) if program && !self.show_desktop_active => {
                let rect = window::window_rect(front);
                let over = |f: HWND| {
                    desktop::is_visible(f)
                        && !self.is_hover_front_window(f)
                        && !self.is_rolled_front_window(f)
                        && at(f).is_some_and(|i| i < front_at)
                        && crate::layout::clearance::overlaps(&window::window_rect(f), &rect, 0)
                };
                self.fences.iter().filter(|(f, _)| over(*f)).count()
            }
            _ => 0,
        };
        let key = front.0 as isize;
        let seen = self
            .over_front
            .filter(|(w, ..)| *w == key && fences_above > 0);
        if let Some((_, since, true)) = self.over_front.filter(|_| seen.is_none()) {
            let lasted_ms = since.elapsed().as_millis() as u64;
            tracing::info!(
                reason,
                lasted_ms,
                "no fence stands above the window in front any more"
            );
        }
        self.over_front = match seen {
            _ if fences_above == 0 => None,
            None => Some((key, Instant::now(), false)),
            Some((_, since, true)) => Some((key, since, true)),
            Some((_, since, false)) => {
                let host_at = self.host.and_then(|h| at(h.host));
                let under = (windows[..host_at.unwrap_or(0)].iter().rev().copied())
                    .find(|&w| desktop::window_pid(w) != own && desktop::has_visible_surface(w));
                let by = under.map(desktop::class_name).unwrap_or_default();
                let host_kind = self.host.map(|h| h.kind);
                tracing::info!(
                    reason,
                    class = %desktop::class_name(front),
                    since_ms = since.elapsed().as_millis() as u64,
                    fences_above,
                    fences_always_on_top = self.fences.iter().filter(|(f, _)| desktop::is_topmost(*f)).count(),
                    front_always_on_top = desktop::is_topmost(front),
                    front_cloaked = desktop::is_cloaked(front),
                    front_elevated = ?pecofence_platform::process::is_elevated(desktop::window_pid(front)),
                    desktop_above_front = host_at < at(front) && host_at.is_some(),
                    ?host_kind,
                    by = %by,
                    by_always_on_top = under.is_some_and(desktop::is_topmost),
                    parked = self.parked_over_raised,
                    layers = %desktop::describe_desktop_windows(),
                    "a fence stands above the window in front"
                );
                Some((key, since, true))
            }
        };
    }

    /// Are all our windows directly above the host (contiguous block ending at host)?
    fn is_anchored(&self) -> bool {
        let Some(h) = self.host else { return false };
        let ours = self.desktop_block();
        let windows = desktop::top_level_windows();
        let Some(host_index) = windows.iter().position(|&w| w == h.host) else {
            return false;
        };
        let mut remaining = ours.len();
        for &cursor in windows[..host_index].iter().rev() {
            if ours.contains(&cursor) {
                remaining -= 1;
                if remaining == 0 {
                    return true;
                }
            } else if !self.is_hover_front_window(cursor)
                && !self.is_rolled_front_window(cursor)
                && desktop::has_visible_surface(cursor)
                && !is_drag_overlay(cursor)
            {
                return false;
            }
        }
        false
    }

    /// Every fence's no-activate style follows the window in front (`follow_shell_flyout`).
    pub fn fences_follow_flyout(&self, seen_by: &'static str) {
        let fences: Vec<HWND> = self.fences.iter().map(|(fence, _)| *fence).collect();
        let changed = follow_shell_flyout(&fences);
        if changed > 0 {
            let front = desktop::foreground_window();
            tracing::info!(
                fences = changed,
                seen_by,
                front_class = %desktop::class_name(front),
                front_band = desktop::window_band(front),
                "the foreground went to or from a window of the shell's own bands: while one is in front the fences take a press as ordinary windows"
            );
        }
    }

    /// Whether `on_foreground` was last told of `hwnd`, and that at or after `since`.
    pub fn told_of_front_since(&self, hwnd: HWND, since: Instant) -> bool {
        self.last_foreground == hwnd.0 as isize && self.last_foreground_at >= since
    }

    pub fn on_foreground(&mut self, hwnd: HWND) {
        self.last_foreground = hwnd.0 as isize;
        self.last_foreground_at = Instant::now();
        self.fences_follow_flyout("foreground event");
        if let Some(callback) = self.on_foreground_changed.as_ref() {
            callback(hwnd);
        }
        let root = desktop::root_ancestor(hwnd);
        let cls = desktop::class_name(root);
        // Windows 11's desktop menu: this window of Explorer's comes to the front with it, and
        // with no other menu (the taskbar's and a folder window's leave their window in front).
        // Explorer keeps it, empty, after the menu closed. It can be the next in line when
        // another window closes (a name box, the Peek, another program's): no menu is up then.
        if is_desktop_menu_host(root) {
            if front_after_a_closed_one() {
                tracing::debug!(
                    "the empty window of the desktop's menu came to the front after a window that closed: no menu is up"
                );
            } else {
                self.on_desktop_menu_up(
                    "the window of Windows 11's desktop menu came to the front",
                );
                self.quick.windows11_menu = Some(Instant::now());
            }
        }
        // A window of the shell helper or of a 属性 process is a dialog of ours, as it was when
        // it opened inside PecoFence: no window of another program came to the front. One
        // that shows belongs to the fence it was opened from, which takes the keyboard back
        // when it closes; with two 属性 windows from two fences each goes back to its own. The
        // helper's hidden window, in front while a command runs, is nobody's dialog: it has
        // no size. (A box is in front a moment before it is visible, so that is not asked.)
        let helper = self
            .helper_fence
            .as_ref()
            .and_then(|of| of(desktop::window_pid(root)));
        if let Some(fence) = helper {
            let rect = window::window_rect(root);
            let sized = rect.right > rect.left && rect.bottom > rect.top;
            tracing::info!(%cls, sized, of_a_fence = fence != 0, "a window of a shell helper process is in front");
            if sized && fence != 0 {
                self.dialog_from = Some(DialogFrom {
                    fence: HWND(fence as *mut core::ffi::c_void),
                    dialog: Some(root),
                });
            }
            return;
        }
        // The window the user goes to from a shell popup is the real change.
        if is_shell_popup(&cls) {
            tracing::debug!(%cls, "shell popup in front; foreground change ignored");
            return;
        }
        if !is_explorer_window(root) {
            // Another program's window: Explorer lowers the desktop within the second after
            // this event, which is watched anyway.
            self.parked_over_raised = false;
        }
        // Windows reports a window's request for the foreground before it grants it, and when
        // it refuses it, too: a window of ours is still in front. A refused window shows
        // later, under the fences. A window that is gone by now has no process (200 windows
        // of one program that end at once are reported one after the other).
        let own = std::process::id();
        let front = desktop::root_ancestor(desktop::foreground_window());
        let asker = desktop::window_pid(root);
        if asker != 0
            && asker != own
            && desktop::window_pid(front) == own
            && !self.is_desktop_window(hwnd)
        {
            self.refused_front = Some((root.0 as isize, Instant::now()));
            self.sentinel
                .set_timer(TIMER_REFUSED_FRONT, REFUSED_FRONT_LOOK_MS);
            tracing::info!(
                class = %cls,
                shows = desktop::has_visible_surface(root),
                peeking = self.peeking,
                show_desktop = self.show_desktop_active,
                "a window of another program asked for the foreground while a window of ours has it (Windows grants that a moment later, or refuses it when a press on a fence came after the open and shows the window under the fences): it is looked for until it shows, and the fences are placed then"
            );
        }
        if self.peeking {
            // Peek is a glance: the first foreign window that comes to the front ends it. Our
            // own windows (fences, dimmer, rename popup, menus) do not.
            let ours = cls == FENCE_CLASS
                || cls == SENTINEL_CLASS
                || cls.starts_with("PecoFence.")
                || cls == "#32768";
            if !ours && !root.0.is_null() {
                tracing::info!(class = %cls, "foreground changed during peek; ending it");
                if let Some(cb) = self.on_peek_interrupted.as_ref() {
                    cb();
                }
            }
            return;
        }
        let is_desktop = self.is_desktop_window(hwnd);
        let follow = self.follows_desktop_clicks(hwnd);
        let raised = Self::desktop_is_raised_over_us(self.host);
        let held = window::primary_button_down_async();
        let back_to = self.fence_after_dialog(held);
        tracing::debug!(?hwnd, %cls, is_desktop, raised, "foreground changed");
        if cls == SWITCHER_CLASS {
            self.switch_looks = AFTER_SWITCH_LOOKS;
            self.sentinel
                .set_timer(TIMER_FOREGROUND_AFTER_SWITCH, AFTER_SWITCH_LOOK_MS);
        }
        // Only the changes to and from the desktop, once each: they say what was in front and
        // whether the desktop's clicks (quick hide, marquee) are followed. Leaving the desktop,
        // the line also counts what raw input reported since the last such line.
        if is_desktop != self.desktop_front {
            self.desktop_front = is_desktop;
            let button_down = window::primary_button_down_async();
            let pt = window::cursor_pos();
            if is_desktop {
                tracing::info!(
                    class = %cls,
                    desktop = is_desktop,
                    raised,
                    button_down,
                    ?pt,
                    "foreground moved to or from the desktop"
                );
            } else {
                let seen = std::mem::take(&mut self.quick.seen);
                tracing::info!(
                    class = %cls,
                    desktop = is_desktop,
                    follow,
                    raised,
                    button_down,
                    ?pt,
                    inputs = seen.inputs,
                    unreadable = seen.unreadable,
                    presses = seen.presses,
                    taken = seen.taken,
                    on_ours = seen.on_ours,
                    not_desktop = seen.not_desktop,
                    on_icon = seen.on_icon,
                    "foreground moved to or from the desktop"
                );
            }
        }

        if is_desktop {
            if let Some(callback) = self.on_desktop_front.as_ref() {
                callback();
            }
            let sink_was_on = self.quick.sink_registered;
            self.set_raw_input_sink(true);
            let pt = window::cursor_pos();
            self.quick
                .desktop_activated(sink_was_on, held, Instant::now(), pt);
            // The press that activated the desktop reached Explorer before the sink existed: a
            // drag it starts still draws a marquee (from where the pointer is now). A press the
            // sink already took keeps its own point: this event can come 200 ms into the drag,
            // and starting again there moved the rectangle's corner (0.5.1 release test).
            // Activated any other way, the desktop ends the fence selection like a click on it
            // does, unless a dialog opened from a fence just closed (the fence takes it back below).
            if held {
                if self.quick.marquee_origin.is_none() {
                    self.press_at(pt, Instant::now(), true);
                }
            } else if back_to.is_none() {
                // The event is handled a moment after it happened. A fence that took the
                // foreground from the desktop meanwhile (files let go beside it: Explorer's
                // desktop took the drop, the fence the keyboard) keeps its selection: the
                // desktop is not in front any more, and nobody clicked it.
                if self.is_desktop_window(desktop::foreground_window()) {
                    self.emit_marquee(MarqueeEvent::Pressed {
                        additive: additive_modifier(),
                        invert: invert_modifier(),
                    });
                } else {
                    tracing::debug!(
                        "the desktop's foreground event came after another window took the foreground: no selection is ended"
                    );
                }
            }
        } else {
            self.set_raw_input_sink(follow);
            self.quick.pending_click = None;
            if self.quick.marquee_origin.take().is_some()
                && std::mem::take(&mut self.quick.marquee_live)
            {
                self.sentinel.kill_timer(TIMER_MARQUEE_WATCH);
                self.emit_marquee(MarqueeEvent::Cancelled);
            }
        }

        // Explorer may reorder the host slightly after the foreground event (Win+D activates
        // the desktop before raising it), so verify now and again on a short retry ladder.
        self.ensure_anchored("foreground");
        self.retry_step = 0;
        self.sentinel.set_timer(TIMER_RETRY, RETRY_DELAYS_MS[0]);
        if self.show_desktop_active
            && self
                .started_at
                .is_some_and(|at| at.elapsed() < STARTED_FRONT_FOR)
            && !is_desktop
            && desktop::window_pid(root) != std::process::id()
            && !is_explorer_window(root)
        {
            self.asked_front = Some(root.0 as isize);
            self.hand_front_over();
        }
        if let Some(fence) = back_to {
            // As Explorer's window gets the keyboard back when its Properties close.
            let claimed = window::claim_foreground(fence);
            tracing::info!(
                claimed,
                "the fence the dialog was opened from takes the foreground back"
            );
        }
    }

    /// The fences that windows of other programs hide completely right now (or will, once a
    /// Peek ends and the fences are back above the desktop), shadow included. Such a fence
    /// fades in and out with the Peek's dimmer; one of which any part shows is left out,
    /// because fading it would make that part blink. A window counts when it paints a surface,
    /// is a program's window (no overlay, no surface of Windows itself), and its drawn frame
    /// holds the whole fence (the part of it in its own monitor's work area).
    pub fn covered_fences(&self) -> Vec<HWND> {
        // Fences kept over the raised desktop are in the topmost band: nothing covers them.
        if self.show_desktop_active
            && self.behavior == ShowDesktopBehavior::KeepVisible
            && self.show_desktop_under.is_none()
        {
            return Vec::new();
        }
        let Some(host) = self.host else {
            return Vec::new();
        };
        let windows = desktop::top_level_windows();
        let Some(host_index) = windows.iter().position(|&w| w == host.host) else {
            return Vec::new();
        };
        let own = std::process::id();
        // Overlays and Windows' own surfaces span the screen without hiding it: the task
        // switcher and the desktop switcher are tool windows that take no focus, Start, search
        // and the notification centre are top-level core windows.
        let no_cover =
            style::EX_LAYERED | style::EX_TRANSPARENT | style::EX_TOOLWINDOW | style::EX_NOACTIVATE;
        let covers: Vec<(HWND, RECT)> = windows[..host_index]
            .iter()
            .filter(|&&w| {
                desktop::has_visible_surface(w)
                    && desktop::ex_style(w) & no_cover == 0
                    && desktop::window_pid(w) != own
                    && desktop::class_name(w) != SHELL_CORE_WINDOW
            })
            .filter_map(|&w| desktop::frame_rect(w).map(|r| (w, r)))
            .collect();
        if covers.is_empty() {
            return Vec::new();
        }
        let monitors = pecofence_platform::monitors::enumerate();
        self.fences
            .iter()
            .filter(|(f, shadow)| {
                if !desktop::is_visible(*f) {
                    return false;
                }
                let body = window::window_rect(*f);
                let cast = shadow
                    .filter(|s| desktop::is_visible(*s))
                    .map_or(body, window::window_rect);
                // The shadow's spill under the taskbar or onto the next monitor does not count.
                let screen = monitors
                    .iter()
                    .find(|m| crate::layout::clearance::overlaps(&m.bounds, &body, 0))
                    .map(|m| m.work_area);
                let seen = screen.map_or(cast, |b| RECT {
                    left: cast.left.max(b.left),
                    top: cast.top.max(b.top),
                    right: cast.right.min(b.right),
                    bottom: cast.bottom.min(b.bottom),
                });
                let by = covers.iter().find(|(_, c)| rect_holds(c, &seen));
                if let Some((w, _)) = by {
                    tracing::debug!(
                        fence = ?f,
                        by = ?w,
                        class = %desktop::class_name(*w),
                        ex_style = format_args!("{:#x}", desktop::ex_style(*w)),
                        "fence hidden by a window"
                    );
                }
                by.is_some()
            })
            .map(|(f, _)| *f)
            .collect()
    }

    /// Before `set_peek(true)`: `fences` stay where they are (under the windows that hide
    /// them) until `release_peek_held`.
    pub fn hold_for_peek(&mut self, fences: &[HWND]) {
        self.peek_held = fences.to_vec();
    }

    /// Whether the Peek has not raised `hwnd` yet (`hold_for_peek`).
    pub fn is_peek_held(&self, hwnd: HWND) -> bool {
        self.peek_held.contains(&hwnd)
    }

    /// The held fences join the others in the Peek's band. False when none was held.
    pub fn release_peek_held(&mut self) -> bool {
        if self.peek_held.is_empty() {
            return false;
        }
        let count = self.peek_held.len();
        self.peek_held.clear();
        if self.peeking {
            self.place_topmost_band();
        }
        tracing::debug!(count, "covered fences raised into the peek band");
        true
    }

    /// The fences the running Peek made visible although they are hidden (隐藏所有栅栏): they
    /// are hidden again when it ends.
    pub fn peek_shown_fences(&self) -> Vec<HWND> {
        self.peek_shown.clone()
    }

    /// Peek (Fences Win+Space): float every fence into the topmost band above `over` (the
    /// dimmer windows, if any) and pause anchoring; `false` restores the desktop z-band.
    pub fn set_peek(&mut self, on: bool, over: &[HWND]) {
        if on == self.peeking {
            return;
        }
        self.peeking = on;
        if on {
            self.clear_hover_front();
            self.with_anchoring(|s| {
                for w in over {
                    let _ = desktop::set_topmost(*w, true);
                }
                for (f, shadow) in s.fences.clone() {
                    if s.peek_only.is_some_and(|only| only != f) {
                        continue;
                    }
                    // One that quick hide is still fading out is visible until the fade ends.
                    let quick_hidden =
                        s.quick.fences_hidden && !s.quick_hide_excluded.contains(&(f.0 as isize));
                    if !desktop::is_visible(f) || quick_hidden {
                        // Quick-hidden: fade it in for the peek (its shadow follows on its own).
                        set_fence_visible(f, shadow, true);
                        s.peek_shown.push(f);
                    }
                    if s.peek_held.contains(&f) {
                        continue;
                    }
                    for h in std::iter::once(f).chain(shadow) {
                        let _ = desktop::set_topmost(h, true);
                    }
                    let _ = desktop::raise_in_band(f);
                    if let Some(sh) = shadow {
                        let _ = desktop::insert_after(sh, f);
                    }
                }
            });
            tracing::info!(count = self.fences.len(), "peek on");
        } else {
            self.topmost_refused = false;
            self.peek_held.clear();
            self.peek_only = None;
            self.with_anchoring(|s| {
                for (f, shadow) in s.fences.clone() {
                    for h in std::iter::once(f).chain(shadow) {
                        let _ = desktop::set_topmost(h, false);
                    }
                }
                for h in std::mem::take(&mut s.peek_shown) {
                    let shadow = s.fences.iter().find(|(f, _)| *f == h).and_then(|(_, s)| *s);
                    set_fence_visible(h, shadow, false);
                }
            });
            // Show desktop may have ended during the peek, which suspends its checks; left
            // active, the fences would float above the window that came to the front.
            self.check_show_desktop(self.host, "peek off");
            self.reanchor("peek off");
            tracing::info!("peek off");
        }
    }

    /// Re-anchors only if the host changed or our block is no longer directly above it.
    fn ensure_anchored(&mut self, reason: &'static str) {
        if self.peeking {
            return;
        }
        self.note_fence_over_front(reason);
        // Windows 11 can cancel a sign-out without sending us WM_ENDSESSION(0)
        // (`shutdown_cancelled`): once the session goes on, take back the icons it left hidden.
        if self.icons.left_hidden && !window::session_ending() && !window::quit_posted() {
            self.icons.left_hidden = false;
            if !self.icons.we_hid_them {
                tracing::info!("session goes on: taking back the desktop icons left hidden");
                self.request_hide_desktop_icons();
            }
        }
        // A hide that failed at startup (desktop not ready) is retried on every tick, not only
        // when the z-order is off, so the setting converges with reality without a toggle.
        if self.icons.pending
            && self.icons.pending_attempts < HIDE_ICONS_MAX_ATTEMPTS
            && shell_icons::toggle_out().is_none()
        {
            self.icons.pending_attempts += 1;
            if self.hide_desktop_icons() {
                tracing::info!(
                    attempts = self.icons.pending_attempts,
                    "desktop icons hidden on retry"
                );
                self.icons.pending = false;
                self.icons.pending_attempts = 0;
            }
        }
        let resolved = desktop::resolve_icon_host(self.generation);
        let left_progman = self.host.map(|h| h.kind)
            == Some(desktop::HostKind::ProgmanNotYetRaised)
            && resolved.map(|h| h.kind) == Some(desktop::HostKind::WorkerW);
        if resolved != self.host && self.show_desktop_active {
            // Explorer restarted: the raised desktop went with it.
            self.end_show_desktop("icon host changed");
        }
        self.check_show_desktop(resolved, reason);
        let passing = |since: Instant| since.elapsed() < DESKTOP_PASS_LIMIT;
        if self.pass_seen.is_some_and(passing) && !self.show_desktop_active {
            // Windows' own short raise of the icons' window: it is back in a few ms, with our
            // windows where they were.
            self.retry_soon();
            return;
        }
        if self.show_desktop_active {
            if resolved != self.host {
                // Windows 10: the WorkerW the icons moved into is the raised desktop.
                tracing::info!(
                    reason,
                    old = ?self.host,
                    new = ?resolved,
                    layers = %desktop::describe_desktop_windows(),
                    "icon host changed"
                );
                self.host = resolved;
            }
            if self.behavior == ShowDesktopBehavior::KeepVisible {
                let under = self.program_window_over_raised_desktop(resolved);
                let key = under.map(|w| w.0 as isize);
                if key != self.show_desktop_under {
                    self.show_desktop_under = key;
                    match under {
                        Some(by) => tracing::info!(
                            window = ?by,
                            class = %desktop::class_name(by),
                            "show desktop: a program's window shows over the raised desktop; the fences go under it"
                        ),
                        None => tracing::info!(
                            "show desktop: that window is gone; the fences float again"
                        ),
                    }
                }
                if under.is_some() {
                    // Out of the topmost band into their place above the desktop: under it.
                    if self.fences.iter().any(|(f, _)| desktop::is_topmost(*f)) {
                        self.reanchor(reason);
                    }
                } else if !self.fences.iter().all(|(f, _)| desktop::is_topmost(*f)) {
                    self.place_topmost_band();
                }
            }
            if left_progman {
                self.watch_wallpaper_layer(reason);
            }
            self.check_wallpaper_layer(reason);
            return;
        }
        self.sync_reorder_hook();
        let host_changed = resolved != self.host;
        if host_changed || !self.is_anchored() {
            if !host_changed {
                self.note_covered(reason);
            }
            self.reanchor(reason);
            for (w, _) in self.fences.clone() {
                if desktop::is_cloaked(w) {
                    tracing::info!(hwnd = ?w, "fence was cloaked; uncloaking");
                    if let Err(e) = desktop::set_cloak(w, false) {
                        tracing::warn!(hwnd = ?w, error = %e, "uncloaking a fence failed");
                    }
                }
                let (hidden, minimized) = (!desktop::is_visible(w), desktop::is_iconic(w));
                if (hidden || minimized)
                    && !self.quick.fences_hidden
                    && !self.off_desktop.contains(&(w.0 as isize))
                {
                    tracing::info!(hwnd = ?w, hidden, minimized, reason, "fence hidden/minimized; showing");
                    desktop::show_no_activate(w);
                }
            }
        }
        if left_progman {
            self.watch_wallpaper_layer(reason);
        }
        self.check_wallpaper_layer(reason);
    }

    /// Windows 10 and Windows 11 up to 23H2. The icon view left Progman for a WorkerW. Show
    /// desktop does that, and so does a program that asks Explorer to split the desktop. WPS
    /// Office asks when it opens a file, to copy the wallpaper for the blur behind its windows
    /// (message 0x052C with 0, 0 to Progman), and takes it back a moment later (0x052C with
    /// 1, 0), which hides the layer Explorer draws the wallpaper in from then on. With Windows'
    /// icons shown the icon view draws the wallpaper instead. With the icons hidden, as
    /// PecoFence keeps them, nothing does: the wallpaper is black, with the fences and the
    /// taskbar on it, until the icons are shown again (feedback #252 and #168, GitHub #187;
    /// measured on Windows Server 2019 with WPS Office 12.1.0.29690, and with Windows' own
    /// 「显示桌面图标」 switched off and PecoFence not running). The checks of the next seconds
    /// look for that layer (`check_wallpaper_layer`).
    fn watch_wallpaper_layer(&mut self, reason: &'static str) {
        self.wallpaper_layer_watch = Some(Instant::now());
        self.wallpaper_layer_seen = false;
        tracing::info!(
            reason,
            show_desktop = self.show_desktop_active,
            icons_hidden = shell_icons::desktop_icons_hidden(),
            layer_shows = desktop::wallpaper_layer_shows(),
            "the icon view left Progman; Explorer's wallpaper layer is watched"
        );
        self.retry_soon();
    }

    /// During the watch: Explorer's wallpaper layer is hidden while Windows' icons are hidden.
    /// Explorer is asked once to show it again, with the message live wallpaper players send;
    /// the icons stay hidden. A later check logs whether the layer came back. Show desktop
    /// itself has no such layer and draws the wallpaper all the same: recognised without the
    /// layer having shown, it ends the watch. A split with the desktop in front reads as show
    /// desktop too; there the layer showed first, and Explorer is asked when it goes away.
    fn check_wallpaper_layer(&mut self, reason: &'static str) {
        if let Some(asked) = self.wallpaper_layer_asked {
            let shows = desktop::wallpaper_layer_shows();
            if shows || asked.elapsed() >= WALLPAPER_LAYER_ANSWER {
                self.wallpaper_layer_asked = None;
                tracing::info!(
                    reason,
                    shows,
                    ms = asked.elapsed().as_millis() as u64,
                    layers = %desktop::describe_desktop_windows(),
                    "Explorer's wallpaper layer after it was asked for"
                );
            }
        }
        let Some(since) = self.wallpaper_layer_watch else {
            return;
        };
        let in_worker = self.host.map(|h| h.kind) == Some(desktop::HostKind::WorkerW);
        if since.elapsed() >= WALLPAPER_LAYER_WATCH || !in_worker {
            self.wallpaper_layer_watch = None;
            tracing::debug!(
                reason,
                in_worker,
                "wallpaper layer watch over; nothing asked"
            );
            return;
        }
        if desktop::wallpaper_layer_shows() {
            self.wallpaper_layer_seen = true;
            return;
        }
        if self.show_desktop_active && !self.wallpaper_layer_seen {
            // Show desktop itself moved the icon view: the watch must not outlast it, or its
            // end, with the icon view still in the WorkerW, would read as a hidden layer.
            self.wallpaper_layer_watch = None;
            tracing::debug!(
                reason,
                "wallpaper layer watch over: show desktop moved the icon view"
            );
            return;
        }
        if since.elapsed() < WALLPAPER_LAYER_SETTLE || !shell_icons::desktop_icons_hidden() {
            return;
        }
        self.wallpaper_layer_watch = None;
        // Posted: the line below still describes the windows as they were found.
        let asked = desktop::ask_for_wallpaper_layer();
        tracing::info!(
            reason,
            asked,
            watched_ms = since.elapsed().as_millis() as u64,
            show_desktop = self.show_desktop_active,
            layer_seen = self.wallpaper_layer_seen,
            layers = %desktop::describe_desktop_windows(),
            "Explorer's wallpaper layer is hidden while Windows' icons are hidden: nothing draws the wallpaper; Explorer is asked to show it again"
        );
        if asked {
            self.wallpaper_layer_asked = Some(Instant::now());
            self.retry_soon();
        }
    }

    fn set_raw_input_sink(&mut self, on: bool) {
        if on == self.quick.sink_registered {
            return;
        }
        let r = if on {
            rawinput::register_mouse_sink(self.sentinel.hwnd())
        } else {
            rawinput::unregister_mouse_sink()
        };
        match r {
            Ok(()) => {
                self.quick.sink_registered = on;
                if on {
                    self.quick.seen = SinkCounts::default();
                }
                tracing::debug!(on, "raw input sink");
            }
            Err(e) => tracing::warn!(on, error = %e, "RegisterRawInputDevices failed"),
        }
    }

    /// `WM_INPUT` on the sentinel: left button down/up on the bare desktop drive quick hide
    /// (double-click) and the marquee (fence selection / new fence); moves in between draw it.
    fn on_raw_input(&mut self, lparam: isize) {
        self.quick.seen.inputs += 1;
        let Some(buttons) = rawinput::mouse_buttons_from_wm_input(lparam) else {
            let error = std::io::Error::last_os_error();
            self.quick.seen.unreadable += 1;
            // Once per stay of the desktop in front: a broken read would repeat on every move.
            if self.quick.seen.unreadable == 1 {
                tracing::debug!(%error, "raw input without readable mouse data");
            }
            return;
        };
        if buttons.left_down {
            self.quick.seen.presses += 1;
        }
        // A press waits for Explorer's word on its place: what the buttons do meanwhile is
        // carried out behind it, in order. Moves need nothing: the rectangle begins at the
        // next move once the press is settled, or at the release (`on_button_report`).
        // (An answer that never came, because this handler could not be entered when it was
        // posted, counts as none after half a second.)
        if let Some(press) = &self.quick.press_out
            && press.at.elapsed() > PRESS_ANSWER_LIMIT
        {
            let ask = press.ask;
            tracing::info!(
                ask,
                "desktop press: no word of Explorer's answer on its place came; it counts as none"
            );
            self.on_press_place_answer(ask, -2);
        }
        if self.quick.press_out.is_some() {
            if buttons.left_down || buttons.left_up || buttons.right_up {
                self.quick.held_reports.push(HeldReport {
                    left_down: buttons.left_down,
                    left_up: buttons.left_up,
                    right_up: buttons.right_up,
                    pt: window::cursor_pos(),
                    at: Instant::now(),
                });
            }
            return;
        }
        if !buttons.left_down && !buttons.left_up && !buttons.right_up {
            // Windows hands out the raw report before it has moved the pointer: asked here,
            // the pointer is still where the report before put it, so the rectangle stands
            // one report behind. That is 1 to 8 ms with a mouse. A source that reports every
            // 25 to 31 ms (a remote session, the test box) made the rectangle begin one step
            // late and run a step behind the pointer (stress round, perf-01 and motion-12):
            // such a report names its place itself, and the rectangle goes there.
            self.track_marquee(buttons.moved_to.map(|(x, y)| POINT { x, y }));
            return;
        }
        let report = HeldReport {
            left_down: buttons.left_down,
            left_up: buttons.left_up,
            right_up: buttons.right_up,
            pt: window::cursor_pos(),
            at: Instant::now(),
        };
        self.on_button_report(&report, false);
    }

    /// A report of the left button going down or up, or the right one going up, on the
    /// desktop. `held`: it waited behind a press whose place Explorer was asked about.
    fn on_button_report(&mut self, buttons: &HeldReport, held: bool) {
        if buttons.right_up {
            self.on_desktop_menu_button_up();
        }
        if !buttons.left_down && !buttons.left_up {
            if !held {
                self.track_marquee(None);
            }
            return;
        }
        if buttons.left_up {
            // The moves of a rectangle drawn while its press waited for Explorer were not
            // followed: it begins here, from the press to where the button came up.
            if held
                && !self.quick.marquee_live
                && let Some(origin) = self.quick.marquee_origin
            {
                let (sx, sy) = window::drag_threshold();
                if (buttons.pt.x - origin.x).abs() > sx || (buttons.pt.y - origin.y).abs() > sy {
                    tracing::debug!(?origin, pt = ?buttons.pt, "desktop marquee begins at its release: its press waited for Explorer");
                    self.quick.marquee_live = true;
                    self.report_marquee(origin, buttons.pt);
                }
            }
            self.on_desktop_button_up(held.then_some(buttons.pt));
            // Second click of the double-click released without dragging: toggle now rather
            // than 300 ms later (TIMER_QUICKHIDE stays armed as the fallback for a lost up).
            if let Some(origin) = self.quick.pending_toggle.take() {
                self.sentinel.kill_timer(TIMER_QUICKHIDE);
                if self.quick_hide_drag_started(origin) {
                    tracing::debug!("quick hide cancelled (drag/marquee started)");
                } else {
                    self.toggle_unless_icon();
                }
            }
        }
        if !buttons.left_down {
            return;
        }
        self.press_at(buttons.pt, buttons.at, false);
    }

    /// A left press on the desktop at `pt`: carried out now, or when Explorer has said whether
    /// it is on one of its icons. `marquee_only`: a press found late (the desktop came to the
    /// front with the button down, or the poll found the button down), which starts a
    /// rectangle and is no click of a double-click.
    fn press_at(&mut self, pt: POINT, at: Instant, marquee_only: bool) {
        // The press is being settled already (the sink saw it, and now the desktop comes to
        // the front with it).
        if self.quick.press_out.is_some() {
            return;
        }
        let hit = desktop::window_from_point(pt.x, pt.y);
        // On Explorer's list of desktop icons (they show): Explorer says whether the press is
        // on an icon. Asked on a thread: on this one the question stood for up to 200 ms at
        // every press while Explorer's desktop thread was busy.
        if self.press_place(hit).is_none() && desktop::class_name(hit) == "SysListView32" {
            self.quick.press_asks += 1;
            let ask = self.quick.press_asks;
            if shell_icons::ask_desktop_icon_hovered(
                hit,
                self.sentinel.hwnd(),
                WM_ICON_HOVERED,
                ask,
            ) {
                self.quick.press_out = Some(HeldPress {
                    ask,
                    pt,
                    at,
                    marquee_only,
                });
                return;
            }
        }
        self.press_settled(pt, at, marquee_only, on_icon(hit));
    }

    fn press_settled(&mut self, pt: POINT, at: Instant, marquee_only: bool, on_icon: bool) {
        if !marquee_only {
            self.press_on_desktop(pt, at, on_icon);
        } else if self.begin_marquee(pt, on_icon) {
            self.track_marquee(None);
        }
    }

    /// Explorer's answer to the question of a press (`item`: the icon under the pointer, -1
    /// for none, -2 for no answer within 200 ms, which counts as an icon, as it did when this
    /// thread waited: nothing begins on a desktop that does not answer). The press is carried
    /// out, then the button reports that waited behind it.
    fn on_press_place_answer(&mut self, ask: usize, item: isize) {
        let Some(press) = self.quick.press_out.take_if(|p| p.ask == ask) else {
            tracing::debug!(ask, item, "an answer about a press that nothing waits for");
            return;
        };
        let waited_ms = press.at.elapsed().as_millis() as u64;
        let held = std::mem::take(&mut self.quick.held_reports);
        if waited_ms >= 20 || !held.is_empty() {
            tracing::info!(
                item,
                waited_ms,
                held = held.len(),
                "desktop press: Explorer's word on its place is in; the press and what waited behind it are carried out"
            );
        }
        self.press_settled(press.pt, press.at, press.marquee_only, item != -1);
        let mut held = held.into_iter();
        while let Some(report) = held.next() {
            self.on_button_report(&report, true);
            // A press among them that Explorer is asked about in its turn: the rest waits on.
            if self.quick.press_out.is_some() {
                self.quick.held_reports.extend(held);
                break;
            }
        }
    }

    /// A left press on the desktop at `pt`, `on_icon` by Explorer's word.
    fn press_on_desktop(&mut self, pt: POINT, at: Instant, on_icon: bool) {
        if !self.begin_marquee(pt, on_icon) {
            self.quick.pending_click = None;
            return;
        }
        let limit = pecofence_platform::sysparams::double_click_time_ms() as u128;
        let slop = rawinput::double_click_slop_px();
        if !self.quick_hide_enabled {
            // Not PecoFence's to use: other programs act on a double-click on the desktop and
            // listen for it at Windows' icon view, which gets none while its icons are hidden
            // (GitHub #323). The second click is handed on there.
            let double = self.quick.desktop_press(at, pt, limit, slop);
            let passed_on = double.is_some()
                && (self.host)
                    .is_some_and(|h| shell_icons::double_click_hidden_icon_view(h.def_view));
            tracing::debug!(
                ?pt,
                double = double.is_some(),
                passed_on,
                "press on the bare desktop; quick hide is off"
            );
            if passed_on {
                tracing::info!(
                    ?pt,
                    "double-click on the bare desktop, not used here: handed on to Windows' hidden icon view"
                );
            }
            return;
        }
        if let Some((interval_ms, first)) = self.quick.desktop_press(at, pt, limit, slop) {
            let asked = self.ask_icon_selected();
            tracing::info!(
                ?pt,
                interval_ms,
                ?first,
                asked,
                "double-click on empty desktop → quick hide on release"
            );
            self.quick.toggle_held = false;
            self.quick.pending_toggle = Some(pt);
            self.sentinel.set_timer(TIMER_QUICKHIDE, QUICKHIDE_DELAY_MS);
        }
    }

    /// The right button came up: on the bare desktop Windows opens its menu there, and what its
    /// 新建 and 粘贴 make goes to that spot on a Windows desktop (#238). The App keeps the point
    /// for the next new icons of 「桌面」 when it places them freely.
    fn on_desktop_menu_button_up(&mut self) {
        self.quick.menu_click = Some(Instant::now());
        self.quick.windows11_menu = None;
        // With Windows' own icons shown 「桌面」 does not arrange like the desktop, and asking
        // Explorer which icon is under the pointer (up to 200 ms) would come just as it builds
        // its menu.
        if !shell_icons::desktop_icons_hidden() {
            return;
        }
        let pt = window::cursor_pos();
        let hit = desktop::window_from_point(pt.x, pt.y);
        let root = desktop::root_ancestor(hit);
        // Windows' icons are hidden here, so none can be under the pointer.
        let bare = !self.all_windows().contains(&root) && self.is_desktop_window(hit);
        tracing::debug!(
            ?pt,
            bare,
            hit = %desktop::class_name(hit),
            "right button up while the desktop is in front"
        );
        if bare {
            self.note_foreign_desktop_window(hit, "right button up");
            self.emit_marquee(MarqueeEvent::MenuAt(pt));
        } else {
            self.note_desktop_stand_in(hit, "right button up");
        }
    }

    /// Windows' desktop menu is up (`sign`: how that is known), and the right-click that opened
    /// it was not seen (GitHub #341). On Windows 11 the desktop's clicks are followed only
    /// while the desktop, the taskbar or no window is in front (`follows_desktop_clicks`). A
    /// click on the bare desktop brings the desktop to the front first, so it is seen; where
    /// one of Windows' own icons stands, also while they are hidden, Explorer takes the click
    /// without that: the window in front loses the foreground, none gets it, no event tells,
    /// and the menu opens (measured on build 26100: 47 ms from the press to its release, the
    /// menu 11 ms later; the poll that finds "no window in front" comes every 250 ms). With
    /// another program in front such a right-click left no place for what the menu's 新建
    /// makes and no name box (#238, #314), on a desktop with many files nearly everywhere.
    /// The menu itself is the sign then: the pointer is still where it was opened.
    fn on_desktop_menu_up(&mut self, sign: &'static str) {
        let seen = (self.quick.menu_click).is_some_and(|at| at.elapsed() < MENU_OF_CLICK);
        if seen || !shell_icons::desktop_icons_hidden() {
            return;
        }
        let pt = window::cursor_pos();
        let hit = desktop::window_from_point(pt.x, pt.y);
        let root = desktop::root_ancestor(hit);
        // The desktop, or by now the menu over it: not one of our windows, the taskbar or a
        // folder window (a menu opened with the keyboard while the pointer rests elsewhere).
        let bare = !self.all_windows().contains(&root)
            && is_explorer_window(root)
            && !self.is_taskbar(hit)
            && desktop::class_name(root) != "CabinetWClass";
        tracing::info!(
            ?pt,
            bare,
            sign,
            under = %desktop::class_name(hit),
            "Windows' desktop menu is up and its right-click was not seen (another window was in front): the place is the pointer's"
        );
        if bare {
            self.emit_marquee(MarqueeEvent::MenuAt(pt));
        }
    }

    /// A menu started in the window `owner` of another program (`dnd::watch_desktop_drops`):
    /// in the desktop's own window it is Windows' desktop menu in its classic form (Windows
    /// 10's, and Windows 11's where the old menu is switched back on). Behind 「显示更多选项」
    /// of Windows 11's menu it belongs to that menu's right-click, whose place stands: the
    /// pointer is on that row by now, some 300 px away, and what 新建 made went there.
    pub fn on_menu_started(&mut self, owner: HWND) {
        if self.is_desktop_window(owner) {
            let first = self.quick.windows11_menu.take();
            if first.is_some_and(|at| at.elapsed() < MENU_STAYS) {
                tracing::debug!(
                    "the classic desktop menu opened from Windows 11's: the place stays"
                );
                return;
            }
            self.on_desktop_menu_up("a menu started in the desktop's window");
        }
    }

    /// A click on the desktop went to a window of another program that stands inside
    /// Explorer's desktop window (a wallpaper player or a desktop widget puts its window
    /// there). Over such a window Windows opens no desktop menu, since the click never reaches
    /// Explorer's icon view, while a left press there still counts as one on the bare desktop
    /// here (`is_desktop_window` looks at the top-level window): the rectangle is drawn and
    /// the double-click hides the fences. Feedback #270: "a right-click on the empty desktop
    /// does nothing" while the double-click worked and the fences' own menus opened; starting
    /// PecoFence again did not help, a restart of the PC did. Logged once per class of such a
    /// window, so that a report like that names the program's window.
    fn note_foreign_desktop_window(&mut self, hit: HWND, what: &'static str) {
        if desktop::window_pid(hit) == desktop::window_pid(desktop::shell_window()) {
            return;
        }
        let class = desktop::class_name(hit);
        // A desktop organizer opens a menu of its own for the click (腾讯桌面整理, whose window
        // classes are `TXMiniSkin` and, since its version 5, Qt's): while its program does not
        // answer, no menu comes at all, with PecoFence running or not.
        // Asked of the window itself, for a tenth of a second at most, and after a failure
        // not again for ten seconds: Windows' own word (`IsHungAppWindow`) stayed "answers"
        // for that program's window inside the desktop while its process was suspended.
        let known = self
            .foreign_desktop_hits
            .iter()
            .position(|(c, _, _)| *c == class);
        if let Some(i) = known
            && let (_, false, asked) = &self.foreign_desktop_hits[i]
            && asked.elapsed() < FOREIGN_ASK_AGAIN
        {
            return;
        }
        let answers = shell_icons::desktop_view_answers(hit, 100);
        let entry = (class.clone(), answers, Instant::now());
        let told = match known {
            Some(i) => std::mem::replace(&mut self.foreign_desktop_hits[i], entry).1 == answers,
            None => {
                self.foreign_desktop_hits.push(entry);
                false
            }
        };
        if told {
            return;
        }
        tracing::info!(
            what,
            class = %class,
            answers,
            "a click on the desktop went to a window of another program inside Explorer's desktop window: Windows opens no desktop menu over it (answers: whether that program takes messages; while it does not, it opens no menu of its own either)"
        );
    }

    /// A click where the desktop is went to Windows' stand-in for a window that does not
    /// answer (class `Ghost`). Windows shows it in the place of Explorer's desktop window when
    /// a window of another program inside the desktop stops taking messages, since the two
    /// share their input: no desktop menu comes, and a press there is none on the desktop
    /// for us, so no rectangle is drawn and the double-click hides nothing, until that
    /// program answers again or ends. Feedback #270, made on a test PC with 腾讯桌面整理's
    /// program suspended. Logged once a run, with the class of that program's window.
    fn note_desktop_stand_in(&mut self, hit: HWND, what: &'static str) {
        let top = desktop::root_ancestor(hit);
        if self.desktop_stand_in_told || desktop::class_name(top) != "Ghost" {
            return;
        }
        let stood_for = desktop::hung_window_of_ghost(top);
        if !self.is_desktop_window(stood_for) {
            return;
        }
        let class = desktop::foreign_class_inside(stood_for).unwrap_or_default();
        tracing::info!(
            what,
            class = %class,
            "a click where the desktop is went to Windows' stand-in for a window that does not answer: Explorer's desktop window takes no clicks while a window of another program inside it (class; empty: none found) does not answer; no desktop menu and no rectangle until it does"
        );
        self.desktop_stand_in_told = true;
    }

    /// No window is in front any more and the button is down: a press on the desktop that
    /// Explorer took without bringing the desktop to the front. It does that where one of
    /// Windows' own icons stands, also while we keep them hidden: the program that was in
    /// front loses the foreground, no window gets it and no event tells. The press did
    /// nothing then, no rectangle and no first click of a double-click; the next one worked.
    /// The poll that finds it comes up to 0.3 s into the drag, so the rectangle starts where
    /// the pointer set off (`drag_start`), as it does for a press the sink saw.
    fn take_unseen_desktop_press(&mut self) {
        if !window::primary_button_down_async() || self.quick.marquee_origin.is_some() {
            return;
        }
        let pt = window::cursor_pos();
        let (history, beside) = window::pointer_history(pt);
        let set_off = drag_start(&history, window::tick_count()).unwrap_or(pt);
        // A pointer that came from another program's window and was pressed on the desktop
        // right away set off over that window: no press on the desktop was there. The press
        // is where the pointer is. (The first click of a double-click was noted at the place
        // it had come from, 700 px away, so the second one hid no fence: 1 round in 40 of the
        // desktop tests, in 0.5.3 as well.)
        let hit = desktop::window_from_point(set_off.x, set_off.y);
        let from = if self.press_place(hit).is_some() {
            pt
        } else {
            set_off
        };
        self.quick
            .desktop_activated(false, true, Instant::now(), from);
        tracing::info!(
            ?from,
            ?set_off,
            ?pt,
            reports = history.len(),
            ?beside,
            "the button is down and no window is in front: a press the desktop took without coming to the front"
        );
        self.press_at(from, Instant::now(), true);
    }

    /// The left button is down at `pt`. On the bare desktop (not over one of our windows or one
    /// of Windows' own icons) a marquee may start there while the fences show; returns false
    /// anywhere else.
    /// Why a press on `hit` is none on the desktop, as far as this process knows by itself.
    fn press_place(&self, hit: HWND) -> Option<PressRefused> {
        let root = desktop::root_ancestor(hit);
        if self.all_windows().contains(&root) {
            Some(PressRefused::OnOurs)
        } else if !self.is_desktop_window(hit) {
            Some(PressRefused::NotDesktop)
        } else {
            None
        }
    }

    fn begin_marquee(&mut self, pt: POINT, on_icon: bool) -> bool {
        let hit = desktop::window_from_point(pt.x, pt.y);
        let root = desktop::root_ancestor(hit);
        let refused = self
            .press_place(hit)
            .or(on_icon.then_some(PressRefused::OnIcon));
        if let Some(reason) = refused {
            let seen = &mut self.quick.seen;
            match reason {
                PressRefused::OnOurs => seen.on_ours += 1,
                PressRefused::NotDesktop => seen.not_desktop += 1,
                PressRefused::OnIcon => seen.on_icon += 1,
            }
            tracing::debug!(
                ?pt,
                ?reason,
                hit = %desktop::class_name(hit),
                top = %desktop::class_name(root),
                explorer = desktop::window_pid(root) == desktop::window_pid(desktop::shell_window()),
                "press not taken as one on the bare desktop"
            );
            self.note_desktop_stand_in(hit, "left press");
            self.quick.marquee_origin = None;
            self.quick.marquee_live = false;
            return false;
        }
        self.quick.seen.taken += 1;
        tracing::debug!(
            ?pt,
            hit = %desktop::class_name(hit),
            top = %desktop::class_name(root),
            "press taken as one on the bare desktop"
        );
        self.note_foreign_desktop_window(hit, "left press");
        if !self.quick.fences_hidden {
            self.quick.marquee_origin = Some(pt);
            self.quick.marquee_live = false;
            self.quick.marquee_last = None;
            self.emit_marquee(MarqueeEvent::Pressed {
                additive: additive_modifier(),
                invert: invert_modifier(),
            });
        }
        true
    }

    /// The Windows icons show and one of them is selected: the double-click just seen was on
    /// that icon. Its first click selected it, and a click on the bare desktop selects none.
    /// `on_icon` does not catch every press on an icon: Explorer's list view marks the icon
    /// under the pointer when the pointer moves onto it, drops the mark when a window comes
    /// over the pointer, and does not set it again when that window goes away (closed, or
    /// show desktop) while the pointer rests where it was. A double-click on the icon then
    /// passed as one on the bare desktop and hid every fence (measured on Windows 10 19045
    /// and Windows 11 26300).
    ///
    /// Explorer is asked on a thread (`shell_icons::ask_desktop_selected_count`): on this one
    /// the question stood for up to 200 ms while Explorer's desktop thread was busy. The
    /// toggle belongs to the release of the second click, so the answer is usually in by
    /// then; a release that comes first holds the toggle for it (`toggle_unless_icon`).
    /// Whether the question went out: not while the icons are hidden, when none can be
    /// selected.
    fn ask_icon_selected(&mut self) -> bool {
        self.quick.icon_ask_out = false;
        if shell_icons::desktop_icons_hidden() {
            return false;
        }
        let Some(host) = self.host else {
            return false;
        };
        self.quick.icon_ask += 1;
        self.quick.icon_ask_out = shell_icons::ask_desktop_selected_count(
            host.def_view,
            self.sentinel.hwnd(),
            WM_ICONS_SELECTED,
            self.quick.icon_ask,
        );
        self.quick.icon_ask_out
    }

    /// The double-click's toggle is due (its release, or the timer for a release that went
    /// unseen): made now, or when Explorer has said that no icon is selected.
    fn toggle_unless_icon(&mut self) {
        if self.quick.icon_ask_out {
            tracing::debug!("quick hide waits for Explorer's answer whether an icon is selected");
            self.quick.toggle_held = true;
        } else {
            self.toggle_fences_hidden();
        }
    }

    /// Explorer's answer to `ask_icon_selected` (`count` -1: none within 200 ms, which
    /// counts as no icon selected, as it did when this thread waited for it).
    fn on_icon_selected_answer(&mut self, ask: usize, count: isize) {
        if ask != self.quick.icon_ask || !self.quick.icon_ask_out {
            tracing::debug!(
                ask,
                count,
                "an answer about selected icons that nothing waits for"
            );
            return;
        }
        self.quick.icon_ask_out = false;
        let held = std::mem::take(&mut self.quick.toggle_held);
        if count > 0 {
            tracing::info!(
                count,
                held,
                "double-click on one of Windows' own desktop icons (it is selected); no quick hide"
            );
            self.quick.pending_toggle = None;
            self.sentinel.kill_timer(TIMER_QUICKHIDE);
        } else if held {
            tracing::info!(
                count,
                "no icon of Windows' is selected: the quick hide that waited for the answer is made"
            );
            self.toggle_fences_hidden();
        }
    }

    /// The pointer moved with the button down since a press on the bare desktop: past the drag
    /// threshold the marquee is live and reported on every move.
    fn track_marquee(&mut self, at: Option<POINT>) {
        let Some(origin) = self.quick.marquee_origin else {
            return;
        };
        if !window::primary_button_down_async() {
            // The release went unseen: finish the marquee here.
            self.on_desktop_button_up(None);
            return;
        }
        let pt = at.unwrap_or_else(window::cursor_pos);
        if !self.quick.marquee_live {
            let (sx, sy) = window::drag_threshold();
            if (pt.x - origin.x).abs() <= sx && (pt.y - origin.y).abs() <= sy {
                return;
            }
            self.quick.marquee_live = true;
            self.quick.marquee_reported = None;
            tracing::debug!(
                ?origin,
                ?pt,
                from_report = at.is_some(),
                "desktop marquee begins: the pointer is past the drag threshold"
            );
            // An Esc from before the drag is forgotten: only one pressed from now on counts.
            window::key_pressed_async(msg::VK_ESCAPE);
            self.sentinel
                .set_timer(TIMER_MARQUEE_WATCH, MARQUEE_WATCH_MS);
        }
        // A mouse that reports 1000 times a second had the rectangle redrawn for every report
        // (two thirds of a core for as long as it was drawn). A report skipped here is made
        // up for by the next one, or by the watch timer when the pointer stops.
        if self
            .quick
            .marquee_reported
            .is_some_and(|t| t.elapsed() < MARQUEE_REPORT_EVERY)
        {
            return;
        }
        self.report_marquee(origin, pt);
    }

    /// Tells the App where the rectangle is now, unless it was told this very place.
    fn report_marquee(&mut self, origin: POINT, pt: POINT) {
        if self.quick.marquee_last == Some(pt) {
            return;
        }
        self.quick.marquee_last = Some(pt);
        self.quick.marquee_reported = Some(Instant::now());
        self.emit_marquee(MarqueeEvent::Moved(marquee_rect(origin, pt)));
    }

    /// Left button released after a drag that started on the bare desktop: the fences the
    /// marquee touches are selected, or a large enough one that touches none offers a new
    /// fence there (the App decides).
    fn on_desktop_button_up(&mut self, end: Option<POINT>) {
        let Some(origin) = self.quick.marquee_origin.take() else {
            return;
        };
        if !std::mem::take(&mut self.quick.marquee_live) {
            return;
        }
        self.sentinel.kill_timer(TIMER_MARQUEE_WATCH);
        // `end`: where the button came up, for a release that waited behind its press.
        let rect = marquee_rect(origin, end.unwrap_or_else(window::cursor_pos));
        tracing::info!(?rect, "desktop marquee");
        if rect.right - rect.left >= MARQUEE_MIN_PX && rect.bottom - rect.top >= MARQUEE_MIN_PX {
            // A marquee that began with the second click of a double-click is not a quick hide.
            self.quick.pending_toggle = None;
            self.sentinel.kill_timer(TIMER_QUICKHIDE);
        }
        self.emit_marquee(MarqueeEvent::Released(rect));
    }

    /// `TIMER_MARQUEE_WATCH`, while a rectangle is drawn: Esc ends it. Explorer's own rectangle
    /// goes at Esc; ours went on growing and offered a new fence at the release.
    fn watch_marquee(&mut self) {
        if !self.quick.marquee_live {
            self.sentinel.kill_timer(TIMER_MARQUEE_WATCH);
            return;
        }
        if window::key_pressed_async(msg::VK_ESCAPE) {
            self.sentinel.kill_timer(TIMER_MARQUEE_WATCH);
            let origin = self.quick.marquee_origin.take();
            self.quick.marquee_live = false;
            tracing::info!(
                ?origin,
                "desktop marquee ended by Esc; the rest of this drag draws nothing"
            );
            self.emit_marquee(MarqueeEvent::Escaped);
        } else if let Some(origin) = self.quick.marquee_origin {
            // Where the pointer came to rest after a report that was skipped.
            self.report_marquee(origin, window::cursor_pos());
        }
    }

    fn emit_marquee(&self, event: MarqueeEvent) {
        if let Some(cb) = self.on_marquee.as_ref() {
            cb(event);
        }
    }

    /// The pointer left the double-click spot (twice the drag threshold) since the second
    /// click: the user is dragging a marquee, not asking for a quick hide.
    fn quick_hide_drag_started(&self, origin: POINT) -> bool {
        let now = window::cursor_pos();
        let (sx, sy) = window::drag_threshold();
        (now.x - origin.x).abs() > sx * 2 || (now.y - origin.y).abs() > sy * 2
    }

    pub fn fences_hidden(&self) -> bool {
        self.quick.fences_hidden
    }

    /// Marks a fence as exempt from quick hide (Fences "排除出快速隐藏").
    pub fn set_quick_hide_excluded(&mut self, hwnd: HWND, excluded: bool) {
        if excluded {
            self.quick_hide_excluded.insert(hwnd.0 as isize);
        } else {
            self.quick_hide_excluded.remove(&(hwnd.0 as isize));
        }
    }

    /// Quick hide's double-click on the empty desktop.
    pub fn toggle_fences_hidden(&mut self) {
        if self.windows_desktop {
            // Showing the fences here would leave Windows' icons under them and the mode on.
            tracing::info!(
                "double-click on the desktop during the temporary Windows desktop; the App ends it"
            );
            self.emit_marquee(MarqueeEvent::DoubleClickInWindowsDesktop);
            return;
        }
        self.toggle_fences_hidden_by("double-click on the desktop");
        if self.quick.fences_hidden {
            self.emit_marquee(MarqueeEvent::HiddenByDoubleClick);
        }
    }

    /// `reason` (a fixed text) goes to the log.
    pub fn toggle_fences_hidden_by(&mut self, reason: &'static str) {
        self.set_fences_hidden(!self.quick.fences_hidden, false, reason);
    }

    /// Hides or shows the fences as quick hide does; `every` includes the ones kept on the
    /// desktop by 「双击桌面隐藏时保留此栅栏」 (「临时显示 Windows 桌面」 hides those too).
    pub fn set_fences_hidden(&mut self, hide: bool, every: bool, reason: &'static str) {
        self.quick.fences_hidden = hide;
        for (w, shadow) in self.fences.clone() {
            if !every && self.quick_hide_excluded.contains(&(w.0 as isize)) {
                continue;
            }
            set_fence_visible(w, shadow, !hide);
        }
        if hide
            && let Some(&(f, _)) = self.hover_front.first()
            && (every || !self.quick_hide_excluded.contains(&(f.0 as isize)))
        {
            self.end_hover_front(f);
        }
        if !hide {
            // Shown during a peek: ending it must not hide them again.
            self.peek_shown.clear();
            self.reanchor("fences shown again");
            crate::commands::fences_shown_again();
            self.emit_marquee(MarqueeEvent::FencesShown);
        }
        tracing::info!(
            hidden = hide,
            count = self.fences.len(),
            reason,
            "fences visibility toggled"
        );
    }

    /// Hides the real desktop icons (writing the crash-recovery marker first), waiting
    /// `ICONS_QUICK_WAIT` at most for Explorer. A toggle it has not answered by then stays
    /// out with the marker: the retries (`pending`) find the icons hidden and adopt them, and
    /// send no second toggle meanwhile.
    pub fn hide_desktop_icons(&mut self) -> bool {
        let wait = ICONS_QUICK_WAIT;
        if self.host.is_none() {
            self.host = desktop::resolve_icon_host(self.generation);
        }
        let Some(h) = self.host else { return false };
        let kept = self.icons.kept.clone();
        // A show of ours that Explorer has not answered yet: the icons still read as hidden
        // and are about to show. Not adopted: the hide below waits for that show.
        let showing = shell_icons::toggle_out() == Some(false);
        if showing {
            tracing::info!("desktop icons hide asked while a show is still out; it goes after it");
        }
        if shell_icons::desktop_icons_hidden() && !showing {
            if self.icons.marker.exists() || kept.exists() {
                // Our previous run died without restoring them, or left them hidden on purpose
                // (`release_desktop_icons`), or Explorer answered our toggle late. Taking them
                // back lets exit restore or keep them as the setting says, and a fresh watchdog
                // covers a crash.
                if !self.marker_written() {
                    self.icons.pending = true;
                    return false;
                }
                tracing::info!("desktop icons hidden under our marker; adopting");
                self.icons.we_hid_them = true;
                self.spawn_watchdog();
            } else {
                tracing::info!("desktop icons already hidden by user/other tool; leaving as is");
            }
            return true;
        }
        // The marker first (and the kept one goes: shown by the user since, nothing of ours
        // to keep).
        if !self.marker_written() {
            self.icons.pending = true;
            return false;
        }
        match shell_icons::set_desktop_icons_hidden_within(true, h.def_view, h.host, wait) {
            shell_icons::IconToggle::Done(true) => {
                self.icons.we_hid_them = true;
                tracing::info!("desktop icons hidden (0x7402)");
                self.spawn_watchdog();
                true
            }
            shell_icons::IconToggle::Waiting => {
                // Retried from ensure_anchored: the first check after Explorer answered adopts.
                self.icons.pending = true;
                tracing::info!(
                    wait_ms = wait.as_millis(),
                    "desktop icons hide out; Explorer has not answered it yet"
                );
                false
            }
            other => {
                tracing::warn!(?other, "hiding desktop icons failed");
                self.remove_marker_later(self.icons.marker.clone(), "the hide failed");
                false
            }
        }
    }

    /// Has the crash-recovery marker of a hide written (and the kept one removed) on a thread
    /// of its own, and says whether that is done: this thread waits `MARKER_WAIT` for it. The
    /// write ran here, and a disk that is busy right after a sign-in kept this thread in it
    /// for 743 ms, with the fences on screen and not answering (a Windows 10 guest; 28 bytes
    /// into a new file). A write that takes longer stays out: the hide is not done yet, and
    /// the thread has the sentinel run the pending hide (`TIMER_RETRY`) when it has written.
    fn marker_written(&mut self) -> bool {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::mpsc::RecvTimeoutError;
        let (rx, late) = match self.icons.marker_write.take() {
            Some(out) => out,
            None => {
                let (tx, rx) = std::sync::mpsc::channel();
                let late = std::sync::Arc::new(AtomicBool::new(false));
                let (marker, kept) = (self.icons.marker.clone(), self.icons.kept.clone());
                let (sentinel, waits) = (self.sentinel.hwnd().0 as isize, late.clone());
                let removal = self.icons.marker_removal.take();
                let write = move || {
                    // A removal that is still out goes first: it must not take this marker.
                    if let Some(removal) = removal {
                        let _ = removal.join();
                    }
                    let started = Instant::now();
                    test_slow_marker();
                    if let Some(dir) = marker.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    let written = std::fs::write(&marker, b"pecofence hid desktop icons\n");
                    let _ = std::fs::remove_file(&kept);
                    let ms = started.elapsed().as_millis() as u64;
                    let _ = tx.send(());
                    let late = waits.load(Ordering::Acquire);
                    if late || written.is_err() {
                        tracing::info!(
                            ms,
                            ok = written.is_ok(),
                            late,
                            "desktop icons marker written on its own thread"
                        );
                    }
                    if late {
                        window::post_message(
                            HWND(sentinel as *mut core::ffi::c_void),
                            msg::WM_TIMER,
                            TIMER_RETRY,
                            0,
                        );
                    }
                };
                let spawned = std::thread::Builder::new()
                    .name("pecofence-icons-marker".into())
                    .spawn(write);
                if let Err(error) = spawned {
                    // No thread: written here, as it was.
                    tracing::warn!(%error, "no thread for the desktop icons marker; written here");
                    if let Some(dir) = self.icons.marker.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    let _ = std::fs::write(&self.icons.marker, b"pecofence hid desktop icons\n");
                    let _ = std::fs::remove_file(&self.icons.kept);
                    return true;
                }
                (rx, late)
            }
        };
        let written = match rx.recv_timeout(MARKER_WAIT) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => true,
            Err(RecvTimeoutError::Timeout) => {
                // The thread posts the retry when it finds this set after its word; a word
                // that came just before is taken here.
                late.store(true, Ordering::Release);
                rx.try_recv().is_ok()
            }
        };
        if !written {
            tracing::info!(
                wait_ms = MARKER_WAIT.as_millis() as u64,
                "desktop icons hide waits: its marker is not written yet"
            );
            self.icons.marker_write = Some((rx, late));
        }
        written
    }

    /// Requests hiding; if it cannot be done now (Explorer not ready) keeps retrying from
    /// ensure_anchored until it works or the retry budget is spent.
    pub fn request_hide_desktop_icons(&mut self) -> bool {
        // Set again by a hide that is asked and only not done within its own short waits.
        self.icons.pending = false;
        if self.hide_desktop_icons() {
            self.icons.pending = false;
            self.icons.pending_attempts = 0;
            return true;
        }
        // Asked, and not done within the hide's short waits (its marker's file, 30 ms; Explorer's
        // answer, 100 ms): the next look takes it up, a moment later. That is no desktop that
        // is not ready, which is what the warning is for.
        if self.icons.pending {
            tracing::info!("desktop icons hide is on its way; the next look takes it up");
        } else {
            tracing::warn!("desktop icons not hidden yet; will retry when the desktop is ready");
        }
        self.icons.pending = true;
        self.icons.pending_attempts = 0;
        false
    }

    /// Runs the next checks (and so a pending hide) on the short retry ladder instead of
    /// waiting for the 2 s check.
    pub fn retry_soon(&mut self) {
        self.retry_step = 0;
        self.sentinel.set_timer(TIMER_RETRY, RETRY_DELAYS_MS[0]);
    }

    /// True after the retry budget was exhausted without success (caller should stop the
    /// retries and tell the user).
    pub fn hide_desktop_icons_gave_up(&self) -> bool {
        self.icons.pending && self.icons.pending_attempts >= HIDE_ICONS_MAX_ATTEMPTS
    }

    pub fn cancel_pending_hide(&mut self) {
        self.icons.pending = false;
        self.icons.pending_attempts = 0;
        self.icons.left_hidden = false;
        // A marker still being written for the hide that is given up: it goes when it is
        // there, unless the icons are ours by then.
        if let Some((rx, _)) = self.icons.marker_write.take()
            && !self.icons.we_hid_them
        {
            let marker = self.icons.marker.clone();
            tracing::info!(
                "desktop icons hide given up while its marker is written; the marker goes"
            );
            // In the removals' order: a hide asked for again writes its marker after this.
            let earlier = self.icons.marker_removal.take();
            self.icons.marker_removal = std::thread::Builder::new()
                .name("pecofence-icons-marker-undo".into())
                .spawn(move || {
                    if let Some(earlier) = earlier {
                        let _ = earlier.join();
                    }
                    let _ = rx.recv();
                    let _ = std::fs::remove_file(&marker);
                })
                .ok();
        }
    }

    /// Starts `pecofence-watchdog.exe` (next to our exe): after a crash it starts PecoFence
    /// again, and it shows the icons PecoFence hid when no PecoFence runs afterwards.
    pub fn spawn_watchdog(&mut self) {
        self.start_watchdog(false);
    }

    /// `spawn_watchdog` at the start of PecoFence, off the thread that owns the windows:
    /// creating the process took 2.8 and 3.0 s in two starts of ten on a test box whose
    /// virus scanner was busy, with the fences on screen and not answering. The Windows
    /// desktop icons are hidden only when the start has reported (`settle_watchdog`).
    pub fn spawn_watchdog_in_background(&mut self) {
        self.start_watchdog(true);
    }

    /// True when no start of the watchdog is under way (any more). `wait`: waits for the one
    /// that is.
    pub fn settle_watchdog(&mut self, wait: bool) -> bool {
        let Some(rx) = self.icons.watchdog_starting.as_ref() else {
            return true;
        };
        let pid = if wait {
            rx.recv().ok().flatten()
        } else {
            match rx.try_recv() {
                Ok(pid) => pid,
                Err(std::sync::mpsc::TryRecvError::Empty) => return false,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => None,
            }
        };
        self.icons.watchdog_starting = None;
        self.icons.watchdogs.extend(pid);
        true
    }

    fn start_watchdog(&mut self, background: bool) {
        // One per run: it checks the marker when we exit, whatever happened before. A start
        // under way counts; who needs the watchdog now waits for it.
        if !self.settle_watchdog(!background) || !self.icons.watchdogs.is_empty() {
            return;
        }
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let Some(dir) = exe.parent() else { return };
        let wd = dir.join("pecofence-watchdog.exe");
        // Not there, or there and not to be looked at (another program keeps it away): the
        // log tells the two apart, with Windows' error. Feedback #276: access denied when the
        // file was started, and three minutes later this line.
        if let Err(e) = std::fs::metadata(&wd) {
            let reason = if e.kind() == std::io::ErrorKind::NotFound {
                "the file is not there"
            } else {
                "the file cannot be looked at"
            };
            tracing::warn!(
                path = %wd.display(),
                error = %e,
                reason,
                "watchdog executable missing; no crash protection"
            );
            return;
        }
        let pid = pecofence_platform::process::current_pid().to_string();
        let marker = self.icons.marker.to_string_lossy().to_string();
        // After a crash it starts us again with these arguments.
        let mut args = vec![pid, marker];
        args.extend(std::env::args().skip(1));
        let wd = wd.to_string_lossy().to_string();
        let start = move || -> Option<u32> {
            // Debug builds: `PECOFENCE_TEST_SLOW_WATCHDOG_MS` makes the start take that long.
            #[cfg(debug_assertions)]
            if let Some(ms) = std::env::var("PECOFENCE_TEST_SLOW_WATCHDOG_MS")
                .ok()
                .and_then(|v| v.parse().ok())
            {
                std::thread::sleep(Duration::from_millis(ms));
            }
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            // How long Windows took over the call: at once when Windows itself refuses, a
            // second or more when another program looks at the file first (feedback #276).
            let called = Instant::now();
            let outcome = pecofence_platform::process::spawn_detached(&wd, &args);
            let ms = called.elapsed().as_millis() as u64;
            match outcome {
                Ok(wpid) => {
                    tracing::info!(watchdog_pid = wpid, background, ms, "watchdog started");
                    Some(wpid)
                }
                Err(e) => {
                    tracing::warn!(error = %e, background, ms, "watchdog spawn failed");
                    None
                }
            }
        };
        if background {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(start());
            });
            self.icons.watchdog_starting = Some(rx);
        } else {
            self.icons.watchdogs.extend(start());
        }
    }

    /// The watchdog processes setup has to wait for before it replaces their executable.
    pub fn watchdog_pids(&self) -> &[u32] {
        &self.icons.watchdogs
    }

    /// Restores the icons if (and only if) we hid them. Also cancels a pending retry, so turning
    /// the setting off never hides the icons later. Explorer has the request from the first
    /// moment (`show_desktop_icons_within`); when it has not answered within
    /// `ICONS_QUICK_WAIT` the icons stay ours, with the marker, until a later call finds them
    /// shown (the caller's `App::after_icons_answer`, the exit, the next start, the watchdog).
    pub fn restore_desktop_icons(&mut self) {
        self.cancel_pending_hide();
        if !self.icons.we_hid_them {
            return;
        }
        let host = self
            .host
            .or_else(|| desktop::resolve_icon_host(self.generation));
        if let Some(h) = host {
            match shell_icons::show_desktop_icons_within(h.def_view, h.host, ICONS_QUICK_WAIT) {
                shell_icons::IconToggle::Done(false) => tracing::info!("desktop icons restored"),
                shell_icons::IconToggle::Waiting => {
                    tracing::info!(
                        wait_ms = ICONS_QUICK_WAIT.as_millis(),
                        "desktop icons show out; Explorer has not answered it yet"
                    );
                    return;
                }
                other => {
                    tracing::warn!(?other, "restoring desktop icons failed");
                    // Keep ownership and the crash-recovery marker until restoration
                    // succeeds. Explorer can be restarting or temporarily unresponsive.
                    return;
                }
            }
        } else {
            return;
        }
        self.icons.we_hid_them = false;
        self.remove_marker_later(self.icons.marker.clone(), "the icons are shown again");
    }

    /// Removes a marker (the crash-recovery one or the kept one) on a thread of its own: a
    /// removal waits on a busy disk as a write does, and it ran on this thread when the icons
    /// were shown again and at the exit. Nothing waits for it. A marker that outlives the
    /// process (a quit while the disk is busy) says nothing wrong: the watchdog, which looks
    /// 0.3 s after the process has gone, finds the icons shown and removes it, and so does
    /// the next start (`forget_stale_marker`). Removals run in the order they were asked
    /// for, and the marker's next write after them (`marker_written`).
    fn remove_marker_later(&mut self, path: PathBuf, why: &'static str) {
        let earlier = self.icons.marker_removal.take();
        let gone = path.clone();
        let remove = move || {
            if let Some(earlier) = earlier {
                let _ = earlier.join();
            }
            let started = Instant::now();
            test_slow_marker();
            let removed = std::fs::remove_file(&path);
            let ms = started.elapsed().as_millis() as u64;
            if ms >= MARKER_WAIT.as_millis() as u64 {
                tracing::info!(
                    ms,
                    why,
                    ok = removed.is_ok(),
                    "desktop icons marker removed on its own thread"
                );
            }
        };
        match std::thread::Builder::new()
            .name("pecofence-icons-marker".into())
            .spawn(remove)
        {
            Ok(removal) => self.icons.marker_removal = Some(removal),
            // No thread: removed here, as it was.
            Err(_) => {
                let _ = std::fs::remove_file(&gone);
            }
        }
    }

    /// The hooks on other programs' windows go (the show desktop detection, Explorer's
    /// z-order): for an exit that leaves the process a little longer (`App::leave_the_process`).
    pub fn end_hooks(&mut self) {
        self._hook = None;
        self.reorder_hook = None;
        self.selection_hook = None;
    }

    /// At exit and at the end of the session: restores the icons, or with `keep_icons_hidden`
    /// leaves them hidden for the next sign-in. The kept marker says they are still ours, so
    /// the next start adopts them and the uninstaller shows them; the watchdog leaves them.
    pub fn release_desktop_icons(&mut self) {
        if self.keep_icons_hidden && self.icons.we_hid_them {
            self.cancel_pending_hide();
            // On this thread, and waited for: the process ends right after (at the end of a
            // session Windows ends it), and the watchdog, 0.3 s later, shows the icons of a
            // marker that is still there. Both files must be as they are meant to be by then.
            let _ = std::fs::write(&self.icons.kept, b"pecofence keeps desktop icons hidden\n");
            self.icons.we_hid_them = false;
            self.icons.left_hidden = true;
            let _ = std::fs::remove_file(&self.icons.marker);
            tracing::info!("desktop icons left hidden for the next sign-in");
            return;
        }
        self.restore_desktop_icons();
    }

    /// The previous run left the icons hidden (`release_desktop_icons`), but this one hides none
    /// (「Windows 桌面图标」 shown or `--no-hide-icons`): shows them again. The kept marker
    /// stays while Explorer does not answer, so the next start tries again.
    pub fn show_kept_desktop_icons(&mut self) {
        let kept = self.icons.kept.clone();
        if !kept.exists() {
            return;
        }
        if shell_icons::desktop_icons_hidden() {
            let shown = self
                .host
                .or_else(|| desktop::resolve_icon_host(self.generation))
                .map(|h| {
                    shell_icons::set_desktop_icons_hidden_within(
                        false,
                        h.def_view,
                        h.host,
                        ICONS_QUICK_WAIT,
                    )
                });
            if shown != Some(shell_icons::IconToggle::Done(false)) {
                tracing::warn!(?shown, "showing the kept desktop icons failed");
                return;
            }
            tracing::info!("desktop icons kept hidden by our previous run shown again");
        }
        self.remove_marker_later(kept, "the kept icons are shown");
    }

    /// True when a previous run left the marker behind (crashed without restoring).
    pub fn stale_marker_present(&self) -> bool {
        self.icons.marker.exists()
    }

    /// The previous run's marker with the icons showing anyway: it restored them but was ended
    /// before it removed the marker. Kept, it would take a later hide by the user for ours.
    pub fn forget_stale_marker(&mut self) {
        if !self.icons.we_hid_them {
            self.remove_marker_later(self.icons.marker.clone(), "a stale marker");
        }
    }

    fn on_timer(&mut self, id: usize) {
        match id {
            TIMER_ANCHOR_CHECK => self.ensure_anchored("periodic check"),
            TIMER_FOREGROUND_POLL => {
                // While the fences float over the raised desktop, a program's window that shows
                // without taking the foreground comes with no event of ours: found here, it is
                // under the fences for about a quarter of a second, not until the 2 s check.
                if self.show_desktop_active && self.behavior == ShowDesktopBehavior::KeepVisible {
                    self.ensure_anchored("show desktop poll");
                    self.hand_front_over();
                }
                // Windows 10 reports no foreground change when Win+Ctrl+Left/Right shows another
                // virtual desktop, and the desktop comes to the front only with the first click on
                // it: that click went unseen and the first double-click hid nothing. So the poll
                // notices the switch itself, from the current desktop a thread keeps read for it
                // (a registry read here waits whenever Windows holds the registry's lock).
                let current = pecofence_platform::wallpaper::desktop_id_kept();
                if current != self.poll_desktop {
                    let before = std::mem::replace(&mut self.poll_desktop, current);
                    if let Some(&(fence, _)) = self.hover_front.first() {
                        self.end_hover_front(fence);
                    }
                    if before.is_some() && current.is_some() {
                        self.follow_desktop_after_switch();
                    }
                }
                let front = desktop::foreground_window();
                if front.0 as isize == self.last_foreground {
                    return;
                }
                // A change that came without an event: a window of our own in front, or none.
                self.fences_follow_flyout("foreground poll");
                if front.0.is_null() {
                    // No window in front (a window closed, nothing else was activated): the
                    // click that brings the desktop back may come without an event.
                    self.last_foreground = 0;
                    if !self.quick.sink_registered {
                        tracing::info!("no window in front; following the desktop's clicks");
                        self.set_raw_input_sink(true);
                        self.take_unseen_desktop_press();
                    }
                    return;
                }
                // Our own windows (Peek's dimmer and search box, Settings) are not reported by the
                // hook either, on purpose.
                if desktop::window_pid(desktop::root_ancestor(front)) == std::process::id() {
                    self.last_foreground = front.0 as isize;
                    let root = desktop::root_ancestor(front);
                    if let Some(d) = self.dialog_from.as_mut()
                        && d.dialog.is_none()
                        && desktop::class_name(root) == "#32770"
                    {
                        d.dialog = Some(root);
                        tracing::info!("a dialog opened from a fence is in front");
                    }
                    // That dialog has closed and Windows gave the keyboard to a window of
                    // ours itself: nothing is left to take back when another window comes to
                    // the front later.
                    let closed = |d: &DialogFrom| d.dialog.is_some_and(|w| !desktop::is_visible(w));
                    if self.dialog_from.as_ref().is_some_and(closed) {
                        self.dialog_from = None;
                        tracing::info!(
                            "the dialog opened from a fence closed with a window of ours in front"
                        );
                    }
                    return;
                }
                // Only what the hook missed and matters: the desktop in front or gone from it, or
                // the taskbar (the desktop's clicks are followed then). Other changes come as
                // events.
                if self.is_desktop_window(front) != self.desktop_front
                    || self.follows_desktop_clicks(front) != self.quick.sink_registered
                {
                    let cls = desktop::class_name(desktop::root_ancestor(front));
                    tracing::info!(
                        class = %cls,
                        "foreground change Windows did not report; caught by the poll"
                    );
                    self.on_foreground(front);
                } else {
                    self.last_foreground = front.0 as isize;
                }
            }
            TIMER_SWITCH_FOLLOW_END => {
                self.sentinel.kill_timer(TIMER_SWITCH_FOLLOW_END);
                let front = desktop::foreground_window();
                if self.quick.sink_registered && !self.follows_desktop_clicks(front) {
                    let cls = desktop::class_name(desktop::root_ancestor(front));
                    tracing::info!(
                        class = %cls,
                        "the desktop did not come to the front after the switch; its clicks are no longer followed"
                    );
                    self.set_raw_input_sink(false);
                }
            }
            TIMER_FOREGROUND_AFTER_SWITCH => {
                let front = desktop::foreground_window();
                self.switch_looks = self.switch_looks.saturating_sub(1);
                let missed = !front.0.is_null()
                    && front.0 as isize != self.last_foreground
                    && (self.is_desktop_window(front) != self.desktop_front
                        || self.follows_desktop_clicks(front) != self.quick.sink_registered);
                if missed || self.switch_looks == 0 {
                    self.sentinel.kill_timer(TIMER_FOREGROUND_AFTER_SWITCH);
                }
                if missed {
                    let cls = desktop::class_name(desktop::root_ancestor(front));
                    tracing::info!(
                        class = %cls,
                        looks_left = self.switch_looks,
                        "foreground after a virtual desktop switch caught"
                    );
                    self.on_foreground(front);
                }
            }
            TIMER_REORDER_LATER => {
                self.sentinel.kill_timer(TIMER_REORDER_LATER);
                self.on_shell_reorder();
            }
            TIMER_HIDDEN_SELECTION => {
                self.sentinel.kill_timer(TIMER_HIDDEN_SELECTION);
                if let Some(host) = self.host {
                    shell_icons::deselect_hidden_desktop_icons(host.def_view);
                }
            }
            TIMER_FOREGROUND_LATER => {
                self.sentinel.kill_timer(TIMER_FOREGROUND_LATER);
                let front = desktop::foreground_window();
                let cls = desktop::class_name(desktop::root_ancestor(front));
                tracing::info!(class = %cls, "foreground change handled after the anchor was busy");
                self.on_foreground(front);
            }
            TIMER_RETRY => {
                self.sentinel.kill_timer(TIMER_RETRY);
                self.ensure_anchored("retry");
                self.retry_step += 1;
                if self.retry_step < RETRY_DELAYS_MS.len() {
                    self.sentinel
                        .set_timer(TIMER_RETRY, RETRY_DELAYS_MS[self.retry_step]);
                }
            }
            TIMER_REFUSED_FRONT => {
                let Some((asked, since)) = self.refused_front else {
                    self.sentinel.kill_timer(TIMER_REFUSED_FRONT);
                    return;
                };
                let window = HWND(asked as *mut core::ffi::c_void);
                let shows = desktop::has_visible_surface(window);
                let waited = since.elapsed();
                if !shows && desktop::is_window(window) && waited < REFUSED_FRONT_WATCH {
                    return;
                }
                self.sentinel.kill_timer(TIMER_REFUSED_FRONT);
                self.refused_front = None;
                tracing::info!(
                    shows,
                    waited_ms = waited.as_millis() as u64,
                    in_front = desktop::root_ancestor(desktop::foreground_window()) == window,
                    peeking = self.peeking,
                    "the window that asked for the foreground while a window of ours had it shows, and the fences are placed now (in_front: false, Windows refused it the foreground; shows: false, it is gone or did not show in 10 s)"
                );
                if shows {
                    self.ensure_anchored("a window that asked for the foreground shows");
                }
            }
            TIMER_MARQUEE_WATCH => self.watch_marquee(),
            TIMER_QUICKHIDE => {
                self.sentinel.kill_timer(TIMER_QUICKHIDE);
                if let Some(origin) = self.quick.pending_toggle.take() {
                    let moved = self.quick_hide_drag_started(origin);
                    let still_down = window::key_down(msg::VK_LBUTTON);
                    if moved || still_down {
                        tracing::debug!("quick hide cancelled (drag/marquee started)");
                    } else {
                        self.toggle_unless_icon();
                    }
                }
            }
            _ => {}
        }
    }

    pub fn zorder_report(&self, all_visible: bool) -> String {
        desktop::describe_zorder(&self.all_windows(), all_visible)
    }

    /// The fences' windows right now, for a feedback report.
    pub fn window_report(&self) -> WindowReport {
        let order = desktop::top_level_windows();
        let host_at = self
            .host
            .and_then(|h| order.iter().position(|&w| w == h.host));
        let below_host = |w: HWND| {
            host_at.is_some_and(|i| order.iter().position(|&x| x == w).is_some_and(|p| p > i))
        };
        // Windows of other programs only: our own (a card, the settings, the Peek's box) cover
        // nothing a user would miss.
        let me = std::process::id();
        let covered: Vec<Vec<HWND>> = self
            .fences
            .iter()
            .map(|(f, _)| {
                let Some(at) = order.iter().position(|x| x == f) else {
                    return Vec::new();
                };
                // The windows between the fence and the host (none for a fence below the host).
                order
                    .get(at + 1..host_at.unwrap_or(order.len()))
                    .unwrap_or_default()
                    .iter()
                    .copied()
                    .filter(|&x| {
                        desktop::window_pid(x) != me
                            && !self.is_desktop_window(x)
                            && desktop::has_visible_surface(x)
                    })
                    .collect()
            })
            .collect();
        // The same for the frames outside the fences' edges, which belong to no fence here.
        let strips_above_windows = order
            .iter()
            .enumerate()
            .take(host_at.unwrap_or(order.len()))
            .filter(|&(at, &w)| {
                desktop::class_name(w) == crate::shadow::GRAB_EDGE_CLASS
                    && desktop::window_pid(w) == me
                    && desktop::has_visible_surface(w)
                    && order[at + 1..host_at.unwrap_or(order.len())]
                        .iter()
                        .any(|&x| {
                            desktop::window_pid(x) != me
                                && !self.is_desktop_window(x)
                                && desktop::has_visible_surface(x)
                        })
            })
            .count();
        // What they are, for the report: the first three classes.
        let mut covered_classes: Vec<String> = Vec::new();
        for &w in covered.iter().flatten() {
            let cls = desktop::class_name(w);
            if covered_classes.len() < 3 && !covered_classes.contains(&cls) {
                covered_classes.push(cls);
            }
        }
        if !covered_classes.is_empty() {
            tracing::debug!(classes = ?covered_classes, "fences above windows of other programs");
        }
        let screens: Vec<RECT> = pecofence_platform::monitors::enumerate()
            .iter()
            .map(|m| m.bounds)
            .collect();
        let off_screen = |w: HWND| {
            let r = window::window_rect(w);
            !screens.iter().any(|s| {
                r.left < s.right && r.right > s.left && r.top < s.bottom && r.bottom > s.top
            })
        };
        let count =
            |test: &dyn Fn(HWND) -> bool| self.fences.iter().filter(|(f, _)| test(*f)).count();
        WindowReport {
            fences: self.fences.len(),
            visible: count(&desktop::is_visible),
            cloaked: count(&desktop::is_cloaked),
            topmost: count(&desktop::is_topmost),
            below_host: count(&below_host),
            above_windows: covered.iter().filter(|c| !c.is_empty()).count(),
            covered_classes,
            strips_above_windows,
            off_screen: count(&off_screen),
            quick_hidden: self.quick.fences_hidden,
            peeking: self.peeking,
            show_desktop: self.show_desktop_active,
            host: self.host.map(|h| h.kind),
        }
    }
}

thread_local! {
    /// The drag shield's window while it is up (0: none), see `set_drag_shield`.
    static DRAG_SHIELD: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
}

/// The window that stands in for the desktop while many icons are dragged out of a fence
/// (`DragShield` in the fence's mouse handler), or None when that drag is over. A pass of
/// `reanchor` puts the fences directly above the desktop, which is under the shield: the pass
/// places the shield after them, so a fence the drag hovers over still gets the drop.
pub fn set_drag_shield(hwnd: Option<HWND>) {
    DRAG_SHIELD.with(|s| s.set(hwnd.map_or(0, |h| h.0 as isize)));
}

fn drag_shield() -> Option<HWND> {
    let raw = DRAG_SHIELD.with(|s| s.get());
    (raw != 0).then_some(HWND(raw as *mut core::ffi::c_void))
}

/// Registers the sentinel window class.
pub fn register_sentinel_class() -> Result<WindowClass> {
    WindowClass::register(SENTINEL_CLASS, ClassOptions::default())
}

impl Drop for DesktopAnchor {
    fn drop(&mut self) {
        // A clean exit released the icons already; a panic unwinding to here shows them.
        self.restore_desktop_icons();
        self.set_raw_input_sink(false);
    }
}

/// Debug builds: `PECOFENCE_TEST_SLOW_MARKER_MS` makes the write of the desktop icons' marker
/// and every removal of it take that long, standing in for a disk that is busy right after a
/// sign-in (the kit's stress-perf M).
fn test_slow_marker() {
    #[cfg(debug_assertions)]
    if let Some(ms) = std::env::var("PECOFENCE_TEST_SLOW_MARKER_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
    {
        std::thread::sleep(Duration::from_millis(ms));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 允许栅栏重叠: the order that is saved leaves a hover raise out, and the saved order put
    /// back keeps a hover-raised window on top with its place to return to; a window the
    /// order does not name (a new one) lies above the named ones.
    #[test]
    fn the_lasting_order_of_the_fences_and_putting_it_back() {
        let h = |n: usize| HWND((0x100 + n) as *mut _);
        // 1, 2, 3 from the lowest; a hover raised 1, which goes back under 2.
        let live = [h(2), h(3), h(1)];
        assert_eq!(lasting_order_of(&live, &[(h(1), 0)]), [h(1), h(2), h(3)]);
        assert_eq!(lasting_order_of(&live, &[]), live);
        // After a start the windows stand in the order they were made: 3 was pressed last
        // before 2, and 4 is new.
        let mut fences = vec![(h(1), None), (h(2), None), (h(3), None), (h(4), None)];
        stack_as(&mut fences, &mut [], &[h(1), h(3), h(2)]);
        let order = |f: &[(HWND, Option<HWND>)]| f.iter().map(|(w, _)| *w).collect::<Vec<_>>();
        assert_eq!(order(&fences), [h(1), h(3), h(2), h(4)]);
        // With 3 hover-raised: it stays on top and returns between 1 and 2.
        let mut fences = vec![(h(1), None), (h(2), None), (h(4), None), (h(3), None)];
        let mut raised = [(h(3), 2)];
        stack_as(&mut fences, &mut raised, &[h(1), h(3), h(2)]);
        assert_eq!(order(&fences), [h(1), h(2), h(4), h(3)]);
        assert_eq!(raised, [(h(3), 1)]);
        assert_eq!(
            lasting_order_of(&order(&fences), &raised),
            [h(1), h(3), h(2), h(4)]
        );
        // Without a desktop to stand on each window is sent under the one before it: from
        // the top fence down, its shadow right after it.
        let stack = [(h(1), Some(h(11))), (h(2), None), (h(3), Some(h(13)))];
        assert_eq!(from_the_top(&stack), [h(3), h(13), h(2), h(1), h(11)]);
    }

    /// What the anchor's foreground hook notes as "the window in front" (review of a flaky
    /// stress-dndin run): Explorer's hidden progress window for the undo Ctrl+Z hands to it was
    /// noted, and the next drop's own hidden progress window then gave the keyboard to the
    /// desktop, where Ctrl+Z did nothing.
    #[test]
    fn a_progress_window_or_a_hidden_window_is_not_the_window_in_front() {
        assert!(counts_as_front("Notepad", true));
        assert!(counts_as_front("CabinetWClass", true));
        assert!(!counts_as_front("OperationStatusWindow", false));
        assert!(!counts_as_front("OperationStatusWindow", true));
        assert!(!counts_as_front("Notepad", false));
        assert!(!counts_as_front("", false));
    }
    use std::time::Duration;

    fn pt(x: i32, y: i32) -> POINT {
        POINT { x, y }
    }

    fn ms(t: Instant, ms: u64) -> Instant {
        t + Duration::from_millis(ms)
    }

    #[test]
    fn a_window_hides_a_fence_only_when_it_holds_all_of_it() {
        let r = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let window = r(0, 0, 1600, 852);
        // The fence with its shadow, inside the window and up to its edges.
        assert!(rect_holds(&window, &r(180, 140, 520, 400)));
        assert!(rect_holds(&window, &r(0, 0, 1600, 852)));
        // One pixel out on any side shows beside the window: not hidden.
        assert!(!rect_holds(&window, &r(-1, 140, 520, 400)));
        assert!(!rect_holds(&window, &r(1300, 600, 1601, 800)));
        assert!(!rect_holds(&window, &r(1300, 600, 1600, 853)));
        // A fence wholly off its monitor's work area (nothing left after the clip).
        assert!(!rect_holds(&window, &r(400, 300, 400, 500)));
    }

    #[test]
    fn a_click_that_brings_the_desktop_back_counts_once_when_raw_input_saw_it() {
        // The desktop was in front (sink on), then a fence or Explorer's menu; the click on the
        // desktop or on 刷新 brings the desktop back, and raw input reports that click as well.
        let t = Instant::now();
        let mut q = QuickHide::default();
        q.desktop_activated(true, true, t, pt(700, 560));
        assert_eq!(q.desktop_press(ms(t, 2), pt(700, 560), 500, (2, 2)), None);
        // A real second click still makes it a double-click.
        assert_eq!(
            q.desktop_press(ms(t, 200), pt(701, 560), 500, (2, 2)),
            Some((198, pt(700, 560)))
        );
        // A third one starts over.
        assert_eq!(q.desktop_press(ms(t, 350), pt(701, 560), 500, (2, 2)), None);
    }

    #[test]
    fn the_press_that_activates_the_desktop_unseen_is_the_first_click() {
        // Another program was in front (sink off): raw input never reports that press.
        let t = Instant::now();
        let mut q = QuickHide::default();
        q.desktop_activated(false, true, t, pt(300, 420));
        assert_eq!(
            q.desktop_press(ms(t, 150), pt(300, 421), 500, (2, 2)),
            Some((150, pt(300, 420)))
        );
    }

    #[test]
    fn a_menu_item_click_that_brings_the_desktop_back_is_no_first_click() {
        // Explorer's menu was in front (sink off); its 刷新 runs on the release, so the button is
        // up when the desktop comes back. A click there right after is a single click.
        let t = Instant::now();
        let mut q = QuickHide::default();
        q.desktop_activated(false, false, t, pt(390, 204));
        assert_eq!(q.desktop_press(ms(t, 120), pt(390, 204), 500, (2, 2)), None);
    }

    #[test]
    fn a_drag_found_late_starts_where_the_pointer_rested() {
        // Reports newest first; the poll looks at 10_000 ms.
        let now = 10_000;
        let moves = |from_ms: u32, n: u32| -> Vec<(u32, POINT)> {
            (0..n)
                .map(|i| (from_ms - i * 8, pt(400 - i as i32 * 10, 300)))
                .collect()
        };
        // At rest at 100,300 (came there a second ago), pressed, 15 moves since: the rest place.
        let mut h = moves(9_995, 15);
        h.push((9_600, pt(100, 300)));
        h.push((9_000, pt(90, 290)));
        assert_eq!(drag_start(&h, now), Some(pt(100, 300)));
        // Pressed and not moved yet.
        let still = [(9_500, pt(100, 300)), (9_492, pt(96, 300))];
        assert_eq!(drag_start(&still, now), Some(pt(100, 300)));
        // A pause in the drag just now: still the place the drag began at.
        let mut paused = moves(9_900, 15);
        paused.push((9_700, pt(100, 300)));
        assert_eq!(drag_start(&paused, now), Some(pt(100, 300)));
        // A fast mouse: all 64 reports are moves of this drag, the oldest is the nearest.
        let fast: Vec<(u32, POINT)> = (0..64)
            .map(|i| (9_999 - i, pt(400 - i as i32, 300)))
            .collect();
        assert_eq!(drag_start(&fast, now), Some(pt(400 - 63, 300)));
        // A rest from before the last poll is no press of this drag.
        let mut old = moves(9_995, 60);
        old.push((9_400, pt(5, 5)));
        assert_eq!(drag_start(&old, now).map(|p| p.y), Some(300));
        assert_eq!(drag_start(&[], now), None);
    }

    #[test]
    fn after_a_windows_10_switch_only_the_taskbar_counts_as_no_program_in_front() {
        assert!(is_taskbar("Shell_TrayWnd") && is_taskbar("Shell_SecondaryTrayWnd"));
        assert!(!is_taskbar("Notepad") && !is_taskbar("Progman") && !is_taskbar(""));
    }

    #[test]
    fn presses_too_far_apart_in_time_or_place_are_single_clicks() {
        let t = Instant::now();
        let mut q = QuickHide::default();
        assert_eq!(q.desktop_press(t, pt(100, 100), 500, (2, 2)), None);
        assert_eq!(q.desktop_press(ms(t, 600), pt(100, 100), 500, (2, 2)), None);
        assert_eq!(q.desktop_press(ms(t, 700), pt(105, 100), 500, (2, 2)), None);
        // Within 4 px (more than the 2 px of the system rectangle) is the same place.
        assert_eq!(
            q.desktop_press(ms(t, 800), pt(109, 104), 500, (2, 2)),
            Some((100, pt(105, 100)))
        );
    }

    #[test]
    fn the_kept_marker_stays_in_our_folder_when_the_crash_marker_is_legacy() {
        let root = std::env::temp_dir().join(format!("pecofence-icons-{}", std::process::id()));
        let ours = root.join("PecoFence");
        let legacy = root.join(pecofence_core::brand::LEGACY_DATA_DIR);
        std::fs::create_dir_all(&legacy).unwrap();
        std::fs::write(legacy.join("icons-hidden.marker"), b"").unwrap();
        let icons = DesktopIcons::in_dir(&ours, "icons-hidden.marker");
        assert_eq!(icons.marker, legacy.join("icons-hidden.marker"));
        assert_eq!(icons.kept, ours.join("icons-hidden.kept"));
        std::fs::remove_dir_all(&root).unwrap();
        let icons = DesktopIcons::in_dir(&ours, "icons-hidden.test.marker");
        assert_eq!(icons.marker, ours.join("icons-hidden.test.marker"));
        assert_eq!(icons.kept, ours.join("icons-hidden.test.kept"));
    }
}
