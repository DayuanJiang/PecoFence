//! Reading and toggling the "Show desktop icons" shell setting (plan §5.3).
//!
//! Reading uses `SHGetSetSettings(SSF_HIDEICONS)`. Toggling sends the same `WM_COMMAND 0x7402`
//! that Explorer's "View → Show desktop icons" menu item sends to `SHELLDLL_DefView`, so Explorer
//! persists the state itself (registry `HideIcons`) and the menu stays in sync.

use crate::bindings::*;
use crate::wide::to_wide;
use windows_core::PCWSTR;

const HIDE_ICONS_BIT: u32 = 1 << 12; // SHELLSTATE::fHideIcons
const DOUBLE_CLICK_BIT: u32 = 1 << 5; // SHELLSTATE::fDoubleClickInWebView
const SSF_DOUBLECLICKINWEBVIEW: u32 = 0x80;
const SHOW_INFO_TIP_BIT: u32 = 1 << 11; // SHELLSTATE::fShowInfoTip
const SSF_SHOWINFOTIP: u32 = 0x2000;
const SHOW_EXTENSIONS_BIT: u32 = 1 << 1; // SHELLSTATE::fShowExtensions
const SSF_SHOWEXTENSIONS: u32 = 0x2;
const ICONS_ONLY_BIT: u32 = 1 << 4; // SHELLSTATE::fIconsOnly, in the second bit field
const SSF_ICONSONLY: u32 = 0x0100_0000;
const CMD_TOGGLE_DESKTOP_ICONS: usize = 0x7402;
/// The desktop view's Edit › Undo (`SFVIDM_EDIT_UNDO`).
const CMD_UNDO: usize = 0x701B;
const LVM_GETSELECTEDCOUNT: u32 = 0x1000 + 50; // LVM_FIRST + 50
const LVM_GETHOTITEM: u32 = 0x1000 + 61; // LVM_FIRST + 61
const LVM_GETITEMCOUNT: u32 = 0x1000 + 4; // LVM_FIRST + 4
const LVM_GETITEMSTATE: u32 = 0x1000 + 44; // LVM_FIRST + 44
const LVIS_DROPHILITED: isize = 0x0008;
const LVM_EDITLABELW: u32 = 0x1000 + 118; // LVM_FIRST + 118
const LVM_CANCELEDITLABEL: u32 = 0x1000 + 179; // LVM_FIRST + 179

/// The shell's `SHELLSTATE`, with the flags in `mask` filled in.
fn shell_state(mask: u32) -> SHELLSTATEW {
    let mut state = SHELLSTATEW::default();
    // SAFETY: SHELLSTATEA and SHELLSTATEW share the same layout; `state` outlives the call.
    unsafe {
        SHGetSetSettings(Some((&mut state as *mut SHELLSTATEW).cast()), mask, false);
    }
    state
}

/// The first bit field of the shell's `SHELLSTATE`, with the flags in `mask` filled in.
fn shell_flags(mask: u32) -> u32 {
    shell_state(mask)._bitfield1.0 as u32
}

/// True when the shell currently hides desktop icons.
pub fn desktop_icons_hidden() -> bool {
    shell_flags(SSF_HIDEICONS as u32) & HIDE_ICONS_BIT != 0
}

/// The icon size File Explorer has saved for the Windows desktop (查看 › 大图标 / 中等图标 /
/// 小图标 are 96 / 48 / 32, Ctrl+wheel any size from 16 to 256), in the same units at every
/// display scale (48 at 100 % and at 150 %). `None` when Explorer has saved none. Explorer
/// writes the value when it ends at the latest, and not always when the size changes: measured
/// on Server 2025, it still read 48 forty-five seconds after 大图标 and after Ctrl+wheel in the
/// Explorer of the sign-in, read 96 once that Explorer had ended, and followed a change within
/// two seconds in an Explorer started again. So this can be the size of the last sign-in.
pub fn windows_desktop_icon_size() -> Option<u32> {
    crate::shell::reg_dword(
        HKEY_CURRENT_USER,
        r"Software\Microsoft\Windows\Shell\Bags\1\Desktop",
        "IconSize",
    )
}

/// True when Explorer opens items with a single click (Folder Options › "Single-click to open
/// an item (point to select)"), as the desktop then does.
pub fn single_click_open() -> bool {
    shell_flags(SSF_DOUBLECLICKINWEBVIEW) & DOUBLE_CLICK_BIT == 0
}

/// True when Explorer shows a tip for the item under a resting pointer (Folder Options › View ›
/// "Show pop-up description for folder and desktop items", on by default).
pub fn show_info_tips() -> bool {
    shell_flags(SSF_SHOWINFOTIP) & SHOW_INFO_TIP_BIT != 0
}

/// True when Explorer shows the extensions of known file types (View › Show › File name
/// extensions): the names the shell gives for files then carry them.
pub fn show_extensions() -> bool {
    shell_flags(SSF_SHOWEXTENSIONS) & SHOW_EXTENSIONS_BIT != 0
}

/// True when Explorer shows type icons in place of thumbnails (Folder Options › View › "Always
/// show icons, never thumbnails"): the shell then hands out no thumbnails and no folder previews.
pub fn icons_only() -> bool {
    shell_state(SSF_ICONSONLY)._bitfield2.0 as u32 & ICONS_ONLY_BIT != 0
}

/// Sends the toggle command to the desktop view (falls back to `Progman` when `def_view` is
/// null). Returns false if Explorer did not answer within the timeout.
pub fn toggle_desktop_icons(def_view: HWND, fallback: HWND) -> bool {
    let target = if def_view.0.is_null() {
        fallback
    } else {
        def_view
    };
    if target.0.is_null() {
        return false;
    }
    let mut result: usize = 0;
    // SAFETY: plain FFI call with a timeout; Explorer owns the target window.
    let ok = unsafe {
        SendMessageTimeoutW(
            target,
            WM_COMMAND as u32,
            WPARAM(CMD_TOGGLE_DESKTOP_ICONS),
            LPARAM(0),
            SMTO_ABORTIFHUNG as u32,
            1000,
            Some(&mut result),
        )
    };
    ok.0 != 0
}

/// Whether Explorer's desktop view takes messages now. It mostly does not while Explorer is at
/// work on something of its own there, as its undo of a file operation (which takes it a
/// minute on a desktop of 2,000 files); between two pieces of such work it does. At most
/// `wait_ms`, and at once when Windows already counts the view as not responding. Also asked
/// of a window of another program inside the desktop that a click went to (feedback #270).
pub fn desktop_view_answers(def_view: HWND, wait_ms: u32) -> bool {
    if def_view.0.is_null() {
        return true;
    }
    let mut result: usize = 0;
    // SAFETY: plain FFI call with a timeout; Explorer owns the target window.
    let ok = unsafe {
        SendMessageTimeoutW(
            def_view,
            WM_NULL as u32,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG as u32,
            wait_ms,
            Some(&mut result),
        )
    };
    ok.0 != 0
}

/// Asks the desktop view to undo the newest file operation in Windows' own undo list: the
/// command its Edit › Undo and Ctrl+Z on the desktop run. The list is Explorer's and holds the
/// operations of every program that recorded them (`FOFX_ADDUNDORECORD`): a delete to the
/// Recycle Bin, a move, a copy. Posted, so a busy Explorer does not hold the caller, and the
/// view takes it with its icons hidden too. False when there is no view to ask.
pub fn undo_last_file_operation(def_view: HWND) -> bool {
    if def_view.0.is_null() {
        return false;
    }
    // SAFETY: plain FFI call; Explorer owns the target window.
    unsafe {
        PostMessageW(
            Some(def_view),
            WM_COMMAND as u32,
            WPARAM(CMD_UNDO),
            LPARAM(0),
        )
        .as_bool()
    }
}

/// How many desktop icons are selected in Explorer's list view under `def_view`; None when
/// there is no view or Explorer did not answer.
pub fn desktop_selected_count(def_view: HWND) -> Option<usize> {
    if def_view.0.is_null() {
        return None;
    }
    let class = to_wide("SysListView32");
    // SAFETY: the string outlives the call.
    let list =
        unsafe { FindWindowExW(Some(def_view), None, PCWSTR(class.as_ptr()), PCWSTR::null()) };
    if list.0.is_null() {
        return None;
    }
    let mut count: usize = 0;
    // SAFETY: plain FFI call with a timeout; Explorer owns the list view.
    let ok = unsafe {
        SendMessageTimeoutW(
            list,
            LVM_GETSELECTEDCOUNT,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG as u32,
            200,
            Some(&mut count),
        )
    };
    (ok.0 != 0).then_some(count)
}

/// [`desktop_selected_count`] asked on a thread of its own, so that the UI thread does not
/// wait for Explorer (up to 200 ms when Explorer's desktop thread is busy). The answer is
/// posted to `reply_to` as `message`, with `tag` in wParam and the count in lParam, -1 when
/// there is no list or Explorer did not answer in that time. False when the thread could not
/// be started: nothing will be posted.
pub fn ask_desktop_selected_count(
    def_view: HWND,
    reply_to: HWND,
    message: u32,
    tag: usize,
) -> bool {
    let (def_view, reply_to) = (def_view.0 as isize, reply_to.0 as isize);
    std::thread::Builder::new()
        .name("pecofence-icons-selected".into())
        .stack_size(64 * 1024)
        .spawn(move || {
            let started = std::time::Instant::now();
            let selected = desktop_selected_count(HWND(def_view as *mut core::ffi::c_void));
            tracing::info!(
                ?selected,
                tag,
                ms = started.elapsed().as_millis() as u64,
                "desktop icons: Explorer was asked how many are selected, off the UI thread"
            );
            let count = selected.map_or(-1, |n| n as isize);
            // SAFETY: plain FFI call; a window that is gone by now takes nothing.
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(reply_to as *mut core::ffi::c_void)),
                    message,
                    WPARAM(tag),
                    LPARAM(count),
                );
            }
        })
        .is_ok()
}

/// The point of the two messages of [`double_click_hidden_icon_view`], as a mouse message
/// carries it: 100 px left of and above the icon view's corner. The view's corner is the
/// corner of all screens, so no icon stands there.
fn nowhere_in_the_icon_view() -> isize {
    let off = (-100i16) as u16 as isize;
    (off << 16) | off
}

/// A double-click on the bare desktop that PecoFence does not use goes on to Explorer's icon
/// view when that view is hidden. PecoFence hides Windows' icons with Explorer's own switch,
/// and Windows then gives the desktop's clicks to the view's parent; programs that act on a
/// double-click on the desktop listen at the icon view. Measured with Listary 6.3 (GitHub
/// #323): its menu came in 0 of 3 double-clicks with the view hidden (by PecoFence, and by
/// Windows' own 显示桌面图标 with PecoFence not running), and in 3 of 3 with these two messages
/// posted to the hidden view. The messages' point is none of a hidden icon, which a
/// double-click at the pointer's own place could open; such a program shows what it shows at
/// the pointer (Listary's menu did, wherever the message's point was).
/// False, and nothing posted: the view under `def_view` shows (it got the double-click
/// itself), or there is none.
pub fn double_click_hidden_icon_view(def_view: HWND) -> bool {
    let class = to_wide("SysListView32");
    // SAFETY: plain FFI calls; the string outlives the call, and a window that is gone takes
    // nothing.
    unsafe {
        let list = FindWindowExW(Some(def_view), None, PCWSTR(class.as_ptr()), PCWSTR::null());
        if list.0.is_null() || IsWindowVisible(list).as_bool() {
            return false;
        }
        let at = LPARAM(nowhere_in_the_icon_view());
        let down = PostMessageW(Some(list), WM_LBUTTONDBLCLK as u32, WPARAM(1), at);
        // The button's release ends what the view began with the press.
        let up = PostMessageW(Some(list), WM_LBUTTONUP as u32, WPARAM(0), at);
        down.as_bool() && up.as_bool()
    }
}

/// True when the pointer is on one of Windows' own desktop icons: `window` (what
/// `WindowFromPoint` found under it) is Explorer's desktop list view, and the icon it tracks for
/// its hover highlight is set. False for its empty space, any other window, or no answer.
pub fn desktop_icon_hovered(window: HWND) -> bool {
    if crate::desktop::class_name(window) != "SysListView32" {
        return false;
    }
    let mut item = usize::MAX;
    // SAFETY: plain FFI call with a timeout; Explorer owns the list view.
    unsafe {
        SendMessageTimeoutW(
            window,
            LVM_GETHOTITEM,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG as u32,
            200,
            Some(&mut item),
        );
    }
    (item as isize) >= 0
}

/// [`desktop_icon_hovered`] asked on a thread of its own, so that the UI thread does not wait
/// for Explorer at a press on the desktop. The answer is posted to `reply_to` as `message`,
/// with `tag` in wParam and in lParam the index of the icon under the pointer, -1 for none,
/// -2 when Explorer did not answer within 200 ms. False when the thread could not be started:
/// nothing will be posted.
pub fn ask_desktop_icon_hovered(list: HWND, reply_to: HWND, message: u32, tag: usize) -> bool {
    let (list, reply_to) = (list.0 as isize, reply_to.0 as isize);
    std::thread::Builder::new()
        .name("pecofence-icon-hovered".into())
        .stack_size(64 * 1024)
        .spawn(move || {
            let started = std::time::Instant::now();
            let mut item = usize::MAX;
            // SAFETY: plain FFI call with a timeout; Explorer owns the list view.
            let answered = unsafe {
                SendMessageTimeoutW(
                    HWND(list as *mut core::ffi::c_void),
                    LVM_GETHOTITEM,
                    WPARAM(0),
                    LPARAM(0),
                    SMTO_ABORTIFHUNG as u32,
                    200,
                    Some(&mut item),
                )
            }
            .0 != 0;
            let item = if answered { (item as isize).max(-1) } else { -2 };
            let ms = started.elapsed().as_millis() as u64;
            if ms >= 20 || !answered {
                tracing::info!(item, answered, tag, ms, "desktop icons: Explorer was asked which one is under the pointer, off the UI thread");
            }
            // SAFETY: plain FFI call; a window that is gone by now takes nothing.
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(reply_to as *mut core::ffi::c_void)),
                    message,
                    WPARAM(tag),
                    LPARAM(item),
                );
            }
        })
        .is_ok()
}

/// How long [`desktop_icon_drop_target`] may ask Explorer in all. 1500 icons take about
/// 30 ms when Explorer is idle.
const DROP_TARGET_BUDGET: std::time::Duration = std::time::Duration::from_millis(300);

/// True while a drag is over one of Windows' own desktop icons that takes the drop (a folder,
/// a program, the Recycle Bin): `window` is Explorer's desktop list view, which marks that icon
/// drop-highlighted. False for its empty space, any other window, or no answer. Each icon is
/// asked on its own: on build 26300 `LVM_GETNEXTITEM` finds no drop-highlighted icon while
/// `LVM_GETITEMSTATE` shows it. The asking ends at the first question Explorer does not
/// answer within 200 ms and after `DROP_TARGET_BUDGET` in all (a busy Explorer answered each
/// one only after up to 200 ms, a freeze of icons x 200 ms): the drop then goes back to the
/// fence, as on empty desktop space.
pub fn desktop_icon_drop_target(window: HWND) -> bool {
    if crate::desktop::class_name(window) != "SysListView32" {
        return false;
    }
    let started = std::time::Instant::now();
    let ask = |msg: u32, wparam: usize, lparam: isize| {
        let mut out = 0usize;
        // SAFETY: plain FFI call with a timeout; Explorer owns the list view.
        let answered = unsafe {
            SendMessageTimeoutW(
                window,
                msg,
                WPARAM(wparam),
                LPARAM(lparam),
                SMTO_ABORTIFHUNG as u32,
                200,
                Some(&mut out),
            )
        };
        (answered.0 != 0).then_some(out)
    };
    let Some(count) = ask(LVM_GETITEMCOUNT, 0, 0).map(|n| n.min(4096)) else {
        tracing::info!("desktop icon under a drop: Explorer did not answer; not a drop target");
        return false;
    };
    for i in 0..count {
        match ask(LVM_GETITEMSTATE, i, LVIS_DROPHILITED) {
            Some(state) if state & LVIS_DROPHILITED as usize != 0 => return true,
            Some(_) if started.elapsed() < DROP_TARGET_BUDGET => {}
            answer => {
                tracing::info!(
                    asked = i + 1,
                    count,
                    answered = answer.is_some(),
                    elapsed_ms = started.elapsed().as_millis(),
                    "desktop icon under a drop: Explorer too slow to ask every icon; not a drop target"
                );
                return false;
            }
        }
    }
    false
}

/// Sets the hidden state, toggling only when it differs. Returns the state read back afterwards.
pub fn set_desktop_icons_hidden(hidden: bool, def_view: HWND, fallback: HWND) -> Option<bool> {
    if desktop_icons_hidden() != hidden && !toggle_desktop_icons(def_view, fallback) {
        return None;
    }
    Some(desktop_icons_hidden())
}

/// What [`set_desktop_icons_hidden_within`] found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconToggle {
    /// The state read back (after a toggle, or at once when it already matched).
    Done(bool),
    /// Explorer has not answered within the wait: the toggle is still out, and no other is
    /// sent until it is back.
    Waiting,
    /// No answer from Explorer (it hangs), or no window to send to.
    Failed,
}

/// A toggle sent from [`set_desktop_icons_hidden_within`]'s worker that Explorer has not
/// answered yet: 0 none, `TOGGLE_HIDE` or `TOGGLE_SHOW`. A second one sent meanwhile would undo
/// the first once both are processed.
static TOGGLE_OUT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
const TOGGLE_HIDE: u8 = 1;
const TOGGLE_SHOW: u8 = 2;

/// How long the worker waits for Explorer to process a toggle. Explorer hides 1400 icons in
/// about 0.3 s when idle; at sign-in, or with a large copy into the desktop, it took 20 s.
const TOGGLE_ANSWER_MS: u32 = 60_000;

/// The state a toggle of this process leads to (true: hidden) that Explorer has not answered
/// yet; None when none is out.
pub fn toggle_out() -> Option<bool> {
    match TOGGLE_OUT.load(std::sync::atomic::Ordering::Acquire) {
        TOGGLE_HIDE => Some(true),
        TOGGLE_SHOW => Some(false),
        _ => None,
    }
}

/// [`set_desktop_icons_hidden`] on a worker thread, waiting `wait` at most for it. The UI
/// thread waited on Explorer for 20.6 s here (the 1000 ms timeout of the call did not hold
/// there), with every fence frozen. A toggle the other way still out is waited for first
/// (within `wait`); one the same way is not sent again. A toggle the worker has not sent, or a
/// hide that Explorer has not taken, when the process ends is lost: PecoFence shows the icons with
/// [`show_desktop_icons_within`].
pub fn set_desktop_icons_hidden_within(
    hidden: bool,
    def_view: HWND,
    fallback: HWND,
    wait: std::time::Duration,
) -> IconToggle {
    toggle_within(hidden, false, def_view, fallback, wait)
}

/// Shows the icons again, with the toggle handed to Explorer before anything is waited for
/// (`SendNotifyMessageW`) when they are hidden and no toggle of this process is out. Handed
/// over like this it stays in Explorer's queue and is done even when this process has ended
/// before Explorer took it; one sent with a wait for its answer (`SendMessageTimeoutW`) is
/// dropped then (Windows Server 2025, the sender ended while Explorer's desktop thread was
/// stopped: 2 of 2 each way). So the end of the session and 退出 need not hold the UI thread
/// until Explorer answers (4 s when it was busy): the worker only waits for the answer, and
/// `wait` is how long the caller cares to know it. Without the question that goes first in
/// [`set_desktop_icons_hidden_within`]: the icons PecoFence shows are the ones it hid, and no
/// toggle of its own is out.
pub fn show_desktop_icons_within(
    def_view: HWND,
    fallback: HWND,
    wait: std::time::Duration,
) -> IconToggle {
    toggle_within(false, true, def_view, fallback, wait)
}

/// Hands Explorer the toggle that shows its icons, without a wait, and right behind it the end
/// of a name edit.
///
/// What the desktop menu's 新建 makes while the icons are hidden is selected and gets its name
/// edit only when they show again. Explorer opens that edit in the middle of showing and closes
/// it some 20 ms later without noticing: from then on it takes its desktop for one with a name
/// edit open, and Ctrl+Z, Delete and F2 do nothing there until Explorer starts again (build
/// 26100, with Windows' own 「显示桌面图标」 and no PecoFence too; Server 2022, the Windows 10
/// desktop, keeps track of it). Ended right behind the toggle, the edit closes the regular way.
/// The end has to wait in Explorer's queue when the toggle is done: sent after the answer to
/// the toggle it came too late. Without a name edit it does nothing.
fn hand_over_show(target: HWND) -> bool {
    let class = to_wide("SysListView32");
    // SAFETY: plain FFI calls that do not wait; the string outlives the call and Explorer owns
    // the windows.
    unsafe {
        let list = FindWindowExW(Some(target), None, PCWSTR(class.as_ptr()), PCWSTR::null());
        let command = WPARAM(CMD_TOGGLE_DESKTOP_ICONS);
        let handed = SendNotifyMessageW(target, WM_COMMAND as u32, command, LPARAM(0)).as_bool();
        if handed && !list.0.is_null() {
            let _ = SendNotifyMessageW(list, LVM_CANCELEDITLABEL, WPARAM(0), LPARAM(0));
        }
        handed
    }
}

/// The icons were shown again by something else, Windows' own menu for one: a name edit of the
/// last icon (the newest file) opened and ended in one go, before Explorer draws it. Once such
/// an edit has ended the regular way, Explorer knows again that none is open (see
/// [`hand_over_show`]).
pub fn end_lost_name_edit(def_view: HWND) {
    let class = to_wide("SysListView32");
    let mut count: usize = 0;
    // SAFETY: plain FFI calls, the only one that waits with a timeout; the string outlives the
    // call and Explorer owns the windows.
    unsafe {
        let list = FindWindowExW(Some(def_view), None, PCWSTR(class.as_ptr()), PCWSTR::null());
        if list.0.is_null() {
            return;
        }
        let (none, flags) = ((WPARAM(0), LPARAM(0)), SMTO_ABORTIFHUNG as u32);
        let got = SendMessageTimeoutW(
            list,
            LVM_GETITEMCOUNT,
            none.0,
            none.1,
            flags,
            100,
            Some(&mut count),
        );
        if got.0 != 0 && count > 0 {
            let _ = SendNotifyMessageW(list, LVM_EDITLABELW, WPARAM(count - 1), LPARAM(0));
            let _ = SendNotifyMessageW(list, LVM_CANCELEDITLABEL, WPARAM(0), LPARAM(0));
        }
    }
    tracing::info!(
        icons = count,
        "desktop icons shown again: a name edit Explorer lost is ended"
    );
}

/// `ahead`: the toggle goes to Explorer before the worker starts (see
/// [`show_desktop_icons_within`]).
fn toggle_within(
    hidden: bool,
    ahead: bool,
    def_view: HWND,
    fallback: HWND,
    wait: std::time::Duration,
) -> IconToggle {
    use std::sync::atomic::Ordering;
    let started = std::time::Instant::now();
    let want = if hidden { TOGGLE_HIDE } else { TOGGLE_SHOW };
    loop {
        match TOGGLE_OUT.load(Ordering::Acquire) {
            0 => break,
            out if out == want || started.elapsed() >= wait => return IconToggle::Waiting,
            _ => std::thread::sleep(std::time::Duration::from_millis(10)),
        }
    }
    let target = if def_view.0.is_null() {
        fallback
    } else {
        def_view
    };
    if target.0.is_null() {
        return IconToggle::Failed;
    }
    if ahead {
        if desktop_icons_hidden() != hidden {
            let handed = hand_over_show(target);
            tracing::info!(
                hidden,
                handed,
                "desktop icons toggle handed to Explorer ahead of its answer"
            );
            if !handed {
                return IconToggle::Failed;
            }
        } else {
            return IconToggle::Done(hidden);
        }
    }
    let (answer, answered) = std::sync::mpsc::channel();
    let target = target.0 as isize;
    TOGGLE_OUT.store(want, Ordering::Release);
    let spawned = std::thread::Builder::new()
        .name("pecofence-icons-toggle".into())
        .stack_size(64 * 1024)
        .spawn(move || {
            let started = std::time::Instant::now();
            let target = HWND(target as *mut core::ffi::c_void);
            // SAFETY: plain FFI call with a timeout; Explorer owns the target window. No
            // SMTO_ABORTIFHUNG: a busy Explorer that pumps no messages for 5 s still processes
            // the message later, and the next toggle must wait for it.
            let send = |msg: u32, wparam: usize| unsafe {
                let mut result: usize = 0;
                SendMessageTimeoutW(
                    target,
                    msg,
                    WPARAM(wparam),
                    LPARAM(0),
                    SMTO_NORMAL as u32,
                    TOGGLE_ANSWER_MS,
                    Some(&mut result),
                )
                .0 != 0
            };
            // Explorer answers sent messages in the order they came: once it has answered this
            // one, a toggle sent before (by an attempt given up on, or by a PecoFence that has
            // quit since: its message still arrives) is done, and the state read next is the
            // one to act on. Without it the watchdog toggled the icons back to hidden.
            let state = if !send(WM_NULL as u32, 0) {
                None
            } else if ahead || desktop_icons_hidden() == hidden {
                // Handed over before: Explorer has done it by the time it answers this.
                Some(desktop_icons_hidden())
            } else if !hidden {
                (hand_over_show(target) && send(WM_NULL as u32, 0)).then(desktop_icons_hidden)
            } else {
                send(WM_COMMAND as u32, CMD_TOGGLE_DESKTOP_ICONS).then(desktop_icons_hidden)
            };
            TOGGLE_OUT.store(0, Ordering::Release);
            tracing::info!(
                hidden,
                ?state,
                elapsed_ms = started.elapsed().as_millis(),
                "desktop icons toggle answered"
            );
            let _ = answer.send(state);
        });
    if spawned.is_err() {
        TOGGLE_OUT.store(0, Ordering::Release);
        if ahead {
            return IconToggle::Waiting;
        }
        return set_desktop_icons_hidden(hidden, def_view, fallback)
            .map_or(IconToggle::Failed, IconToggle::Done);
    }
    let outcome = match answered.recv_timeout(wait.saturating_sub(started.elapsed())) {
        Ok(Some(state)) => IconToggle::Done(state),
        Ok(None) => IconToggle::Failed,
        Err(_) => IconToggle::Waiting,
    };
    if outcome != IconToggle::Done(hidden) {
        tracing::info!(
            hidden,
            ?outcome,
            waited_ms = started.elapsed().as_millis(),
            "desktop icons toggle not done within the wait"
        );
    }
    outcome
}

/// Windows' own desktop icons where its desktop view has them (Explorer keeps them while
/// PecoFence hides them): 自由摆放 starts from these places when it has no cells of its own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DesktopIconPlaces {
    /// The spacing of Windows' icon grid: one column, one row, in DIPs ([`grid_in_dips`]).
    pub spacing: (f32, f32),
    /// What it was worked out from, for the log: the spacing Explorer names (px), and the width of
    /// an icon's cell in its list (px) with the DPI of the monitor the icon is on.
    pub reported: (i32, i32),
    pub cell: Option<(i32, u32)>,
    /// How large Windows draws an icon (DIPs).
    pub icon: f32,
    /// Windows' 「自动排列图标」 is on.
    pub auto_arrange: bool,
    /// Each icon's parsing name (a file path, or `::{CLSID}` for This PC, the Recycle Bin, ...)
    /// and the top-left of its place (screen px).
    pub icons: Vec<(String, (i32, i32))>,
}

/// `IShellWindows::FindWindowSW` class of the desktop, and its "give me a dispatch" option.
const SWC_DESKTOP: i32 = 8;
const SWFO_NEEDDISPATCH: i32 = 1;
/// `IFolderView::ItemCount` / `Item`: every item of the view, not only the selected ones.
const SVGIO_ALLVIEW: u32 = 2;

/// The DPI of the monitor at a screen point.
fn dpi_at((x, y): (i32, i32)) -> u32 {
    let monitor = crate::monitors::query(crate::monitors::monitor_from_point(x, y));
    monitor.map_or(96, |m| m.dpi.max(96))
}

/// The spacing of Windows' icon grid in DIPs. The one Explorer names (`reported`, px) can be that
/// of a scale the monitor had before (measured on Windows 11 after a change of the scale alone:
/// 76 x 104 named at 150 %, the icons 114 x 156 apart; 152 x 200 named at 125 %, 95 x 125 apart).
/// The cell of an icon in Explorer's list is as wide as a column always: `cell` is that width
/// (px) and the DPI of the icon's monitor. Without it `reported` counts, at `dpi`.
fn grid_in_dips(reported: (i32, i32), cell: Option<(i32, u32)>, dpi: u32) -> (f32, f32) {
    let (w, dpi) = cell.unwrap_or((reported.0, dpi));
    let cx = w as f32 * 96.0 / dpi as f32;
    (cx, reported.1 as f32 * cx / reported.0.max(1) as f32)
}

/// `GetSystemMetrics`: the top-left of all monitors together.
const SM_XVIRTUALSCREEN: i32 = 76;
const SM_YVIRTUALSCREEN: i32 = 77;

/// Explorer's desktop view (the desktop's top-level browser, its active view, `IFolderView`)
/// and the screen point its icon positions are counted from. The error is the step that
/// failed and Windows' error.
///
/// # Safety
/// COM must be initialized on the calling thread (a worker thread: Explorer answers itself).
unsafe fn desktop_view() -> Result<(IFolderView, POINT, HWND), (&'static str, String)> {
    use windows_core::Interface;
    // SAFETY: COM calls on interfaces this function owns; every result is checked.
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL as u32)
            .map_err(|e| ("ShellWindows", e.to_string()))?;
        // CSIDL_DESKTOP (0) as the location, as the shell's own samples ask for the desktop.
        let mut loc = VARIANT::default();
        (*loc.Anonymous.Anonymous).vt = VARTYPE(VT_I4 as u16);
        (*loc.Anonymous.Anonymous).Anonymous.lVal = 0;
        let root = VARIANT::default();
        let mut hwnd = 0i32;
        let desktop = windows
            .FindWindowSW(&loc, &root, SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH)
            .map_err(|e| ("FindWindowSW", e.to_string()))?;
        let view = desktop
            .cast::<IServiceProvider>()
            .and_then(|sp| sp.QueryService::<IShellBrowser>(&SID_STopLevelBrowser))
            .and_then(|b| b.QueryActiveShellView())
            .map_err(|e| ("desktop view", e.to_string()))?;
        let folder_view = view
            .cast::<IFolderView>()
            .map_err(|e| ("IFolderView", e.to_string()))?;
        // The positions are the list view's client coordinates; its client area starts at the
        // top-left of all monitors together. (The view's own GetWindow is an input-synchronous
        // call, which a worker thread may not make: RPC_E_CANTCALLOUT_ININPUTSYNCCALL.)
        let mut origin = POINT {
            x: GetSystemMetrics(SM_XVIRTUALSCREEN),
            y: GetSystemMetrics(SM_YVIRTUALSCREEN),
        };
        let mut list = HWND::default();
        if let Some(host) = crate::desktop::resolve_icon_host(crate::desktop::detect_generation())
            && !host.def_view.0.is_null()
        {
            let class = to_wide("SysListView32");
            list = FindWindowExW(
                Some(host.def_view),
                None,
                PCWSTR(class.as_ptr()),
                PCWSTR::null(),
            );
            let mut at = POINT::default();
            if !list.0.is_null() && ClientToScreen(list, &mut at).as_bool() {
                origin = at;
            }
        }
        Ok((folder_view, origin, list))
    }
}

/// [`DesktopIconPlaces`]' spacing with the two numbers it is worked out from, and the icon size.
fn read_spacing(
    view: &IFolderView,
    list: HWND,
    origin: POINT,
) -> Result<DesktopIconPlaces, (&'static str, String)> {
    let mut named = POINT::default();
    // SAFETY: a live view; the out-pointer is a local.
    unsafe { view.GetSpacing(&mut named) }
        .ok()
        .map_err(|e| ("GetSpacing", e.to_string()))?;
    let reported = (named.x, named.y);
    let first = crate::focus::child_location(list, 1).filter(|r| r.width > 0);
    let cell = first.map(|r| (r.width, dpi_at((r.x + r.width / 2, r.y + r.height / 2))));
    // SAFETY: a live view; its item ID list is freed once.
    let place = unsafe {
        view.Item(0).and_then(|pidl| {
            let at = view.GetItemPosition(pidl);
            ILFree(Some(pidl));
            at
        })
    };
    // The picture stands in the middle of its cell, and an icon's place is its left edge.
    let icon = match (first, cell, place) {
        (Some(r), Some((w, dpi)), Ok(p)) => {
            (w - 2 * (p.x + origin.x - r.x)) as f32 * 96.0 / dpi as f32
        }
        _ => 0.0,
    };
    Ok(DesktopIconPlaces {
        icon: if icon >= 16.0 { icon } else { 48.0 },
        spacing: grid_in_dips(reported, cell, dpi_at((0, 0))),
        reported,
        cell,
        ..Default::default()
    })
}

/// `IFolderView::SelectAndPositionItems`: select the item, take the selection from the
/// others, and put it at the point.
const SVSI_SELECT: u32 = 0x1;
const SVSI_DESELECTOTHERS: u32 = 0x4;
const SVSI_POSITIONITEM: u32 = 0x80;

/// Puts icons of Windows' own desktop where the user let them go: `wanted` holds each file's
/// path and where the middle of its picture is now (screen px). As a drag on the Windows desktop does,
/// the icons are selected, and Explorer lines them up with its grid when that is on (with
/// 「自动排列图标」 it keeps its own order). For icons dragged out of a fence while Windows
/// shows its desktop icons: the file's icon is on that desktop already, somewhere else.
/// Explorer answers these calls itself, so call it on a worker thread with COM initialized.
/// Returns how many icons were placed; the error is the step that failed and Windows' error.
pub fn place_desktop_icons(
    wanted: &[(String, (i32, i32))],
) -> Result<usize, (&'static str, String)> {
    // SAFETY: COM calls on interfaces this function owns; every result is checked, and every
    // item ID list the view hands out is freed once.
    unsafe {
        let (folder_view, origin, list) = desktop_view()?;
        let icon = read_spacing(&folder_view, list, origin)?.icon;
        let names = SHGetDesktopFolder().map_err(|e| ("desktop folder", e.to_string()))?;
        let count = folder_view
            .ItemCount(SVGIO_ALLVIEW)
            .map_err(|e| ("ItemCount", e.to_string()))?;
        let mut placed = 0;
        for i in 0..count {
            let Ok(pidl) = folder_view.Item(i) else {
                continue;
            };
            let mut name = STRRET::default();
            let mut parsing = windows_core::PWSTR::null();
            let path = if names
                .GetDisplayNameOf(pidl, SHGDN_FORPARSING, &mut name)
                .is_ok()
                && StrRetToStrW(&mut name, Some(pidl), &mut parsing).is_ok()
            {
                crate::shell::take_string(parsing)
            } else {
                String::new()
            };
            if let Some((_, middle)) = wanted.iter().find(|(p, _)| p.eq_ignore_ascii_case(&path)) {
                // The picture's top-left, in the view's own coordinates, as Windows' own drag
                // has it: Explorer takes the cell nearest to it.
                let half = (icon * dpi_at(*middle) as f32 / 192.0).round() as i32;
                let at = POINT {
                    x: middle.0 - half - origin.x,
                    y: middle.1 - half - origin.y,
                };
                let others = if placed == 0 { SVSI_DESELECTOTHERS } else { 0 };
                let item = pidl as LPCITEMIDLIST;
                if folder_view
                    .SelectAndPositionItems(1, &item, &at, SVSI_POSITIONITEM | SVSI_SELECT | others)
                    .is_ok()
                {
                    placed += 1;
                }
            }
            ILFree(Some(pidl));
        }
        Ok(placed)
    }
}

/// `IFolderView::ItemCount`: the selected items only.
const SVGIO_SELECTION: u32 = 1;

/// Takes the selection from Windows' own desktop icons while their list is hidden, on a thread
/// of its own (Explorer answers the view's calls itself). Nothing is done when the list under
/// `def_view` shows or none of its icons is selected.
///
/// Windows 11's desktop menu makes what its 新建 makes inside the icon that is selected when
/// the menu opens: a new folder lands unseen in a selected folder, and with a file selected
/// the menu ends in Explorer's box "无法创建文件夹 ... 文件系统错误 (16389)" (feedback #225;
/// build 26100, with PecoFence not running too). A list on screen takes its selection away at
/// the press that opens the menu. A hidden one gets no press and keeps its selection until
/// the icons show again, and it gets one whenever Explorer's desktop takes a drop: the file
/// let go there is selected.
pub fn deselect_hidden_desktop_icons(def_view: HWND) {
    let class = to_wide("SysListView32");
    // SAFETY: plain FFI calls; the string outlives the call.
    let hidden = unsafe {
        let list = FindWindowExW(Some(def_view), None, PCWSTR(class.as_ptr()), PCWSTR::null());
        !list.0.is_null() && !IsWindowVisible(list).as_bool()
    };
    if !hidden {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("pecofence-icons-deselect".into())
        .spawn(|| {
            let started = std::time::Instant::now();
            let _com = crate::com::MtaGuard::init();
            // SAFETY: COM calls on an interface this thread owns; every result is checked.
            let outcome = unsafe {
                desktop_view().and_then(|(view, ..)| {
                    let selected = view
                        .ItemCount(SVGIO_SELECTION)
                        .map_err(|e| ("ItemCount", e.to_string()))?;
                    if selected > 0 {
                        // No item, and every other one deselected.
                        view.SelectItem(-1, SVSI_DESELECTOTHERS)
                            .ok()
                            .map_err(|e| ("SelectItem", e.to_string()))?;
                    }
                    Ok(selected)
                })
            };
            let ms = started.elapsed().as_millis() as u64;
            match outcome {
                Ok(0) => {}
                Ok(selected) => tracing::info!(
                    selected,
                    ms,
                    "hidden desktop icons were selected (a drop on the bare desktop selects what it brings): the selection is taken away, for the desktop menu of Windows 11 makes its new items inside a selected icon"
                ),
                Err((step, error)) => tracing::info!(
                    step,
                    %error,
                    ms,
                    "hidden desktop icons: their selection was not read or not taken away"
                ),
            }
        });
    if let Err(error) = spawned {
        tracing::warn!(%error, "no thread to take the selection from the hidden desktop icons");
    }
}

/// Reads [`DesktopIconPlaces`] from Explorer's desktop view (the desktop's top-level browser,
/// its active view, `IFolderView`). Explorer answers these calls itself, so call it on a worker
/// thread with COM initialized. The error is the step that failed (no desktop yet at sign-in,
/// for one) and Windows' error.
pub fn desktop_icon_places() -> Result<DesktopIconPlaces, (&'static str, String)> {
    // SAFETY: COM calls on interfaces this function owns; every result is checked, and every
    // item ID list the view hands out is freed once.
    unsafe {
        let (folder_view, origin, list) = desktop_view()?;
        let read = read_spacing(&folder_view, list, origin)?;
        let auto_arrange = folder_view.GetAutoArrange() == S_OK;
        let names = SHGetDesktopFolder().map_err(|e| ("desktop folder", e.to_string()))?;
        let count = folder_view
            .ItemCount(SVGIO_ALLVIEW)
            .map_err(|e| ("ItemCount", e.to_string()))?;
        let mut icons = Vec::with_capacity(count.max(0) as usize);
        for i in 0..count {
            let Ok(pidl) = folder_view.Item(i) else {
                continue;
            };
            let at = folder_view.GetItemPosition(pidl);
            let mut name = STRRET::default();
            let mut parsing = windows_core::PWSTR::null();
            let path = if names
                .GetDisplayNameOf(pidl, SHGDN_FORPARSING, &mut name)
                .is_ok()
                && StrRetToStrW(&mut name, Some(pidl), &mut parsing).is_ok()
            {
                crate::shell::take_string(parsing)
            } else {
                String::new()
            };
            ILFree(Some(pidl));
            if let (Ok(p), false) = (at, path.is_empty()) {
                icons.push((path, (p.x + origin.x, p.y + origin.y)));
            }
        }
        Ok(DesktopIconPlaces {
            auto_arrange,
            icons,
            ..read
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Measured on Windows 11 (Server 2025) and Windows 10 (Server 2022): what Explorer names, the
    /// width of an icon's cell, the monitor's DPI, and how far apart the icons stand there.
    #[test]
    fn the_icon_grid_is_the_one_the_icons_stand_on() {
        for (named, cell, dpi, real) in [
            // Windows 11, the scale alone from 100 to 150 %, and from 150 to 100 %.
            ((76, 104), 114, 144, (114, 156)),
            ((114, 153), 76, 96, (76, 102)),
            // Its size too; then the scale alone back to 100 %, from 200 to 125 and to 150 %.
            ((114, 153), 114, 144, (114, 153)),
            ((112, 147), 74, 96, (75, 98)),
            ((152, 200), 94, 120, (95, 125)),
            ((152, 204), 114, 144, (114, 153)),
            // Windows 10 names the new one always.
            ((114, 159), 114, 144, (114, 159)),
            ((76, 103), 76, 96, (76, 103)),
        ] {
            let (x, y) = grid_in_dips(named, Some((cell, dpi)), 96);
            let px = |dips: f32| (dips * dpi as f32 / 96.0).round() as i32;
            // Two px at most: 20 columns or rows on, still less than half a cell.
            let off = ((px(x) - real.0).abs(), (px(y) - real.1).abs());
            assert!(
                off.0 <= 2 && off.1 <= 2,
                "{named:?} {cell} {dpi}: {x} x {y}"
            );
        }
        assert_eq!(grid_in_dips((114, 153), None, 144), (76.0, 102.0));
    }

    #[test]
    fn the_point_of_a_handed_on_double_click_is_outside_the_icon_view() {
        // As a window reads a mouse message's point: two signed 16 bit numbers.
        let at = nowhere_in_the_icon_view();
        let (x, y) = (
            (at & 0xffff) as u16 as i16,
            ((at >> 16) & 0xffff) as u16 as i16,
        );
        assert_eq!((x, y), (-100, -100));
    }
}
