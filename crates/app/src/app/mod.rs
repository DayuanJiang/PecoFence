//! The application: owns state, fence windows, tray, watchers; drains the command queue.

use crate::anchor::{self, AnchorCell, DesktopAnchor, ShowDesktopBehavior, ZMode};
use crate::commands::{
    Command, CommandQueue, TransferMode, WM_APP_AFTER_SAVE, WM_APP_COMMAND, WM_APP_DEVICE_AHEAD,
    WM_APP_DIALOG_OFFER, WM_APP_EVERYTHING_SETUP, WM_APP_FRAME, WM_APP_FS_CHANGED,
    WM_APP_ICONS_SELECTED, WM_APP_LIVE_WALLPAPER, WM_APP_NAME_BOX_SHOWN, WM_APP_NAME_DRAWN,
    WM_APP_NAMES_LISTED, WM_APP_PEEK_FOCUSED, WM_APP_PREWARM_DONE, WM_APP_SAVE_FAILED,
    WM_APP_SAVE_WRITTEN, WM_APP_SCRIPT_DONE, WM_APP_SHELL_CHANGED, WM_APP_SHELL_HOST,
    WM_APP_SMART_FS, WM_APP_SMART_READ, WM_APP_STARTUP_BACKDROPS, WM_APP_STARTUP_TASK,
    WM_APP_THEMES_CHANGED, WM_APP_TRAY, WM_APP_WALLPAPER, WM_APP_WALLPAPER_READ,
};
use crate::fence_window::{
    BackdropMode, BackdropSets, Behavior, FenceContext, FenceWindow, ItemView, SearchMarks, TabView,
};
use crate::icons::{IconCache, IconVariant, WM_APP_ICON_READY};
use crate::ipc_server::{IpcServer, PendingQueue};
use crate::layout::GridSpec;
use crate::peek::PeekOverlay;
use crate::quiet_timer::QuietTimer;
use crate::settings_host::{HostKind, SettingsHost, WebEnvironment};
use crate::shadow::{ShadowStyle, ShadowWindow};
use crate::state::{AppState, FolderFrom};
use pecofence_core::geometry::WorkArea;
use pecofence_core::hotkey::Hotkey;
use pecofence_core::{
    FenceId, FenceKind, IconAlign, ItemId, ItemKey, ShowDesktopSetting, SortMode, Spacing, Target,
    ThemeSetting, TitleSize, ViewLayout, ZOrderSetting,
};
use pecofence_platform::clipboard;
use pecofence_platform::frameclock::FrameClock;
use pecofence_platform::hotkey;
use pecofence_platform::shell;
use pecofence_platform::shell_notify::ShellChangeWatch;
use pecofence_platform::sysparams;
use pecofence_platform::tray::{self, PopupMenu, TrayIcon};
use pecofence_platform::watcher::{DirWatcher, FsEvent};
use pecofence_platform::window::{
    self, ClassOptions, MessageHandler, Window, WindowBuilder, WindowClass, style,
};
use pecofence_platform::{
    HWND, POINT, RECT, desktop, monitors, msg, process, theme as systheme, wallpaper,
};
use pecofence_render::fence_chrome::FenceChrome;
use pecofence_render::fence_chrome::FenceStyle;
use pecofence_render::motion::Motion;
use pecofence_render::{
    BitmapCache, CustomTheme, Image, MonitorBackdrop, RenderStack, Theme, ThemeMode,
    WallpaperPosition,
};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_core::Result;

mod arrange;
mod boxes;
mod busy;
mod desktop_import;
mod desktop_menu;
mod dnd;
mod dock;
mod everything_setup;
mod ext_rule;
mod feedback;
mod fence_options;
mod fences;
mod fileops;
mod filter;
mod found_layout;
mod group;
mod group_rename;
mod helper_drop;
mod helper_files;
mod ipc;
mod items;
mod keyfocus;
mod launch;
mod light;
mod light_host;
mod live_wallpaper;
pub(crate) mod lnk_targets;
pub(crate) mod local_plugin;
mod media;
mod media_keys;
mod menu_frames;
mod menus;
mod migrate;
mod motion;
mod peek;
mod pick;
pub(crate) use pick::Look as FlyoutLook;
mod plugin_methods;
mod plugins;
mod portals;
mod push;
mod rating;
mod search;
mod settings;
mod shared_folder;
mod smart;
mod smart_editor;
mod sync;
mod tabs;
#[cfg(test)]
mod tests;
mod testscript;
mod tools;
mod undo;
mod updates;
pub(crate) use items::wait_for_opens;
pub(crate) use light_host::dev_log;
pub(crate) use tools::EndingScripts;
pub(crate) use updates::{confirm_zip_update, finish_zip_update};
mod usage;
mod vdesktops;
mod view;
mod visuals;
mod wallpaper_refresh;
mod web;
mod welcome;
mod windows_desktop;

use fences::work_areas;
use fileops::{FileOp, FileOpThen};
use peek::peek_hotkey_label;
use visuals::{
    StartupBackdrops, apply_menu_colors, apply_menu_style, backdrop_mode_for, custom_theme_names,
    fence_style_for, icon_variant_for, load_custom_theme, pick_theme_mode, ready_themes_json,
    shadow_style_for, text_size_index, theme_for, tray_icon_image, verify_wallpaper_later,
    write_starter_theme,
};
use wallpaper_refresh::{
    BackdropCache, FIRST_CHECK_MS, RefreshSchedule, WallpaperReader, key_change, supersedes,
};

const TIMER_SAVE: usize = 40;
const TIMER_FS: usize = 41;
/// Folder-change coalescing window: the first event of a batch is handled this soon.
const FS_DEBOUNCE_MS: u64 = 60;
/// Minimum spacing between batches while changes keep streaming in (large copies).
const FS_STORM_MS: u64 = 400;
/// While changes keep streaming in, a batch waits this many times as long as the one before
/// it took to read (when that is more than `FS_STORM_MS`), `FS_STORM_MAX_MS` at most: the
/// reads then take a fifth of the UI thread's time at most. With 20,000 files on the desktop
/// one read takes 0.15 to 1.2 s, and a read every 0.4 s left the fences no time to answer.
const FS_STORM_TIMES: u32 = 4;
const FS_STORM_MAX_MS: u64 = 5000;
/// The first change after a quiet time while a file operation of our own runs (a paste, a drop
/// into a fence, a delete) is taken up after one frame: the pasted icon came 0.1 s after the
/// key, on Windows' desktop it is there after 0.05 s.
const FS_OWN_MS: u64 = 15;
const TIMER_HOUSEKEEPING: usize = 42;
const TIMER_ICONS: usize = 43;
const TIMER_WALLPAPER: usize = 44;
const TIMER_WORKAREA: usize = 45;
/// Explorer was started again: looks at the work areas once its new taskbar has its place, and
/// a second time for one that takes it late. Windows sends no word when they are other ones.
const TIMER_TASKBAR_BACK: [usize; 2] = [188, 189];
/// After a display change the fences wait this long for the monitors to settle (plugging,
/// unplugging and a monitor waking pass through in-between sets) before they are laid out.
const DISPLAY_SETTLE_MS: u32 = 1000;
const TIMER_CMD_RETRY: usize = 46;
/// The frame message arrived while the App was borrowed (modal loop); retry shortly.
const TIMER_FRAME_RETRY: usize = 47;
/// `--test-script` stepper.
const TIMER_TEST: usize = 48;
/// Retry a completed Peek focus handoff if the App is temporarily borrowed.
const TIMER_PEEK_FOCUS_RETRY: usize = 49;
/// The longest the Peek's covered fences wait for the frame clock before they are raised
/// (`App::peek_raise_overdue`).
const TIMER_PEEK_RAISE: usize = 79;
/// Another look whether a program fills the screen (`App::show_dock_edges`).
const TIMER_DOCK_EDGES: usize = 187;
/// The Peek has shown: its search box is made ahead of the first letter (`prepare_peek_search`).
const TIMER_PEEK_SEARCH_READY: usize = 132;
/// Low-frequency safety net for changes that did not produce a wallpaper notification.
const TIMER_WALLPAPER_POLL: usize = 50;
/// `events.subscribe` diff tick while at least one CLI stream is open (see `ipc.rs`).
const TIMER_IPC_EVENTS: usize = 53;
const TIMER_PLUGIN_METHODS: usize = 140;
/// Read only the 16-byte desktop identity, never images/COM, while otherwise idle.
const TIMER_DESKTOP_ID: usize = 51;
/// Pushed back by every panel draw (`GPU_TRIM`): due once drawing has been quiet this long,
/// and releases GPU scratch memory (`RenderStack::trim`).
const TIMER_GPU_TRIM: usize = 54;
const GPU_TRIM_IDLE_MS: u32 = 3_000;
/// Prepares the other virtual desktops' wallpapers once wallpaper signals have been quiet
/// this long (every signal re-arms it), and finishes a prepared one.
const TIMER_WALLPAPER_PREWARM: usize = 55;
const TIMER_PREWARM_FINISH: usize = 56;
/// The tray icon could not be added (taskbar not ready, or the App was busy on
/// `TaskbarCreated`): try again.
const TIMER_TRAY_RETRY: usize = 57;
const TRAY_RETRY_MS: u32 = 2_000;
/// With 「显示托盘图标」 off the icon came back for a notification: the longest it stays when
/// Windows does not say that the notification went away.
const TIMER_TRAY_LOAN: usize = 133;
/// WM_ENDSESSION(FALSE) arrived while the App was borrowed: hide the icons again shortly.
const TIMER_SHUTDOWN_CANCELLED: usize = 58;
/// A theme, accent or system settings change arrived while the App was borrowed: apply it
/// shortly.
const TIMER_SYSTEM_SETTINGS_RETRY: usize = 52;
/// Rebuilding the GPU device failed (driver reset in progress): try again, backing off.
const TIMER_DEVICE_RETRY: usize = 59;
const DEVICE_RETRY_FIRST_MS: u32 = 1_000;
/// Pushed back by every panel draw, like `TIMER_GPU_TRIM`: once drawing has been quiet this long,
/// hands the memory the last burst of work touched back to Windows
/// (`memstats::trim_working_set`). While memory is plentiful Windows leaves a normal-priority
/// process's pages resident, so without it Task Manager keeps counting everything any earlier
/// interaction touched (~28 MB after hours of use on a 4K PC), although an idle app touches
/// ~3 MB.
const TIMER_IDLE_TRIM: usize = 60;
const IDLE_TRIM_MS: u32 = 30_000;

// No call into Windows per draw: the two only note the time (`QuietTimer`). Until they are
// due, Windows' timers tick once a second and once in five seconds.
thread_local! {
    static GPU_TRIM: QuietTimer = const { QuietTimer::new(TIMER_GPU_TRIM, 1_000) };
    static IDLE_TRIM: QuietTimer = const { QuietTimer::new(TIMER_IDLE_TRIM, 5_000) };
}

/// The GPU trim is due `ms` from now (`QuietTimer::arm`).
fn arm_gpu_trim(control: HWND, ms: u32) {
    GPU_TRIM.with(|t| t.arm(control, ms));
}

/// The idle trim is due `ms` from now.
fn arm_idle_trim(control: HWND, ms: u32) {
    IDLE_TRIM.with(|t| t.arm(control, ms));
}

/// The live wallpaper capture worker finished (`WM_APP_LIVE_WALLPAPER`); retried while the App
/// is borrowed.
const TIMER_LIVE_CAPTURED: usize = 61;
/// While Liquid Glass shows a live wallpaper in real time (`tick_live_streams`): the newest
/// frame for the fences over it. Stopped while no window can be streamed.
const TIMER_LIVE_FRAME: usize = 150;
/// `TaskbarCreated` arrived while the App was borrowed: renew the shell change registration
/// shortly.
const TIMER_SHELL_WATCH_RETRY: usize = 62;
/// The shell said that icons changed (`shell_notify::icons_changed`): the pictures whose files
/// changed are read again (`recheck_icon_sources`), `ICON_SOURCES_MS` after the last such
/// notice (an installer sends several, and is still writing when the first one comes).
const TIMER_ICON_SOURCES: usize = 76;
const ICON_SOURCES_MS: u32 = 1500;
/// The startup wallpaper worker finished late (see `StartupBackdrops`).
const TIMER_STARTUP_BACKDROPS: usize = 63;
/// The Store edition's startup switch was read (`WM_APP_STARTUP_TASK`); retried while the App
/// is borrowed.
const TIMER_STARTUP_TASK: usize = 64;
/// A `.tmp` the rules skipped as too new has lasted long enough: sync the desktop again.
const TIMER_TMP_SETTLE: usize = 65;
/// The themes folder is read again once its changes have been quiet this long: editors save
/// a file in several steps (a temporary file, then a rename).
const TIMER_THEMES: usize = 66;
/// 脚本栅栏: a script run ended (`WM_APP_SCRIPT_DONE`); retried while the App is borrowed.
const TIMER_SCRIPT_DONE: usize = 67;
/// An icon's name box is on screen (`WM_APP_NAME_BOX_SHOWN`): taken up once the App is free.
const TIMER_NAME_BOX_SHOWN: usize = 137;
/// An icon's new name takes long to come (`App::name_awaited`).
const TIMER_NAME_AWAITED: usize = 188;
/// `WM_APP_AFTER_SAVE` handled; retried while the App is borrowed.
const TIMER_AFTER_SAVE: usize = 103;
/// `WM_APP_SAVE_WRITTEN` handled; retried while the App is borrowed.
const TIMER_SAVE_WRITTEN: usize = 104;
/// 脚本栅栏: a run PecoFence started by itself has taken a second: its footer says so now.
const TIMER_SCRIPT_QUIET: usize = 131;
/// Peek: the one late look at the window in front (`peek_keyboard_left`).
const TIMER_PEEK_FRONT: usize = 173;
/// `retry_held`: the chosen Peek shortcut and the command line's pipe, which something else
/// held when they were asked for, are asked for again.
const TIMER_HELD_RETRY: usize = 181;
/// Search box: the typing pause before Everything is asked is over.
const TIMER_EVERYTHING: usize = 68;
/// 搜索整台电脑: Everything was installed or started; the settings card asks again.
const TIMER_EVERYTHING_STATUS: usize = 69;
/// 搜索整台电脑: the install ended (`WM_APP_EVERYTHING_SETUP`); retried while the App is
/// borrowed.
const TIMER_EVERYTHING_SETUP: usize = 71;
/// 对话框跳转 offer: a dialog to offer it to (`WM_APP_DIALOG_OFFER`); retried while the App is
/// borrowed.
const TIMER_DIALOG_OFFER: usize = 73;
/// 智能栅栏: a watched folder changed; the searches of its fences run again.
const TIMER_SMART_SOON: usize = 93;
/// 智能栅栏: a folder read finished (`WM_APP_SMART_READ`); retried while the App is borrowed.
const TIMER_SMART_READ: usize = 94;
/// 智能栅栏: a smart fence's watcher saw a change (`WM_APP_SMART_FS`); retried while the App is
/// borrowed.
const TIMER_SMART_FS: usize = 95;
/// 智能栅栏: a fence waits for Everything; its window is looked for again.
const TIMER_SMART_WAIT: usize = 100;
/// A folder shown in a fence is gone: look for it again soon (`check_missing_portals`), not
/// only at the minute's housekeeping.
const TIMER_PORTAL_BACK: usize = 80;
/// The wallpaper reader answered (`WM_APP_WALLPAPER_READ`); retried while the App is borrowed.
const TIMER_WALLPAPER_READ: usize = 90;
/// A config file another program held open at start: try to read it again (one shot, re-armed
/// while it stays locked; see `retry_locked_config`).
const TIMER_CONFIG_LOCKED: usize = 77;
/// The start hides the Windows desktop icons half way through the fences' fade-in (one shot;
/// it stays armed while the App is borrowed). See `hide_icons_as_fences_come`.
const TIMER_START_ICONS: usize = 75;
/// 退出: the fences start to fade out once File Explorer's icons are about to show (one shot;
/// it stays armed while the App is borrowed). See `Command::Quit`.
const TIMER_QUIT_FADE: usize = 86;
/// After Ctrl+Z was passed on to Windows for a delete: a look at whether its files came back
/// (`check_undone_delete`).
const TIMER_UNDO_DELETE_CHECK: usize = 91;
/// Windows needs two to four seconds to bring 500 files back; the first ones are there at once.
const UNDO_DELETE_CHECK_MS: u32 = 6000;
/// While Explorer's desktop is at work the undo still waits in its queue or runs (10 to 163 s
/// for one file on a desktop of 2,000): the look is put off, this many times at most (five
/// minutes).
const UNDO_DELETE_CHECKS: u32 = 50;
/// Explorer's desktop thread is at work when it used this much processor time between two
/// looks. Measured per six seconds: 3.2 to 6 s while an undo waited in its queue or ran (a
/// desktop of 2,000 files, the processors free or shared with four busy loops), 2 ms when
/// Windows had no record of the delete.
const UNDO_DELETE_BUSY: Duration = Duration::from_millis(300);
/// How many files of a delete are remembered for that look.
const UNDO_DELETE_SAMPLE: usize = 20;
/// 「临时显示 Windows 桌面」: the same wait before the fences fade out (one shot; it stays
/// armed while the App is borrowed). See `set_windows_desktop`.
const TIMER_WINDOWS_DESKTOP_FADE: usize = 87;
/// How long the fences stay after File Explorer was asked for its icons, at 退出 and for
/// 「临时显示 Windows 桌面」.
const ICONS_BACK_HOLD_MS: u32 = 400;
/// The desktop icons show again, with Windows' own menu for one: Explorer's name edit is ended
/// a moment later (one shot; `App::end_lost_name_edit`).
const TIMER_NAME_EDIT: usize = 174;
/// Looks whether Explorer has answered the show or hide of its desktop icons that something
/// waits for (`App::after_icons_answer`), every 30 ms until it has.
const TIMER_ICONS_ANSWER: usize = 171;
/// How long that waits at most; then it goes on as it did when the UI thread itself had
/// waited this long without an answer.
const ICONS_ANSWER_WAIT: Duration = Duration::from_secs(4);
/// What goes on once Explorer has answered: for the log, since when, and the step itself.
type IconsThen = (&'static str, Instant, Box<dyn FnOnce(&mut App)>);
const CONFIG_LOCKED_RETRY_MS: u32 = 2_000;
const THEMES_SETTLE_MS: u32 = 300;
const DEVICE_RETRY_MAX_MS: u32 = 30_000;
/// Growth of private commit plus GPU memory that logs a memory line before the hour is up.
const MEMORY_LOG_GROWTH: u64 = 64 << 20;
const WALLPAPER_PREWARM_DELAY_MS: u32 = 3_000;
const SPI_SETDESKWALLPAPER: usize = 0x0014;
const SPI_SETWORKAREA: usize = 0x002F;
const WM_POWERBROADCAST: u32 = 0x0218;
/// The system time or the time zone changed.
const WM_TIMECHANGE: u32 = 0x001E;
/// Sent to a clipboard format listener (`clipboard::listen`) after every change.
const WM_CLIPBOARDUPDATE: u32 = 0x031D;
const WM_WTSSESSION_CHANGE: u32 = 0x02B1;
const PBT_APMSUSPEND: usize = 0x0004;
const PBT_APMRESUMEAUTOMATIC: usize = 0x0012;
const PBT_POWERSETTINGCHANGE: usize = 0x8013;
const TRAY_ID: u32 = 1;
const HOTKEY_PEEK: i32 = 1;
/// Registered for a moment to learn whether a shortcut the user picks is free.
const HOTKEY_PROBE: i32 = 2;
/// 「临时显示 Windows 桌面」.
const HOTKEY_WINDOWS_DESKTOP: i32 = 3;
/// Ctrl+V while Explorer's desktop is in front with its icons hidden (`follow_desktop_paste`).
/// 4 is the dialog jump's Ctrl+G.
const HOTKEY_DESKTOP_PASTE: i32 = 5;
/// No registered hotkey: 「双击 Ctrl」 that came while a start waited for its reads, handed to
/// the control window again when the fence windows are made (`App::start_keeps`).
const HOTKEY_DOUBLE_CTRL_KEPT: i32 = 0x7001;
/// The undo step of a paste through the shell (`finish_shell_paste`): Ctrl+Z stops there.
const SHELL_PASTE_STEP: &str = "pasted through the shell";

/// How long a fence-menu "新建" keeps its claim on the next desktop item (plan §5.8).
const PENDING_CREATION_SECS: u64 = 15;
/// How long a shell drop onto a virtual fence claims the shortcuts that appear on the desktop
/// afterwards.
const SHELL_DROP_CLAIM_SECS: u64 = 5;

/// Frame cadence of one animation run (from the first requested frame to the frame nothing
/// moves any more), for the "animation run stuttered" diagnostics.
#[derive(Default, Clone, Copy)]
struct FrameRun {
    started: Option<Instant>,
    frames: u32,
    max_gap: Duration,
    max_frame: Duration,
    /// UI-thread time of all its frames together: divided by the frames it is the mean work
    /// per frame, which a fast machine's even frame gaps do not show.
    work: Duration,
}

/// Runtime-only: a desktop path we expect to appear shortly (created from a fence's "新建" menu,
/// or moved out of a folder portal) goes straight into `fence`, bypassing the rules.
struct PendingRoute {
    fence: FenceId,
    path: PathBuf,
    since: Instant,
    /// Open the inline rename popup once it lands ("新建").
    rename: bool,
}

/// Runtime-only: where the icon of a `PendingRoute` lands in its fence when it was let go
/// between the icons there (dragged out of a folder fence, its file first moves to the
/// desktop). Kept by the route's path in `App::route_places`; goes when the route does.
struct RoutePlace {
    /// In front of this icon, the one the insertion line stood before; None = after the others.
    before: Option<ItemId>,
    /// Centre of its drag picture at the release (unscrolled content DIPs of the fence's
    /// window): it glides in from there (`FenceWindow::set_drop_landing`).
    from: Option<(f32, f32)>,
}

/// Runtime-only: a paste that copies files within the folder they already live in
/// (`FileOpThen::Duplicate`). Only the shell knows the copies' names ("xxx - 副本"), so they
/// are found as the folder's new entries (`claim_pasted_duplicates`).
struct PasteDup {
    /// The file operation making the copies.
    serial: u64,
    fence: FenceId,
    dir: PathBuf,
    /// The folder's entries when the paste started, plus the copies already claimed.
    known: HashSet<PathBuf>,
    /// The files being copied.
    sources: Vec<PathBuf>,
    /// What the operation has made so far, as the shell reports it: the copies that are
    /// selected (a file found by its name alone is not).
    made: fileops::MadePaths,
    /// How many of those reports `claim_pasted_duplicates` has looked at: each is looked at once.
    reports: usize,
}

/// Runtime-only: the files the last paste put, or is still putting, into `fence`. They are
/// selected there once they show, as Explorer selects what it pasted (`select_pasted`).
struct Pasted {
    fence: FenceId,
    paths: Vec<PathBuf>,
    /// The pasted icons selected so far.
    chosen: Vec<ItemId>,
    /// The fence's selection as the paste last left it: what was selected when it started,
    /// then `chosen`. Once the user has selected something else, the paste selects no more.
    left: HashSet<ItemId>,
    /// When the paste started, or the last file operation ended after that.
    since: Instant,
    /// Files of the same paste or drop whose name was taken at the destination when it
    /// started. Until Windows' question is answered each is the file that stood there before:
    /// it joins `paths` only when the operation reports that it wrote it (replaced, not
    /// skipped), see `settle_held`. The record stays while any is waiting.
    held: Vec<PathBuf>,
    /// The file operation that carries the files (its serial), when one was started: its end,
    /// and no other operation's, settles `held`.
    op: Option<u64>,
    /// The record of files let go beside the fence (`BesideDrop`): the later files of that
    /// drop join this record and no other (not the one of a paste into the same fence
    /// meanwhile).
    beside: bool,
}

/// Runtime-only: files were let go on the bare desktop a few pixels beside `fence` (by another
/// program, or as a copy or shortcut dragged out of a fence), so the files that are new on
/// the desktop go into it, see `Command::NewDesktopIconsAt` and `on_fs_changed`.
struct BesideDrop {
    fence: FenceId,
    /// The claim stands until then: `dnd::DROP_PLACE_FOR` after the drop, and after each
    /// batch of new files it took (a copy writes its files one after another).
    until: Instant,
    /// Never longer than this (`dnd::DROP_CLAIM_MAX` after the drop).
    end: Instant,
    /// A program downloads the files after a drop on the fence itself (`Command::ShellDrop`):
    /// taken until `end`, one long file after another, and not selected.
    downloads: bool,
    /// The files taken so far.
    claimed: Vec<PathBuf>,
}

/// What the start still has to do from the desktop sync on (`App::start_goes_on`), kept while
/// it waits, with the message loop running, for the reads of the desktop and the wallpaper and
/// then for Explorer's answer about Windows' icon places.
struct StartRest {
    args: Args,
    started: Instant,
    after_explorer_s: Option<f64>,
    desktops_differ: Rc<Cell<bool>>,
    /// The desktop as a thread has been reading it since the start began; the sync takes it.
    read: Option<sync::StartRead>,
    /// The wallpaper, read and decoded by a thread; taken when the fence windows are made.
    backdrops: Option<StartupBackdrops>,
    startup_snapshot: Option<wallpaper::WallpaperSnapshot>,
    /// When the start first asked whether the desktop's read is in, and the wallpaper's.
    desktop_asked: Option<Instant>,
    wallpaper_asked: Option<Instant>,
    /// And whether its texts are laid out (`App::start_text_in`).
    text_asked: Option<Instant>,
    /// Since when the start waits with the message loop running; None: it runs.
    waits: Option<Instant>,
    /// How long it has waited so in all: not the start's own time.
    waited: Duration,
    /// The desktop is synced (`read` is taken then) and the fence windows are made.
    filed: bool,
    /// The fences waited for Windows' icon places (`startup done` was written before).
    places_waited: bool,
    /// What came for the control window while the start waited for its reads, in the order
    /// it came: the poke for queued commands and requests (once), hotkeys, clicks on the tray
    /// icon. The window gets them again when the fence windows are made (`App::start_keeps`).
    kept: Vec<(u32, usize, isize)>,
    /// So did a batch of folder changes (with its `desktop` flag, see `on_fs_batch`).
    fs_again: Option<bool>,
    /// A display or work area change came meanwhile (`App::start_holds_display`).
    display_again: bool,
    /// Tells the two reader threads which window to wake when they are done.
    wake: sync::StartWake,
    /// The Store edition's own layout of before, when it was saved last (`shared_folder.rs`).
    store_first: Option<pecofence_core::found_layout::Candidate>,
}

impl StartRest {
    /// The start's own time on the UI thread so far, in ms.
    fn own_ms(&self) -> u64 {
        let waiting = self.waits.map_or(Duration::ZERO, |since| since.elapsed());
        self.started
            .elapsed()
            .saturating_sub(self.waited + waiting)
            .as_millis() as u64
    }
}

/// How long the start waits on the UI thread for its reads (`App::start_read_in`): they are
/// in by then on a PC at rest.
const START_READS_ON_UI: Duration = Duration::from_millis(30);
/// How long the start waits, with the message loop running, for the thread that lays the
/// fences' titles out (`App::start_text_in`). A font's file that Windows keeps from opening
/// for longer is opened by the first drawing itself, as it was before that thread: the
/// fences do not come sooner for it, and the start does not hang on a file that never opens
/// for another thread. The opens seen held after a sign-in took 0.4 to 0.9 s.
const START_TEXT_LIMIT: Duration = Duration::from_secs(2);
/// Looks whether the start's reads are in (`App::start_reads_tick`).
const TIMER_START_READS: usize = 172;
const START_READS_TICK_MS: u32 = 10;

pub struct Args {
    pub light: bool,
    pub dark: bool,
    pub wallpaper_override: Option<String>,
    pub portable: bool,
    pub no_hide_icons: bool,
    pub exit_after_ms: Option<u32>,
    pub dump_stats: bool,
    pub open_settings: bool,
    /// Started by 「新建栅栏」 of Windows' desktop menu (`second_start::NEW_FENCE_ARG`).
    pub new_fence: bool,
    /// `--portal <folder>`: create (or reveal) a folder-portal fence for this folder at start.
    pub portal: Option<String>,
    /// `--test-script <file>`: drive the app from a script (see `testscript.rs`).
    pub test_script: Option<String>,
    /// `PECOFENCE_INSTANCE` (trimmed, non-empty) of this process; names the IPC pipe.
    pub instance: Option<String>,
    /// The crashed run's exit code ("0xC0000005") when the watchdog started this one again.
    pub restarted_after_crash: Option<String>,
    /// With it, from the watchdog: when the crashed run ended, when the watchdog saw its end
    /// and when it asked for this run (milliseconds of the Unix clock, space-separated).
    pub restart_times: Option<String>,
}

/// One action that waits for a save (`App::after_save`). Asked on the UI thread whether its
/// wait is over (told to wait for that when the bool is set): it then goes on and says true.
type AfterSave = Box<dyn FnMut(&mut App, bool) -> bool>;

pub struct App {
    state: AppState,
    ctx: Rc<FenceContext>,
    fences: HashMap<FenceId, FenceWindow>,
    /// Windows of deleted / merged fences, kept alive while they fade out; dropped (destroyed)
    /// on `Command::FadeOutDone`.
    dying: Vec<FenceWindow>,
    /// GPU recovery retry: one is armed (`TIMER_DEVICE_RETRY`), and the delay of the next one.
    device_retry_pending: bool,
    device_retry_ms: u32,
    /// GPU memory at the first idle point after startup or the last rebuild that handed it
    /// back, and when that rebuild ran (`motion::hand_back_gpu_memory`). With `true` it is the
    /// private commit instead: software rendering reports no GPU memory.
    gpu_baseline: Option<(bool, u64)>,
    gpu_rebuilt: Option<Instant>,
    /// The device of an idle rebuild while its thread makes it (`motion::PendingDevice`).
    device_ahead: Option<motion::PendingDevice>,
    /// The test script asked for an idle rebuild (`hand-back-gpu`).
    test_hand_back: bool,
    /// `--test-script` state while a script runs.
    test: Option<testscript::TestScript>,
    /// 发送使用统计: set in a run that may record (`usage.rs`).
    usage: Option<usage::Usage>,
    /// Selection kept by a Ctrl / Shift desktop marquee in progress (empty for a plain one);
    /// `None` between marquees.
    marquee_base: Option<Vec<(HWND, FenceId)>>,
    /// The last right-click on the bare desktop (Windows' desktop menu opened there): the next
    /// new icons of 「桌面」 placed freely go under it, as 新建 and 粘贴 put them on a Windows
    /// desktop (#238). With the time until which it stands (`MENU_PLACE_FOR` after a click,
    /// `dnd::DROP_PLACE_FOR` after a drop that was only heard); taken by the first icons
    /// placed.
    desktop_menu_at: Option<(Instant, POINT)>,
    /// The entry PecoFence has in Windows' desktop menu now (`sync_desktop_menu_entry`).
    desktop_menu_entry: Option<desktop_menu::DesktopMenuEntry>,
    /// Until when the wait for what the desktop menu's 新建 makes stands, whose name box is
    /// due: from a right-click on the bare desktop until the first new desktop items or
    /// another program's window in front (`name_what_the_desktop_menu_made`, GitHub #314).
    name_after_menu: Option<Instant>,
    /// The desktop's menu was open while the desktop icons were hidden: Explorer may keep the
    /// name edit of a new file for the moment they show (`end_lost_name_edit`).
    name_edit_waits: bool,
    /// An item the desktop menu's 新建 made in 「桌面」 with free places (its fence, since
    /// when): its name box opens once its cell is placed (`name_what_the_desktop_menu_made`).
    name_box_due: Option<(FenceId, ItemId, Instant)>,
    /// Whether 「桌面」 had saved cells in the last arrange: cells gone since mean a sort lined
    /// the icons up again, and a right-click before it is dropped.
    desktop_had_cells: HashSet<FenceId>,
    /// Our rubber band for desktop marquees (created on first use), and whether the marquee in
    /// progress shows it (only while Explorer's icons are hidden: Explorer draws its own).
    marquee_band: Option<crate::marquee_band::MarqueeBand>,
    marquee_work: group::MarqueeWork,
    marquee_draws_band: bool,
    /// The rectangle being drawn has put its band on screen since the press (a band that is
    /// there before that belongs to the buttons of the rectangle before it).
    marquee_band_drawn: bool,
    anchor: AnchorCell,
    control: Window,
    queue: CommandQueue,
    tray: Option<TrayIcon>,
    /// The user's and the public desktop folder, each with its watcher (restarted per folder
    /// by `revive_watchers`).
    watchers: Vec<(PathBuf, DirWatcher)>,
    /// Shell change notifications for the Recycle Bin and the desktop namespace, which no
    /// folder watcher sees (`None` when the shell refused the registration).
    _shell_watch: Option<ShellChangeWatch>,
    /// One watcher per folder-portal fence on the folder it currently shows (kept in sync by
    /// `ensure_portal_watchers`; navigating swaps the watcher).
    portal_watchers: HashMap<FenceId, (PathBuf, DirWatcher)>,
    /// 智能栅栏: each smart fence's last run and folder watcher.
    smart: smart::SmartState,
    /// What the open name box or note's editor stood on after the last batch of commands
    /// (`settle_typed_boxes`).
    box_over: Option<boxes::Seat>,
    /// 筛选: the text each filtered fence is filtered by (runtime only).
    fence_filters: HashMap<FenceId, String>,
    /// The fence whose filter was typed into it without Ctrl+F: that one goes when the user
    /// leaves the fence (`watch_typed_filter`).
    typed_filter: Option<FenceId>,
    /// Per fence, the folders an up (Backspace, the back button) left, newest last: the
    /// forward button goes back into them. Any other navigation forgets them.
    portal_forward: HashMap<FenceId, Vec<PathBuf>>,
    /// Portal folders whose watcher could not be started after a long wait (an unreachable
    /// network share): how many times, and when to try again (see `ensure_portal_watchers`).
    watcher_retry: HashMap<PathBuf, (u32, Instant)>,
    /// Folders on a share that were listed on a thread of their own (`read_share_portal`).
    share_reads: HashMap<PathBuf, sync::ShareRead>,
    /// Fences on a folder on a share whose first listing since the start is not back yet:
    /// they say nothing where an empty folder's fence says 此文件夹为空。
    share_unread: HashSet<FenceId>,
    /// `sync::SHARE_WAIT_SAID` has passed since the start: such a fence says 正在读取… now.
    share_waits_long: bool,
    /// `TIMER_PORTAL_BACK` is set: a folder shown in a fence is gone (see `sync.rs`).
    portal_back_armed: bool,
    /// Per window: the tab, icon size and height before its icon size changed, and the height
    /// the last change left (`apply_icon_size`): stepping back to that size gives that height
    /// back, unless the height is no longer the one the last change left (sized by hand).
    icon_size_heights: HashMap<FenceId, (FenceId, u32, i32, i32)>,
    /// 应用到所有栅栏: each window's saved rect before and after the last apply, for its 撤销.
    apply_to_all_rects: Vec<(FenceId, RECT, RECT)>,
    /// While 应用到所有栅栏 sets fence after fence: a fit takes its height at once, so the fences
    /// below are pushed for the final height before the next one fits.
    fits_at_once: bool,
    fs_pending: Arc<Mutex<Vec<FsEvent>>>,
    /// Finished shell file operations from the worker threads (see `fileops.rs`).
    fileops_done: fileops::FileOpResults,
    /// Launches that ended on their worker threads (`start_launch`).
    launches_done: Arc<Mutex<Vec<items::Launched>>>,
    /// Fences sorted by open count whose new order waits until the pointer has left them
    /// (`note_opened`).
    resort_waiting: Vec<FenceId>,
    /// File operations still running: their PendingRoutes must not expire mid-copy.
    fileops_running: usize,
    /// Serial of the last file operation started (`run_fileop`).
    fileop_serial: u64,
    /// Gives the foreground back when a hidden progress window of Windows takes it
    /// (`fileops::watch_progress_windows`).
    _progress_watch: Option<pecofence_platform::winevent::WinEventHook>,
    /// Hears drags of other programs that end on the bare desktop (`dnd::watch_desktop_drops`).
    _desktop_drop_watch: Option<pecofence_platform::winevent::WinEventHook>,
    /// The items of each copy or move that runs, by the operation's serial: another operation
    /// on one of them is not started (`start_fileop`).
    transferring: Vec<(u64, Vec<PathBuf>)>,
    /// Files a shell delete is running for; another Delete leaves them out (`start_shell_delete`).
    deleting: HashSet<PathBuf>,
    /// CLI requests waiting for the UI thread (see `ipc_server.rs` / `ipc.rs`).
    ipc_pending: PendingQueue,
    /// The named-pipe listener; `None` when the pipe name was unavailable.
    _ipc: Option<IpcServer>,
    /// The pipe's name, for a later try when another process had it at the start.
    ipc_pipe: Option<String>,
    /// The pause before the next `retry_held`, 0 while none is due.
    held_retry_ms: u32,
    /// Warnings the CLI handler being run has queued for its reply (see `ipc.rs`).
    ipc_warnings: Vec<String>,
    /// What the reply of the request being handled still needs from the disk (`ipc::DiskPart`).
    ipc_disk: Option<ipc::DiskPart>,
    /// Open `events.subscribe` streams and the last tick's state they are diffed against.
    ipc_subscribers: Vec<ipc::IpcSubscriber>,
    plugin_calls: HashMap<String, plugin_methods::PendingMethod>,
    ipc_event_state: Option<ipc::EventState>,
    /// `PECOFENCE_INSTANCE` of this process (reported by `status.get`).
    instance: Option<String>,
    settings: Option<SettingsHost>,
    /// Fence to select on the settings page once it reports `ready` (opened via 栅栏选项…).
    settings_focus_fence: Option<FenceId>,
    /// Page to show once the settings page reports `ready` (the what's-new notice).
    settings_focus_page: Option<(&'static str, Option<&'static str>)>,
    /// The settings window's rectangle while its page makes a tool fence, which is placed
    /// clear of it (`place_new_tool`); None for a tool from a menu or the CLI.
    tool_clear_of: Option<RECT>,
    /// Where the settings window was closed and what it showed, for the next open.
    settings_kept: settings::SettingsKept,
    /// The 「反馈」 form on 「关于」: pending focus and the crash offer (see `feedback.rs`).
    feedback: feedback::FeedbackState,
    updates: updates::Updates,
    /// The one-time Store rating offer (see `rating.rs`).
    rating: rating::RatingPrompt,
    /// The first start's tip, the what's-new notice or a 对话框跳转 notice while it is on screen
    /// (see `welcome.rs`).
    welcome: Option<(crate::notice::Notice, welcome::Welcome)>,
    /// The start's texts being laid out on threads of their own (`prepare_start_text`): each
    /// flag is set when its thread is done; the start's fence windows wait for all of them.
    start_texts: Vec<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    /// The texts handed to those threads so far: the second hand-over takes the new ones.
    start_texts_laid: std::collections::HashSet<String>,
    /// The notices' record that was saved last, until it is in its file (`save_notices`).
    notices_unwritten: std::sync::Arc<std::sync::Mutex<Option<Vec<u8>>>>,
    /// The thread that writes the notices' record last (`save_notices`).
    notices_write: Cell<Option<std::thread::JoinHandle<()>>>,
    /// Ctrl+Z in a fence: the newest undoable step last (see `undo.rs`).
    undo: Vec<undo::UndoStep>,
    /// A welcome card whose button was just clicked, while the app acts on it: a card that
    /// the answer brings up takes its place where it stands (`show_welcome`).
    answered_card: Option<crate::notice::Notice>,
    /// The roll-up tip waits for the name box of the fence just made (see `welcome.rs`).
    roll_tip_waits: welcome::RollTipWait,
    /// The tip (a first-start tip, the roll-up tip) that an offer took the place of: it comes
    /// back later (`feature_tip_allowed`).
    displaced_tip: Option<welcome::Welcome>,
    /// The earlier layout of another copy that this first start found and has not offered yet
    /// (see `found_layout.rs`).
    found_layout: Option<pecofence_core::found_layout::Candidate>,
    /// 「接着用」 took an earlier layout over in this run and its save is not in the file yet
    /// (`found_layout.rs`: the notices file says so for the next start).
    found_layout_unsaved: bool,
    /// F6 gave the keyboard to a card: the window that was in front then, and the fence the
    /// key was pressed in (null: none), to give the keyboard back to.
    card_keys_back: Option<(HWND, HWND)>,
    /// The 「已删除栅栏」 or 「已按规则整理」 notice with 撤销, and what it undoes.
    undo_notice: Option<(crate::notice::Notice, undo::UndoNotice)>,
    /// Ctrl+Z was pressed while a file operation was running: it runs when that has finished.
    undo_waiting: bool,
    /// The 「新建栅栏」 / 「在此显示文件夹…」 buttons after a desktop marquee, with its rectangle.
    marquee_offer: Option<(crate::marquee_offer::MarqueeOffer, RECT)>,
    /// The buttons that were clicked, fading out (their window hides itself at the end), and
    /// the rectangle that fades with them.
    marquee_offer_leaving: Option<(crate::marquee_offer::MarqueeOffer, RECT)>,
    /// The question to Explorer whether its own rectangle selected icons is out: its number
    /// and the fence the buttons will offer when the answer is none
    /// (`ask_desktop_icons_selected`). `offer_asks` counts the questions.
    offer_ask: Option<(usize, RECT)>,
    offer_asks: usize,
    /// The folder picker of 「在此显示文件夹…」 / 「选择其他文件夹…」 is open (on its own thread).
    folder_picker_open: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// The welcome, what's-new and 对话框跳转 notices may show (not under a test script or
    /// `--exit-after`).
    notices: bool,
    /// 功能提示: files of one extension the user dragged into a fence during this run, per
    /// (fence, extension), for the rule tip (`welcome.rs`).
    tip_drags: HashMap<(FenceId, String), u32>,
    /// The fence Settings › 「栅栏」 is editing, which wears the selection ring (`group.rs`).
    settings_ring: Vec<FenceId>,
    web_env: Option<WebEnvironment>,
    /// WebView2's library, which a worker thread loads before the first environment is asked
    /// for (`web_library_loaded`): None not asked yet, false being loaded, true done.
    web_library: Option<bool>,
    /// The environment was asked for without a wait (`load_hosts`): where its answer comes.
    web_env_made: Option<Rc<Cell<Option<windows_core::Result<WebEnvironment>>>>>,
    /// The fence windows whose web plugin page starts once the environment is there.
    web_env_wanted: Vec<FenceId>,
    settings_class: WindowClass,
    /// 智能栅栏编辑器: its window class and the editor while it is open (one at a time).
    editor_class: WindowClass,
    smart_editor: Option<smart_editor::SmartEditor>,
    /// Editors closed while the browser gives no answer, until their windows are gone.
    hosts_going: Vec<SettingsHost>,
    theme_mode: ThemeMode,
    /// The user's accent palette at the last visual refresh (None = built-in default look).
    accent: Option<systheme::AccentPalette>,
    /// The custom theme at the last visual refresh (see `load_custom_theme`), or why the chosen
    /// file did not load.
    custom_theme: Option<CustomTheme>,
    custom_theme_error: Option<String>,
    /// The last colour picked in the system colour dialog per settings swatch row (the page's
    /// `pickColor` target), which its 「自定义颜色」 swatch keeps showing; kept for the session.
    picked_colors: HashMap<String, String>,
    /// Watches the `themes` folder once it exists, so a saved theme file shows at once.
    theme_watcher: Option<DirWatcher>,
    wallpaper_override: Option<String>,
    pending_routes: Vec<PendingRoute>,
    route_places: HashMap<PathBuf, RoutePlace>,
    /// The virtual fence a shell drop just went to, and when: the first desktop change batch
    /// within `SHELL_DROP_CLAIM_SECS` that adds shortcuts puts them into it (the shell writes
    /// some after `Drop` returned), see `on_fs_changed`.
    shell_drop_claim: Option<(FenceId, Instant)>,
    beside_drop: Option<BesideDrop>,
    /// Where files were let go on the bare desktop (`Command::NewDesktopIconsAt`): a copy of
    /// several files brings them one after another, and each arrival makes the place
    /// (`desktop_menu_at`) stand for the next, `dnd::DROP_PLACE_FOR` long, until the time
    /// kept here (`dnd::DROP_CLAIM_MAX` after the drop).
    desktop_drop_at: Option<(Instant, POINT)>,
    /// Pastes still copying files within their own folder, see `PasteDup`.
    paste_dups: Vec<PasteDup>,
    /// What the last paste put into its fence, until it is selected there, see `Pasted`.
    pasted: Option<Pasted>,
    /// The start has shown the fences and waits for their first frame to hide the Windows
    /// desktop icons (`hide_icons_as_fences_come`).
    hide_icons_at_frame: bool,
    /// Previous frame's timestamp while an animation runs (frame-gap diagnostics).
    frame_prev: Option<Instant>,
    /// Cadence statistics of the animation run in progress.
    frame_run: FrameRun,
    /// A push moved fences during an animation run: the desktop fence re-arranges its loose
    /// icons once the run ends (`reflow_pushed_except`).
    desktop_arrange_after_frames: bool,
    /// `--no-hide-icons`: keep Explorer's icons visible this run without persisting the choice.
    no_hide_icons: bool,
    /// `--portable`: the configuration lives next to the program, and so must the startup entry.
    portable: bool,
    /// The Store edition's startup switch as a worker last read or set it (`StartupState as u8`,
    /// 0 not read yet), for [`Self::finish_store_startup`].
    store_startup: Arc<std::sync::atomic::AtomicU8>,
    /// Set by the worker of a click on 「随 Windows 启动」 when the app could not make the change
    /// (a state only the user or an administrator can change): Windows' Startup settings open.
    store_startup_refused: Arc<std::sync::atomic::AtomicBool>,
    /// The state [`Self::finish_store_startup`] last took over; the settings page explains the
    /// states the app cannot change.
    store_startup_state: Option<pecofence_platform::store::StartupState>,
    /// Signalled when the last startup task switch is done, for a CLI reply that waits for it.
    store_startup_done: Option<std::sync::mpsc::Receiver<()>>,
    /// 脚本栅栏: last results, running and next due script fences.
    script_runs: tools::ScriptRuns,
    plugins: plugins::Plugins,
    light: light::Light,
    web_pages: web::Web,
    /// Plugin restarts held while a plugin fence's input is open (`view.rs`).
    held: view::Held,
    /// `--light` / `--dark`: pin the theme this run.
    theme_override: Option<ThemeMode>,
    peek_class: WindowClass,
    /// Dimmer windows while a Peek is active.
    peek: Option<PeekOverlay>,
    /// Peek search matches in reading order (host window, tab, item) and the highlighted one.
    peek_hits: Vec<(FenceId, FenceId, ItemId)>,
    peek_hit: usize,
    /// Fences the search moved to another tab, with the tab each showed before.
    peek_tabs: HashMap<FenceId, FenceId>,
    /// Frames left until the fences a window hid at the start of the Peek are raised over it
    /// and fade in (`prepare_peek_fade`); `None` when none waits.
    peek_raise_in: Option<u8>,
    /// Frames left until the fences the Peek faded are opaque again, once they are back under
    /// the windows (`end_peek_now`); `None` when none waits.
    peek_rest_in: Option<u8>,
    /// The desktop window or the fence that had the keyboard when the Peek opened, and, once
    /// the user closed the Peek, the same window while it waits to get the keyboard back
    /// (`end_peek_now`).
    peek_from: Option<HWND>,
    peek_back: Option<HWND>,
    /// The window in front when the Peek opened, of any program: a web plugin's page gives the
    /// keyboard back to it (`end_peek_now`).
    peek_front: Option<HWND>,
    /// The hidden owner of an open that was made with a window of the Peek in front (Enter on
    /// a search result): when the Peek begins to end it stands alone and takes the foreground
    /// (`peek_open_stands_alone`).
    peek_open: Option<HWND>,
    /// The Peek that opens now was asked for with a key (`toggle_peek_by_key`).
    peek_by_key: bool,
    /// The reason of an `end_peek` that came while the Peek took the keyboard; decided in
    /// `on_peek_focused`.
    peek_left_held: Option<&'static str>,
    /// In this Peek a window's coming to the front was passed over, a window of the Peek being
    /// in front by the time it was handled (`peek_keyboard_left`).
    peek_passed_over: Option<Instant>,
    /// The Peek shows this fence window alone (a plugin command's shortcut, `launch.rs`).
    peek_only: Option<HWND>,
    /// The plugin fence whose shortcut opened that Peek, or took it over last: the same
    /// shortcut again ends the Peek, the shortcut of another plugin tab of the window does not.
    peek_plugin: Option<FenceId>,
    /// The search list (rows, Everything's answer, a dialog waiting behind the Peek).
    search: search::SearchState,
    /// 「安装 Everything」 is running winget.
    everything_installing: bool,
    /// A settings slider's live tick is being applied: `apply_cell_snap` waits for the release.
    snap_held: bool,
    /// The desktop folder could not be read at the last sync (removable / network drive).
    desktop_unavailable: bool,
    /// New desktop shortcuts kept out of the syncs until their targets are read off the UI
    /// thread, and since when each waits (`hold_unread_shortcuts`).
    lnk_held: HashMap<PathBuf, Instant>,
    /// When the shortcuts that waited were last filed (at most one sync per `LNK_FILE_GAP`
    /// while targets still come).
    lnk_filed: Instant,
    /// Since when folder changes wait for the delete of our own that is running
    /// (`holds_for_own_delete`).
    delete_hold: Option<Instant>,
    /// A batch held for that delete asked for a sync of the desktop: the batch that is taken
    /// next carries the request.
    delete_held_desktop: bool,
    /// A batch of folder changes waits for the listing of the desktop that a thread of its own
    /// reads (`on_fs_batch`): since when, and whether a batch that came due meanwhile asked for
    /// a sync of the desktop.
    desktop_read: Option<(Instant, bool)>,
    /// That listing, back: the batch it is for files it.
    desktop_listing: Option<sync::DesktopListing>,
    /// How many times the item table moved on by itself, by a sync of the desktop or a rename
    /// of PecoFence's own: tells a listing that it was overtaken.
    desktop_syncs: u64,
    /// The tray told the user that the configuration cannot be saved (once per run).
    save_failure_shown: bool,
    /// Actions that go on once a save is written, oldest first (`after_save`).
    after_saves: VecDeque<AfterSave>,
    /// Tries to read the config file another program held open at start (`retry_locked_config`).
    config_lock_tries: u32,
    /// Last run of the rules that depend on the clock ("闲置天数"); see `housekeeping`.
    idle_rules_checked: Option<Instant>,
    /// When the last memory line was logged and the total it showed; see `log_memory`.
    memory_logged: Option<(Instant, u64)>,
    /// When this run started: its age in feedback reports, the startup time in the log.
    started: Instant,
    /// The last display change: when, and what it did (for feedback reports).
    last_display_change: Option<(Instant, DisplayChangeSummary)>,
    /// The windows are being synced to another layout (a display change's, a restored
    /// snapshot's, an imported file's): they still stand where the old one had them, so auto
    /// height waits until they are placed (feedback #194); see `apply_auto_height`.
    placing_layout: bool,
    /// The auto-height fence whose window is as tall as a room for dragged icons made it
    /// (`follow_drop_room`): that height is not in the layout.
    drop_room_height: Option<FenceId>,
    /// `set_fence_dock` sent these fences on their way (`dock_arrived`, `end_docking`). The layout
    /// has them where they land; a layout that replaces it empties this.
    docking: HashSet<FenceId>,
    /// Fences dragged off the side edge they were docked at: which edge, the open rect there and
    /// whether they were rolled up, for Ctrl+Z.
    undocked: HashMap<FenceId, (pecofence_core::HorizontalAnchor, RECT, bool)>,
    /// What notices the pointer at the edge over the strip of a docked fence (`dock.rs`).
    dock_edges: HashMap<FenceId, (RECT, crate::edge_strip::EdgeStrip)>,
    /// Animation runs and slow commands since the last `activity` line; see `log_memory`.
    activity: Activity,
    /// GitHub #241: the processor time of the last minute, for the busy line (`check_busy`).
    busy: busy::BusyWatch,
    /// Fingerprint of the snapshot the current backdrops were built from.
    wallpaper_sig: Option<String>,
    /// Reads the wallpaper for the checks on a worker (see `WallpaperReader`).
    wallpaper_reader: WallpaperReader,
    /// The wallpaper as the last read found it: what live wallpaper captures and the other
    /// desktops' prepared pictures are laid out by.
    last_wallpaper: Option<wallpaper::WallpaperSnapshot>,
    wallpaper_cache: BackdropCache,
    /// The signature of a wallpaper not seen before that a worker thread decodes for a check
    /// (`show_wallpaper`).
    decoding: Option<String>,
    /// Liquid Glass before a rebuild of the render stack (`glass_pictures_ready`): Some(false)
    /// while a worker thread decodes the wallpaper's full pictures for it, Some(true) once
    /// they are back in the backdrops.
    glass_pictures: Option<bool>,
    /// The theme a worker thread decodes the wallpaper for (`refresh_visuals`), and how many
    /// such decodes were started: only the last one's pictures are taken.
    refreshing: Option<Theme>,
    refresh_jobs: u64,
    /// The backdrops a worker thread decoded for a theme, for the `refresh_visuals` that
    /// asked for them and runs again with them.
    decoded: Option<(Theme, windows_core::Result<(Rc<BackdropSets>, String)>)>,
    /// Another virtual desktop's wallpaper being decoded ahead of a switch there.
    prewarm: Option<visuals::PrewarmJob>,
    /// The startup wallpaper worker, while Explorer has not answered it (see `StartupBackdrops`).
    startup_backdrops: Option<StartupBackdrops>,
    /// Monitors a live wallpaper covers, and the capture of them in progress.
    live: Vec<live_wallpaper::LiveWallpaper>,
    live_capture: Option<live_wallpaper::LiveCapture>,
    /// Real-time GPU captures of the live wallpapers' windows (Liquid Glass), one per window.
    live_streams: Vec<live_wallpaper::LiveStream>,
    /// The live wallpaper windows Windows.Graphics.Capture refused: not asked again while
    /// they are the wallpaper.
    live_refused: Vec<isize>,
    /// The live wallpaper windows a stream has started for.
    live_streamed: Vec<isize>,
    /// Windows whose session did not start or gave no frame: not before when the next try
    /// comes, and how many have failed in a row.
    live_retry: Vec<(isize, Instant, u32)>,
    /// The running number of the newest live frame, the fences that drew frames at the last
    /// tick, and the monitors another program's window covers (with when that was looked up).
    live_serial: u64,
    live_shown: Vec<isize>,
    live_covers: Option<(Instant, Vec<RECT>)>,
    /// A stream that stays closed with its player there: the player's window, when the reason
    /// was looked up last, and the reason as told (`tick_live_streams`).
    live_kept_closed: Option<(isize, Instant, String)>,
    /// The worker of a given-up capture that has not returned yet (one at most).
    live_abandoned: Option<std::thread::JoinHandle<()>>,
    /// The card that says why Liquid Glass fences are frosted panes over a live wallpaper
    /// (`offer_live_wallpaper_card`): the players it was answered for (`notices.json`, read
    /// once), why it last did not show, and what the settings page was last told.
    live_card_told: Option<Vec<String>>,
    live_card_waits: &'static str,
    live_told_page: Option<(bool, bool, bool, Option<&'static str>, bool)>,
    /// Whether Windows.Graphics.Capture hands out the live wallpaper window last asked about
    /// (`live_wallpaper_note`).
    live_offer: Cell<Option<(isize, bool)>>,
    /// The hotkey currently registered (None = registration failed or Peek disabled).
    peek_hotkey: Option<Hotkey>,
    /// The combination the last `sync_peek_hotkey` tried to register (the user's choice), so a
    /// persisting conflict does not re-toast on every settings apply.
    peek_hotkey_wanted: Option<Hotkey>,
    /// The settings page is recording a new shortcut: `peek_hotkey` and
    /// `windows_desktop_hotkey` are unregistered meanwhile, so pressing one reaches the page
    /// instead of starting a Peek.
    hotkeys_paused: bool,
    /// 「临时显示 Windows 桌面」 is on: every fence hidden, the icons PecoFence hid shown. Never
    /// saved.
    windows_desktop: bool,
    /// What waits for Explorer's answer to a show or hide of its desktop icons
    /// (`after_icons_answer`).
    icons_then: Option<IconsThen>,
    /// The rest of the start, while the fences wait for Windows' icon places
    /// (`windows_places_before_show`).
    start_rest: Option<StartRest>,
    /// A paste through the shell waiting for the App to be free (`paste_shell_items`).
    shell_paste: Option<items::ShellPaste>,
    /// 在哪个虚拟桌面显示 (see `vdesktops.rs`): whether the virtual-desktop poll runs, and (a
    /// test-script switch) whether only the poll is followed, as the Store edition must.
    desktop_poll: bool,
    vd_poll_only: bool,
    /// Its shortcut as registered (None = none chosen, or taken).
    windows_desktop_hotkey: Option<Hotkey>,
    /// The chosen shortcut last found taken, so a lasting conflict is told once.
    windows_desktop_hotkey_taken: Option<Hotkey>,
    /// Items put on the clipboard with 剪切 (drawn dimmed) and the clipboard sequence number at
    /// that moment: any later clipboard change (Explorer pasted, something else was copied)
    /// clears the dimming.
    cut_items: HashSet<ItemId>,
    /// The icon whose name box has closed and whose file is getting its new name: the icon stays
    /// without a name until then (`show_awaited_name`).
    name_awaited: Option<ItemId>,
    /// The item and the name of the last Enter in a name box that was held back for a changed
    /// extension (`name_box_problem`): the same Enter again goes ahead. Forgotten when the box
    /// closes.
    ext_change_asked: Option<(ItemId, String)>,
    /// The item and the name whose changed extension that second Enter confirmed: only such a
    /// name changes an extension when its box closes (`Command::RenameItemCommit`).
    ext_change_confirmed: Option<(ItemId, String)>,
    /// The item and the name of the last name box that opened again after a click elsewhere
    /// had closed it over a refused name (`reopen_refused_name`).
    refused_reopened: Option<(ItemId, String)>,
    /// Files of the delete whose undo was just passed on to Windows, how often the look at
    /// them was put off, and the processor time Explorer's desktop thread had used at the last
    /// look (`check_undone_delete`).
    undone_delete: Option<(Vec<PathBuf>, u32, Option<Duration>)>,
    /// Explorer's 「文件扩展名」 as last seen: when it changes, the icons' names are asked again
    /// (`follow_extensions_setting`).
    show_extensions: bool,
    /// Explorer's 「始终显示图标，从不显示缩略图」 as last seen: when it changes, the thumbnails
    /// and folder previews are asked again (`on_system_settings_changed`).
    icons_only: bool,
    /// The names were asked again once in this run (at the first housekeeping).
    names_asked_again: bool,
    /// How often the names were asked again (`follow_extensions_setting`), and what the
    /// thread of an ask left: its number, the names and how long the listing took. The names
    /// of an ask that is no longer the last are dropped.
    names_asked: u64,
    names_listed: Arc<Mutex<Option<(u64, crate::state::DisplayNames, u64)>>>,
    /// The shell helper `pecofence-shell.exe`: Windows' part of the icon menus comes from
    /// it, and 属性 opens in a process of its own. Shared with the menu that is open, which
    /// holds the App (`menus::live_menu_changes`).
    shell_host: Rc<RefCell<crate::shell_host::ShellHost>>,
    /// The Windows entry that runs in the helper is one of a special icon (回收站, 此电脑):
    /// the desktop is listed again when it has returned.
    shell_resync: bool,
    /// The verb of the Windows entry that runs in the helper (`start_pin_refused`).
    shell_verb_run: Option<String>,
    cut_clip_seq: u32,
    /// A paste of cut files is still being moved by a worker thread: the serial of that file
    /// operation and the clipboard sequence number at the paste. The clipboard is emptied when
    /// the move succeeds, unless something else was put on it meanwhile (see `paste_into`).
    cut_paste: Option<(u64, u32)>,
    /// Pastes that wait for a share (`ask_share_for_paste`).
    paste_waits: Vec<items::PasteWait>,
    /// 自由摆放 with no saved cells: Windows' own icon places, read once (#204).
    windows_places: desktop_import::WindowsPlaces,
}

pub type AppCell = Rc<RefCell<Option<App>>>;

/// What to do when Windows refuses to read the saved files because they are not encrypted
/// (`ReadError::not_encrypted`): the Store edition's data then lives on another drive.
fn not_encrypted_hint() -> &'static str {
    pecofence_core::i18n::text(
        "商店版装在 C 盘以外时会这样：请在 Windows 设置 › 应用 › 已安装的应用 中把 PecoFence 移到 C 盘，或改用便携版。",
    )
}

/// Seconds from Explorer's start to this process's, to a tenth (negative: Explorer restarted
/// since).
/// Where the time between a crashed run's end and this run's first line went, from the
/// watchdog's three moments: its wait until the old process was gone, its own checks up to
/// asking for this run, Windows making this process, and this process up to here.
fn restart_ms(times: Option<&str>) -> [Option<u64>; 4] {
    let times: Vec<u64> = (times.unwrap_or_default().split(' '))
        .filter_map(|t| t.parse().ok())
        .collect();
    let [ended, seen, asked] = times[..] else {
        return [None; 4];
    };
    let now = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH))
        .map_or(0, |d| d.as_millis() as u64);
    let made = process::made_unix_ms();
    [
        Some(seen.saturating_sub(ended)),
        Some(asked.saturating_sub(seen)),
        Some(made.saturating_sub(asked)),
        Some(now.saturating_sub(made)),
    ]
}

fn seconds_after_explorer() -> Option<f64> {
    let explorer = desktop::window_pid(desktop::shell_window());
    process::seconds_after_start_of(explorer).map(|s| (s * 10.0).round() / 10.0)
}

/// Whether Explorer runs elevated (as administrator): while one of its windows (the desktop
/// too) is in front, Windows delivers no raw mouse input to a program that is not elevated, so
/// double-click hide and the desktop marquee see no clicks. "unreadable" = its token could not
/// be read.
fn explorer_elevated() -> &'static str {
    let explorer = desktop::window_pid(desktop::shell_window());
    if explorer == 0 {
        return "no shell";
    }
    match process::is_elevated(explorer) {
        Some(true) => "yes",
        Some(false) => "no",
        None => "unreadable",
    }
}

/// The Desktop folder's integrity label (`shell::integrity_label`), once a thread has read it
/// at the start: for the problem report.
pub(super) static DESKTOP_LABEL: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();

/// Re-reads whether virtual desktops keep different pictures. The 100 ms desktop poll (and the
/// foreground signal) only run while they do: a switch cannot change the wallpaper otherwise.
fn sync_desktops_differ(control: HWND, differ: &Cell<bool>) {
    let now = wallpaper::desktops_differ();
    // Starts false with no poll running.
    if differ.replace(now) != now {
        tracing::debug!(desktops_differ = now, "virtual desktop wallpapers");
        wallpaper::desktops_polled(now);
        if now {
            window::set_coalescable_timer(control, TIMER_DESKTOP_ID, 100, 25);
        } else {
            window::kill_timer(control, TIMER_DESKTOP_ID);
        }
    }
}

/// The settings and the fences a run starts with, two lines for the head of the log (which a
/// report always carries): a previous run's report may come from other settings than today's.
fn log_start_state(state: &AppState) {
    let s = &state.config.settings;
    tracing::info!(
        hide_icons = s.hide_real_icons,
        keep_icons_hidden = s.keep_icons_hidden,
        quick_hide = s.quick_hide.enabled,
        peek = s.peek.enabled,
        hover_peek = s.roll_up.hover_peek,
        snapping = s.snapping.enabled,
        offer_new_fence = s.offer_new_fence,
        desktop_menu_new_fence = s.desktop_menu_new_fence,
        keep_in_desktop_peek = s.keep_in_desktop_peek,
        per_desktop_fences = s.per_desktop_fences,
        feature_tips = s.feature_tips,
        undo_notices = s.undo_notices,
        liquid_glass = s.theme_style == pecofence_core::ThemeStyle::LiquidGlass,
        custom_theme = s.custom_theme.is_some(),
        icon_size = s.icon_size,
        autostart = s.autostart,
        // 自动隐藏滚动条: off, a fence's scroll bar always shows; on, it goes 2 s after the
        // pointer left (feedback #286: 「滚动条在鼠标离开栅栏后不能自动隐藏」, the report did not
        // say which).
        hide_scrollbar = s.roll_up.hide_inactive_scrollbar,
        // The Desktop folder seen at the last run is kept once one run saved it; it does not
        // say that the desktop moved.
        desktop_path_saved = s.desktop_path.is_some(),
        rules = state.config.rules.list.len(),
        rules_follow = state.config.rules.keep_updated,
        "settings at start"
    );
    // Two facts of this PC that reports turned on and the reporter had to be asked for.
    let what = sysparams::wheel_goes_to();
    tracing::info!(
        what,
        "Windows sends the wheel to (what): to the window with the keyboard, a fence scrolls only after a click on it"
    );
    std::thread::spawn(|| {
        let Some(dir) = shell::user_desktop() else {
            return;
        };
        let what = shell::integrity_label(&dir);
        let _ = DESKTOP_LABEL.set(what);
        tracing::info!(
            what,
            place = shell::path_place(&dir),
            "desktop folder: its integrity label (what); labelled low, Windows takes its files for files from the internet and asks or refuses at every open"
        );
    });
    let fences = state.fences();
    let count =
        |test: &dyn Fn(&pecofence_core::Fence) -> bool| fences.iter().filter(|f| test(f)).count();
    tracing::info!(
        fences = fences.len(),
        tabs = count(&|f| f.tab_host.is_some()),
        portals = count(&|f| f.kind == pecofence_core::FenceKind::FolderPortal),
        rolled = count(&|f| f.rolled_up),
        locked = count(&|f| f.locked),
        desktop_layout = count(&|f| f.desktop_layout),
        on_some_desktops = count(&|f| !f.virtual_desktops.is_empty()),
        items = state.config.items.len(),
        layouts = state.config.layouts.len(),
        layout = state.layout,
        "workspace at start"
    );
}

/// What the last display change did, for feedback reports.
#[derive(Clone, Copy, Default)]
pub(super) struct DisplayChangeSummary {
    pub(super) monitors: usize,
    pub(super) layout: usize,
    /// Fences placed again, and how many of those ended up somewhere else.
    pub(super) placed: usize,
    pub(super) moved: usize,
}

/// Timings counted between two `activity` lines; only the worst go to the log one by one.
#[derive(Default)]
pub(super) struct Activity {
    pub(super) animation_runs: u32,
    /// Runs with a gap of two 60 Hz frames or a frame longer than a 60 Hz period.
    pub(super) stuttered_runs: u32,
    pub(super) max_gap_ms: f64,
    /// Commands that held the UI thread longer than a compositor frame (8 ms).
    pub(super) slow_commands: u32,
    /// Drops into fences and drags out of them.
    pub(super) drops: u32,
    pub(super) drags_out: u32,
    /// Desktop folder watchers started again (their folder came back, or they exited).
    pub(super) watchers_restarted: u32,
    /// Listings of folders on a share made away from the UI thread (`read_share_portal`).
    pub(super) share_reads: u32,
    pub(super) worst_command_ms: f64,
    pub(super) worst_command: String,
}

/// The variant name of a command (its `Debug` form up to the first `{`, `(` or space).
fn command_name(cmd: &Command) -> String {
    let s = format!("{cmd:?}");
    s.split(['{', '(', ' ']).next().unwrap_or("").to_string()
}

/// Commands the usage statistics leave out. Every other command is recorded under its name.
fn not_recorded(cmd: &Command) -> bool {
    matches!(
        cmd,
        // The program queues these for itself: after an animation or a layout pass, on a
        // timer, for a window that opened, closed, was pressed or came under the pointer,
        // with a worker's answer.
        Command::FenceBoundsChanged { .. }
            | Command::GlideEnded(_)
            | Command::DesktopCellsPlaced { .. }
            | Command::DesktopIconsAtRest
            | Command::NewDesktopIconsAt { .. }
            | Command::MenuStarted(_)
            | Command::BeginFenceRename(_)
            | Command::EndItemRename { .. }
            | Command::RenameItemEnter { .. }
            | Command::ItemRenameCancelled { .. }
            | Command::FocusFence(_)
            | Command::RaiseFence(_)
            | Command::RaiseForHover(_)
            | Command::ResumeHoverFront(_)
            | Command::EndHoverRaise(_)
            | Command::EndHoverFront(_)
            | Command::DockEdgeRested(_)
            | Command::DockedShown
            | Command::RolledFrontChanged
            | Command::ZoomEnded(_)
            | Command::DropRoomResized(_)
            | Command::FirstRowsDrawn(..)
            | Command::PortalPointerIn(_)
            | Command::PointerLeftFence(_)
            | Command::LaunchItems { .. }
            | Command::EndItemSelection { .. }
            | Command::EndNoteEdit
            | Command::EndPluginBox
            | Command::PluginBoxMenu { .. }
            | Command::ItemMenuPressed { .. }
            | Command::CardKeysBack
            | Command::ClearFenceSelection
            | Command::PeekDragStarted
            | Command::DragOverDesktop { .. }
            | Command::PeekDragEnded { .. }
            | Command::PeekDropElsewhere
            | Command::PeekKeysToFence
            | Command::PeekKeyboardLeft
            | Command::PeekSearchFaded
            | Command::NoteCaretBlink { .. }
            | Command::SmartResults { .. }
            | Command::EverythingResults { .. }
            | Command::DeviceLost
            | Command::RedrawAll
            | Command::WindowGone(_)
            | Command::BrowserStep
            | Command::NamesListed
            | Command::FadeOutDone(_)
            | Command::ToolShownChanged
            | Command::SettingsActivated
            | Command::RolledWidthStale(_)
            | Command::FenceInkChanged { .. }
            | Command::ScriptPicturesReady { .. }
            // A web plugin's page asks for these, not the user: every `pf.*` call, its
            // notifications, its own start, reload and failure.
            | Command::StartWebFence(_)
            | Command::WebCall { .. }
            | Command::WebNotification { .. }
            | Command::WebPageReload { .. }
            | Command::WebPageFailed { .. }
            | Command::HostBrowserGone(_)
            // One for every row of a plugin fence the pointer goes onto or off.
            | Command::PluginHover { .. }
            // Queued by the fence's own drawing when its width changed under an open text box.
            | Command::PluginLineMoved { .. }
            // A press on a plugin's row that a new view took away: nothing was done.
            | Command::ScriptPressCancelled { .. }
            // One for every key typed into a plugin's text box.
            | Command::PluginLineTyped { .. }
            // A row of a plugin's view dragged to another place: the plugin's own matter.
            | Command::PluginReorder { .. }
            | Command::PluginPointer { .. }
            | Command::PluginKey { .. }
            | Command::PluginContextMenu { .. }
            // One for every frame while the 「新建栅栏」 button fades away by itself.
            | Command::MarqueeOffer(crate::marquee_offer::OfferEvent::Fading(_))
            // Many during one drag or one turn of the wheel.
            | Command::MergeHint { .. }
            | Command::DesktopMarquee(_)
            | Command::PeekSearchScroll(_)
            | Command::PluginWheel { .. }
            // One for every typed character or move of the caret in a note.
            | Command::PeekSearchType(_)
            | Command::TypeFenceFilter(..)
            | Command::FilterKeyToFence(..)
            | Command::AcceptFenceFilter(_)
            | Command::WatchTypedFilter
            | Command::PeekSearchChanged
            | Command::FenceFilterText { .. }
            | Command::EditorMessage(_)
            | Command::NoteEditState { .. }
            | Command::NoteCaret { .. }
            | Command::NoteCaretLine { .. }
            // Recorded where they are handled: `settings.page`, `settings.set`,
            // `settings.fence`, `exit`, `notice` (with its card).
            | Command::SettingsMessage(_)
            | Command::Quit(_)
            | Command::Notice(..)
    )
}

/// The App as the control window's procedure takes it: busy while a menu or dialog holds it,
/// and also while the anchor's own handlers (its sentinel's timer and raw input, the foreground
/// hook, a fence's TaskbarCreated) hold the anchor without it. Those wait on Explorer with the
/// anchor held, and a message another program sends meanwhile (WM_QUERYENDSESSION,
/// WM_SETTINGCHANGE, a tray click) comes in; App code takes the anchor without `try`, so the
/// message waits as it does during a menu (GitHub #166: a borrow held across a call that lets
/// sent messages in).
struct ControlApp {
    app: Rc<RefCell<Option<App>>>,
    anchor: Rc<std::cell::OnceCell<AnchorCell>>,
}

impl ControlApp {
    fn try_borrow_mut(&self) -> std::result::Result<std::cell::RefMut<'_, Option<App>>, ()> {
        let app = self.app.try_borrow_mut().map_err(drop)?;
        if self.anchor_busy() {
            return Err(());
        }
        Ok(app)
    }

    fn try_borrow(&self) -> std::result::Result<std::cell::Ref<'_, Option<App>>, ()> {
        let app = self.app.try_borrow().map_err(drop)?;
        if self.anchor_busy() {
            return Err(());
        }
        Ok(app)
    }

    fn anchor_busy(&self) -> bool {
        let busy = self
            .anchor
            .get()
            .is_some_and(|a| a.try_borrow_mut().is_err());
        if busy {
            tracing::info!("control message deferred: the anchor is busy without the App");
        }
        busy
    }
}

impl App {
    /// Creates everything and returns the shared cell the control window drives.
    pub fn create(args: Args) -> Result<AppCell> {
        let cell: AppCell = Rc::new(RefCell::new(None));
        let started = Instant::now();

        // Elevation decides which windows the fences may be placed under; the delay after
        // Explorer shows how long a launch at sign-in waited.
        let after_explorer_s = seconds_after_explorer();
        let install = feedback::install_kind(args.portable);
        let [
            restart_wait_ms,
            restart_ask_ms,
            restart_make_ms,
            restart_line_ms,
        ] = restart_ms(args.restart_times.as_deref());
        tracing::info!(
            version = env!("CARGO_PKG_VERSION"),
            install = install.as_str(),
            packaged = process::is_packaged(),
            elevated = ?process::is_elevated(process::current_pid()),
            explorer_elevated = explorer_elevated(),
            after_explorer_s = ?after_explorer_s,
            remote_desktop = sysparams::remote_session(),
            restarted_after_crash = %args.restarted_after_crash.as_deref().unwrap_or("None"),
            ?restart_wait_ms,
            ?restart_ask_ms,
            ?restart_make_ms,
            ?restart_line_ms,
            "process started"
        );
        let stack = Rc::new(RenderStack::new()?);
        let gpu = stack.adapter_info();
        tracing::info!(
            queue = stack.queue_path,
            warp = stack.is_warp,
            gpu_vendor = gpu.as_ref().map(|g| format!("{:#06x}", g.vendor)),
            gpu_device = gpu.as_ref().map(|g| format!("{:#06x}", g.device)),
            driver = gpu.as_ref().map(|g| g.driver.clone()),
            "composition stack ready"
        );

        let areas = work_areas();
        fences::log_monitors(&areas);
        // The Store edition shares %APPDATA%\PecoFence with the setup edition: its own folder
        // of before is brought over first (`shared_folder.rs`).
        let store_asks = (process::is_packaged() && !args.portable)
            .then(shared_folder::share_folder)
            .flatten();
        let (store_asks, store_first) = store_asks.unzip();
        let state = AppState::load(areas, args.portable);
        // Which file the settings came from: config.json, its .bak, a daily backup, or none
        // (a new configuration, after a first start or with every file unusable).
        let source = match &state.recovered_from {
            Some(from) if from.extension().is_some_and(|e| e == "bak") => "config.bak",
            Some(_) => "daily backup",
            None if state.folder_from == FolderFrom::None => "new: no folder",
            None if state.locked_config.is_some() => "new: files locked",
            None if state.first_run && !state.load_failures.is_empty() => "new: files unusable",
            None if state.first_run => "new",
            None => "config.json",
        };
        // A portable copy: by the flag, or by the marker file beside the program.
        let portable_by = match crate::state::portable_marker() {
            _ if std::env::args().any(|a| a == "--portable") => "flag",
            Some(marker) => marker,
            None => "-",
        };
        tracing::info!(
            path = %state.config_path().display(),
            storage = state.storage_kind(),
            folder_from = state.folder_from.as_str(),
            portable_by,
            source,
            schema = state.config.schema_version,
            first_run = state.first_run,
            fences = state.fences().len(),
            "config loaded"
        );
        for (what, path, error) in &state.load_failures {
            let what = *what;
            tracing::warn!(what, path = %path.display(), place = shell::path_place(path), error = %error, "config file unusable");
        }
        if let Some(p) = &state.recovered_from {
            tracing::warn!(from = %p.display(), "config recovered from backup");
        }
        if let Some(p) = &state.unreadable_moved_to {
            tracing::warn!(to = %p.display(), "config.json unreadable; kept aside");
        }
        if let Some(p) = &state.locked_config
            && state.folder_from != FolderFrom::None
        {
            tracing::warn!(
                path = %p.display(),
                "config file locked by another program; saves held until it can be read"
            );
        }
        log_start_state(&state);

        let theme_mode = pick_theme_mode(state.config.settings.theme, &args);
        apply_menu_colors(state.config.settings.menu_color, theme_mode, "start");
        apply_menu_style(state.config.settings.menu_style);
        let accent = systheme::accent_palette();
        let loaded = load_custom_theme(&state);
        let custom_theme_error = loaded.as_ref().err().cloned();
        let custom_theme = loaded.ok().flatten();
        let theme = theme_for(
            theme_mode,
            state.config.settings.theme_style,
            custom_theme.as_ref(),
            accent.as_ref(),
            state.config.settings.fence_corners,
        );
        // Decoded on a worker while the rest of startup runs; in place before the first fence.
        let start_wake = sync::StartWake::default();
        let startup_backdrops = StartupBackdrops::start(
            &theme,
            args.wallpaper_override.as_deref(),
            start_wake.clone(),
        );
        // The desktop is listed, and the targets of its new shortcuts are read, on a thread
        // as well: the sync takes them when the start gets there.
        let start_read = sync::StartRead::begin(&state, start_wake.clone());

        let queue = CommandQueue::new();
        // Whether a virtual-desktop switch can change the picture (see `sync_desktops_differ`).
        let desktops_differ = Rc::new(Cell::new(false));
        // The desktop anchor once it exists: WM_QUERYENDSESSION shows the real icons again
        // through it while a menu or dialog holds the App.
        let session_anchor: Rc<std::cell::OnceCell<AnchorCell>> = Rc::default();

        // Control window: timers, tray callbacks, command pump.
        let control_class = WindowClass::register("PecoFence.Control", ClassOptions::default())?;
        let control_handler: MessageHandler = {
            let cell = ControlApp {
                app: cell.clone(),
                anchor: session_anchor.clone(),
            };
            let taskbar_created = desktop::taskbar_created_message();
            // Folder-watcher debounce state (see WM_APP_FS_CHANGED / TIMER_FS).
            let fs_armed = Cell::new(false);
            let fs_flushed: Cell<Option<Instant>> = Cell::new(None);
            // How many batches in a row began within FS_STORM_MS of the one before.
            let fs_run: Cell<u32> = Cell::new(0);
            // How long the last batch took to take up (`FS_STORM_TIMES`).
            let fs_took: Cell<Duration> = Cell::new(Duration::ZERO);
            // The batch that is armed is the early one of our own file operation (`FS_OWN_MS`),
            // and when the last such batch was taken: one per run of changes.
            let fs_own = Cell::new(false);
            let fs_own_at: Cell<Option<Instant>> = Cell::new(None);
            // The pending batch must sync the desktop even if its events all lie in portal
            // folders: a shell notice or a menu asked for it.
            let fs_desktop = Cell::new(false);
            // TIMER_ICONS is armed for a batch of results (see WM_APP_ICON_READY).
            let icons_armed = Cell::new(false);
            let peek_focus_pending: Cell<Option<usize>> = Cell::new(None);
            // A display change is waiting out DISPLAY_SETTLE_MS on TIMER_WORKAREA.
            let display_settling = Cell::new(false);
            // WM_DISPLAYCHANGE and SPI_SETWORKAREA broadcasts since the last layout pass.
            let display_signals = Cell::new((0u32, 0u32));
            // This lives outside App so nested/modal loops cannot lose a wallpaper signal.
            let wallpaper_schedule = Rc::new(Cell::new(RefreshSchedule::default()));
            let last_desktop_id = Cell::new(wallpaper::desktop_id_kept());
            let desktops_differ = desktops_differ.clone();
            let session_anchor = session_anchor.clone();
            // Waits for the saver thread when a menu or dialog holds the App at the end of
            // the session (WM_QUERYENDSESSION).
            let save_waiter = state.save_waiter();
            let queue = queue.clone();
            // Asks which virtual desktop a foreground window is on (see WM_APP_WALLPAPER);
            // started the first time desktops keep different pictures.
            let foreground_desktops: RefCell<Option<std::sync::mpsc::Sender<Option<isize>>>> =
                RefCell::new(None);
            let notify_wallpaper = {
                let wallpaper_schedule = wallpaper_schedule.clone();
                move |hwnd| {
                    let mut schedule = wallpaper_schedule.get();
                    if let Some(delay) = schedule.notify(Instant::now()) {
                        window::set_timer(hwnd, TIMER_WALLPAPER, delay);
                    }
                    wallpaper_schedule.set(schedule);
                    window::set_timer(hwnd, TIMER_WALLPAPER_PREWARM, WALLPAPER_PREWARM_DELAY_MS);
                }
            };
            Box::new(
                move |hwnd: HWND, message: u32, wparam: usize, lparam: isize| -> Option<isize> {
                    // A start that still waits for its reads keeps a hotkey and a click on
                    // the tray icon until its fence windows are made (`App::start_keeps`).
                    if matches!(message, msg::WM_HOTKEY | WM_APP_TRAY)
                        && let Ok(mut guard) = cell.try_borrow_mut()
                        && let Some(app) = guard.as_mut()
                        && app.start_keeps(message, wparam, lparam)
                    {
                        return Some(0);
                    }
                    match message {
                        WM_APP_COMMAND => {
                            if let Ok(mut guard) = cell.try_borrow_mut() {
                                let (paste, popup) = guard.as_mut().map_or((None, None), |app| {
                                    app.process_commands();
                                    (app.take_shell_paste(), app.take_plugin_popup())
                                });
                                drop(guard);
                                // A plugin's drop-down runs with the App free as well: the
                                // plugin's new views are shown while its menu is open.
                                if let Some(mut job) = popup {
                                    let chosen = job.run();
                                    match cell.try_borrow_mut() {
                                        Ok(mut guard) => {
                                            if let Some(app) = guard.as_mut() {
                                                app.finish_plugin_popup(job, chosen);
                                            }
                                        }
                                        Err(_) => tracing::warn!(
                                            ?chosen,
                                            "a plugin's drop-down closed while the App is busy: its choice is lost"
                                        ),
                                    }
                                }
                                // The shell's paste runs with the App free: its progress and
                                // name-conflict dialogs are a modal loop, in which hotkeys,
                                // timers and the fences' messages need the App.
                                if let Some(job) = paste {
                                    let effect = items::run_shell_paste(&job);
                                    match cell.try_borrow_mut() {
                                        Ok(mut guard) => {
                                            if let Some(app) = guard.as_mut() {
                                                app.finish_shell_paste(job, effect);
                                            }
                                        }
                                        Err(_) => tracing::warn!(
                                            ?effect,
                                            "paste through the shell done while the App is busy: not filed"
                                        ),
                                    }
                                }
                            } else {
                                // The App is borrowed (modal loop inside a handler: menu, file
                                // dialog): retry shortly. A re-post would spin the CPU for as
                                // long as the modal loop runs.
                                window::set_timer(hwnd, TIMER_CMD_RETRY, 50);
                            }
                            Some(0)
                        }
                        // The dimmer went to another place among the windows: the fences go
                        // back above it (no change of the keyboard).
                        WM_APP_PEEK_FOCUSED if lparam == 3 => {
                            crate::peek::mask_move_taken();
                            if let Ok(mut guard) = cell.try_borrow_mut()
                                && let Some(app) = guard.as_mut()
                            {
                                app.on_peek_mask_moved(HWND(wparam as *mut core::ffi::c_void));
                            } else {
                                // The App is busy: the focus path's retry puts them back too.
                                peek_focus_pending.set(Some(wparam));
                                window::set_timer(hwnd, TIMER_PEEK_FOCUS_RETRY, 50);
                            }
                            Some(0)
                        }
                        WM_APP_PEEK_FOCUSED => {
                            if lparam != 0 {
                                crate::peek::taking_done(lparam == 2);
                            }
                            peek_focus_pending.set(Some(wparam));
                            if let Ok(mut guard) = cell.try_borrow_mut()
                                && let Some(app) = guard.as_mut()
                            {
                                app.on_peek_focused(HWND(wparam as *mut core::ffi::c_void));
                                peek_focus_pending.set(None);
                            } else {
                                window::set_timer(hwnd, TIMER_PEEK_FOCUS_RETRY, 50);
                            }
                            Some(0)
                        }
                        WM_APP_FS_CHANGED | WM_APP_SHELL_CHANGED => {
                            if message == WM_APP_SHELL_CHANGED {
                                // The shell's own notice (Recycle Bin filled or emptied, a
                                // desktop namespace item toggled): release its payload and
                                // treat it like a folder change.
                                let event = ShellChangeWatch::release(wparam, lparam);
                                if pecofence_platform::shell_notify::icons_changed(event) {
                                    window::set_timer(hwnd, TIMER_ICON_SOURCES, ICON_SOURCES_MS);
                                }
                                // The Recycle Bin may have changed: ask it at the next sync.
                                // Plain folder events leave the cached answer alone (asking
                                // touches every fixed drive); without this channel the sync
                                // itself asks every time.
                                shell::recycle_bin_changed();
                            }
                            if message == WM_APP_SHELL_CHANGED || wparam != 0 {
                                fs_desktop.set(true);
                            }
                            // Explorer reacts to a folder change within a frame or two; a file
                            // the shell just moved onto the desktop (drag-out from a portal)
                            // must be filed as fast. Coalesce for one short window, never
                            // postpone while events keep coming, and back off only when
                            // batches keep coming (a big copy in progress): from the third
                            // in a row. One change soon after another (a second file saved,
                            // a new file renamed at once) is no copy, and its icon waited
                            // 0.4 s longer than the first one's.
                            if !fs_armed.replace(true) {
                                let soon = fs_flushed.get().is_some_and(|t| {
                                    t.elapsed() < Duration::from_millis(FS_STORM_MS)
                                });
                                let run = if soon { fs_run.get() + 1 } else { 0 };
                                fs_run.set(run);
                                // Our own operation's first files: no wait for more of them.
                                // This batch is one more, ahead of the usual ones, which
                                // gather a paste of many files as before.
                                let own = !soon
                                    && fs_own_at.get().is_none_or(|t| {
                                        t.elapsed() > Duration::from_millis(FS_STORM_MS)
                                    })
                                    && cell.try_borrow().ok().is_some_and(|g| {
                                        g.as_ref().is_some_and(|a| a.fileops_running > 0)
                                    });
                                fs_own.set(own);
                                let delay = if own {
                                    FS_OWN_MS
                                } else if run >= 2 {
                                    let by_work = (fs_took.get() * FS_STORM_TIMES).as_millis();
                                    (by_work as u64).clamp(FS_STORM_MS, FS_STORM_MAX_MS)
                                } else {
                                    FS_DEBOUNCE_MS
                                };
                                tracing::debug!(
                                    run,
                                    delay,
                                    own,
                                    last_ms = fs_took.get().as_millis() as u64,
                                    "fs change batch armed"
                                );
                                window::set_timer(hwnd, TIMER_FS, delay as u32);
                            }
                            Some(0)
                        }
                        WM_APP_STARTUP_BACKDROPS => {
                            window::set_timer(hwnd, TIMER_STARTUP_BACKDROPS, 1);
                            Some(0)
                        }
                        WM_APP_STARTUP_TASK => {
                            window::set_timer(hwnd, TIMER_STARTUP_TASK, 1);
                            Some(0)
                        }
                        WM_APP_SCRIPT_DONE => {
                            window::set_timer(hwnd, TIMER_SCRIPT_DONE, 1);
                            Some(0)
                        }
                        WM_APP_NAME_BOX_SHOWN => {
                            window::set_timer(hwnd, TIMER_NAME_BOX_SHOWN, 1);
                            Some(0)
                        }
                        WM_APP_NAME_DRAWN => {
                            crate::rename::close_leaving();
                            Some(0)
                        }
                        WM_APP_AFTER_SAVE => {
                            window::set_timer(hwnd, TIMER_AFTER_SAVE, 1);
                            Some(0)
                        }
                        WM_APP_SAVE_WRITTEN => {
                            window::set_timer(hwnd, TIMER_SAVE_WRITTEN, 1);
                            Some(0)
                        }
                        WM_APP_ICONS_SELECTED => {
                            // While a menu or dialog holds the App the answer is dropped: the
                            // rectangle it was for brings no buttons.
                            if let Ok(mut guard) = cell.try_borrow_mut()
                                && let Some(app) = guard.as_mut()
                            {
                                app.on_desktop_icons_selected(wparam, lparam);
                            }
                            Some(0)
                        }
                        // The device of an idle rebuild is made: the next idle point
                        // puts it in (`App::hand_back_gpu_memory`).
                        WM_APP_DEVICE_AHEAD => {
                            arm_idle_trim(hwnd, 1);
                            Some(0)
                        }
                        WM_APP_SAVE_FAILED => {
                            // While a menu or dialog holds the App, the next save takes
                            // the failure.
                            if let Ok(mut guard) = cell.try_borrow_mut()
                                && let Some(app) = guard.as_mut()
                            {
                                app.notice_save_failure();
                            }
                            Some(0)
                        }
                        WM_APP_EVERYTHING_SETUP => {
                            window::set_timer(hwnd, TIMER_EVERYTHING_SETUP, 1);
                            Some(0)
                        }
                        WM_APP_DIALOG_OFFER => {
                            window::set_timer(hwnd, TIMER_DIALOG_OFFER, 1);
                            Some(0)
                        }
                        WM_APP_SMART_READ => {
                            window::set_timer(hwnd, TIMER_SMART_READ, 1);
                            Some(0)
                        }
                        WM_APP_SMART_FS => {
                            window::set_timer(hwnd, TIMER_SMART_FS, 1);
                            Some(0)
                        }
                        lnk_targets::WM_APP_LNK_TARGETS => {
                            window::set_timer(hwnd, lnk_targets::TIMER_LNK_TARGETS, 1);
                            Some(0)
                        }
                        WM_APP_NAMES_LISTED => {
                            queue.push(Command::NamesListed);
                            Some(0)
                        }
                        // Everything's answer to a smart fence's search.
                        pecofence_platform::everything::WM_COPYDATA_MSG => {
                            if let Some((kind, bytes)) =
                                pecofence_platform::everything::copydata(lparam)
                            {
                                queue.push(Command::SmartResults { kind, bytes });
                            }
                            Some(1)
                        }
                        desktop_import::WM_APP_WINDOWS_PLACES => {
                            window::set_timer(hwnd, desktop_import::TIMER_WINDOWS_PLACES, 1);
                            Some(0)
                        }
                        WM_APP_WALLPAPER_READ => {
                            window::set_timer(hwnd, TIMER_WALLPAPER_READ, 1);
                            Some(0)
                        }
                        WM_APP_THEMES_CHANGED => {
                            window::set_timer(hwnd, TIMER_THEMES, THEMES_SETTLE_MS);
                            Some(0)
                        }
                        WM_APP_PREWARM_DONE => {
                            window::set_timer(hwnd, TIMER_PREWARM_FINISH, 1);
                            Some(0)
                        }
                        // A thread of the shell helper has something for this one. While an
                        // icon menu holds the App it is that menu's rows.
                        WM_APP_SHELL_HOST => {
                            if let Ok(mut guard) = cell.try_borrow_mut()
                                && let Some(app) = guard.as_mut()
                            {
                                app.on_shell_events();
                            } else {
                                menus::live_menu_changes();
                            }
                            Some(0)
                        }
                        WM_APP_LIVE_WALLPAPER => {
                            if wparam == 0 {
                                window::set_timer(hwnd, TIMER_LIVE_CAPTURED, 1);
                            } else if wparam == 2 {
                                window::set_timer(hwnd, TIMER_LIVE_FRAME, 1);
                            } else if let Ok(mut guard) = cell.try_borrow_mut()
                                && let Some(app) = guard.as_mut()
                            {
                                app.capture_live_wallpapers(live_wallpaper::LIVE_FRONT_REFRESH);
                            }
                            Some(0)
                        }
                        WM_APP_ICON_READY => {
                            // One timer per batch: SetTimer restarts a running timer, so arming
                            // it for every result would hold the drain back for as long as the
                            // workers keep finishing icons less than 40 ms apart.
                            if !icons_armed.replace(true) {
                                window::set_timer(hwnd, TIMER_ICONS, 40);
                            }
                            Some(0)
                        }
                        msg::WM_HOTKEY if wparam as i32 == HOTKEY_PEEK => {
                            if let Ok(mut guard) = cell.try_borrow_mut()
                                && let Some(app) = guard.as_mut()
                            {
                                pecofence_core::usage::event_with("hotkey", "peek");
                                app.toggle_peek_by_key();
                            } else {
                                menu_frames::hotkey_in_menu(wparam, lparam);
                            }
                            Some(0)
                        }
                        // Peek's 「双击 Ctrl」 (raw keyboard input, only listened to).
                        msg::WM_INPUT => {
                            if crate::double_ctrl::on_input(lparam) {
                                if let Ok(mut guard) = cell.try_borrow_mut()
                                    && let Some(app) = guard.as_mut()
                                {
                                    pecofence_core::usage::event_with("hotkey", "double_ctrl");
                                    // During a start that waits for its reads: kept as a hotkey.
                                    let kept =
                                        (msg::WM_HOTKEY, HOTKEY_DOUBLE_CTRL_KEPT as usize, 0);
                                    if !app.start_keeps(kept.0, kept.1, kept.2) {
                                        app.search_by_double_ctrl();
                                    }
                                } else {
                                    // A menu or a dialog of PecoFence's own runs its loop.
                                    crate::double_ctrl::refused(
                                        "PecoFence is inside a menu or a dialog of its own",
                                        0,
                                    );
                                }
                            }
                            None
                        }
                        msg::WM_HOTKEY if wparam as i32 == HOTKEY_DOUBLE_CTRL_KEPT => {
                            if let Ok(mut guard) = cell.try_borrow_mut()
                                && let Some(app) = guard.as_mut()
                            {
                                app.search_by_double_ctrl();
                            }
                            Some(0)
                        }
                        msg::WM_HOTKEY if wparam as i32 == crate::dialog_jump::HOTKEY_ID => {
                            pecofence_core::usage::event_with("hotkey", "dialog_jump");
                            crate::dialog_jump::on_hotkey();
                            Some(0)
                        }
                        msg::WM_HOTKEY if wparam as i32 == HOTKEY_DESKTOP_PASTE => {
                            // Decided by the window in front now; a busy App (a modal loop in
                            // one of its handlers) cannot decide, and the key goes on.
                            let taken = match cell.try_borrow_mut() {
                                Ok(mut guard) => {
                                    guard.as_mut().is_some_and(|app| app.on_desktop_paste_key())
                                }
                                Err(_) => false,
                            };
                            if !taken {
                                items::pass_on_desktop_paste(
                                    hwnd,
                                    "not the desktop in front, or the App busy",
                                );
                            }
                            Some(0)
                        }
                        msg::WM_HOTKEY if media_keys::ID_RANGE.contains(&(wparam as i32)) => {
                            if let Ok(mut guard) = cell.try_borrow_mut()
                                && let Some(app) = guard.as_mut()
                            {
                                app.media_key_pressed(wparam as i32);
                            } else {
                                menu_frames::hotkey_in_menu(wparam, lparam);
                            }
                            Some(0)
                        }
                        msg::WM_HOTKEY if wparam as i32 >= launch::HOTKEY_PLUGIN_FIRST => {
                            if let Ok(mut guard) = cell.try_borrow_mut()
                                && let Some(app) = guard.as_mut()
                            {
                                pecofence_core::usage::event_with("hotkey", "plugin");
                                app.plugin_key_pressed(wparam as i32);
                            } else {
                                menu_frames::hotkey_in_menu(wparam, lparam);
                            }
                            Some(0)
                        }
                        msg::WM_HOTKEY if wparam as i32 == HOTKEY_WINDOWS_DESKTOP => {
                            if let Ok(mut guard) = cell.try_borrow_mut()
                                && let Some(app) = guard.as_mut()
                            {
                                pecofence_core::usage::event_with("hotkey", "windows_desktop");
                                app.set_windows_desktop(!app.windows_desktop, "hotkey");
                            } else {
                                menu_frames::hotkey_in_menu(wparam, lparam);
                            }
                            Some(0)
                        }
                        WM_APP_TRAY => {
                            let ev = tray::decode_tray_message(wparam, lparam);
                            // Every message but the pointer's moves: a click that opened
                            // nothing either never reached the icon (the release test of 0.5.5
                            // clicked beside it, and the log could not say so) or came while
                            // the App was busy.
                            if ev.event != msg::WM_MOUSEMOVE {
                                tracing::debug!(
                                    event = ev.event,
                                    x = ev.x,
                                    y = ev.y,
                                    "tray icon message"
                                );
                            }
                            // Right click (or Shift+F10) = menu; left click (or Enter) =
                            // settings, at once: no double-click action to wait for.
                            if ev.event == tray::TRAY_EVENT_ADD_FAILED {
                                // From the tray thread: the taskbar is not there yet (logon).
                                // wParam: 2 s, or 250 ms for the add after TaskbarCreated.
                                let retry_ms = wparam as u32;
                                tracing::warn!(retry_ms, "tray icon not added yet; retrying");
                                window::set_timer(hwnd, TIMER_TRAY_RETRY, retry_ms);
                            } else if ev.event == tray::TRAY_EVENT_CONTEXTMENU {
                                if let Ok(mut guard) = cell.try_borrow_mut()
                                    && let Some(app) = guard.as_mut()
                                {
                                    pecofence_core::usage::event_with("tray", "menu");
                                    app.show_tray_menu(ev.x, ev.y);
                                }
                            } else if (ev.event == tray::TRAY_EVENT_SELECT
                                || ev.event == tray::TRAY_EVENT_KEYSELECT)
                                && let Ok(mut guard) = cell.try_borrow_mut()
                                && let Some(app) = guard.as_mut()
                            {
                                pecofence_core::usage::event_with("tray", "click");
                                app.open_settings();
                            } else if ev.event == tray::TRAY_EVENT_BALLOONUSERCLICK
                                && let Ok(mut guard) = cell.try_borrow_mut()
                                && let Some(app) = guard.as_mut()
                            {
                                app.on_balloon_click();
                                app.tray_balloon_gone();
                            } else if (ev.event == tray::TRAY_EVENT_BALLOONTIMEOUT
                                || ev.event == tray::TRAY_EVENT_BALLOONHIDE)
                                && let Ok(mut guard) = cell.try_borrow_mut()
                                && let Some(app) = guard.as_mut()
                            {
                                app.on_balloon_gone();
                                app.tray_balloon_gone();
                            }
                            Some(0)
                        }
                        msg::WM_TIMER => {
                            match wparam {
                                TIMER_SAVE => {
                                    if let Ok(mut guard) = cell.try_borrow_mut()
                                        && let Some(app) = guard.as_mut()
                                    {
                                        window::kill_timer(hwnd, TIMER_SAVE);
                                        app.notice_save_failure();
                                        app.state.save_if_dirty();
                                    } else {
                                        // Busy (modal loop): retry shortly instead of dropping.
                                        window::set_timer(hwnd, TIMER_SAVE, 500);
                                    }
                                }
                                TIMER_FS => {
                                    if let Ok(mut guard) = cell.try_borrow_mut()
                                        && let Some(app) = guard.as_mut()
                                    {
                                        window::kill_timer(hwnd, TIMER_FS);
                                        fs_armed.set(false);
                                        let started = Instant::now();
                                        app.on_fs_batch(fs_desktop.take());
                                        fs_took.set(started.elapsed());
                                        if fs_own.take() {
                                            fs_own_at.set(Some(Instant::now()));
                                        } else {
                                            fs_flushed.set(Some(Instant::now()));
                                        }
                                    } else {
                                        // Busy (modal loop): retry shortly; stays armed.
                                        window::set_timer(hwnd, TIMER_FS, FS_STORM_MS as u32);
                                    }
                                }
                                TIMER_GPU_TRIM => {
                                    if GPU_TRIM.with(|t| t.due(hwnd)) {
                                        if let Ok(mut guard) = cell.try_borrow_mut()
                                            && let Some(app) = guard.as_mut()
                                        {
                                            let quiet_ms = GPU_TRIM.with(|t| t.stop(hwnd));
                                            tracing::debug!(quiet_ms, "GPU trim timer due");
                                            app.trim_gpu_if_idle();
                                        } else {
                                            GPU_TRIM.with(|t| t.again(hwnd));
                                        }
                                    } else {
                                        tracing::debug!(
                                            "GPU trim timer: pushed back since it was set; it waits for the rest"
                                        );
                                    }
                                }
                                TIMER_START_ICONS => {
                                    if let Ok(mut guard) = cell.try_borrow_mut()
                                        && let Some(app) = guard.as_mut()
                                    {
                                        window::kill_timer(hwnd, TIMER_START_ICONS);
                                        app.hide_icons_after_start();
                                    }
                                }
                                TIMER_UNDO_DELETE_CHECK => {
                                    if let Ok(mut guard) = cell.try_borrow_mut()
                                        && let Some(app) = guard.as_mut()
                                    {
                                        window::kill_timer(hwnd, TIMER_UNDO_DELETE_CHECK);
                                        app.check_undone_delete();
                                    }
                                }
                                TIMER_NAME_EDIT => {
                                    if let Ok(mut guard) = cell.try_borrow_mut()
                                        && let Some(app) = guard.as_mut()
                                    {
                                        window::kill_timer(hwnd, TIMER_NAME_EDIT);
                                        app.end_lost_name_edit();
                                    }
                                }
                                TIMER_QUIT_FADE => {
                                    if let Ok(mut guard) = cell.try_borrow_mut()
                                        && let Some(app) = guard.as_mut()
                                    {
                                        window::kill_timer(hwnd, TIMER_QUIT_FADE);
                                        app.fade_out_and_quit("after the hold");
                                    }
                                }
                                TIMER_WINDOWS_DESKTOP_FADE => {
                                    if let Ok(mut guard) = cell.try_borrow_mut()
                                        && let Some(app) = guard.as_mut()
                                    {
                                        window::kill_timer(hwnd, TIMER_WINDOWS_DESKTOP_FADE);
                                        app.hide_fences_for_windows_desktop();
                                    }
                                }
                                TIMER_ICONS_ANSWER => {
                                    if let Ok(mut guard) = cell.try_borrow_mut()
                                        && let Some(app) = guard.as_mut()
                                    {
                                        app.icons_answer_tick(false);
                                    }
                                }
                                TIMER_START_READS => {
                                    if let Ok(mut guard) = cell.try_borrow_mut()
                                        && let Some(app) = guard.as_mut()
                                    {
                                        app.start_reads_tick();
                                    }
                                }
                                TIMER_IDLE_TRIM => {
                                    if IDLE_TRIM.with(|t| t.due(hwnd)) {
                                        if let Ok(mut guard) = cell.try_borrow_mut()
                                            && let Some(app) = guard.as_mut()
                                        {
                                            let quiet_ms = IDLE_TRIM.with(|t| t.stop(hwnd));
                                            tracing::debug!(quiet_ms, "idle trim timer due");
                                            app.trim_if_idle();
                                        } else {
                                            IDLE_TRIM.with(|t| t.again(hwnd));
                                        }
                                    } else {
                                        tracing::debug!(
                                            "idle trim timer: pushed back since it was set; it waits for the rest"
                                        );
                                    }
                                }
                                crate::dialog_jump::RECHECK_TIMER => {
                                    crate::dialog_jump::recheck(hwnd);
                                }
                                crate::dialog_jump::POLL_TIMER => {
                                    crate::dialog_jump::poll(hwnd);
                                }
                                TIMER_WALLPAPER_PREWARM
                                | TIMER_PREWARM_FINISH
                                | TIMER_LIVE_CAPTURED
                                | TIMER_LIVE_FRAME
                                | TIMER_SHELL_WATCH_RETRY
                                | TIMER_ICON_SOURCES
                                | TIMER_STARTUP_TASK
                                | TIMER_TMP_SETTLE
                                | TIMER_THEMES
                                | TIMER_SCRIPT_DONE
                                | TIMER_NAME_BOX_SHOWN
                                | TIMER_NAME_AWAITED
                                | TIMER_AFTER_SAVE
                                | TIMER_SAVE_WRITTEN
                                | TIMER_SCRIPT_QUIET
                                | TIMER_EVERYTHING
                                | TIMER_PEEK_FRONT
                                | TIMER_HELD_RETRY
                                | TIMER_EVERYTHING_STATUS
                                | TIMER_EVERYTHING_SETUP
                                | TIMER_DIALOG_OFFER
                                | TIMER_SMART_SOON
                                | TIMER_SMART_READ
                                | TIMER_SMART_FS
                                | TIMER_SMART_WAIT
                                | lnk_targets::TIMER_LNK_TARGETS
                                | lnk_targets::TIMER_LNK_HELD
                                | updates::TIMER_UPDATE_CHECK
                                | updates::TIMER_UPDATE_CARD
                                | updates::TIMER_UPDATE_RESUME
                                | plugins::TIMER_PLUGINS_CHECK
                                | light::TIMER_PLUGIN_APPS
                                | light::TIMER_PLUGIN_POINTER
                                | live_wallpaper::TIMER_WEB_COVER
                                | rating::TIMER_RATING_WATCH
                                | TIMER_PORTAL_BACK
                                | TIMER_CONFIG_LOCKED
                                | filter::TIMER_TYPED_FILTER
                                | desktop_import::TIMER_WINDOWS_PLACES
                                | TIMER_STARTUP_BACKDROPS => {
                                    if let Ok(mut guard) = cell.try_borrow_mut()
                                        && let Some(app) = guard.as_mut()
                                    {
                                        window::kill_timer(hwnd, wparam);
                                        match wparam {
                                            TIMER_PREWARM_FINISH => app.finish_prewarm(),
                                            TIMER_LIVE_CAPTURED => app.finish_live_capture(),
                                            TIMER_LIVE_FRAME => app.tick_live_streams(),
                                            live_wallpaper::TIMER_WEB_COVER => {
                                                app.sync_web_occlusion()
                                            }
                                            TIMER_SHELL_WATCH_RETRY => app.renew_shell_watch(),
                                            TIMER_ICON_SOURCES => app.recheck_icon_sources(),
                                            TIMER_STARTUP_TASK => app.finish_store_startup(),
                                            TIMER_TMP_SETTLE => app.sync_settled_tmp(),
                                            TIMER_THEMES => app.on_themes_changed(),
                                            TIMER_SCRIPT_DONE => app.drain_scripts(),
                                            TIMER_NAME_BOX_SHOWN => app.item_name_box_shown(),
                                            TIMER_NAME_AWAITED => app.show_awaited_name(),
                                            TIMER_AFTER_SAVE => app.go_on_after_saves(false),
                                            TIMER_SAVE_WRITTEN => app.note_take_over_saved(),
                                            TIMER_SCRIPT_QUIET => app.show_long_script_runs(),
                                            TIMER_EVERYTHING => app.send_everything_query(),
                                            TIMER_PEEK_FRONT => app.peek_keyboard_left(true),
                                            TIMER_HELD_RETRY => app.retry_held(),
                                            TIMER_EVERYTHING_STATUS => {
                                                // Everything was started or installed: the
                                                // smart fences waiting for it search now
                                                // (once it has read its index).
                                                app.look_for_everything();
                                                app.push_settings_state();
                                            }
                                            TIMER_EVERYTHING_SETUP => app.on_everything_setup(
                                                everything_setup::SETUP_RESULT
                                                    .load(std::sync::atomic::Ordering::Relaxed),
                                            ),
                                            TIMER_STARTUP_BACKDROPS => {
                                                app.finish_startup_backdrops()
                                            }
                                            TIMER_DIALOG_OFFER => app.offer_dialog_jump(),
                                            TIMER_SMART_SOON => app.run_soon_smart(),
                                            TIMER_SMART_READ => app.drain_smart_reads(),
                                            TIMER_SMART_FS => app.smart_watchers_fired(),
                                            TIMER_SMART_WAIT => app.look_for_everything(),
                                            lnk_targets::TIMER_LNK_TARGETS
                                            | lnk_targets::TIMER_LNK_HELD => app.lnk_targets_read(),
                                            updates::TIMER_UPDATE_CHECK => app.auto_check_updates(),
                                            updates::TIMER_UPDATE_CARD => app.show_update_card(),
                                            plugins::TIMER_PLUGINS_CHECK => {
                                                app.daily_plugins_check()
                                            }
                                            light::TIMER_PLUGIN_APPS => app.poll_plugin_apps(),
                                            light::TIMER_PLUGIN_POINTER => {
                                                app.poll_plugin_pointer()
                                            }
                                            rating::TIMER_RATING_WATCH => app.watch_rating_card(),
                                            updates::TIMER_UPDATE_RESUME => {
                                                app.update_check_after_resume()
                                            }
                                            TIMER_PORTAL_BACK => app.check_missing_portals(),
                                            TIMER_CONFIG_LOCKED => app.retry_locked_config(),
                                            filter::TIMER_TYPED_FILTER => app.end_left_filter(),
                                            desktop_import::TIMER_WINDOWS_PLACES => {
                                                app.finish_windows_places()
                                            }
                                            _ => app.prewarm_wallpapers(),
                                        }
                                    } else {
                                        window::set_timer(hwnd, wparam, 200);
                                    }
                                }
                                TIMER_HOUSEKEEPING => {
                                    if let Ok(mut guard) = cell.try_borrow_mut()
                                        && let Some(app) = guard.as_mut()
                                    {
                                        app.housekeeping();
                                    }
                                }
                                TIMER_PLUGIN_METHODS => {
                                    if let Ok(mut guard) = cell.try_borrow_mut()
                                        && let Some(app) = guard.as_mut()
                                    {
                                        app.expire_methods();
                                    }
                                }
                                TIMER_IPC_EVENTS => {
                                    if let Ok(mut guard) = cell.try_borrow_mut()
                                        && let Some(app) = guard.as_mut()
                                    {
                                        app.ipc_events_tick();
                                    }
                                }
                                TIMER_ICONS => {
                                    if let Ok(mut guard) = cell.try_borrow_mut()
                                        && let Some(app) = guard.as_mut()
                                    {
                                        icons_armed.set(false);
                                        window::kill_timer(hwnd, TIMER_ICONS);
                                        app.on_icons_ready();
                                    } else {
                                        // WebView2 creation and native menus pump messages while
                                        // the App is borrowed. Keep the completed icon batch
                                        // pending; workers may have sent their final notification.
                                        window::set_timer(hwnd, TIMER_ICONS, 100);
                                    }
                                }
                                TIMER_WALLPAPER_READ => {
                                    if let Ok(mut guard) = cell.try_borrow_mut()
                                        && let Some(app) = guard.as_mut()
                                    {
                                        window::kill_timer(hwnd, TIMER_WALLPAPER_READ);
                                        // Monitors settle: an answer from before is not
                                        // shown (see TIMER_WALLPAPER_POLL).
                                        app.on_wallpaper_read(display_settling.get());
                                    } else {
                                        window::set_timer(hwnd, TIMER_WALLPAPER_READ, 50);
                                    }
                                }
                                TIMER_WALLPAPER => {
                                    window::kill_timer(hwnd, TIMER_WALLPAPER);
                                    if display_settling.get() {
                                        // After the display change (see TIMER_WALLPAPER_POLL).
                                        window::set_timer(hwnd, TIMER_WALLPAPER, DISPLAY_SETTLE_MS);
                                    } else if let Ok(mut guard) = cell.try_borrow_mut()
                                        && let Some(app) = guard.as_mut()
                                    {
                                        app.check_wallpaper("notification");
                                        let mut schedule = wallpaper_schedule.get();
                                        if let Some(delay) = schedule.checked(Instant::now()) {
                                            window::set_timer(hwnd, TIMER_WALLPAPER, delay);
                                        }
                                        wallpaper_schedule.set(schedule);
                                    } else {
                                        window::set_timer(hwnd, TIMER_WALLPAPER, FIRST_CHECK_MS);
                                    }
                                }
                                TIMER_WALLPAPER_POLL => {
                                    sync_desktops_differ(hwnd, &desktops_differ);
                                    // Monitors come or go: the backdrops are rebuilt once they
                                    // settled and the fences moved (TIMER_WORKAREA). Redrawing
                                    // every fence for the new monitors before that crashed in an
                                    // AMD driver (feedback #59).
                                    if display_settling.get() {
                                        tracing::debug!("wallpaper poll skipped; monitors settle");
                                    } else if let Ok(mut guard) = cell.try_borrow_mut()
                                        && let Some(app) = guard.as_mut()
                                    {
                                        app.check_wallpaper("poll");
                                    }
                                }
                                vdesktops::TIMER_VD_POLL => {
                                    if let Ok(mut guard) = cell.try_borrow_mut()
                                        && let Some(app) = guard.as_mut()
                                    {
                                        app.check_virtual_desktop("poll");
                                    }
                                }
                                TIMER_DESKTOP_ID => {
                                    if let Some(id) = wallpaper::desktop_id_kept()
                                        && last_desktop_id.replace(Some(id)) != Some(id)
                                    {
                                        tracing::debug!(
                                            "desktop identity changed; checking wallpaper"
                                        );
                                        notify_wallpaper(hwnd);
                                    }
                                }
                                TIMER_CMD_RETRY => {
                                    window::kill_timer(hwnd, TIMER_CMD_RETRY);
                                    window::post_message(hwnd, WM_APP_COMMAND, 0, 0);
                                }
                                TIMER_FRAME_RETRY => {
                                    window::kill_timer(hwnd, TIMER_FRAME_RETRY);
                                    window::post_message(hwnd, WM_APP_FRAME, 0, 0);
                                }
                                TIMER_PEEK_FOCUS_RETRY => {
                                    window::kill_timer(hwnd, TIMER_PEEK_FOCUS_RETRY);
                                    if let Some(dimmer) = peek_focus_pending.get() {
                                        if let Ok(mut guard) = cell.try_borrow_mut()
                                            && let Some(app) = guard.as_mut()
                                        {
                                            app.on_peek_focused(HWND(
                                                dimmer as *mut core::ffi::c_void,
                                            ));
                                            peek_focus_pending.set(None);
                                        } else {
                                            window::set_timer(hwnd, TIMER_PEEK_FOCUS_RETRY, 50);
                                        }
                                    }
                                }
                                TIMER_PEEK_SEARCH_READY => {
                                    window::kill_timer(hwnd, TIMER_PEEK_SEARCH_READY);
                                    if let Ok(mut guard) = cell.try_borrow_mut()
                                        && let Some(app) = guard.as_mut()
                                    {
                                        app.prepare_peek_search();
                                    }
                                }
                                TIMER_DOCK_EDGES => {
                                    if let Ok(guard) = cell.try_borrow()
                                        && let Some(app) = guard.as_ref()
                                    {
                                        window::kill_timer(hwnd, TIMER_DOCK_EDGES);
                                        app.show_dock_edges();
                                    }
                                }
                                TIMER_PEEK_RAISE => {
                                    window::kill_timer(hwnd, TIMER_PEEK_RAISE);
                                    // Borrowed (a modal loop): the frame clock's beat raises
                                    // them when it comes.
                                    if let Ok(mut guard) = cell.try_borrow_mut()
                                        && let Some(app) = guard.as_mut()
                                    {
                                        app.peek_raise_overdue();
                                    }
                                }
                                TIMER_TEST => {
                                    if let Ok(mut guard) = cell.try_borrow_mut()
                                        && let Some(app) = guard.as_mut()
                                    {
                                        app.test_step();
                                        if app.test.is_none() {
                                            window::kill_timer(hwnd, TIMER_TEST);
                                        }
                                    }
                                }
                                TIMER_DEVICE_RETRY => {
                                    window::kill_timer(hwnd, TIMER_DEVICE_RETRY);
                                    if let Ok(mut guard) = cell.try_borrow_mut()
                                        && let Some(app) = guard.as_mut()
                                    {
                                        app.retry_device_recovery();
                                    } else {
                                        window::set_timer(hwnd, TIMER_DEVICE_RETRY, 250);
                                    }
                                }
                                TIMER_SHUTDOWN_CANCELLED => {
                                    window::kill_timer(hwnd, TIMER_SHUTDOWN_CANCELLED);
                                    if let Ok(mut guard) = cell.try_borrow_mut()
                                        && let Some(app) = guard.as_mut()
                                    {
                                        app.shutdown_cancelled();
                                    } else {
                                        window::set_timer(hwnd, TIMER_SHUTDOWN_CANCELLED, 250);
                                    }
                                }
                                TIMER_SYSTEM_SETTINGS_RETRY => {
                                    window::kill_timer(hwnd, TIMER_SYSTEM_SETTINGS_RETRY);
                                    if let Ok(mut guard) = cell.try_borrow_mut()
                                        && let Some(app) = guard.as_mut()
                                    {
                                        app.on_system_settings_changed();
                                    } else {
                                        window::set_timer(hwnd, TIMER_SYSTEM_SETTINGS_RETRY, 250);
                                    }
                                }
                                TIMER_TRAY_LOAN => {
                                    if let Ok(guard) = cell.try_borrow()
                                        && let Some(t) =
                                            guard.as_ref().and_then(|a| a.tray.as_ref())
                                    {
                                        t.end_loan();
                                    }
                                }
                                TIMER_TRAY_RETRY => {
                                    window::kill_timer(hwnd, TIMER_TRAY_RETRY);
                                    let shown = cell.try_borrow().ok().and_then(|g| {
                                        g.as_ref().map(|a| a.show_tray(TRAY_RETRY_MS))
                                    });
                                    if shown.is_none() {
                                        window::set_timer(hwnd, TIMER_TRAY_RETRY, TRAY_RETRY_MS);
                                    }
                                }
                                id if TIMER_TASKBAR_BACK.contains(&id) => {
                                    window::kill_timer(hwnd, id);
                                    if let Ok(guard) = cell.try_borrow()
                                        && let Some(app) = guard.as_ref()
                                    {
                                        app.follow_work_areas("Explorer's new taskbar");
                                    } else {
                                        window::set_timer(hwnd, id, 500);
                                    }
                                }
                                TIMER_WORKAREA => {
                                    window::kill_timer(hwnd, TIMER_WORKAREA);
                                    if let Ok(mut guard) = cell.try_borrow_mut()
                                        && let Some(app) = guard.as_mut()
                                    {
                                        if app.start_holds_display() {
                                            window::set_timer(hwnd, TIMER_WORKAREA, 250);
                                            return Some(0);
                                        }
                                        display_settling.set(false);
                                        live_wallpaper::screen_away(
                                            live_wallpaper::AWAY_SETTLING,
                                            false,
                                        );
                                        window::set_timer(hwnd, TIMER_LIVE_FRAME, 1);
                                        let (display_changes, work_area_changes) =
                                            display_signals.take();
                                        tracing::info!(
                                            display_changes,
                                            work_area_changes,
                                            "work area changed; re-laying out fences"
                                        );
                                        app.on_display_changed();
                                    } else {
                                        window::set_timer(hwnd, TIMER_WORKAREA, 500);
                                    }
                                }
                                _ => {}
                            }
                            Some(0)
                        }
                        msg::WM_SETTINGCHANGE if wparam == SPI_SETDESKWALLPAPER => {
                            wallpaper::note_signal(wallpaper::Signal::SettingChange);
                            sync_desktops_differ(hwnd, &desktops_differ);
                            notify_wallpaper(hwnd);
                            None
                        }
                        WM_APP_FRAME => {
                            if let Ok(mut guard) = cell.try_borrow_mut()
                                && let Some(app) = guard.as_mut()
                            {
                                // The next frame an animation asks for waits until this
                                // frame's drawing is on its way to the screen
                                // (`FrameClock::request`). Not inside a menu's or a drag's
                                // loop: the thread's own loop is not there to say when.
                                let frames = app.ctx.frames.clone();
                                if window::outermost_message() {
                                    frames.frame_begins();
                                }
                                app.on_frame();
                                frames.frame_ends();
                            } else if !menu_frames::menu_frame() {
                                // A modal loop holds the App (a popup menu's loop ticks the
                                // fences itself, a dialog's gets the frame again shortly).
                                window::set_timer(hwnd, TIMER_FRAME_RETRY, 16);
                            }
                            Some(0)
                        }
                        WM_APP_WALLPAPER => {
                            // A virtual-desktop switch shows other fences (the poll catches
                            // it when the App is busy now).
                            if let Ok(mut guard) = cell.try_borrow_mut()
                                && let Some(app) = guard.as_mut()
                            {
                                app.check_virtual_desktop(if wparam == 1 {
                                    "foreground"
                                } else {
                                    "registry"
                                });
                                if wparam == 1 {
                                    // A window came to the front: a web plugin's page may now be
                                    // covered by a maximised window. Its clock keeps ticking, but
                                    // visual effects pause until the fence is visible again.
                                    app.sync_web_occlusion();
                                    app.show_dock_edges();
                                    // (A program goes full screen only after that.)
                                    window::set_timer(hwnd, TIMER_DOCK_EDGES, 1500);
                                    app.name_wait_front(HWND(lparam as *mut core::ffi::c_void));
                                    app.notices_below(HWND(lparam as *mut core::ffi::c_void));
                                    app.watch_typed_filter();
                                    app.follow_desktop_paste(HWND(
                                        lparam as *mut core::ffi::c_void,
                                    ));
                                }
                            }
                            if wparam == 3 {
                                // The thread that keeps the virtual desktops read others
                                // (`wallpaper::on_desktops_read`): that was for the fences
                                // above; the picture has its own signals.
                                return Some(0);
                            }
                            if wparam == 1 {
                                // A foreground change: a desktop switch announcing itself. It
                                // cannot change the picture while every desktop shows the same,
                                // and a window on the previous one's desktop is no switch. Which
                                // desktop it is on is a call into Explorer: a worker asks and
                                // comes back with wparam 2 when it is another one.
                                let mut desktops = foreground_desktops.borrow_mut();
                                if !desktops_differ.get() {
                                    if let Some(desktops) = desktops.as_ref() {
                                        let _ = desktops.send(None);
                                    }
                                    return Some(0);
                                }
                                if desktops.is_none() {
                                    *desktops = wallpaper_refresh::start_foreground_desktops(hwnd);
                                }
                                if let Some(desktops) = desktops.as_ref() {
                                    let _ = desktops.send(Some(lparam));
                                }
                                return Some(0);
                            } else if wparam == 2 {
                                // The worker found the foreground window on another desktop.
                            } else {
                                sync_desktops_differ(hwnd, &desktops_differ);
                            }
                            // Try promptly, then keep checking while Explorer publishes the
                            // new desktop's image. Repeated notifications never delay a check.
                            tracing::debug!(source = wparam, "wallpaper refresh signal");
                            notify_wallpaper(hwnd);
                            Some(0)
                        }
                        msg::WM_SETTINGCHANGE if wparam == SPI_SETWORKAREA => {
                            // Taskbar moved/resized/auto-hide toggled. The shell may broadcast
                            // several times while the taskbar animates; coalesce (and never cut
                            // a display change's wait short).
                            let wait = if display_settling.get() {
                                DISPLAY_SETTLE_MS
                            } else {
                                250
                            };
                            let (d, w) = display_signals.get();
                            display_signals.set((d, w + 1));
                            window::set_timer(hwnd, TIMER_WORKAREA, wait);
                            None
                        }
                        msg::WM_SETTINGCHANGE
                        | msg::WM_THEMECHANGED
                        | msg::WM_DWMCOLORIZATIONCOLORCHANGED => {
                            if let Ok(mut guard) = cell.try_borrow_mut()
                                && let Some(app) = guard.as_mut()
                            {
                                app.on_system_settings_changed();
                            } else {
                                // A menu or dialog runs; Windows does not repeat the broadcast.
                                window::set_timer(hwnd, TIMER_SYSTEM_SETTINGS_RETRY, 250);
                            }
                            None
                        }
                        // The clipboard changed (another program copied something): icons cut
                        // here go back to their full look now. They stayed dim until the next
                        // click or key in a fence, while nothing could paste them any more.
                        WM_CLIPBOARDUPDATE => {
                            if let Ok(mut guard) = cell.try_borrow_mut()
                                && let Some(app) = guard.as_mut()
                            {
                                app.check_cut_clipboard();
                            }
                            Some(0)
                        }
                        WM_TIMECHANGE => {
                            // While a menu or dialog runs, the clocks' own next tick takes
                            // the new time.
                            if let Ok(guard) = cell.try_borrow()
                                && let Some(app) = guard.as_ref()
                            {
                                app.refresh_clocks("the system time changed");
                            }
                            None
                        }
                        msg::WM_DISPLAYCHANGE => {
                            // Each change restarts the wait: lay out once the monitors settled.
                            display_settling.set(true);
                            live_wallpaper::screen_away(live_wallpaper::AWAY_SETTLING, true);
                            let (d, w) = display_signals.get();
                            display_signals.set((d + 1, w));
                            window::set_timer(hwnd, TIMER_WORKAREA, DISPLAY_SETTLE_MS);
                            Some(0)
                        }
                        m if m == taskbar_created && m != 0 => {
                            // Explorer (re)started: its new taskbar has no notification icons.
                            tracing::info!("TaskbarCreated: adding the tray icon again");
                            window::set_timer(hwnd, TIMER_TASKBAR_BACK[0], 1000);
                            window::set_timer(hwnd, TIMER_TASKBAR_BACK[1], 5000);
                            let shown = cell
                                .try_borrow()
                                .ok()
                                .and_then(|g| g.as_ref().map(|a| a.show_tray(250)));
                            if shown.is_none() {
                                window::set_timer(hwnd, TIMER_TRAY_RETRY, 250);
                            }
                            if let Ok(mut guard) = cell.try_borrow_mut()
                                && let Some(app) = guard.as_mut()
                            {
                                app.renew_shell_watch();
                            } else {
                                window::set_timer(hwnd, TIMER_SHELL_WATCH_RETRY, 250);
                            }
                            Some(0)
                        }
                        msg::WM_QUERYENDSESSION => {
                            if let Ok(mut guard) = cell.try_borrow_mut()
                                && let Some(app) = guard.as_mut()
                            {
                                app.commit_open_note();
                                app.go_on_after_saves(true);
                                if app.state.save_and_wait("session end") {
                                    app.note_take_over_saved();
                                }
                                if let Some(a) = app.anchor.borrow_mut().as_mut() {
                                    a.release_desktop_icons();
                                }
                                app.notices_written();
                                app.save_usage();
                            } else {
                                // The session may end before the menu or dialog returns.
                                if let Some(anchor) = session_anchor.get()
                                    && let Ok(mut guard) = anchor.try_borrow_mut()
                                    && let Some(a) = guard.as_mut()
                                {
                                    a.release_desktop_icons();
                                }
                                // What changed before the menu opened went to the saver
                                // thread then (every menu saves first): the files are
                                // written before Windows is told to go on.
                                save_waiter.wait();
                            }
                            Some(1)
                        }
                        msg::WM_CANCELMODE if window::session_ending() => {
                            // The session ends while the tray menu is open: show the real icons
                            // before the menu closes, as for a fence menu (`on_cancelmode`).
                            if let Some(anchor) = session_anchor.get()
                                && let Ok(mut guard) = anchor.try_borrow_mut()
                                && let Some(a) = guard.as_mut()
                            {
                                tracing::info!("session ending with a menu open");
                                a.release_desktop_icons();
                            }
                            None
                        }
                        msg::WM_ENDSESSION if wparam == 0 => {
                            // The shutdown was cancelled (another program refused, or the user
                            // chose Cancel): WM_QUERYENDSESSION showed the real icons again.
                            if let Ok(mut guard) = cell.try_borrow_mut()
                                && let Some(app) = guard.as_mut()
                            {
                                app.shutdown_cancelled();
                            } else {
                                window::set_timer(hwnd, TIMER_SHUTDOWN_CANCELLED, 250);
                            }
                            Some(0)
                        }
                        msg::WM_ENDSESSION => {
                            // The session ends, or a package update or Restart Manager asks
                            // this program to close (ENDSESSION_CLOSEAPP): leave as 退出 does
                            // (WM_QUERYENDSESSION saved and showed the icons). Staying makes
                            // Windows wait, then kill it and report a hang.
                            tracing::info!(close_app = lparam & 1 != 0, "session ending: quitting");
                            if lparam & 1 == 0 {
                                items::session_ends_now();
                            }
                            // Windows may end the process any time from here: the line
                            // that says why is in the file first.
                            pecofence_core::log_file::written(pecofence_core::log_file::LINE_WAIT);
                            if let Ok(mut guard) = cell.try_borrow_mut() {
                                if let Some(app) = guard.as_mut() {
                                    app.ask_scripts_to_end();
                                }
                            } else {
                                // A menu holds the App, and its loop keeps running past the
                                // quit below: close it, then quit as 退出 does (saving first)
                                // once the App is free again.
                                tray::end_menu();
                                queue.push(Command::Quit("session end"));
                            }
                            window::post_quit(0);
                            Some(0)
                        }
                        WM_WTSSESSION_CHANGE => {
                            // Next to the display changes they bring: a Remote Desktop session
                            // has the other computer's monitors.
                            let event = sysparams::session_event_name(wparam);
                            tracing::info!(
                                what = event,
                                monitors = monitors::enumerate().len(),
                                remote_desktop = sysparams::remote_session(),
                                "session changed"
                            );
                            // WTS_SESSION_LOCK, WTS_SESSION_UNLOCK: nobody sees the fences
                            // behind the lock screen.
                            if matches!(wparam, 7 | 8) {
                                live_wallpaper::screen_away(
                                    live_wallpaper::AWAY_LOCKED,
                                    wparam == 7,
                                );
                                window::set_timer(hwnd, TIMER_LIVE_FRAME, 1);
                                window::set_timer(hwnd, live_wallpaper::TIMER_WEB_COVER, 1);
                            }
                            None
                        }
                        WM_POWERBROADCAST => {
                            // Display changes and a lost GPU device often follow a wake.
                            match wparam {
                                PBT_APMSUSPEND => tracing::info!("system suspending"),
                                PBT_POWERSETTINGCHANGE => {
                                    if let Some(on) = sysparams::display_on(lparam) {
                                        live_wallpaper::screen_away(live_wallpaper::AWAY_DARK, !on);
                                        window::set_timer(hwnd, TIMER_LIVE_FRAME, 1);
                                        window::set_timer(hwnd, live_wallpaper::TIMER_WEB_COVER, 1);
                                    }
                                }
                                PBT_APMRESUMEAUTOMATIC => {
                                    tracing::info!("system resumed");
                                    // 自动检查更新: a check once the network is back, when the
                                    // last one is over a day old.
                                    window::set_timer(
                                        hwnd,
                                        updates::TIMER_UPDATE_RESUME,
                                        updates::resume_check_ms(),
                                    );
                                }
                                _ => {}
                            }
                            None
                        }
                        msg::WM_DESTROY => Some(0),
                        _ => None,
                    }
                },
            )
        };
        let control = WindowBuilder::new(&control_class)
            .title("PecoFence")
            .style(style::POPUP)
            .ex_style(style::EX_TOOLWINDOW | style::EX_NOACTIVATE)
            .bounds(0, 0, 0, 0)
            .create(control_handler)?;
        if !sysparams::watch_session_changes(control.hwnd()) {
            tracing::warn!("session change notifications unavailable");
        }
        // For the live wallpaper streams, which rest while the display is off.
        sysparams::watch_display(control.hwnd());
        queue.attach(&control);
        if !clipboard::listen(control.hwnd()) {
            tracing::warn!(
                "clipboard changes are not heard: cut icons stay dim until the next command"
            );
        }
        lnk_targets::init(control.hwnd());
        std::mem::forget(control_class); // class lives for the process
        // The Recycle Bin is asked on a worker; a new answer means listing the desktop again.
        shell::notify_recycle_bin_changes(control.hwnd(), WM_APP_FS_CHANGED);
        pecofence_platform::hangwatch::start(control.hwnd());
        crate::state::wake_on_save_failure(control.hwnd());
        // Before any item menu can be built: see `prepare_handler_cache`.
        pecofence_platform::shell_menu::prepare_handler_cache();

        // Desktop anchor (z-order, show desktop, quick hide, icon hiding).
        let sentinel_class = anchor::register_sentinel_class()?;
        let zmode = match state.config.settings.zorder {
            ZOrderSetting::InsertAboveHost => ZMode::InsertAboveHost,
            ZOrderSetting::HwndBottom => ZMode::HwndBottom,
        };
        let behavior = match state.config.settings.show_desktop {
            ShowDesktopSetting::KeepVisible => ShowDesktopBehavior::KeepVisible,
            ShowDesktopSetting::HideWithDesktop => ShowDesktopBehavior::HideWithDesktop,
        };
        let anchor_cell = DesktopAnchor::create(
            zmode,
            behavior,
            state.config.settings.quick_hide.enabled,
            &sentinel_class,
        )?;
        std::mem::forget(sentinel_class);
        let _ = session_anchor.set(anchor_cell.clone());
        if let Some(a) = anchor_cell.borrow_mut().as_mut() {
            let q = queue.clone();
            a.on_marquee = Some(Box::new(move |event| {
                q.push(Command::DesktopMarquee(event))
            }));
        }

        crate::desktop_peek::set_kept(state.config.settings.keep_in_desktop_peek);
        let motion = Rc::new(Motion::new(&stack)?);
        motion.set_enabled(sysparams::client_area_animation());
        let frames = {
            // HWND is not Send; the clock thread only ever posts to it.
            let control_hwnd = control.hwnd().0 as isize;
            Rc::new(FrameClock::start(move || {
                window::post_message(
                    HWND(control_hwnd as *mut core::ffi::c_void),
                    WM_APP_FRAME,
                    0,
                    0,
                );
            }))
        };
        {
            let frames = frames.clone();
            window::set_queue_idle_hook(move || frames.queue_idle());
        }
        // The drag feedback's fades run on the frame clock too.
        let feedback_frames = frames.clone();
        let ctx = Rc::new(FenceContext {
            stack: stack.clone(),
            motion,
            frames,
            class: WindowClass::register(
                anchor::FENCE_CLASS,
                ClassOptions {
                    double_clicks: true,
                    background: None,
                },
            )?,
            chrome: Rc::new(FenceChrome::new()?),
            theme: RefCell::new(theme),
            backdrops: RefCell::new(Rc::new(BackdropSets::default())),
            live_frames: RefCell::new(Rc::new(crate::fence_window::LiveFrames::default())),
            anchor: anchor_cell.clone(),
            taskbar_created: desktop::taskbar_created_message(),
            icons: Rc::new(RefCell::new({
                let mut c = IconCache::new(control.hwnd());
                c.set_variant(icon_variant_for(&state.config.settings.icons));
                c.set_calm(state.config.settings.icons.chameleon);
                // Started at sign-in (or before Explorer): the shell's first answers may be
                // placeholders.
                if after_explorer_s.is_none_or(|s| s < 300.0) {
                    c.recheck_after_start();
                }
                c
            })),
            bitmaps: Rc::new(RefCell::new(BitmapCache::new())),
            queue: queue.clone(),
            shadow_class: ShadowWindow::register_class()?,
            shadow_style: std::cell::Cell::new(shadow_style_for(&theme)),
            behavior: Rc::new(Behavior {
                floating: std::cell::Cell::new(false),
                hover_peek: std::cell::Cell::new(state.config.settings.roll_up.hover_peek),
                snapping: std::cell::Cell::new(state.config.settings.snapping.enabled),
                snap_gap_dip: std::cell::Cell::new(settings::snap_gap_dip(
                    &state.config.settings.snapping,
                )),
                size_to_cells: std::cell::Cell::new(state.config.settings.snapping.size_to_cells),
                guide_lines: std::cell::Cell::new(state.config.settings.snapping.guide_lines),
                allow_overlap: std::cell::Cell::new(state.config.settings.snapping.allow_overlap),
                backdrop: std::cell::Cell::new(backdrop_mode_for(state.config.settings.backdrop)),
                click_to_expand: std::cell::Cell::new(
                    state.config.settings.roll_up.click_to_expand,
                ),
                hover_speed: std::cell::Cell::new(state.config.settings.roll_up.hover_speed),
                roll_speed: std::cell::Cell::new(state.config.settings.roll_up.roll_speed),
                dock_wait_ms: std::cell::Cell::new(state.config.settings.roll_up.dock_wait_ms),
                dock_slide_ms: std::cell::Cell::new(state.config.settings.roll_up.dock_slide_ms),
                idle_opacity: std::cell::Cell::new(state.config.settings.idle_opacity),
                title_on_hover: std::cell::Cell::new(state.config.settings.roll_up.title_on_hover),
                title_align: std::cell::Cell::new(state.config.settings.title_align),
                tab_bar: std::cell::Cell::new(state.config.settings.tab_bar),
                label_color: std::cell::Cell::new(state.config.settings.label_color),
                hide_inactive_scrollbar: std::cell::Cell::new(
                    state.config.settings.roll_up.hide_inactive_scrollbar,
                ),
                switch_tab_on_hover: std::cell::Cell::new(
                    state.config.settings.roll_up.switch_tab_on_hover,
                ),
                hide_count_and_chevron: std::cell::Cell::new(
                    state.config.settings.roll_up.hide_count_and_chevron,
                ),
                compact_rolled: std::cell::Cell::new(state.config.settings.roll_up.compact_rolled),
                wheel_lines: std::cell::Cell::new(sysparams::wheel_scroll_lines()),
                drag_beside: std::cell::RefCell::new(None),
                single_click: std::cell::Cell::new(
                    pecofence_platform::shell_icons::single_click_open(),
                ),
                info_tips: std::cell::Cell::new(pecofence_platform::shell_icons::show_info_tips()),
                software_rendering: std::cell::Cell::new(stack.software()),
                drop_preview: std::cell::RefCell::new(
                    crate::drop_preview::DropPreview::create(feedback_frames.clone())
                        .map_err(|e| tracing::warn!(error = %e, "drop preview unavailable"))
                        .ok(),
                ),
                drag_guides: std::cell::RefCell::new(
                    crate::drag_guides::DragGuides::create(feedback_frames)
                        .map_err(|e| tracing::warn!(error = %e, "drag guides unavailable"))
                        .ok(),
                ),
                selection: std::cell::RefCell::new(Vec::new()),
                pushed: std::cell::RefCell::new(Vec::new()),
                zoom_enabled: std::cell::Cell::new(state.config.settings.zoom.enabled),
                zoom_owner: std::cell::RefCell::new(None),
                expand_room: std::cell::RefCell::new(Vec::new()),
                size_move: std::cell::RefCell::new(None),
                defer_backdrop: std::cell::Cell::new(false),
                frame_positions: std::cell::RefCell::new(None),
                roll_quick: std::cell::Cell::new(false),
                dock_open: std::cell::Cell::new(None),
                roll_title_left: std::cell::Cell::new(None),
                opening: std::cell::Cell::new(0),
                opening_since: std::cell::Cell::new(None),
                opening_plain: std::cell::Cell::new(false),
                frame_landings: std::cell::RefCell::new(Vec::new()),
                step_heights: std::cell::RefCell::new(Vec::new()),
            }),
        });

        // Tray (the glyph uses the same accent token as the selection).
        let tray_px = (16.0 * (monitors::system_dpi().max(96) as f32 / 96.0)).round() as i32;
        let tray = tray::icon_from_bgra(
            tray_px,
            tray_px,
            &tray_icon_image(tray_px, theme.accent_rgb8(), theme_mode == ThemeMode::Dark),
        )
        .map(|icon| {
            TrayIcon::new(control.hwnd(), TRAY_ID, WM_APP_TRAY, icon, "PecoFence")
                .with_loan_timer(TIMER_TRAY_LOAN)
        })
        .map_err(|e| tracing::warn!(error = %e, "tray icon image failed"))
        .ok();
        // 「显示托盘图标」 off: the icon is made all the same, for the notifications.
        let tray_wanted = state.config.settings.show_tray_icon;
        tracing::info!(shown = tray_wanted, "tray icon at start, by the setting");
        if let Some(t) = &tray {
            // At logon the taskbar may not exist yet; TaskbarCreated or the retry adds it
            // (TRAY_EVENT_ADD_FAILED).
            t.set_wanted(tray_wanted, TRAY_RETRY_MS);
        }

        // Watchers.
        let fs_pending: Arc<Mutex<Vec<FsEvent>>> = Arc::new(Mutex::new(Vec::new()));
        let watchers =
            sync::start_desktop_watchers(sync::desktop_folders(), control.hwnd(), &fs_pending);

        let shell_watch = ShellChangeWatch::register_desktop(control.hwnd(), WM_APP_SHELL_CHANGED)
            .map_err(|e| tracing::warn!(error = %e, "shell change notifications unavailable"))
            .ok();

        let settings_class = SettingsHost::register_class(HostKind::Settings)?;
        let editor_class = SettingsHost::register_class(HostKind::SmartEditor)?;
        let peek_class = PeekOverlay::register_class()?;

        // CLI named pipe: requests land in `ipc_pending`, the control window is poked.
        let ipc_pending: PendingQueue = Arc::new(Mutex::new(VecDeque::new()));
        let ipc_pipe = match pecofence_platform::pipe::ipc_pipe_name(args.instance.as_deref()) {
            Ok(name) => Some(name),
            Err(error) => {
                tracing::warn!(target: "pecofence::ipc", %error, "user SID unavailable; CLI disabled");
                None
            }
        };
        let ipc = (ipc_pipe.as_deref())
            .and_then(|name| IpcServer::start(name, control.hwnd(), ipc_pending.clone(), false));
        let rating = rating::RatingPrompt::load(
            state.config_path().parent().unwrap_or(Path::new(".")),
            pecofence_platform::process::is_packaged(),
        );

        let plugins = plugins::Plugins::load(&state.config_path_on_disk());
        let wallpaper_reader =
            WallpaperReader::start(control.hwnd(), args.wallpaper_override.clone());
        // Windows' entries are off from the start while the marker of three deaths is there.
        let menus_off = feedback::windows_menu_off_at_start(&state.windows_menu_marker());
        let wake_to = control.hwnd().0 as isize;
        let wake = move || {
            let control = HWND(wake_to as *mut core::ffi::c_void);
            window::post_message(control, WM_APP_SHELL_HOST, 0, 0);
        };
        let shell_host = crate::shell_host::ShellHost::new(menus_off, Box::new(wake));
        // Windows' file and folder dialogs open in a process of the helper from here on.
        crate::shell_dialog::install(shell_host.shots());
        // From here on Windows' operations on folders and the drops on a folder's own drop
        // target run in processes of the helper.
        helper_files::install(shell_host.shots());
        helper_drop::install(shell_host.shots(), wake);
        let mut app = App {
            state,
            ctx,
            fences: HashMap::new(),
            anchor: anchor_cell,
            control,
            queue,
            tray,
            watchers,
            _shell_watch: shell_watch,
            portal_watchers: HashMap::new(),
            smart: Default::default(),
            box_over: None,
            fence_filters: HashMap::new(),
            typed_filter: None,
            portal_forward: HashMap::new(),
            watcher_retry: HashMap::new(),
            share_reads: HashMap::new(),
            share_unread: HashSet::new(),
            share_waits_long: false,
            portal_back_armed: false,
            icon_size_heights: HashMap::new(),
            apply_to_all_rects: Vec::new(),
            fits_at_once: false,
            fs_pending,
            transferring: Vec::new(),
            fileops_done: Arc::new(Mutex::new(Vec::new())),
            launches_done: Arc::new(Mutex::new(Vec::new())),
            resort_waiting: Vec::new(),
            fileops_running: 0,
            fileop_serial: 0,
            _progress_watch: fileops::watch_progress_windows(),
            _desktop_drop_watch: None,
            deleting: HashSet::new(),
            ipc_pending,
            _ipc: ipc,
            ipc_pipe,
            held_retry_ms: 0,
            ipc_warnings: Vec::new(),
            ipc_disk: None,
            ipc_subscribers: Vec::new(),
            plugin_calls: HashMap::new(),
            ipc_event_state: None,
            instance: args.instance.clone(),
            settings: None,
            settings_focus_fence: None,
            settings_focus_page: None,
            tool_clear_of: None,
            settings_kept: Default::default(),
            feedback: Default::default(),
            updates: Default::default(),
            rating,
            welcome: None,
            start_texts: Vec::new(),
            start_texts_laid: Default::default(),
            notices_unwritten: Default::default(),
            notices_write: Cell::new(None),
            undo: Vec::new(),
            answered_card: None,
            roll_tip_waits: Default::default(),
            displaced_tip: None,
            found_layout: store_asks,
            found_layout_unsaved: false,
            card_keys_back: None,
            undo_notice: None,
            undo_waiting: false,
            marquee_offer: None,
            marquee_offer_leaving: None,
            offer_ask: None,
            offer_asks: 0,
            folder_picker_open: Default::default(),
            notices: args.exit_after_ms.is_none() && args.test_script.is_none(),
            tip_drags: HashMap::new(),
            settings_ring: Vec::new(),
            web_env: None,
            web_library: None,
            web_env_made: None,
            web_env_wanted: Vec::new(),
            settings_class,
            editor_class,
            smart_editor: None,
            hosts_going: Vec::new(),
            theme_mode,
            accent,
            custom_theme,
            custom_theme_error,
            picked_colors: HashMap::new(),
            theme_watcher: None,
            wallpaper_override: args.wallpaper_override.clone(),
            pending_routes: Vec::new(),
            route_places: HashMap::new(),
            shell_drop_claim: None,
            beside_drop: None,
            desktop_drop_at: None,
            paste_dups: Vec::new(),
            pasted: None,
            hide_icons_at_frame: false,
            frame_prev: None,
            desktop_arrange_after_frames: false,
            frame_run: FrameRun::default(),
            no_hide_icons: args.no_hide_icons,
            portable: args.portable,
            store_startup: Arc::default(),
            store_startup_refused: Arc::default(),
            store_startup_state: None,
            store_startup_done: None,
            script_runs: tools::ScriptRuns::default(),
            plugins,
            light: light::Light::default(),
            web_pages: web::Web::default(),
            held: view::Held::default(),
            theme_override: if args.light {
                Some(ThemeMode::Light)
            } else if args.dark {
                Some(ThemeMode::Dark)
            } else {
                None
            },
            peek_class,
            peek: None,
            peek_hits: Vec::new(),
            peek_hit: 0,
            peek_tabs: HashMap::new(),
            peek_raise_in: None,
            peek_rest_in: None,
            peek_from: None,
            peek_front: None,
            peek_back: None,
            peek_open: None,
            peek_by_key: false,
            peek_left_held: None,
            peek_passed_over: None,
            peek_only: None,
            peek_plugin: None,
            search: Default::default(),
            everything_installing: false,
            snap_held: false,
            dying: Vec::new(),
            device_retry_pending: false,
            device_retry_ms: DEVICE_RETRY_FIRST_MS,
            gpu_baseline: None,
            gpu_rebuilt: None,
            device_ahead: None,
            test_hand_back: false,
            test: None,
            usage: None,
            marquee_base: None,
            desktop_menu_at: None,
            desktop_menu_entry: None,
            name_after_menu: None,
            name_edit_waits: false,
            name_box_due: None,
            desktop_had_cells: HashSet::new(),
            marquee_band: None,
            marquee_work: Default::default(),
            marquee_draws_band: false,
            marquee_band_drawn: false,
            peek_hotkey: None,
            peek_hotkey_wanted: None,
            hotkeys_paused: false,
            windows_desktop: false,
            icons_then: None,
            start_rest: None,
            shell_paste: None,
            desktop_poll: false,
            vd_poll_only: false,
            windows_desktop_hotkey: None,
            windows_desktop_hotkey_taken: None,
            desktop_unavailable: false,
            lnk_held: HashMap::new(),
            lnk_filed: Instant::now(),
            delete_hold: None,
            delete_held_desktop: false,
            desktop_read: None,
            desktop_listing: None,
            desktop_syncs: 0,
            save_failure_shown: false,
            after_saves: VecDeque::new(),
            config_lock_tries: 0,
            idle_rules_checked: None,
            memory_logged: None,
            started,
            last_display_change: None,
            placing_layout: false,
            drop_room_height: None,
            docking: HashSet::new(),
            undocked: HashMap::new(),
            dock_edges: HashMap::new(),
            activity: Activity::default(),
            busy: busy::BusyWatch::default(),
            cut_items: HashSet::new(),
            name_awaited: None,
            ext_change_asked: None,
            ext_change_confirmed: None,
            refused_reopened: None,
            undone_delete: None,
            show_extensions: pecofence_platform::shell_icons::show_extensions(),
            icons_only: pecofence_platform::shell_icons::icons_only(),
            names_asked_again: false,
            names_asked: 0,
            names_listed: Arc::default(),
            shell_host: Rc::new(RefCell::new(shell_host)),
            shell_resync: false,
            shell_verb_run: None,
            cut_clip_seq: 0,
            cut_paste: None,
            paste_waits: Vec::new(),
            windows_places: desktop_import::WindowsPlaces::default(),
            wallpaper_sig: None,
            wallpaper_reader,
            last_wallpaper: None,
            wallpaper_cache: BackdropCache::default(),
            decoding: None,
            glass_pictures: None,
            refreshing: None,
            refresh_jobs: 0,
            decoded: None,
            prewarm: None,
            startup_backdrops: None,
            live: Vec::new(),
            live_capture: None,
            live_streams: Vec::new(),
            live_refused: Vec::new(),
            live_streamed: Vec::new(),
            live_retry: Vec::new(),
            live_serial: 0,
            live_shown: Vec::new(),
            live_covers: None,
            live_kept_closed: None,
            live_abandoned: None,
            live_card_told: None,
            live_card_waits: "",
            live_told_page: None,
            live_offer: Cell::new(None),
        };
        app.state.current_desktop = App::read_current_desktop();
        app._desktop_drop_watch = dnd::watch_desktop_drops(app.queue.clone());
        app.restore_plugin_inventory();
        app.drop_plain_secrets();
        // Watch the wallpaper settings, virtual-desktop state and Explorer's copies of the
        // picture; any signal starts a bounded burst of fast reads, because the image may arrive
        // after the notification.
        {
            let control_hwnd = app.control.hwnd().0 as isize;
            if let Err(e) = wallpaper::watch_changes(move || {
                window::post_message(
                    HWND(control_hwnd as *mut core::ffi::c_void),
                    WM_APP_WALLPAPER,
                    0,
                    0,
                );
            }) {
                tracing::warn!(error = %e, "wallpaper registry watcher failed; polling only");
            }
            // The fences follow the virtual desktops once the thread that keeps them has read
            // the new ones: the wallpaper's own notice above can come before that reading.
            wallpaper::on_desktops_read(move || {
                window::post_message(
                    HWND(control_hwnd as *mut core::ffi::c_void),
                    WM_APP_WALLPAPER,
                    3,
                    0,
                );
            });
        }
        app.sync_peek_hotkey();
        if app._ipc.is_none() && app.ipc_pipe.is_some() {
            app.arm_held_retry("the command line's pipe");
        }
        app.sync_windows_desktop_hotkey();
        app.sync_dialog_jump();
        app.sync_theme_watcher();
        // The titles and names the first fences show are laid out on a thread from here on,
        // in the fonts they will have: the fonts' files are opened there. The fonts are set
        // when that is done, before the first fence (`start_goes_on`).
        app.prepare_start_text(Some(&start_wake));
        if let Some(a) = app.anchor.borrow_mut().as_mut() {
            let q = app.queue.clone();
            a.on_peek_interrupted = Some(Box::new(move || {
                q.push(Command::EndPeek("another window came to the front"))
            }));
            a.helper_fence = Some(Box::new(app.shell_host.borrow().fence_of()));
            let control_hwnd = app.control.hwnd().0 as isize;
            a.on_foreground_changed = Some(Box::new(move |foreground| {
                window::post_message(
                    HWND(control_hwnd as *mut core::ffi::c_void),
                    WM_APP_WALLPAPER,
                    1,
                    foreground.0 as isize,
                );
            }));
            // A live wallpaper's backdrop catches up with what the desktop shows now.
            a.on_desktop_front = Some(Box::new(move || {
                window::post_message(
                    HWND(control_hwnd as *mut core::ffi::c_void),
                    WM_APP_LIVE_WALLPAPER,
                    1,
                    0,
                );
            }));
        }
        // Started with the desktop in front (at sign-in), no foreground change comes to say so.
        app.follow_desktop_paste(desktop::foreground_window());

        let not_encrypted = app
            .state
            .load_failures
            .iter()
            .any(|(_, _, e)| e.not_encrypted());
        if app.state.folder_from == FolderFrom::None {
            // The whole run: nothing in it can bring a folder, so no retry is armed.
            tracing::info!("notice: no configuration folder");
            if let Some(t) = &app.tray {
                t.show_info(
                    "PecoFence",
                    pecofence_core::i18n::text(
                        "现在的更改不会保存：Windows 没有给出 AppData 文件夹。请注销后重新登录。",
                    ),
                    true,
                );
            }
        } else if app.state.locked_config.is_some() {
            window::set_timer(
                app.control.hwnd(),
                TIMER_CONFIG_LOCKED,
                CONFIG_LOCKED_RETRY_MS,
            );
            if let Some(t) = &app.tray {
                t.show_info(
                    "PecoFence",
                    pecofence_core::i18n::text(
                        "现在的更改不会保存：配置文件正被其他程序占用（可能是杀毒或同步软件）。读到它后，你的栅栏会自动恢复。",
                    ),
                    true,
                );
            }
        } else if not_encrypted && let Some(t) = &app.tray {
            // Short enough for the four lines a notice shows.
            t.show_info(
                "PecoFence",
                pecofence_core::i18n::text(
                    "请把 PecoFence 移到 C 盘（Windows 设置 › 应用 › 已安装的应用），或改用便携版：保存的设置读不出来（Windows 错误 409）。",
                ),
                true,
            );
        } else if let Some(moved) = &app.state.unreadable_moved_to
            && let Some(t) = &app.tray
        {
            let name = |p: &Path| {
                p.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            };
            // A file of a newer PecoFence is whole: the guess is only made for that one. A
            // damaged file gets the plain facts: what shows now, and that the file is kept
            // (its long name would not fit the four lines a notice shows).
            let newer = app.state.load_failures.iter().any(|(what, _, e)| {
                *what == "config.json" && e.to_string().starts_with("unsupported schemaVersion")
            });
            let text = match &app.state.recovered_from {
                _ if newer => pecofence_core::i18n::format(
                    "无法读取配置文件（可能是较新版本的 PecoFence 写入的），原文件已改名为 {0}。",
                    &[name(moved)],
                ),
                Some(from) => pecofence_core::i18n::format(
                    "配置文件读不出来，现在用的是备份 {0}。原来的文件已改名，仍在配置文件夹里。",
                    &[name(from)],
                ),
                None => pecofence_core::i18n::text(
                    "配置文件读不出来，也没有可用的备份，现在是默认的栅栏。原来的文件已改名，仍在配置文件夹里。",
                )
                .to_string(),
            };
            tracing::info!(
                newer,
                from_backup = app.state.recovered_from.is_some(),
                "notice: config.json unreadable"
            );
            t.show_info("PecoFence", &text, true);
        }
        app.remove_left_script_data();
        // Desktop folder moved since last run? Re-point the item records before syncing, or
        // every item would be orphaned and re-routed by the rules.
        if let Some(desk) = shell::user_desktop() {
            let n = app.state.migrate_desktop_path(&desk);
            if n > 0 {
                tracing::info!(count = n, to = %desk.display(), "desktop folder moved; records migrated");
                if let Some(t) = &app.tray {
                    t.show_info(
                        "PecoFence",
                        &pecofence_core::i18n::format(
                            "检测到桌面文件夹已移动，已迁移 {0} 个项目的记录。",
                            &[n.to_string()],
                        ),
                        false,
                    );
                }
            }
        }
        // Installed before the first fence draws, and armed once: an idle startup with no
        // later draw must still release its scratch memory and hand its pages back.
        let control = app.control.hwnd();
        crate::commands::CONTROL.store(control.0 as isize, std::sync::atomic::Ordering::Relaxed);
        pecofence_render::stack::set_draw_hook(move || {
            arm_gpu_trim(control, GPU_TRIM_IDLE_MS);
            arm_idle_trim(control, IDLE_TRIM_MS);
            // A fence that draws may need its live wallpaper's frames again.
            if live_wallpaper::wake_live_streams() {
                window::set_timer(control, TIMER_LIVE_FRAME, 1);
            }
        });
        arm_gpu_trim(control, GPU_TRIM_IDLE_MS);
        arm_idle_trim(control, IDLE_TRIM_MS);
        // What is left of the start needs the desktop's listing and the wallpaper, which two
        // threads have been reading since the start began: it goes on when they are in.
        let rest = StartRest {
            args,
            started,
            after_explorer_s,
            desktops_differ,
            read: Some(start_read),
            backdrops: Some(startup_backdrops),
            startup_snapshot: None,
            desktop_asked: None,
            wallpaper_asked: None,
            text_asked: None,
            waits: None,
            waited: Duration::ZERO,
            filed: false,
            places_waited: false,
            kept: Vec::new(),
            fs_again: None,
            display_again: false,
            wake: start_wake,
            store_first: store_first.flatten(),
        };
        app.start_goes_on(rest);
        *cell.borrow_mut() = Some(app);
        Ok(cell)
    }

    /// Takes the start as far as it goes without this thread waiting for a disk or for
    /// Explorer: the desktop sync once the desktop is read, the fence windows once the
    /// wallpaper is (`start_read_in`), then the fences' show, once Windows' icon places are
    /// in (`windows_places_before_show`). Where it has to wait, the rest is kept in
    /// `start_rest` and the message loop runs: `TIMER_START_READS` or `start_after_places`
    /// come back here. The start stood in each of these waits on the UI thread: 0.8 s for one
    /// shortcut's file and 1.3 to 1.8 s for the wallpaper's right after a sign-in, 1.5 s for
    /// the places.
    fn start_goes_on(&mut self, mut rest: StartRest) {
        if let Some(since) = rest.waits.take() {
            rest.waited += since.elapsed();
        }
        let control = self.control.hwnd();
        let mut came = (Vec::new(), None);
        if !rest.filed {
            // The sync runs while the wallpaper is still being decoded, as it always did.
            let synced = rest.read.is_none();
            // The fence windows wait for the wallpaper and for the texts' fonts alike.
            let read = self.start_read_in(&mut rest, synced);
            let text = !synced || self.start_text_in(&mut rest);
            if !(read && text) {
                rest.wake.set(control);
                rest.waits = Some(Instant::now());
                self.start_rest = Some(rest);
                window::set_timer(control, TIMER_START_READS, START_READS_TICK_MS);
                return;
            }
            if !synced {
                self.start_syncs(&mut rest);
                return self.start_goes_on(rest);
            }
            window::kill_timer(control, TIMER_START_READS);
            self.start_texts.clear();
            self.start_texts_laid = Default::default();
            // Before the first fence: a custom theme's fonts, the chosen font, Windows' icon
            // font. Setting a font lays a text out; the threads above have its file open.
            self.apply_fonts();
            self.start_windows(&mut rest);
            rest.filed = true;
            came = (std::mem::take(&mut rest.kept), rest.fs_again.take());
            // 自由摆放 with no saved cells reads Windows' icon places: taken before the fences
            // show, so the icons do not jump into them. Explorer answers within a few ms as a
            // rule. When it does not (it is busy, or has no desktop yet at a sign-in), the
            // fences wait for the answer, 1.5 s at most.
            if self.windows_places_before_show() {
                // What the start itself had to do is done; the line stands here so that its
                // time is the start's own, and the fences' show gets a line of its own.
                tracing::info!(
                    ms = rest.own_ms(),
                    waited_ms = rest.waited.as_millis() as u64,
                    windows = self.fences.len(),
                    icons_hidden = pecofence_platform::shell_icons::desktop_icons_hidden(),
                    fences_wait = true,
                    "startup done"
                );
                log_layered_covers();
                rest.places_waited = true;
                rest.waits = Some(Instant::now());
                self.start_rest = Some(rest);
                self.start_catches_up(came);
                return;
            }
        }
        self.finish_start(rest);
        self.start_catches_up(came);
    }

    /// Whether the start still waits for its reads with the message loop running. The desktop
    /// is not filed and no fence has a window yet, so what comes meanwhile is not taken up
    /// before that is done.
    pub(super) fn start_waits_for_reads(&self) -> bool {
        self.start_rest.as_ref().is_some_and(|rest| !rest.filed)
    }

    /// Commands, requests of other programs and results of our own threads that come while
    /// the start waits for its reads stay where they are queued: they waited in the message
    /// queue while the start kept this thread, and are taken up in the same order now
    /// (`start_catches_up`).
    fn start_holds(&mut self) -> bool {
        self.start_keeps(WM_APP_COMMAND, 0, 0)
    }

    /// Whether a message for the control window is kept for later because the start still
    /// waits for its reads: no fence has a window yet, and a Peek, a tray menu or a command
    /// would act on a desktop that is not filed. The poke for queued commands, a hotkey and a
    /// click on the tray icon are posted to the window again, in the order they came, when
    /// the windows are made (`start_catches_up`); while the start kept this thread they
    /// waited in its message queue just so.
    pub(super) fn start_keeps(&mut self, message: u32, wparam: usize, lparam: isize) -> bool {
        let Some(rest) = self.start_rest.as_mut().filter(|rest| !rest.filed) else {
            return false;
        };
        // The pointer's moves over the tray icon need no answer later.
        if message == WM_APP_TRAY
            && tray::decode_tray_message(wparam, lparam).event == msg::WM_MOUSEMOVE
        {
            return true;
        }
        // One poke takes up every queued command and request.
        let poked = message == WM_APP_COMMAND && rest.kept.iter().any(|k| k.0 == WM_APP_COMMAND);
        if !poked && rest.kept.len() < 64 {
            rest.kept.push((message, wparam, lparam));
            tracing::info!(
                msg_id = message,
                id = wparam,
                kept = rest.kept.len(),
                "start: a command, a hotkey or a click on the tray icon came before the fence windows are made; it is taken up when they are"
            );
        }
        true
    }

    /// As `start_holds`, for a batch of folder changes (`on_fs_batch`): the changes stay
    /// pending, and the batch is taken up when the desktop is filed.
    pub(super) fn start_holds_fs(&mut self, desktop: bool) -> bool {
        let Some(rest) = self.start_rest.as_mut().filter(|rest| !rest.filed) else {
            return false;
        };
        if rest.fs_again.is_none() {
            tracing::info!(
                desktop,
                "start: folder changes came before the start's reads are in; the batch waits for the desktop to be filed"
            );
        }
        rest.fs_again = Some(rest.fs_again.unwrap_or(false) | desktop);
        true
    }

    /// As `start_holds_fs`, for a display or work area change (`TIMER_WORKAREA`):
    /// `on_display_changed` makes the window of every fence that has none, and in this wait
    /// that is all of them, before the wallpaper is in and the fonts are set. The timer comes
    /// again, and the change is taken up when the start has made the windows.
    pub(super) fn start_holds_display(&mut self) -> bool {
        let Some(rest) = self.start_rest.as_mut().filter(|rest| !rest.filed) else {
            return false;
        };
        if !rest.display_again {
            rest.display_again = true;
            tracing::info!(
                "start: a display or work area change came before the fence windows are made; it is taken up when they are"
            );
        }
        true
    }

    /// What came while the start waited for its reads (`start_keeps`, `start_holds_fs`) is
    /// handed to the control window again, in the order it came, the desktop being filed and
    /// the fence windows made; a batch of folder changes last, behind its usual short wait.
    fn start_catches_up(&mut self, (kept, fs_again): (Vec<(u32, usize, isize)>, Option<bool>)) {
        let control = self.control.hwnd();
        if !kept.is_empty() || fs_again.is_some() {
            tracing::info!(
                kept = kept.len(),
                folder_changes = fs_again.is_some(),
                "start: what came before the fence windows were made is taken up now"
            );
        }
        for (message, wparam, lparam) in kept {
            window::post_message(control, message, wparam, lparam);
        }
        if let Some(desktop) = fs_again {
            window::post_message(control, WM_APP_FS_CHANGED, usize::from(desktop), 0);
        }
    }

    /// Whether one of the start's two reads is in: the desktop's listing with the new
    /// shortcuts' targets (`sync::StartRead`), which the sync needs, or with `wallpaper` the
    /// wallpaper, read and decoded, which the fence windows need (`StartupBackdrops`; an
    /// Explorer that does not answer the wallpaper's question within 150 ms is not waited
    /// for, as before: the fences then start on the plain backdrop). The first time this
    /// thread gives the read `START_READS_ON_UI`, which is all the desktop needs on a PC at
    /// rest. However long it takes after that, the start waits for it as it always did,
    /// with the message loop running now.
    fn start_read_in(&mut self, rest: &mut StartRest, wallpaper: bool) -> bool {
        let slot = if wallpaper {
            &mut rest.wallpaper_asked
        } else {
            &mut rest.desktop_asked
        };
        let first = slot.is_none();
        let asked = *slot.get_or_insert_with(Instant::now);
        let ready = |rest: &mut StartRest| {
            if wallpaper {
                (rest.backdrops.as_mut()).is_none_or(|backdrops| backdrops.settled(asked))
            } else {
                rest.read.as_ref().is_none_or(|read| read.done())
            }
        };
        let mut is_in = ready(rest);
        while first && !is_in && asked.elapsed() < START_READS_ON_UI {
            std::thread::sleep(Duration::from_millis(2));
            is_in = ready(rest);
        }
        let since_asked_ms = asked.elapsed().as_millis() as u64;
        match (wallpaper, is_in) {
            (false, false) if first => tracing::info!(
                "start: the desktop is not read yet; the start goes on when it is, the UI thread does not wait"
            ),
            (true, false) if first => tracing::info!(
                "start: the wallpaper is not read yet; the start goes on when it is, the UI thread does not wait"
            ),
            (false, true) if !first => tracing::info!(
                since_asked_ms,
                "start: the desktop's read is in, the start goes on"
            ),
            (true, true) if !first => tracing::info!(
                since_asked_ms,
                "start: the wallpaper is in, the start goes on"
            ),
            _ => {}
        }
        is_in
    }

    /// Whether the start's texts are laid out on their threads (`prepare_start_text`): the
    /// fonts' files are opened there, and a fence drawn before that would wait for the same
    /// open on this thread. The first time this thread gives them `START_READS_ON_UI`, as it
    /// gives the reads; after that the start waits with the message loop running.
    fn start_text_in(&mut self, rest: &mut StartRest) -> bool {
        use std::sync::atomic::Ordering;
        let first = rest.text_asked.is_none();
        let asked = *rest.text_asked.get_or_insert_with(Instant::now);
        let ready = |app: &Self| app.start_texts.iter().all(|t| t.load(Ordering::Acquire));
        let mut is_in = ready(self);
        while first && !is_in && asked.elapsed() < START_READS_ON_UI {
            std::thread::sleep(Duration::from_millis(2));
            is_in = ready(self);
        }
        match (is_in, first) {
            (false, true) => tracing::info!(
                limit_ms = START_TEXT_LIMIT.as_millis() as u64,
                "start: the texts are not laid out yet; the start goes on when they are or at the limit, the UI thread does not wait"
            ),
            (true, false) => tracing::info!(
                since_asked_ms = asked.elapsed().as_millis() as u64,
                "start: the texts are laid out, the start goes on"
            ),
            (false, false) if asked.elapsed() >= START_TEXT_LIMIT => {
                tracing::warn!(
                    since_asked_ms = asked.elapsed().as_millis() as u64,
                    "start: the texts are not laid out within the limit; the start goes on, the first drawing opens the fonts' files itself"
                );
                return true;
            }
            _ => {}
        }
        is_in
    }

    /// `TIMER_START_READS`: looks again whether the start's reads are in.
    fn start_reads_tick(&mut self) {
        match self.start_rest.take_if(|rest| !rest.filed) {
            Some(rest) => self.start_goes_on(rest),
            // Not waiting for the reads (any more): nothing to look for.
            None => window::kill_timer(self.control.hwnd(), TIMER_START_READS),
        }
    }

    /// The start's desktop sync, with what the read of the desktop brought.
    fn start_syncs(&mut self, rest: &mut StartRest) {
        let app = self;
        // The listing and the targets of the new shortcuts come from the thread that read
        // them; a read that had no thread is made here.
        app.take_start_read(rest.read.take());
        app.sync_desktop_if_available("startup");
        // The names the desktop brought (a first start knows none before): laid out on a
        // thread while the wallpaper is decoded.
        app.prepare_start_text(None);
        // A folder on a share is not read here: at a sign-in while its server is off, each such
        // folder kept the start waiting until the network gave up, before any fence showed
        // (63 s in a test). Its fence comes up without icons and is filled when the share
        // answers, behind the watch `sync_fence_windows` asks for (`read_share_portal`).
        app.state.refresh_portals_where(|dir| !sync::on_share(dir));
        app.share_unread = (app.state.fences().iter())
            .filter(|f| {
                let dir = app.state.portal_path(f.id);
                dir.is_some_and(|dir| sync::on_share(&dir))
            })
            .map(|f| f.id)
            .collect();
        if !app.share_unread.is_empty() {
            tracing::info!(
                fences = app.share_unread.len(),
                "folders on a share are read after the start, away from the UI thread"
            );
            // A share that is there has filled its fence by then (0.3 s in a test), and a
            // text that flashes is worse than none.
            let (jobs, control) = (app.light.jobs.clone(), app.control.hwnd().0 as isize);
            std::thread::spawn(move || {
                std::thread::sleep(sync::SHARE_WAIT_SAID);
                let job: light_host::UiJob = Box::new(|app: &mut App| app.say_share_waits());
                Self::post_job(&jobs, control, job);
            });
        }
    }

    /// The start's fence windows, on the wallpaper that was read for them.
    fn start_windows(&mut self, rest: &mut StartRest) {
        let app = self;
        let args = &rest.args;
        match rest.backdrops.take().map(|mut backdrops| {
            let taken = backdrops.finish(&app.ctx.theme.borrow(), app.control.hwnd());
            (taken, backdrops)
        }) {
            Some((Some(Ok((backdrops, snapshot, signature))), _)) => {
                *app.ctx.backdrops.borrow_mut() = backdrops.clone();
                app.wallpaper_cache.insert(signature.clone(), backdrops);
                app.wallpaper_sig = Some(signature);
                rest.startup_snapshot = Some(snapshot);
            }
            Some((Some(Err(error)), _)) => {
                tracing::warn!(%error, "wallpaper unavailable at startup; solid backdrop");
            }
            // Explorer is slow to answer, or the wallpaper took too long to read: the fences
            // go up now, the glass follows.
            Some((None, mut backdrops)) => {
                backdrops.generation = app.wallpaper_cache.generation();
                app.startup_backdrops = Some(backdrops);
            }
            None => {}
        }
        app.sync_fence_windows();
        if app.state.first_run {
            app.fit_first_run_column();
        }
        app.roll_up_opened_on_top();
        // Fences never stay on top of each other: pull apart any overlap the layout brings.
        app.settle_unplaced(true);
        if let Some(folder) = args.portal.as_deref() {
            let (cx, cy) = app
                .state
                .work_areas
                .first()
                .map(|w| ((w.left + w.right) / 2, (w.top + w.bottom) / 2))
                .unwrap_or((400, 300));
            app.create_portal(PathBuf::from(folder), cx, cy, None);
        }
    }

    /// The start from the moment the fences show: at once in `create`, or when Explorer has
    /// answered the read of Windows' icon places that the fences wait for (`start_goes_on`).
    fn finish_start(&mut self, rest: StartRest) {
        let StartRest {
            args,
            started,
            after_explorer_s,
            startup_snapshot,
            desktops_differ,
            waited,
            store_first,
            places_waited,
            ..
        } = rest;
        let app = self;
        // 允许栅栏重叠: the stack as it was left.
        app.restore_window_order();
        if let Some(a) = app.anchor.borrow_mut().as_mut() {
            a.keep_stack = app.state.overlap_allowed();
            a.reanchor("startup");
        }
        for f in app.fences.values() {
            f.show(false);
        }
        // 像桌面一样排列 was arranged while the other windows were still hidden: now they show,
        // the loose icons flow around them.
        app.arrange_desktop_fence();
        if let Some(a) = app.anchor.borrow_mut().as_mut() {
            a.reanchor("after show");
            tracing::debug!(
                "z-order after show:
{}",
                a.zorder_report(false)
            );
            // Icons already showing: the last run restored them, but a sign-out ended it before
            // it removed the marker.
            if a.stale_marker_present() && !pecofence_platform::shell_icons::desktop_icons_hidden()
            {
                a.forget_stale_marker();
            } else if a.stale_marker_present() && args.restarted_after_crash.is_some() {
                // The watchdog started this run first and left the icons hidden for it.
                tracing::info!(
                    "icons-hidden marker of the crashed run found: taking the icons over"
                );
            } else if a.stale_marker_present() {
                tracing::warn!(
                    "stale icons-hidden marker found: previous run did not restore icons"
                );
                if let Some(t) = &app.tray {
                    t.show_info(
                        "PecoFence",
                        pecofence_core::i18n::text(
                            "上次 PecoFence 没有正常退出，桌面图标没能恢复显示。现在已重新接管。",
                        ),
                        true,
                    );
                }
            }
            a.keep_icons_hidden = app.state.config.settings.keep_icons_hidden;
            if app.state.config.settings.hide_real_icons && !app.no_hide_icons {
                // The fences show only once the message loop runs (about 0.1 s from here on a
                // slow PC): icons hidden here left the desktop empty for that long. They go
                // while the fences come in instead (`hide_icons_as_fences_come`), at the
                // first frame. At logon Explorer's desktop may not be ready yet: retried from
                // the anchor's periodic check; housekeeping tells the user if it never succeeds.
                app.hide_icons_at_frame = true;
                app.ctx.frames.request();
            } else {
                a.show_kept_desktop_icons();
            }
            // The watchdog also starts PecoFence again after a crash: it runs whether the
            // Windows icons are hidden or not.
            a.spawn_watchdog_in_background();
        }
        // Before the startup entry of another copy is rewritten below: it may name the folder
        // of that copy's layout.
        // The Store edition's own layout of before was saved last: it shows first.
        if let Some(own) = store_first {
            app.take_over_at_start(&own);
        }
        app.look_for_earlier_layout(&args);
        // Portable/development runs do not change login startup. Normal releases
        // adopt the renamed entry while keeping an existing working PecoFence copy.
        if !args.portable {
            if let Err(error) = pecofence_platform::autostart::reconcile_product(
                app.state.config.settings.autostart,
                cfg!(debug_assertions),
            ) {
                tracing::warn!(%error, "autostart reconciliation failed");
            }
            feedback::log_autostart(app.state.config.settings.autostart, false);
        } else if !cfg!(debug_assertions) {
            // A portable copy registers nothing by itself: 「随 Windows 启动」 shows whether the
            // startup entry starts this copy (a new portable configuration says on).
            let on = pecofence_platform::autostart::adopt_portable_entry();
            if app.state.config.settings.autostart != on {
                app.state.config.settings.autostart = on;
                app.state.mark_dirty();
            }
            feedback::log_autostart(on, false);
        }
        app.query_store_startup();
        // What startup changed is derived again on the next start: write it once the fences
        // are up instead of before the message loop runs.
        if app.state.is_dirty() {
            app.schedule_save();
        }
        window::set_coalescable_timer(app.control.hwnd(), TIMER_HOUSEKEEPING, 60_000, 5_000);
        // 升级为插件: before the scripts of examples that plugins replace start.
        app.migrate_tools(true);
        // 脚本栅栏: the first results, without waiting for the minute.
        app.run_due_scripts();
        // 智能栅栏: the first search, likewise.
        app.run_all_smart("startup");
        window::set_coalescable_timer(app.control.hwnd(), TIMER_WALLPAPER_POLL, 5_000, 500);
        sync_desktops_differ(app.control.hwnd(), &desktops_differ);
        // Close the gap between the startup snapshot and installing the registry watchers.
        if let Some(signature) = app.wallpaper_sig.clone() {
            // One check (no signal arrived, so no follow-ups), then prepare the other desktops.
            // The check asks Explorer from a worker: it is busy hiding the desktop icons right
            // now (0.8 s for 1000 icons), and the UI thread would wait on it that long. The
            // rest of the check (live wallpapers) runs on the startup read right away.
            verify_wallpaper_later(app.control.hwnd(), signature);
            if let Some(snapshot) = &startup_snapshot {
                app.follow_snapshot(snapshot, "startup");
            }
            window::set_timer(
                app.control.hwnd(),
                TIMER_WALLPAPER_PREWARM,
                WALLPAPER_PREWARM_DELAY_MS,
            );
        } else if app.startup_backdrops.is_none() {
            // Not readable yet (Explorer still starting): keep trying as for a signal.
            window::post_message(app.control.hwnd(), WM_APP_WALLPAPER, 0, 0);
        }

        app.remove_old_update_downloads();
        app.arm_update_check(true);
        app.arm_plugins_check(true);
        // Last of the startup balloons, so it is the one left showing.
        app.offer_crash_feedback();
        // Before the welcome cards, which wait for a card that shows.
        app.after_zip_update_start();
        app.offer_welcome();
        app.offer_icons_twice("start");
        if args.open_settings {
            app.queue.push(Command::OpenSettings);
        }
        if args.new_fence {
            app.new_fence_from_desktop_menu();
        }
        if let Some(path) = args.test_script.as_deref() {
            app.test = testscript::TestScript::load(path);
            if app.test.is_some() {
                tracing::info!(target: "pecofence::test", path, "test script loaded");
                window::set_timer(app.control.hwnd(), TIMER_TEST, 50);
            }
        }
        // `ms`: the start's own time on this thread; `waited_ms`: how long it waited meanwhile
        // for a disk or for Explorer with the message loop running.
        let own_ms = started.elapsed().saturating_sub(waited).as_millis() as u64;
        if places_waited {
            tracing::info!(
                ms = own_ms,
                waited_ms = waited.as_millis() as u64,
                windows = app.fences.len(),
                "start: the fences show, after the wait for the Windows desktop's icon places"
            );
        } else {
            tracing::info!(
                ms = own_ms,
                waited_ms = waited.as_millis() as u64,
                windows = app.fences.len(),
                icons_hidden = pecofence_platform::shell_icons::desktop_icons_hidden(),
                "startup done"
            );
            log_layered_covers();
        }
        // After the fences show: it writes the registry.
        app.sync_desktop_menu_entry(true);
        app.begin_usage(&args, after_explorer_s);
        crate::read_own_file_ahead();
        // The first item menu would load every installed program's menu extensions while the
        // user waits for it: load them in the background once things have settled. Not after a
        // run that crashed or stopped: one of them may have been the cause, and loading it at
        // every start would bring that back each time instead of at a right-click.
        // Which file it is decides which extensions get loaded: a shortcut's menu brings the
        // most (a web link's has a dozen entries less, and the first right-click on a shortcut
        // then still waits for the rest). The items are a hash map, so "the first one" was
        // another file at every start: take the paths in order and a shortcut before the rest.
        // Windows builds a shortcut's menu from its target's: only a shortcut to a file on a
        // fixed local drive is taken (`prewarm_passes_over`), else the first other file. The
        // worker chooses: it reads the shortcuts' targets and asks the disk, off this thread.
        let mut paths: Vec<&str> = app
            .state
            .config
            .items
            .values()
            .filter_map(|it| it.path())
            .collect();
        paths.sort_unstable();
        let is_shortcut = |p: &&&str| p.to_ascii_lowercase().ends_with(".lnk");
        let (shortcuts, files): (Vec<&&str>, Vec<&&str>) = paths.iter().partition(is_shortcut);
        let take = |list: Vec<&&str>| -> Vec<PathBuf> {
            list.into_iter().take(32).map(PathBuf::from).collect()
        };
        let (shortcuts, files, items) = (take(shortcuts), take(files), paths.len());
        // The helper process starts now, with PecoFence, so that a right-click in the first
        // two seconds does not have to start it; what loads the menu extensions comes later.
        app.shell_host.borrow_mut().start();
        // Where File Explorer has not made its list of 新建's kinds yet, the fence menu's 新建
        // reads them from the registry's classes (41 ms for 3,600 classes): now, off this
        // thread, and not at the first fence menu.
        if let Err(e) = std::thread::Builder::new()
            .name("new kinds".into())
            .spawn(|| {
                pecofence_platform::shell_new::warm();
                // And the icons of the menus in Windows 11's look.
                pecofence_platform::windows_icons::start(menus::glyph::FILES);
            })
        {
            tracing::warn!(error = %e, "new kinds: no thread to read the registry's classes at the start");
        }
        if !app.previous_run_ended_normally() {
            tracing::info!("shell menu not prewarmed: the previous run did not end normally");
        } else if app.windows_menu_off() {
            tracing::info!("shell menu not prewarmed: the Windows part of item menus is off");
        } else if items == 0 {
            tracing::info!("shell menu not prewarmed: no file on the desktop");
        } else {
            // Two seconds from now the helper builds that one menu unseen, in its own process.
            let start = app.shell_host.borrow().prewarmer();
            let spawned = std::thread::Builder::new()
                .name("shell menu prewarm".into())
                .spawn(move || {
                    std::thread::sleep(Duration::from_secs(2));
                    let file = prewarm_file(&shortcuts, &files, items);
                    if file.is_none() {
                        tracing::info!("shell menu not prewarmed: no file on the desktop fits");
                    }
                    start(file.into_iter().collect());
                });
            if let Err(e) = spawned {
                tracing::warn!(error = %e, "shell menu prewarm thread failed to start");
            }
        }
        if args.dump_stats {
            match pecofence_platform::memstats::MemoryStats::current() {
                Ok(m) => tracing::info!(memory = %m.summary(), "startup memory"),
                Err(e) => tracing::warn!(error = %e, "memstats failed"),
            }
        }
    }

    fn schedule_save(&self) {
        window::set_timer(self.control.hwnd(), TIMER_SAVE, 800);
    }

    /// For an action that needs the configuration in its files before it goes on (an import
    /// lists the backups, a local plugin's approval is written, an earlier layout's files are
    /// copied in): hands the configuration to the saver thread, and a thread of its own waits
    /// for the files, does `work` with the outcome (true: written; false: the write failed or
    /// was held) and tells this thread, which then runs `then` with what `work` returned.
    /// This thread goes on meanwhile. It used to wait for the files itself (`save_and_wait`):
    /// while another program copied 6 GB onto the desktop, every fence stood still for as long
    /// as the disk kept the save waiting, 36 s on a test box. False when no thread could be
    /// started: the action ends there, and `then` never runs.
    pub(super) fn after_save<T: Send + 'static>(
        &mut self,
        by: &'static str,
        work: impl FnOnce(bool) -> T + Send + 'static,
        then: impl FnOnce(&mut App, T) + 'static,
    ) -> bool {
        let files = self.state.save_for_caller();
        let (done, result) = std::sync::mpsc::channel();
        let control = self.control.hwnd().0 as isize;
        let tell = move || {
            window::post_message(
                HWND(control as *mut core::ffi::c_void),
                WM_APP_AFTER_SAVE,
                0,
                0,
            )
        };
        let wait = move || {
            let _ = done.send(work(files.is_some_and(|files| files.wait_written())));
            tell();
        };
        tracing::debug!(
            by,
            waiting = self.after_saves.len() + 1,
            "an action waits for the config save off the UI thread"
        );
        if let Err(error) = std::thread::Builder::new()
            .name("pecofence-after-save".into())
            .spawn(wait)
        {
            tracing::error!(by, %error, "no thread to wait for the config save: the action is not finished");
            return false;
        }
        let mut then = Some(then);
        self.after_saves.push_back(Box::new(move |app, wait| {
            // `wait`: PecoFence is quitting, and this thread waits for the action's thread.
            let outcome = if wait {
                result.recv().ok()
            } else {
                match result.try_recv() {
                    Err(std::sync::mpsc::TryRecvError::Empty) => return false,
                    answer => answer.ok(),
                }
            };
            if let (Some(outcome), Some(then)) = (outcome, then.take()) {
                then(app, outcome);
            }
            true
        }));
        true
    }

    /// `WM_APP_AFTER_SAVE`: the actions whose save is written go on, in the order they came.
    /// With `wait`, at a quit and at the end of the session, every action still under way is
    /// waited for and finished first, as when this thread did the waiting itself: an earlier
    /// layout half copied in, or an approval not written, would be what the next start finds.
    fn go_on_after_saves(&mut self, wait: bool) {
        while let Some(mut first) = self.after_saves.pop_front() {
            if !first(self, wait) {
                self.after_saves.push_front(first);
                break;
            }
        }
    }

    /// Asks whether a save failed on the saver thread since the last call: when one fails
    /// (`WM_APP_SAVE_FAILED`) and before every save, which then writes its changes again. The
    /// first time in a run the tray says so, since the changes are lost at exit and only the
    /// log had the reason.
    fn notice_save_failure(&mut self) {
        if !self.state.take_save_failure() || self.save_failure_shown {
            return;
        }
        let Some(t) = &self.tray else { return };
        self.save_failure_shown = true;
        let path = self.state.config_path_on_disk();
        t.show_info(
            "PecoFence",
            &pecofence_core::i18n::format(
                "请检查能否写入 {0}：配置无法保存，退出后更改会丢失。",
                &[path.parent().unwrap_or(&path).display().to_string()],
            ),
            true,
        );
    }

    fn housekeeping(&mut self) {
        self.sync_media_keys();
        self.check_busy();
        self.check_cut_clipboard();
        // Once in a run, off the start-up path: names kept from a run before the setting changed.
        if !std::mem::replace(&mut self.names_asked_again, true) {
            self.follow_extensions_setting(true);
        }
        self.run_due_scripts();
        // 智能栅栏: files age out of a time window, Everything may have started or stopped,
        // and a folder without a watcher changes unseen.
        self.run_all_smart("minute");
        // Also the retry of a save that failed: nothing else saves while nothing changes.
        self.notice_save_failure();
        self.state.save_if_dirty();
        // Icons no window needs any more, if a change left some behind without a redraw; the
        // GPU trim then frees the released uploads.
        if self.prune_icons() {
            arm_gpu_trim(self.control.hwnd(), GPU_TRIM_IDLE_MS);
        }
        self.revive_watchers();
        // A themes folder made by hand gets its watcher here.
        self.sync_theme_watcher();
        // While the special desktop items are shown, re-read them once a minute as well: a
        // change in Windows' own "Desktop icon settings" leaves no folder event behind, and the
        // shell notification channel may be unavailable.
        let special_items_shown = self.state.config.settings.hide_real_icons && !self.no_hide_icons;
        if (self.desktop_unavailable && shell::desktop_available()) || special_items_shown {
            let report = self.sync_desktop_if_available("housekeeping");
            if report.changed() {
                self.refresh_all();
                self.schedule_save();
                self.push_workspace_summary();
            }
        }
        // Rules with an idle-days condition depend on the clock, not on desktop events: while
        // automatic filing is on, re-run the rules on the first tick and then hourly.
        let idle_rules_due = {
            let rules = &self.state.config.rules;
            rules.keep_updated
                && rules.has_idle_rules()
                && !self.desktop_unavailable
                && self
                    .idle_rules_checked
                    .is_none_or(|t| t.elapsed() >= Duration::from_secs(3600))
        };
        if idle_rules_due {
            self.idle_rules_checked = Some(Instant::now());
            let entries = shell::enumerate_desktop();
            let moved = self.state.apply_idle_rules(&entries);
            if moved > 0 {
                tracing::info!(moved, "idle-days rules re-applied");
                self.refresh_all();
                self.schedule_save();
            }
        }
        // A DPI that settled late re-lays the window out; its rectangle stays (it still shows
        // whole icons: the columns share the rest, the rows leave it empty).
        for window in self.fences.values() {
            window.check_dpi();
        }
        // Startup hide that kept failing: stop retrying for this run and tell the user. The
        // setting stays on, so the next start (or turning it off and on) tries again.
        if self.state.config.settings.hide_real_icons {
            let gave_up = self
                .anchor
                .borrow()
                .as_ref()
                .is_some_and(|a| a.hide_desktop_icons_gave_up());
            if gave_up {
                if let Some(a) = self.anchor.borrow_mut().as_mut() {
                    a.cancel_pending_hide();
                }
                tracing::warn!(
                    "hiding desktop icons kept failing after startup; trying again at the next start"
                );
                if let Some(t) = &self.tray {
                    t.show_info(
                        "PecoFence",
                        pecofence_core::i18n::text("无法隐藏桌面图标，请稍后再试。"),
                        true,
                    );
                }
            }
        }
        self.log_memory();
        self.usage_minute();
    }

    /// One line with the process's memory: on the first housekeeping tick, then hourly, and
    /// whenever the total grew by `MEMORY_LOG_GROWTH` since the last line, so a log sent with
    /// a high Task Manager number shows when it grew and in which kind of memory.
    fn log_memory(&mut self) {
        let Ok(m) = pecofence_platform::memstats::MemoryStats::current() else {
            return;
        };
        let gpu = self.ctx.stack.gpu_memory();
        let (gpu_local, gpu_shared) = gpu.unwrap_or_default();
        let total = m.private_commit as u64 + gpu_local + gpu_shared;
        let due = match self.memory_logged {
            None => true,
            Some((at, logged)) => {
                at.elapsed() >= Duration::from_secs(3600)
                    || total >= logged.saturating_add(MEMORY_LOG_GROWTH)
            }
        };
        if !due {
            return;
        }
        self.memory_logged = Some((Instant::now(), total));
        let mb = |b: u64| (b as f64 / (1u64 << 20) as f64 * 10.0).round() / 10.0;
        // The GPU fields are left out when the query failed: no zero that looks measured.
        tracing::info!(
            private_ws_mb = mb(m.private_working_set as u64),
            commit_mb = mb(m.private_commit as u64),
            gpu_local_mb = gpu.map(|(local, _)| mb(local)),
            gpu_shared_mb = gpu.map(|(_, shared)| mb(shared)),
            "memory"
        );
        let a = std::mem::take(&mut self.activity);
        let icon_failures = self.ctx.icons.borrow_mut().take_failures();
        // GitHub #251: the share of a core since the last line; a quiet hour that used some
        // writes the line too.
        let cpu = self.busy.take_hour_share();
        if a.animation_runs
            + a.slow_commands
            + a.drops
            + a.drags_out
            + a.share_reads
            + icon_failures
            > 0
            || cpu.is_some_and(|p| p >= 0.5)
        {
            tracing::info!(
                cpu_percent_of_a_core = cpu,
                animation_runs = a.animation_runs,
                stuttered_runs = a.stuttered_runs,
                max_gap_ms = a.max_gap_ms,
                slow_commands = a.slow_commands,
                worst_command_ms = a.worst_command_ms,
                command = a.worst_command,
                drops = a.drops,
                drags_out = a.drags_out,
                watchers_restarted = a.watchers_restarted,
                share_reads = a.share_reads,
                icon_failures,
                "activity"
            );
        }
    }

    /// Drains and executes queued commands. Loops because handlers may enqueue more.
    pub fn process_commands(&mut self) {
        if self.start_holds() {
            return;
        }
        self.check_cut_clipboard();
        self.drain_fileops();
        self.drain_launches();
        self.drain_ipc();
        self.drain_updates();
        self.drain_plugins();
        self.drain_light();
        for _ in 0..8 {
            self.settle_typed_boxes();
            let cmds = self.queue.drain();
            if cmds.is_empty() {
                break;
            }
            for cmd in cmds {
                // A command that blocks the UI thread for more than a compositor frame delays
                // the first frame of any animation it started (time-based tweens then appear
                // to jump ahead): name it.
                let name = command_name(&cmd);
                if !not_recorded(&cmd) {
                    pecofence_core::usage::event_named(&name, "");
                }
                match name.as_str() {
                    "ExternalDrop" | "ExternalUrlDrop" | "ShellDrop" | "DropIntoFolder" => {
                        self.activity.drops += 1
                    }
                    "DragOutFinished" => self.activity.drags_out += 1,
                    _ => {}
                }
                let tip_drop = self.tip_drop(&cmd);
                let into_fence = matches!(
                    cmd,
                    Command::MoveItems { .. } | Command::ExternalDrop { .. }
                );
                let started = Instant::now();
                let cpu_before = pecofence_platform::busy::own_thread_cpu();
                let in_menus = tray::time_in_menus();
                pecofence_platform::hangwatch::running(Some(&name));
                self.handle(cmd);
                pecofence_platform::hangwatch::running(None);
                if let Some((to, names)) = tip_drop {
                    self.note_tip_drag(to, &names);
                }
                if into_fence {
                    self.offer_icons_twice("drop into a fence");
                }
                // A menu it opened waited for the user, which is no delay of ours.
                let spent = started
                    .elapsed()
                    .saturating_sub(tray::time_in_menus() - in_menus);
                if spent > Duration::from_millis(8) {
                    let ms = crate::share_log::millis(spent);
                    let a = &mut self.activity;
                    a.slow_commands += 1;
                    if ms > a.worst_command_ms {
                        a.worst_command_ms = ms;
                        a.worst_command.clone_from(&name);
                    }
                    // One by one from 50 ms: shorter ones (a raise, a settings message) come by
                    // the dozen in an hour and filled the feedback logs; the activity line
                    // counts them.
                    // `cpu_ms`: the processor time of this thread over the command. Far less
                    // than `ms` (a state for Settings that takes 10 ms as a rule took 331 and
                    // 379 ms on two test boxes): the thread waited and did not work.
                    let cpu_ms = cpu_before
                        .zip(pecofence_platform::busy::own_thread_cpu())
                        .map(|(before, after)| after.saturating_sub(before).as_millis() as u64);
                    if spent >= Duration::from_millis(50) {
                        tracing::info!(ms, command = name, cpu_ms, "slow command");
                    } else {
                        tracing::debug!(ms, command = name, cpu_ms, "slow command");
                    }
                }
            }
        }
        // After the batch, however it ended: heights it changed push the fences below now.
        self.reflow_pushed();
    }

    fn handle(&mut self, cmd: Command) {
        match cmd {
            // 像桌面一样排列 places that window itself; its saved rect stays the fence's own
            // for when the option goes off.
            Command::FenceBoundsChanged { fence, .. }
                if self
                    .fences
                    .get(&fence)
                    .is_some_and(|w| w.is_desktop_arranged()) => {}
            // A zoomed fence is only looked at for a moment (`fence_window/zoom.rs`): its window
            // rect is not its place.
            Command::FenceBoundsChanged { fence, rect }
                if self.fences.get(&fence).is_some_and(|w| w.zoom_busy()) =>
            {
                tracing::debug!(%fence, ?rect, "bounds of a zoomed fence not saved");
            }
            // The height animation of a room for dragged icons landed (`follow_drop_room`): a
            // look during the drag, not the fence's size.
            Command::FenceBoundsChanged { fence, rect }
                if self.fences.get(&fence).is_some_and(|w| w.has_drop_room()) =>
            {
                tracing::debug!(%fence, ?rect, "bounds of a fence with a room for dragged icons not saved");
            }
            Command::FenceBoundsChanged { fence, rect } => {
                // (A script or plugin fence's backing is worked out for where it stands now.)
                if let Some(w) = self.fences.get(&fence) {
                    w.redraw_after_move();
                }
                let saved = |s: &crate::state::AppState| {
                    s.fence(fence).map(|f| {
                        let r = s.fence_px_rect(f);
                        let rect = RECT {
                            left: r.left,
                            top: r.top,
                            right: r.right,
                            bottom: r.bottom,
                        };
                        (rect, f.geometry.anchor.horizontal())
                    })
                };
                let before = saved(&self.state);
                let rect = self.dock_follows_drop(fence, rect);
                let (rolled, expanded) = self
                    .fences
                    .get(&fence)
                    .map(|w| (w.is_rolled(), w.expanded_height_px()))
                    .unwrap_or((false, rect.bottom - rect.top));
                self.record_bounds(fence, rect, rolled, expanded, "user");
                // A move or resize (a roll keeps the expanded rect): Ctrl+Z puts it back.
                if let Some((before, side)) = before
                    && let Some((after, _)) = saved(&self.state)
                    && after != before
                {
                    self.note_bounds_for_undo(fence, before, side);
                    self.log_monitor_crossing(&before, &after);
                }
                self.schedule_save();
                self.apply_auto_height(fence);
                // Another fence moved or resized: the desktop-arranged one flows around it.
                self.arrange_desktop_fence();
                self.sync_light();
                self.dock_arrived(fence);
                if self.docked_at(fence).is_some() || self.dock_edges.contains_key(&fence) {
                    self.arrange_strips();
                }
            }
            Command::ToolShownChanged => {
                self.sync_light();
                // A page coming back from hidden may now sit under a maximised window again.
                self.sync_web_occlusion();
            }
            Command::FenceDropped(fence) => self.move_out_of_overlap(fence),
            Command::GlideEnded(fence) => {
                tracing::debug!(%fence, "glide ended: auto height fits the fence where it stands");
                self.apply_auto_height(fence);
            }
            Command::ToggleRollUp(fence) => self.toggle_roll(fence),
            Command::ToggleView(fence) => self.toggle_view(fence),
            Command::RolledWidthStale(fence) => self.apply_auto_height(fence),
            Command::FitToContent(fence) => {
                self.fit_to_content_by_user(fence, "bottom edge double-click")
            }
            Command::CommitExpanded(fence) => {
                if let Some(w) = self.fences.get(&fence) {
                    w.commit_expanded();
                }
                if let Some(f) = self.state.fence_mut(fence) {
                    f.rolled_up = false;
                }
                self.state.mark_dirty();
                self.schedule_save();
                // A committed peek keeps whatever height the peek had; apply the auto-height
                // rule like every other path that expands a fence.
                self.apply_auto_height(fence);
                // 像桌面一样排列: the fence now rests open, the loose icons flow around it.
                self.arrange_desktop_fence();
            }
            Command::LaunchItem { item, from, inside } => self.launch(item, from, inside),
            Command::LaunchItems { items, from } => self.launch_many(items, from),
            Command::RunAsAdmin { fence, items } => self.run_as_admin(fence, &items),
            Command::MoveItems { items, to, at } => {
                let at = at.map(|i| self.unfiltered_index(to, i));
                let coming = self.dropped_files_paths(&items, to);
                self.move_items_at(&items, to, at);
                let selected = self.show_dropped(&items, to);
                self.dropped_files_coming(to, coming, selected);
            }
            Command::ReorderItems {
                fence,
                items,
                index,
            } => self.reorder_items(fence, &items, index),
            Command::DropIntoFolder {
                paths,
                folder,
                fence,
                mode,
            } => self.transfer_files_into_folder(paths, folder, fence, mode),
            Command::DragOutFinished => {
                // The shell performs the file operation itself, often asynchronously: what is
                // not on the desktop yet arrives through the folder watcher a moment later.
                let report = self.sync_desktop_if_available("drag out");
                self.route_pending_creation();
                self.refresh_portals();
                if report.changed() {
                    tracing::info!(?report, "desktop resynced right after the drag-out");
                    self.refresh_all();
                    self.schedule_save();
                }
            }
            Command::PortalEnter { fence, path } => self.portal_enter(fence, &path),
            Command::PortalUp(fence) => self.portal_up(fence),
            Command::PortalForward(fence) => self.portal_forward(fence),
            Command::FocusNextFence { from, back } => self.focus_next_fence(from, back),
            Command::OpenPortalFolder(fence) => self.open_portal_folder(fence, "title glyph"),
            Command::PortalPointerIn(fence) => {
                self.portal_pointer_in(fence);
                self.smart_pointer_in(fence);
            }
            Command::PointerLeftFence(fence) => self.resort_after_pointer_left(fence),
            Command::SwitchTab { host, tab } => self.switch_tab(host, tab),
            Command::SetColumnWidths { fence, widths } => {
                self.state.set_column_widths(fence, widths);
                self.schedule_save();
            }
            Command::MergeHint { target, at } => {
                for w in self.fences.values() {
                    w.set_merge_hint(!target.0.is_null() && w.hwnd() == target, at);
                }
            }
            // 像桌面一样排列 has no tab strip: nothing merges into it, and it merges into nothing.
            Command::MergeFence { fence, into, .. }
                if self
                    .fences
                    .get(&self.state.host_of(fence))
                    .is_some_and(|w| w.is_desktop_arranged())
                    || self
                        .fence_of_hwnd(into)
                        .and_then(|h| self.fences.get(&h))
                        .is_some_and(|w| w.is_desktop_arranged()) =>
            {
                tracing::info!("merge with the desktop-arranged 「桌面」 ignored");
                for w in self.fences.values() {
                    w.set_merge_hint(false, (0, 0));
                }
            }
            Command::MergeFence { fence, into, at } => {
                // The slot the gap sat at (read before the hints — and the gap — are cleared).
                let host = self.fence_of_hwnd(into);
                let index = host
                    .and_then(|h| self.fences.get(&h))
                    .map(|w| w.merge_slot_at(at));
                for w in self.fences.values() {
                    w.set_merge_hint(false, (0, 0));
                }
                // The dragged window's tabs in their order (attach_tab adds them in storage
                // order, which may interleave them with the target's tabs).
                let moved = self.state.tabs_of(fence);
                if let Some(host) = host
                    && host != fence
                    && self.state.attach_tab(fence, host)
                {
                    if let Some(index) = index {
                        // Land where the gap was, so the neighbours do not move again, and
                        // keep the dragged window's tabs together in their order. First to
                        // the end in order (a host without a hand-made order lists them in
                        // creation order, possibly ahead of the gap), then into the gap.
                        for tab in &moved {
                            self.state.reorder_tab(host, *tab, usize::MAX);
                        }
                        for (k, tab) in moved.iter().enumerate() {
                            self.state.reorder_tab(host, *tab, index.saturating_add(k));
                        }
                    }
                    self.resync_windows();
                    self.apply_fence_view(host);
                    if let Some(w) = self.fences.get(&host) {
                        self.queue.push(Command::RaiseFence(w.hwnd()));
                    }
                    // Dropped there by the user's drag (the CLI passes no pointer position):
                    // Ctrl+Z takes the merge back. The dragged window had the keyboard and is
                    // gone now: the window it joined takes it, or that Ctrl+Z would go to the
                    // desktop and undo a file operation there.
                    if at.0 != i32::MIN {
                        self.note_merge_for_undo(fence, &moved);
                        self.give_keyboard(host, "a fence merged into it");
                    }
                    self.schedule_save();
                }
            }
            Command::DetachTab {
                tab,
                x,
                y,
                from_drag,
            } => {
                if let Some(change) = self.detach_tab(tab, x, y, from_drag) {
                    self.note_split_for_undo(change, from_drag);
                }
            }
            Command::CancelDetach { change } => {
                self.drop_split_step(change.tab);
                self.cancel_tab_detach(*change);
            }
            Command::ReorderTab { host, tab, to } => self.reorder_tab(host, tab, to),
            Command::DesktopCellsPlaced { fence } => {
                // The icons of 「桌面」 itself (not a folder opened inside it), as its window
                // placed them last.
                if self
                    .state
                    .fence(fence)
                    .is_some_and(|f| f.free_placement && f.desktop_layout)
                    && self.state.portal_path(fence).is_none()
                    && let Some((from, cells)) = self
                        .fences
                        .get(&fence)
                        .and_then(|w| w.desktop_free_changes())
                    && self.state.place_desktop_cells(fence, &from, &cells)
                {
                    // Icons a fence was let go on a moment ago: Ctrl+Z of that move knows them.
                    self.note_displaced_for_undo(fence, &from, &cells);
                    // New icons took their cells: a right-click before them was for them, the
                    // next new ones take the first free cells again.
                    if cells.iter().any(|(id, _)| !from.contains_key(id))
                        && let Some((until, used)) = self.desktop_menu_at.take()
                    {
                        tracing::debug!("desktop menu's click used by the new icons");
                        // A drop of several files (a copy writes them one after another):
                        // the place stands for the ones still to come.
                        let now = Instant::now();
                        match self.desktop_drop_at {
                            Some((end, pt))
                                if (pt.x, pt.y) == (used.x, used.y) && now < until && now < end =>
                            {
                                tracing::debug!(
                                    ?pt,
                                    "files let go on the bare desktop: the place stands for the next ones of the drop"
                                );
                                self.desktop_menu_at =
                                    Some(((now + dnd::DROP_PLACE_FOR).min(end), pt));
                            }
                            _ => self.desktop_drop_at = None,
                        }
                    }
                    self.schedule_save();
                    // The window's copy of the saved cells catches up (it placed them so).
                    self.arrange_desktop_fence();
                }
                // What the desktop menu's 新建 made has its cell now (GitHub #314).
                if let Some((due, item, since)) = self.name_box_due.take() {
                    if due == fence && since.elapsed() < Duration::from_secs(5) {
                        self.name_box_after_menu(fence, item);
                    } else {
                        tracing::info!(%due, placed = %fence, "name box of a new desktop item not opened: its cell came late or for another fence");
                    }
                }
            }
            Command::DesktopIconsAtRest => self.arrange_desktop_fence(),
            Command::MoveItemsToInbox { items, at } => {
                // Let go a few pixels beside a fence (in the strip between two fences, just
                // past an edge): the user aimed at that fence, the icons go into it.
                let beside = at
                    .as_ref()
                    .filter(|at| at.bare)
                    .and_then(|at| self.fence_beside(at.cursor));
                match beside {
                    Some(to) => {
                        self.move_items_at(&items, to, None);
                        self.show_dropped(&items, to);
                    }
                    None => self.move_items_to_inbox(&items, at),
                }
            }
            // Dropped on a smart fence's tab (its window refuses drops already): no file is moved
            // to the desktop for a fence that would not show it.
            Command::ExternalDrop { to, .. }
            | Command::ExternalUrlDrop {
                to, folder: None, ..
            } if self.state.portal_path(to).is_none()
                && self.state.fence(to).is_some_and(|f| !f.holds_items()) =>
            {
                tracing::info!(fence = %to, "drop refused: the fence holds no items");
            }
            Command::ExternalDrop {
                paths,
                to,
                mode,
                place,
            } if self.state.portal_path(to).is_some() => {
                let on_share = |d: PathBuf| crate::state::on_share(&d);
                if place.is_none() {
                    // A paste keeps its own record of the names (`paste_into`).
                    let running = self.fileops_running;
                    self.transfer_files_into_portal(paths, to, mode);
                    self.pasted_carried_by_last_op(to, running);
                } else if self.state.portal_path(to).is_some_and(on_share) {
                    self.ask_share_for_drop(to, paths, mode);
                } else {
                    self.drop_into_portal(paths, to, mode, None);
                }
            }
            Command::ExternalDrop {
                paths,
                to,
                mode: TransferMode::Link,
                place,
            } => {
                // Create shortcut: the .lnk lands on the desktop and goes straight into `to`
                // (a PendingRoute bypasses the rules), the originals stay where they are.
                if let Some(desktop) = shell::user_desktop() {
                    let made = self.create_shortcuts_in(&paths, &desktop);
                    // One step of Ctrl+Z, like a new folder: the shortcuts go again.
                    self.note_created_for_undo(made.clone());
                    if place.is_some() {
                        self.dropped_files_expected(to, made.clone(), Vec::new(), &made, place);
                    }
                    for path in made {
                        self.pending_routes.push(PendingRoute {
                            fence: to,
                            path,
                            since: Instant::now(),
                            rename: false,
                        });
                    }
                    let report = self.sync_desktop_if_available("shortcut drop");
                    self.route_pending_creation();
                    if report.changed() {
                        self.refresh_all();
                        self.schedule_save();
                    }
                }
            }
            Command::ExternalDrop {
                paths,
                to,
                mode,
                place,
            } => {
                let copy = mode == TransferMode::Copy;
                let desktop_dirs: Vec<PathBuf> = [shell::user_desktop(), shell::public_desktop()]
                    .into_iter()
                    .flatten()
                    .collect();
                let mut ids = Vec::new();
                let mut foreign = Vec::new();
                // The desktop files among them: selected too when a drop brought them.
                let mut here = Vec::new();
                for p in paths {
                    if let Some(id) = self.state.item_by_path(&p) {
                        here.push(p);
                        ids.push(id);
                    } else if p
                        .parent()
                        .is_some_and(|parent| desktop_dirs.iter().any(|d| d == parent))
                    {
                        // On the desktop but not yet synced: sync then retry. A listing that
                        // was read before the file came is older than this sync.
                        let entries = shell::enumerate_desktop();
                        self.state.sync_desktop(&entries);
                        self.desktop_syncs += 1;
                        if let Some(id) = self.state.item_by_path(&p) {
                            ids.push(id);
                        }
                    } else {
                        foreign.push(p);
                    }
                }
                if !foreign.is_empty() {
                    // Like Fences: dropping a file from elsewhere onto a fence moves it to the
                    // desktop and puts it in that fence (a PendingRoute bypasses the rules).
                    if let Some(desktop) = shell::user_desktop() {
                        // A desktop file of the same name is not the one being dropped: a
                        // route would move it into `to` as soon as any watcher batch arrives,
                        // before the conflict dialog is even answered.
                        let (same_name, routed): (Vec<PathBuf>, Vec<PathBuf>) = foreign
                            .iter()
                            .filter_map(|p| shell::transferred_name(p).map(|n| desktop.join(n)))
                            .partition(|p| self.state.live_item_by_path(p).is_some());
                        // One of those that the user lets Windows replace is the dropped file
                        // from then on: it follows into `to` when the operation is done.
                        for path in &routed {
                            self.pending_routes.push(PendingRoute {
                                fence: to,
                                path: path.clone(),
                                since: Instant::now(),
                                rename: false,
                            });
                        }
                        if place.is_some() {
                            let expected = routed.iter().chain(&here).cloned().collect();
                            self.dropped_files_expected(
                                to,
                                expected,
                                same_name.clone(),
                                &routed,
                                place,
                            );
                        } else if let Some(p) = self.pasted.as_mut().filter(|p| p.fence == to) {
                            // A paste keeps its own record (`paste_into`): the names taken on
                            // the desktop wait there too.
                            p.paths.retain(|path| !same_name.iter().any(|s| s == path));
                            p.held.extend(same_name.iter().cloned());
                        }
                        let owner = self.window_for(to).map(|w| w.hwnd());
                        let running = self.fileops_running;
                        self.start_fileop(FileOp {
                            paths: foreign,
                            dest: desktop,
                            copy,
                            rename_on_collision: false,
                            owner,
                            then: FileOpThen::ToDesktop {
                                routed,
                                copy,
                                what: "dropped files placed on the desktop",
                                to,
                                same_name,
                                made: Default::default(),
                            },
                        });
                        self.pasted_carried_by_last_op(to, running);
                    }
                }
                if !ids.is_empty() {
                    // Desktop icons pasted (after a cut) or dropped into `to`: a step of
                    // Ctrl+Z, like icons dragged between fences. Dropped between the icons of
                    // a 手动 fence (dragged out of a window of the Desktop folder), they go
                    // to that place.
                    if place.is_some() && self.pasted.as_ref().is_none_or(|p| p.fence != to) {
                        self.dropped_files_expected(to, here, Vec::new(), &[], None);
                    }
                    self.move_items_at(&ids, to, place.and_then(|p| p.at));
                    if place.is_some() {
                        self.select_pasted();
                    }
                }
            }
            Command::NewDesktopIconsAt { pt, guessed } => {
                if let Some(to) = self.fence_beside((pt.x, pt.y)) {
                    // Let go a few pixels beside a fence (in the strip between two fences,
                    // just past an edge): the user aimed at that fence, as with icons of our
                    // own (`fence_beside`). The files that are new on the desktop in the next
                    // seconds go into it (`on_fs_changed`).
                    tracing::debug!(
                        ?pt,
                        guessed,
                        fence = %to,
                        "files let go on the bare desktop beside a fence: the new files of the next seconds go into it"
                    );
                    let now = Instant::now();
                    self.beside_drop = Some(BesideDrop {
                        fence: to,
                        until: now + dnd::DROP_PLACE_FOR,
                        end: now + dnd::DROP_CLAIM_MAX,
                        downloads: false,
                        claimed: Vec::new(),
                    });
                    // The place of an earlier drop on the bare desktop is not for these files.
                    if let Some((_, old)) = self.desktop_drop_at.take()
                        && self
                            .desktop_menu_at
                            .is_some_and(|(_, at)| (at.x, at.y) == (old.x, old.y))
                    {
                        self.desktop_menu_at = None;
                    }
                } else {
                    tracing::debug!(
                        ?pt,
                        guessed,
                        "files let go on the bare desktop: their new icons go where they were let go"
                    );
                    // An earlier drop beside a fence no longer claims what comes now.
                    self.beside_drop = None;
                    // A guess is good for the drop it was made for: a few seconds, where the
                    // desktop menu's click stands for half a minute.
                    let now = Instant::now();
                    let stands = if guessed {
                        dnd::DROP_PLACE_FOR
                    } else {
                        fences::MENU_PLACE_FOR
                    };
                    self.desktop_menu_at = Some((now + stands, pt));
                    self.desktop_drop_at = Some((now + dnd::DROP_CLAIM_MAX, pt));
                }
            }
            Command::ExternalUrlDrop {
                url,
                name,
                to,
                folder,
                place,
            } => self.create_url_shortcut(url, name, to, folder, place),
            Command::ShellDrop {
                to,
                landed,
                on_desktop,
                downloads,
                place,
            } => self.shell_drop_landed(to, landed, on_desktop, downloads, place),
            Command::PluginDrop {
                fence,
                paths,
                text,
                url,
                row,
                point,
            } => self.plugin_dropped(fence, paths, (text, url), (row, point)),
            Command::PluginDragEnded {
                fence,
                row,
                dropped,
            } => self.plugin_drag_ended(fence, row, dropped),
            Command::FenceMenu { fence, x, y } => self.show_fence_menu(fence, x, y),
            Command::HeaderMenu { fence, x, y } => self.show_header_menu(fence, x, y),
            Command::ItemMenuPressed { items, lead, x, y } => {
                self.item_menu_pressed(&items, lead, (x, y))
            }
            Command::ItemMenu {
                fence,
                items,
                lead,
                x,
                y,
                keys,
            } => self.show_item_menu(fence, items, lead, (x, y), keys),
            Command::ClipboardVerb { fence, items, cut } => {
                let items = self.with_loose_selection(fence, items);
                self.clipboard_verb(fence, &items, cut)
            }
            Command::Paste { fence } => self.paste_into(fence),
            Command::NewFolder { fence } => self.create_desktop_item(fence, true),
            Command::StepIconSize { fence, larger } => self.step_icon_size(fence, larger),
            Command::ItemProperties { fence, items } => self.show_properties(fence, &items, None),
            // F5 in a smart fence runs its search again.
            Command::RefreshFence(fence) if self.state.smart_spec(fence).is_some() => {
                self.run_smart(fence, "f5")
            }
            Command::RefreshFence(fence) => self.manual_refresh(fence),
            Command::RenameFence { fence, title } => {
                self.end_item_rename_visuals();
                let title = title.trim();
                if !title.is_empty() {
                    self.state.rename_fence(fence, title);
                    self.refresh_fence(fence);
                    self.schedule_save();
                    self.push_settings_state();
                }
                if let Some(w) = self.window_for(fence) {
                    w.redraw();
                }
                crate::rename::close_when_drawn(&self.ctx.stack, self.control.hwnd());
                self.roll_tip_after_name_box();
            }
            Command::FocusFence(fence) => {
                self.give_keyboard(fence, "name box or note editor closed")
            }
            Command::DeleteFence(fence) => self.delete_fence(fence),
            Command::NewFence { x, y } => self.new_fence_near(x, y),
            Command::NewFenceFromDesktopMenu => self.new_fence_from_desktop_menu(),
            Command::NewNote { x, y } => self.new_note_near(x, y),
            Command::NewClock { x, y } => self.new_clock_near(x, y),
            Command::OpenSmartEditor { fence, x, y, by } => {
                self.open_smart_editor(fence, (x, y), by)
            }
            Command::SmartResults { kind, bytes } => self.on_smart_results(kind, &bytes),
            Command::OpenFenceFilter(fence) => self.open_fence_filter(fence, "ctrl+f", false),
            Command::TypeFenceFilter(fence, text) => self.type_fence_filter(fence, &text),
            Command::FilterKeyToFence(fence, key) => self.filter_key_to_fence(fence, key),
            Command::AcceptFenceFilter(fence) => self.accept_fence_filter(fence),
            Command::WatchTypedFilter => self.watch_typed_filter(),
            Command::FenceFilterText { fence, text } => {
                self.set_fence_filter(fence, text, "filter box")
            }
            Command::FenceFilterClosed(fence) => {
                tracing::info!(%fence, filtered = self.fence_filter(fence).is_some(), "filter box closed");
                self.sync_filter_view(fence);
                let host = self.state.host_of(fence);
                // In a tab strip the tab's caption names a filter that stays (`filter_title`).
                if let Some(w) = self.fences.get(&host) {
                    w.set_tabs(self.tab_views(host), self.state.active_tab_of(host));
                }
                self.apply_portal_deco(host);
                self.apply_auto_height(fence);
                self.reconcile_fence_activation();
                self.watch_typed_filter();
            }
            Command::ClearFenceFilter(fence) => {
                self.set_fence_filter(fence, String::new(), "esc in the fence, or another tab")
            }
            Command::StartWebFence(host) => self.start_web_fence(host),
            Command::WebCall {
                page,
                id,
                call,
                args,
            } => self.web_call(page, id, call, args),
            Command::WebNotification { fence, title, body } => {
                self.plugin_notify(fence, &title, &body, false)
            }
            Command::WebPageFailed { page, failure } => self.web_page_failed(page, failure),
            Command::HostBrowserGone(hwnd) => self.host_browser_gone(hwnd),
            Command::WebPageReload { page, uri } => self.reload_web_page(page, uri),
            Command::EditNote { fence, caret } => self.edit_note(fence, caret),
            Command::NoteEditState {
                fence,
                text,
                anchor,
                active,
            } => self.note_edit_state(fence, text, anchor, active),
            Command::NoteCaretBlink { fence, on } => {
                // Only in the window that shows the note: a blink queued before a switch
                // to another tab would set the caret of the fence shown now.
                let shows = self.window_for(fence).filter(|w| w.active_fence() == fence);
                if let Some(w) = shows {
                    w.set_note_caret_on(on);
                    // The note was scrolled by the wheel, or its fence was pushed aside,
                    // since the caret was placed: the editor's control (and with it the
                    // input method's window) follows the caret as it is drawn now. Nothing
                    // moves when the place is the same.
                    if let Some((x, top, _)) = w.note_caret_screen() {
                        crate::note_edit::place_caret(fence, x, top);
                    }
                }
            }
            Command::NoteCaret {
                fence,
                offset,
                extend,
                word,
            } => crate::note_edit::set_caret(fence, offset, extend, word),
            Command::NoteCaretLine { fence, dir, extend } => {
                let to = self
                    .window_for(fence)
                    .filter(|w| w.active_fence() == fence)
                    .and_then(|w| w.note_offset_vertical(dir));
                if let Some(offset) = to {
                    crate::note_edit::set_caret(fence, offset, extend, false);
                }
            }
            Command::NoteEditMenu { x, y } => crate::note_edit::text_menu(x, y),
            Command::ToggleNoteLine { fence, line } => {
                let before = self.state.note_text(fence).map(str::to_string);
                self.toggle_note_line(fence, line);
                self.plugin_note_changed(fence, before);
            }
            Command::MoveNoteLine { fence, from, to } => {
                let before = self.state.note_text(fence).map(str::to_string);
                self.move_note_line(fence, from, to);
                self.plugin_note_changed(fence, before);
            }
            Command::OpenNoteLink { fence, line, start } => self.open_note_link(fence, line, start),
            // A stopped web page's rows go to the web layer first: its main.js may still run.
            Command::ScriptRowClicked {
                fence,
                target,
                fraction,
                dragging,
                double,
            } => {
                let (row, cell) = (target.row, target.cell);
                if self.web_row_clicked(fence, row, cell) {
                } else if self.light_runs(fence) {
                    self.plugin_row_clicked(fence, target, fraction, dragging, double)
                } else {
                    self.script_row_clicked(fence, target, fraction, dragging, double)
                }
            }
            Command::ScriptPressCancelled { fence } => self.plugin_press_cancelled(fence),
            Command::PluginLineTyped {
                fence,
                target,
                text,
            } => self.plugin_line_typed(fence, target, text),
            Command::PluginPointer {
                fence,
                target,
                up,
                at,
                keys,
            } => self.plugin_pointer(fence, target, up, at, keys),
            Command::PluginKey {
                fence,
                key,
                keys,
                repeat,
            } => {
                let data = serde_json::json!({ "key": key, "ctrlKey": keys[0], "shiftKey": keys[1],
                    "altKey": keys[2], "repeat": repeat });
                self.plugin_event(fence, "keydown", data)
            }
            Command::PluginContextMenu { fence, row } => {
                self.plugin_event(fence, "contextmenu", serde_json::json!({ "id": row }))
            }
            Command::PluginReorder {
                fence,
                target,
                before,
            } => self.plugin_reordered(fence, target, before),
            Command::ScriptPicturesReady { fence, serial } => self.rows_ready(fence, serial),
            Command::FenceInkChanged { fence, light_text } => {
                self.script_ink_changed(fence, light_text);
                self.plugin_ink_changed(fence, light_text)
            }
            Command::PluginLineClosed {
                fence,
                target,
                text,
                submit,
            } => self.plugin_line_closed(fence, target, text, submit),
            Command::PluginHover { fence, row } => self.plugin_hover(fence, row),
            Command::PluginLineMoved { fence, row } => self.plugin_line_moved(fence, row),
            Command::PluginBoxMenu { fence, at } => self.plugin_box_menu(fence, at),
            Command::EndPluginBox => {
                for w in self.fences.values() {
                    w.box_close("a press in another fence");
                }
            }
            Command::PluginWheel {
                fence,
                target,
                steps,
            } => self.plugin_wheel(fence, target, steps),
            Command::EmptyActionClicked { fence } => self.smart_everything_clicked(fence),
            Command::EndNoteEdit => crate::note_edit::end_active(true),
            Command::NoteEdited { fence, text } => {
                let before = self.state.note_text(fence).map(str::to_string);
                self.note_edited(fence, &text);
                self.plugin_note_changed(fence, before);
            }
            Command::NewFenceRect(rect) => self.offer_new_fence(rect),
            Command::DesktopSpillClicked { items } => self.spill_to_new_fence(items),
            Command::MarqueeOffer(event) => self.on_marquee_offer(event),
            Command::DesktopMarquee(event) => self.on_desktop_marquee(event),
            Command::ClearFenceSelection => self.set_fence_selection(Vec::new()),
            Command::CancelCut => self.cancel_cut(),
            Command::EndItemSelection { except } => self.end_item_selection(except),
            Command::MenuStarted(owner) => {
                if let Some(a) = self.anchor.borrow_mut().as_mut() {
                    a.on_menu_started(owner);
                }
            }
            Command::RaiseForHover(hwnd) => {
                let beside = (self.can_raise_hover_front(hwnd)).then(|| self.strips_beside(hwnd));
                if let Some(a) = self.anchor.borrow_mut().as_mut() {
                    a.raise_for_hover(hwnd, beside.as_deref());
                }
            }
            Command::ResumeHoverFront(hwnd) => {
                if self.can_raise_hover_front(hwnd) {
                    let beside = self.strips_beside(hwnd);
                    if let Some(a) = self.anchor.borrow_mut().as_mut() {
                        a.raise_hover_front(hwnd, &beside);
                    }
                }
            }
            Command::DockEdgeRested(fence) => self.dock_edge_rested(fence),
            Command::RolledFrontChanged => self.sync_rolled_front(),
            Command::DockedShown => {
                self.show_dock_edges();
                for w in self.fences.values() {
                    w.sync_strip();
                }
            }
            Command::ZoomEnded(fence) => self.apply_auto_height(fence),
            Command::DropRoomResized(fence) => self.follow_drop_room(fence),
            Command::FirstRowsDrawn(fence, height) => self.fit_first_rows(fence, height),
            Command::EndHoverRaise(hwnd) => {
                if let Some(a) = self.anchor.borrow_mut().as_mut() {
                    a.end_hover_raise(hwnd);
                }
            }
            Command::EndHoverFront(hwnd) => {
                if let Some(a) = self.anchor.borrow_mut().as_mut() {
                    a.end_hover_front(hwnd);
                }
                self.sync_rolled_front();
            }
            Command::RaiseFence(hwnd) => {
                if let Some(a) = self.anchor.borrow_mut().as_mut() {
                    a.raise_fence(hwnd);
                }
                self.note_window_order();
                // 对话框跳转: a pressed folder fence is where the next jump goes.
                if self.state.config.settings.tools.dialog_jump
                    && let Some(host) = self.fence_of_hwnd(hwnd)
                    && let Some(dir) = self.state.portal_path(self.state.active_tab_of(host))
                {
                    crate::dialog_jump::note_folder(&dir);
                }
            }
            Command::SortColumn { fence, sort } => {
                // Explorer: clicking the active column flips the direction.
                if let Some(f) = self.state.fence(fence) {
                    let reverse = f.view.sort == sort && !f.view.reverse;
                    self.state.set_sort(fence, sort);
                    self.state.set_reverse(fence, reverse);
                    self.refresh_fence(fence);
                    self.schedule_save();
                }
            }
            Command::BeginFenceRename(fence) => self.begin_rename_after_fade(fence),
            Command::EditFenceName(fence) => self.begin_rename(fence),
            Command::RenameItem {
                fence,
                item,
                selection: true,
            } => {
                let items = self.window_for(fence).map(|w| w.selected_items());
                self.rename_items(fence, item, items.unwrap_or_default());
            }
            Command::RenameItem { fence, item, .. } => self.begin_item_rename(fence, item),
            Command::RenameItemCommit {
                item,
                rest,
                name,
                restore_focus,
            } => {
                self.ext_change_asked = None;
                // A changed extension is taken only with the Enter that confirmed it under the
                // box. A box that closes another way (a click elsewhere, also after the first
                // Enter) changed it without that: it comes back with the name and the reason,
                // or, when it cannot (another program is in front, the second click elsewhere),
                // the name is not taken and a notice says why.
                let confirmed = (self.ext_change_confirmed.take())
                    .is_some_and(|(i, n)| i == item && n == name.trim());
                // Several icons keep their own extensions, whatever was typed.
                let single = rest.is_empty();
                let unconfirmed =
                    single && !confirmed && self.extension_change(item, &name).is_some();
                if restore_focus.is_some() {
                    // Enter took a name: "once per name" (`reopen_refused_name`) ended with
                    // this box.
                    self.refused_reopened = None;
                }
                // The icon was drawn with its old name here, for the 3 ms until its file had the new
                // one: that name stood on the screen for a frame after the box had gone.
                self.name_awaited = (!unconfirmed).then_some(item);
                self.end_item_rename_visuals();
                // Where the icon is before it gets its new name: in a folder fence the
                // renamed file is another item.
                let keyboard = restore_focus.map(|fence| (fence, self.item_probe(fence, item)));
                // Closed by a click elsewhere over a name that cannot be taken: the box
                // comes back with the name instead of dropping it.
                let reopened = (restore_focus.is_none() || unconfirmed)
                    && self.reopen_refused_name(item, &rest, &name);
                let mut asked = false;
                if !reopened {
                    if unconfirmed {
                        tracing::info!(%item, "name box closed over a changed extension without the Enter that confirms it: the name is not taken");
                        self.toast(
                            pecofence_core::i18n::text(
                                "名称没有改：新名称改了扩展名，需要在名称框里按 Enter 确认。",
                            )
                            .to_string(),
                        );
                    } else if single {
                        asked = self.rename_item_file(item, &name);
                    } else {
                        asked = self.rename_group(item, rest, &name);
                    }
                    self.after_item_name_box(keyboard, "item name box committed");
                }
                if !asked {
                    self.show_awaited_name();
                } else if self.name_awaited.is_some() {
                    // A slow disk or server: the icon has a name again, the one it has so far.
                    window::set_timer(self.control.hwnd(), TIMER_NAME_AWAITED, 250);
                }
            }
            Command::ItemRenameCancelled {
                fence,
                item,
                restore_focus,
            } => {
                self.ext_change_asked = None;
                self.ext_change_confirmed = None;
                // Esc gave the name up: typed again in a later name box, a refused name comes
                // back again after a click elsewhere (it was remembered as "came back once
                // already", and the later box dropped it with a notification).
                self.refused_reopened = None;
                self.end_item_rename_visuals();
                for w in self.fences.values() {
                    w.redraw();
                }
                self.roll_tip_after_name_box();
                let keyboard = restore_focus.then(|| (fence, self.item_probe(fence, item)));
                self.after_item_name_box(keyboard, "item name box cancelled");
            }
            // Under the name box, which stays open; a Windows notification if it is gone.
            Command::RenameItemInvalid => {
                let why =
                    pecofence_core::i18n::text("名称不能为空，也不能包含 \\ / : * ? \" < > |");
                if !crate::rename::show_hint(why) {
                    self.invalid_name_toast();
                }
            }
            // Enter in an icon's name box: a name that cannot be taken keeps the box open, with
            // the reason under it where the user is looking; any other closes and commits.
            // The command can wait while the App is busy: what is checked and then taken is the
            // text of that icon's box as it is now, and an Enter whose box has closed meanwhile
            // (or was replaced by another icon's) takes nothing.
            Command::RenameItemEnter { item, name } => {
                match crate::rename::active_item_text(item) {
                    None => {
                        tracing::info!(%item, "Enter of a name box that is no longer the open one: nothing is taken");
                    }
                    Some(text) => {
                        if text != name {
                            tracing::info!(%item, "name box: its text changed since Enter, the text it holds now is checked");
                        }
                        self.name_box_enter(item, &text);
                    }
                }
            }
            Command::EndItemRename { commit } => crate::rename::end_active(commit),
            Command::DeleteItems {
                fence,
                items,
                permanent,
            } => {
                let items = self.with_loose_selection(fence, items);
                self.delete_items(fence, &items, permanent)
            }
            Command::DeviceLost => self.recover_device(),
            Command::TogglePeek => self.toggle_peek(),
            Command::EndPeek(reason) => self.end_peek(reason),
            Command::PeekKeyboardLeft => self.peek_keyboard_left(false),
            Command::PeekDragStarted => self.peek_drag(true),
            Command::DragOverDesktop { pt } => {
                let title = self
                    .fence_near(pt)
                    .filter(|near| near.3)
                    .and_then(|near| self.state.fence(near.2))
                    .map(|f| f.title.clone());
                *self.ctx.behavior.drag_beside.borrow_mut() = Some((pt, title));
            }
            Command::PeekDragEnded { elsewhere: true } => {
                self.end_peek("file dropped on another window")
            }
            Command::PeekDragEnded { elsewhere: false } => self.peek_drag(false),
            Command::PeekDropElsewhere => self.end_peek_for_drop(),
            Command::PeekKeysToFence => self.peek_keys_to_fence(),
            Command::PeekSearchType(text) => self.peek_search_type(&text),
            Command::PeekSearchChanged => self.update_peek_search(),
            Command::PeekSearchFaded => crate::peek_search::drop_faded(),
            Command::PeekSearchStep(step) => self.step_search_row(step),
            Command::PeekSearchPage(pages) => self.page_search_row(pages),
            Command::PeekSearchScroll(rows) => self.scroll_search_rows(rows),
            Command::PeekSearchOpen => self.open_search_row(self.search.sel),
            // The box counts the rows it shows.
            Command::PeekSearchOpenRow(row) => {
                if let Some(&index) = self.search.shown.get(row) {
                    self.open_search_row(index);
                }
            }
            Command::PeekSearchOpenFolder => self.open_search_row_folder(),
            Command::PeekSearchActions => self.show_search_actions(None),
            Command::PeekSearchRowMenu { row, x, y } => self.search_row_menu(row, x, y),
            Command::EverythingResults { kind, bytes } => self.on_everything_results(kind, &bytes),
            Command::ApplyRulesNow => {
                let (moved, step) = self.apply_rules_now();
                let shown = step.is_some_and(|id| self.offer_undo_refiled(id, moved));
                if !shown && let Some(t) = &self.tray {
                    // Nothing moved: say that, not "0 items sorted".
                    tracing::debug!(moved, "rules applied from the tray: a notification says so");
                    let text = if moved == 0 {
                        pecofence_core::i18n::text("没有需要整理的项目，图标都已按规则放好。")
                            .to_string()
                    } else {
                        pecofence_core::i18n::format(
                            "已按规则整理 {0} 个项目。",
                            &[moved.to_string()],
                        )
                    };
                    t.show_info("PecoFence", &text, false);
                }
            }
            Command::OpenSettings => self.open_settings(),
            Command::OpenOptionsForFence(fence) => self.open_fence_options(fence),
            Command::RedrawAll => {
                // Also the rename edit's cancel path: the edited label may unfold again.
                self.end_item_rename_visuals();
                for w in self.fences.values() {
                    w.redraw();
                }
                self.roll_tip_after_name_box();
            }
            Command::Quit(reason) => {
                tracing::info!(reason, "quitting");
                self.ask_scripts_to_end();
                self.go_on_after_saves(true);
                if self.state.save_and_wait("quit") {
                    self.note_take_over_saved();
                }
                let hidden = pecofence_platform::shell_icons::desktop_icons_hidden();
                if let Some(a) = self.anchor.borrow_mut().as_mut() {
                    a.release_desktop_icons();
                }
                // The fences go once Explorer has answered, as they did when this thread
                // waited for the answer; the end of the session does not wait.
                if reason == "session end" {
                    self.quit_after_icons(reason, hidden);
                } else {
                    let out = pecofence_platform::shell_icons::toggle_out().is_some();
                    self.after_icons_answer("quit", move |app| {
                        // Asked once more after a wait: a show that could not go out while
                        // a hide was still without its answer goes now, and the marker of
                        // one that Explorer has done since is taken away.
                        if out && let Some(a) = app.anchor.borrow_mut().as_mut() {
                            a.release_desktop_icons();
                        }
                        app.quit_after_icons(reason, hidden)
                    });
                }
            }
            Command::SettingsActivated => self.query_store_startup(),
            Command::WindowGone(hwnd) => {
                // Settings and the editor share one browser: a window that went with its input
                // taken apart from it took the other window's apart too.
                let editor = self.smart_editor.as_ref().map(|ed| ed.hwnd());
                let mut open = self.settings.iter().map(|h| h.hwnd()).chain(editor);
                let other = open.find(|h| *h != hwnd).unwrap_or(hwnd);
                pecofence_platform::hangwatch::join_again(hwnd, other);
                if let Some(h) = self.settings.as_ref().filter(|h| h.hwnd() == hwnd) {
                    // The next open in this run starts where this window was closed.
                    if let Some(at) = h.closed_at() {
                        self.settings_kept.closed_at = Some(at);
                    }
                    self.settings_kept.deleted_snapshot = None;
                    self.settings_kept.restore_undo = None;
                    self.clear_local_preview();
                    self.settings = None;
                    self.set_settings_ring(Vec::new());
                    self.resume_hotkeys();
                }
                self.smart_editor_gone(hwnd);
                self.hosts_going.retain(|h| h.hwnd() != hwnd);
            }
            Command::FadeOutDone(hwnd) => {
                // Dropping the window destroys it (RevokeDragDrop + DestroyWindow).
                self.dying.retain(|w| w.hwnd() != hwnd);
            }
            Command::BrowserStep => self.load_hosts(),
            Command::NamesListed => self.names_listed(),
            Command::SettingsMessage(json) => self.on_settings_message(&json),
            Command::EditorMessage(json) => self.on_editor_message(&json),
            Command::Notice(card, event) => {
                self.on_notice(card, event);
                self.card_keys_settle();
                // It waited while this card was up.
                self.offer_icons_twice("another card gone");
            }
            Command::CardKeys { from } => self.card_takes_keys(from),
            Command::CardKeysBack => self.card_gives_keys_back(),
            Command::Undo => self.undo_last("Ctrl+Z"),
        }
    }

    /// 退出, with Explorer's answer to the show of its icons in (`hidden`: they were hidden
    /// before it was asked).
    fn quit_after_icons(&mut self, reason: &'static str, hidden: bool) {
        // File Explorer shows its icons about a third of a second after it was asked
        // (343 ms with Windows' animations on, measured with 45 icons), and the fences
        // had gone after 167 ms: the desktop was empty in between. The fences stay for
        // `ICONS_BACK_HOLD_MS` first, so that their fade ends after the icons are back.
        let icons_coming = hidden && !pecofence_platform::shell_icons::desktop_icons_hidden();
        let holds = icons_coming
            && reason != "session end"
            && self.ctx.motion.enabled()
            && !self.fences.is_empty();
        tracing::debug!(
            reason,
            icons_coming,
            holds,
            "quit: the fences wait for File Explorer's icons"
        );
        if holds {
            window::set_timer(self.control.hwnd(), TIMER_QUIT_FADE, ICONS_BACK_HOLD_MS);
        } else {
            self.fade_out_and_quit(reason);
        }
    }

    /// Runs `then` once Explorer has answered the show or hide of its desktop icons that is
    /// out; at once when none is out, which is the rule (it answers within the 0.1 s the
    /// anchor waits). The UI thread waited for that answer where this is called, up to 4 s
    /// while Explorer was busy, with every fence standing still; now it goes on, and
    /// `TIMER_ICONS_ANSWER` looks for the answer. `what` (a fixed text) goes to the log.
    pub(super) fn after_icons_answer(
        &mut self,
        what: &'static str,
        then: impl FnOnce(&mut App) + 'static,
    ) {
        // One at a time: what waited before goes on first.
        self.icons_answer_tick(true);
        if pecofence_platform::shell_icons::toggle_out().is_none() {
            return then(self);
        }
        tracing::info!(
            what,
            "desktop icons: Explorer has not answered yet; what follows waits for its answer, the UI thread does not"
        );
        self.icons_then = Some((what, Instant::now(), Box::new(then)));
        window::set_timer(self.control.hwnd(), TIMER_ICONS_ANSWER, 30);
    }

    /// `TIMER_ICONS_ANSWER`: what waits for Explorer's answer goes on when the answer is in,
    /// after `ICONS_ANSWER_WAIT` without one, or `now`.
    fn icons_answer_tick(&mut self, now: bool) {
        let out = pecofence_platform::shell_icons::toggle_out().is_some();
        let waits = |(_, since, _): &IconsThen| out && since.elapsed() < ICONS_ANSWER_WAIT;
        if !now && self.icons_then.as_ref().is_some_and(waits) {
            return;
        }
        window::kill_timer(self.control.hwnd(), TIMER_ICONS_ANSWER);
        if let Some((what, since, then)) = self.icons_then.take() {
            tracing::info!(
                what,
                answered = !out,
                waited_ms = since.elapsed().as_millis() as u64,
                "desktop icons: what waited for Explorer's answer goes on"
            );
            then(self);
        }
    }

    /// The session did not end after all: hide the real desktop icons again if the setting
    /// wants them hidden (WM_QUERYENDSESSION restored them, as for a real logoff).
    fn shutdown_cancelled(&mut self) {
        tracing::info!("shutdown cancelled");
        if self.state.config.settings.hide_real_icons
            && !self.no_hide_icons
            && !self.windows_desktop
            && let Some(a) = self.anchor.borrow_mut().as_mut()
        {
            a.request_hide_desktop_icons();
        }
    }

    /// Explorer (re)started: the new Explorer knows nothing of the old shell change
    /// registration. Its id is not deregistered: the new Explorer may have handed the same
    /// number to another program, or to one of its own views. Should the old registration
    /// still be alive, the duplicate notices merge in the same 60 ms batch.
    fn renew_shell_watch(&mut self) {
        std::mem::forget(self._shell_watch.take());
        self._shell_watch =
            ShellChangeWatch::register_desktop(self.control.hwnd(), WM_APP_SHELL_CHANGED)
                .map_err(|e| tracing::warn!(error = %e, "shell change notifications unavailable"))
                .ok();
    }

    /// Whether the icon belongs in the notification area now: 「显示托盘图标」, and whatever it
    /// says in the two states whose notice sends the user to the icon's menu: the item menus
    /// are without their Windows part (the entry that brings it back is there), and Peek has
    /// no shortcut that works (速览所有栅栏 is there).
    fn tray_wanted(&self) -> bool {
        self.state.config.settings.show_tray_icon
            || self.windows_menu_off()
            || self.peek_without_shortcut()
    }

    /// Adds or removes the icon after the setting, or what else decides, changed. Nothing to
    /// change leaves the icon alone: it may be there for a notification.
    pub(super) fn apply_tray_wanted(&self, why: &'static str) {
        let Some(t) = &self.tray else {
            return;
        };
        let wanted = self.tray_wanted();
        if wanted == t.wanted() {
            return;
        }
        tracing::info!(
            shown = wanted,
            setting = self.state.config.settings.show_tray_icon,
            menus_wait = self.windows_menu_off(),
            peek_without_shortcut = self.peek_without_shortcut(),
            why,
            "tray icon shown or hidden"
        );
        t.set_wanted(wanted, TRAY_RETRY_MS);
    }

    /// A notification went away: an icon that was only there for it leaves again.
    fn tray_balloon_gone(&self) {
        if let Some(t) = &self.tray {
            t.balloon_gone();
        }
    }

    /// (Re)adds the notification icon, unless 「显示托盘图标」 keeps it out. A taskbar that does
    /// not take it says so later (TRAY_EVENT_ADD_FAILED), and the add is tried again `retry_ms`
    /// after that.
    fn show_tray(&self, retry_ms: u32) {
        if let Some(t) = &self.tray {
            t.show(retry_ms);
        }
    }

    /// The scripts that still run are the caller's to wait for, once this is through.
    pub(crate) fn shutdown(&mut self) -> Option<EndingScripts> {
        self.ask_scripts_to_end();
        self.quit_light();
        self.drop_desktop_menu_entry();
        self.end_peek_now();
        self.commit_open_note();
        self.go_on_after_saves(true);
        if self.state.save_and_wait("exit") {
            self.note_take_over_saved();
        }
        // A fence with a web page is taken off the screen and left to end with the process.
        // Destroying its window has WebView2 take leave of the browser on this thread, and
        // closing its page does the same: a quit stood as long as a browser gave no answer
        // (42 s in a test). The browser's processes end by themselves once this one is gone.
        for (id, w) in self.fences.drain() {
            // A page shown or one kept for a hidden tab.
            if !w.webs().is_empty() {
                w.cloak();
                tracing::info!(fence = %id, "web plugin: quitting, the fence's window and its page are left to end with the process");
                std::mem::forget(w);
            }
        }
        self.dying.clear();
        if let Some(a) = self.anchor.borrow_mut().as_mut() {
            a.release_desktop_icons();
        }
        pecofence_core::usage::event("exit");
        self.notices_written();
        self.save_usage();
        self.tray = None;
        let scripts = self.script_runs.ending.take();
        let ending = scripts.as_ref().map_or(0, EndingScripts::running);
        let new_version = crate::START_NEW_VERSION.load(std::sync::atomic::Ordering::Relaxed);
        if items::opens_under_way() > 0 || new_version || ending > 0 {
            self.leave_the_process(new_version, ending);
        }
        scripts
    }
}

/// Why the shell menu prewarm leaves a shortcut alone (None: its menu is safe to build in the
/// background). Windows builds a shortcut's menu from its target's: a folder brings the folder
/// menu (the 「包含到库中」 helper, where the 0.2.4 freeze began), and a target on a share, on a
/// network or removable drive or on a drive that is not there can keep the worker waiting.
/// `target` is the path the shortcut leads to (None: it has none), `drive` that path's
/// `shell::drive_kind`; `is_file` asks the disk (Some(true): a file, Some(false): a folder,
/// None: nothing there) and is called for a fixed drive only.
fn prewarm_passes_over(
    target: Option<&Path>,
    drive: &str,
    is_file: impl FnOnce(&Path) -> Option<bool>,
) -> Option<&'static str> {
    let Some(target) = target else {
        return Some("no target path");
    };
    match drive {
        "fixed" => match is_file(target) {
            Some(true) => None,
            Some(false) => Some("target is a folder"),
            None => Some("target is missing"),
        },
        "unc" => Some("target on a network share"),
        "network" => Some("target on a network drive"),
        "unknown" => Some("target on a drive that is not there"),
        _ => Some("target on a removable drive"),
    }
}

/// The file the shell menu prewarm is made for, with its kind, and why each shortcut before it
/// was left alone: the first of `shortcuts` that `passes_over` has nothing against (a
/// shortcut's menu brings the most extensions), else the first of `files` that is there.
fn prewarm_pick<'a>(
    shortcuts: &'a [PathBuf],
    files: &'a [PathBuf],
    passes_over: impl Fn(&Path) -> Option<&'static str>,
    is_file: impl Fn(&Path) -> bool,
) -> (Option<(&'a Path, &'static str)>, Vec<&'static str>) {
    let mut passed = Vec::new();
    for shortcut in shortcuts {
        match passes_over(shortcut) {
            None => return (Some((shortcut, "shortcut")), passed),
            Some(why) => passed.push(why),
        }
    }
    let file = files.iter().find(|p| is_file(p));
    (file.map(|p| (p.as_path(), "plain file")), passed)
}

/// On the prewarm worker: `prewarm_pick` with the real disk, and the log line that says what
/// was taken and why shortcuts were left alone (kinds and reasons only, no names or paths).
fn prewarm_file(shortcuts: &[PathBuf], files: &[PathBuf], items: usize) -> Option<PathBuf> {
    let started = Instant::now();
    let passes_over = |link: &Path| {
        if !link.is_file() {
            return Some("the shortcut file is gone");
        }
        let target = shell::shortcut_target_expanded(link);
        let drive = target.as_deref().map_or("unknown", shell::drive_kind);
        prewarm_passes_over(target.as_deref(), drive, |t| {
            std::fs::metadata(t).ok().map(|m| m.is_file())
        })
    };
    let (file, passed) = prewarm_pick(shortcuts, files, passes_over, |p| p.is_file());
    // Fixed words only (the shareable log keeps `what` and `reason` as text).
    let what = file.map_or("none", |(_, kind)| kind);
    let reason = passed.join(", ");
    tracing::info!(
        file = ?file.and_then(|(p, _)| p.extension()),
        what,
        shortcuts_left_alone = passed.len(),
        reason,
        items,
        us = started.elapsed().as_micros() as u64,
        "shell menu prewarm: the file it is made for, by kind"
    );
    file.map(|(p, _)| p.to_path_buf())
}

/// At the start: another program's full-screen layered window over the desktop, by class and
/// program file name (`desktop::layered_covers`). With one, every change of a window's place or
/// size takes Windows up to a display refresh (2026-12-08, NVIDIA's overlay on the owner's PC):
/// a report of animations that lose frames can be read against this line.
fn log_layered_covers() {
    for (class, module) in pecofence_platform::desktop::layered_covers() {
        tracing::info!(
            class = %class,
            module = %module,
            "a full-screen layered window of another program lies over the desktop"
        );
    }
}
