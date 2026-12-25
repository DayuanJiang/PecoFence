//! Desktop shell window discovery and z-order anchoring (plan §5.1 / §5.2).
//!
//! Two separate decisions, per the review:
//! * **OS generation** — detected once by capability, never by window shape.
//! * **Icon host** — the top-level window that owns `SHELLDLL_DefView`; re-resolved on every
//!   anchor / show-desktop check because Explorer restructures it at runtime on ≤23H2.

use crate::bindings::*;
use crate::wide::{from_wide, to_wide};
use windows_core::{PCSTR, PCWSTR, PWSTR, Result};

pub use crate::bindings::HWND as RawHwnd;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Generation {
    /// Windows 11 24H2+ : `SHELLDLL_DefView` lives permanently under `Progman`.
    Modern,
    /// ≤ 23H2 : Explorer moves DefView into a top-level `WorkerW` when the desktop is raised.
    Legacy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostKind {
    /// 24H2+: host is Progman (always).
    Progman,
    /// Legacy, right after logon: DefView still under Progman; expect a WorkerW takeover later.
    ProgmanNotYetRaised,
    /// Legacy, raised: a top-level WorkerW contains DefView.
    WorkerW,
    /// Fallback: root ancestor of the FolderView list view.
    ListViewRoot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IconHost {
    pub host: HWND,
    pub def_view: HWND,
    pub kind: HostKind,
}

/// Windows 11's first build.
pub(crate) const WINDOWS_11_BUILD: u32 = 22000;

/// Windows build number via `RtlGetVersion` (not subject to manifest lies).
pub fn os_build() -> u32 {
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: out-pointer to a properly sized local.
    unsafe {
        let _ = RtlGetVersion(&mut info);
    }
    info.dwBuildNumber
}

pub fn shell_window() -> HWND {
    // SAFETY: plain FFI call.
    unsafe { GetShellWindow() }
}

pub fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: buffer length is passed; result is NUL-terminated within it.
    let len = unsafe { GetClassNameW(hwnd, PWSTR(buf.as_mut_ptr()), buf.len() as i32) };
    from_wide(&buf[..len.max(0) as usize])
}

pub fn window_pid(hwnd: HWND) -> u32 {
    let mut pid = 0u32;
    // SAFETY: out-pointer to a local.
    unsafe {
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    pid
}

/// The thread a window belongs to (0 when the window is gone).
pub fn window_thread(hwnd: HWND) -> u32 {
    // SAFETY: plain FFI call.
    unsafe { GetWindowThreadProcessId(hwnd, None) }
}

pub fn style(hwnd: HWND) -> u32 {
    // SAFETY: plain FFI call.
    unsafe { GetWindowLongW(hwnd, GWL_STYLE) as u32 }
}

pub fn ex_style(hwnd: HWND) -> u32 {
    // SAFETY: plain FFI call.
    unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 }
}

/// Sets a window's extended style (`GWL_EXSTYLE`), also of another process's window.
pub fn set_ex_style(hwnd: HWND, ex: u32) {
    // SAFETY: plain FFI call on a window handle.
    unsafe {
        let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex as isize);
    }
}

/// The window that owns `hwnd` (null for a window without an owner).
pub fn owner_window(hwnd: HWND) -> HWND {
    /// `GW_OWNER`.
    const OWNER: u32 = 4;
    // SAFETY: plain FFI call.
    unsafe { GetWindow(hwnd, OWNER) }
}

/// Whether `hwnd` takes input (a window that a modal dialog of its program holds does not).
pub fn is_enabled(hwnd: HWND) -> bool {
    // SAFETY: plain FFI call.
    unsafe { IsWindowEnabled(hwnd).as_bool() }
}

pub fn is_visible(hwnd: HWND) -> bool {
    // SAFETY: plain FFI call.
    unsafe { IsWindowVisible(hwnd).as_bool() }
}

pub fn is_iconic(hwnd: HWND) -> bool {
    // SAFETY: plain FFI call.
    unsafe { IsIconic(hwnd).as_bool() }
}

/// True while `hwnd` still identifies a live window.
pub fn is_window(hwnd: HWND) -> bool {
    // SAFETY: plain FFI call; IsWindow tolerates stale handles.
    unsafe { IsWindow(Some(hwnd)).as_bool() }
}

pub fn root_ancestor(hwnd: HWND) -> HWND {
    // SAFETY: plain FFI call.
    unsafe { GetAncestor(hwnd, GA_ROOT as u32) }
}

/// A full-screen program (a game, a video, a presentation) is in front, as the shell decides
/// it for its notifications: the shell's state then (2 busy, 3 a Direct3D program full
/// screen, 4 presentation mode), for the log. A maximized window is not full screen.
pub fn fullscreen_app_state() -> Option<i32> {
    // SAFETY: plain FFI call with no arguments.
    let state = unsafe { SHQueryUserNotificationState() }.ok()?;
    matches!(
        state,
        QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE
    )
    .then_some(state)
}

pub fn foreground_window() -> HWND {
    // SAFETY: plain FFI call.
    unsafe { GetForegroundWindow() }
}

/// `GetWindowBand(hwnd, band)`.
type GetWindowBand = unsafe extern "system" fn(HWND, *mut u32) -> windows_core::BOOL;

/// `GetWindowBand` is in user32.dll since Windows 8 and is not documented: it is looked up
/// at run time, so that the program still starts on a Windows that has none.
fn get_window_band() -> Option<GetWindowBand> {
    static PROC: std::sync::OnceLock<Option<GetWindowBand>> = std::sync::OnceLock::new();
    *PROC.get_or_init(|| {
        let name = to_wide("user32.dll");
        // SAFETY: loading a system DLL by name from System32 and looking up an export; the
        // transmute matches the signature of that export.
        unsafe {
            let dll = LoadLibraryExW(
                PCWSTR(name.as_ptr()),
                None,
                LOAD_LIBRARY_SEARCH_SYSTEM32 as u32,
            );
            if dll.0.is_null() {
                return None;
            }
            let proc = GetProcAddress(dll, PCSTR(c"GetWindowBand".as_ptr().cast()))?;
            Some(std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                GetWindowBand,
            >(proc))
        }
    })
}

/// The band of windows `hwnd` stands in, 0 for no window or where Windows does not say.
/// Ordinary windows, the desktop and the taskbar are in band 1; Windows keeps the bands above
/// it for its own shell: 2 for programs with UI access, 4 for Quick settings and the
/// notification center, 5 for Task View, 6 for the Start menu, 13 for Search opened with Win+S
/// (measured on build 26100).
pub fn window_band(hwnd: HWND) -> u32 {
    let mut band = 0u32;
    let Some(get) = get_window_band() else {
        return 0;
    };
    // SAFETY: plain FFI call with an out-pointer to a local.
    if hwnd.0.is_null() || !unsafe { get(hwnd, &mut band) }.as_bool() {
        return 0;
    }
    band
}

pub fn window_from_point(x: i32, y: i32) -> HWND {
    // SAFETY: plain FFI call.
    unsafe { WindowFromPoint(POINT { x, y }) }
}

/// The window that Windows' stand-in `ghost` is shown for. Windows puts a window of class
/// `Ghost` (drawn by dwm.exe) in the place of a top-level window whose program does not
/// answer, and the clicks there go to the stand-in. Null when `ghost` is no such window.
pub fn hung_window_of_ghost(ghost: HWND) -> HWND {
    windows_core::link!("user32.dll" "system" fn HungWindowFromGhostWindow(ghost: HWND) -> HWND);
    // SAFETY: plain FFI call on a window handle.
    unsafe { HungWindowFromGhostWindow(ghost) }
}

/// The class of the first visible window of another program anywhere inside `top` (a desktop
/// organizer or a wallpaper player puts its window into Explorer's desktop window).
pub fn foreign_class_inside(top: HWND) -> Option<String> {
    unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> windows_core::BOOL {
        // SAFETY: `lparam` is the pointer `foreign_class_inside` passed for this call alone.
        let found = unsafe { &mut *(lparam.0 as *mut (u32, Option<String>)) };
        if is_visible(hwnd) && window_pid(hwnd) != found.0 {
            found.1 = Some(class_name(hwnd));
            return false.into();
        }
        true.into()
    }
    let mut found = (window_pid(top), None);
    // SAFETY: the callback only runs inside this call, while `found` lives.
    unsafe {
        let _ = EnumChildWindows(Some(top), Some(each), LPARAM(&mut found as *mut _ as isize));
    }
    found.1
}

/// Detects the desktop window generation by capability (Lively + Rainmeter probes).
pub fn detect_generation() -> Generation {
    let shell = shell_window();
    let noredir = !shell.0.is_null() && (ex_style(shell) & WS_EX_NOREDIRECTIONBITMAP as u32) != 0;
    // SAFETY: querying an export by name; both handles are process-lifetime.
    let topology_export = unsafe {
        let user32 = GetModuleHandleW(PCWSTR(to_wide("user32.dll").as_ptr()));
        !user32.0.is_null()
            && GetProcAddress(
                user32,
                PCSTR(c"GetCurrentMonitorTopologyId".as_ptr().cast()),
            )
            .is_some()
    };
    if noredir != topology_export {
        tracing::warn!(
            noredir,
            topology_export,
            "generation probes disagree; taking OR"
        );
    }
    if noredir || topology_export {
        Generation::Modern
    } else {
        Generation::Legacy
    }
}

fn find_child(parent: HWND, class: &str) -> HWND {
    let class = to_wide(class);
    // SAFETY: strings outlive the call.
    unsafe { FindWindowExW(Some(parent), None, PCWSTR(class.as_ptr()), PCWSTR::null()) }
}

/// The top-level windows of `class`, in z-order (top to bottom): what filtering
/// `top_level_windows` by `class_name` gives, without a class lookup per window.
pub fn windows_of_class(class: &str) -> Vec<HWND> {
    let class = to_wide(class);
    let mut out = Vec::new();
    let mut prev: Option<HWND> = None;
    loop {
        // SAFETY: plain FFI enumeration; the string outlives the call.
        let next = unsafe { FindWindowExW(None, prev, PCWSTR(class.as_ptr()), PCWSTR::null()) };
        if next.0.is_null() {
            break;
        }
        out.push(next);
        prev = Some(next);
    }
    out
}

/// The rectangles of other programs' windows that lie above every window of `fences` in the
/// z-order and hide what is under them: visible, not minimised, not cloaked, not click-through,
/// and solid (`solid_part`). A window among them that covers a monitor hides the fences
/// there, whichever window has the foreground. During a Peek, and while Windows shows the
/// desktop, the fences are above the other windows and the list is empty.
pub fn windows_above(fences: &[HWND]) -> Vec<RECT> {
    above(fences).into_iter().map(|(_, solid)| solid).collect()
}

/// The first window of [`windows_above`] that covers `area` whole: its class, its program's
/// file name and its solid rectangle, for the log lines of a live wallpaper stream that closes
/// or stays closed because nothing shows.
pub fn cover_above(fences: &[HWND], area: &RECT) -> Option<(String, String, RECT)> {
    let (cover, solid) = above(fences).into_iter().find(|(_, c)| {
        c.left <= area.left && c.top <= area.top && c.right >= area.right && c.bottom >= area.bottom
    })?;
    let module = crate::process::image_path(window_pid(cover))
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default();
    Some((class_name(cover), module, solid))
}

fn above(fences: &[HWND]) -> Vec<(HWND, RECT)> {
    let own = std::process::id();
    top_level_windows()
        .into_iter()
        .take_while(|hwnd| !fences.contains(hwnd))
        .filter(|&hwnd| {
            is_visible(hwnd)
                && !is_iconic(hwnd)
                && !is_cloaked(hwnd)
                && window_pid(hwnd) != own
                && ex_style(hwnd) & WS_EX_TRANSPARENT as u32 == 0
        })
        .filter_map(|hwnd| Some((hwnd, solid_part(hwnd)?)))
        .collect()
}

/// The part of a window that hides what lies under it, in screen pixels; None for a window
/// the desktop shows through. Windows itself tells both:
/// - A layered window hides only when it is opaque as a whole. One with a whole-window alpha
///   under 255, one with a colour key and one drawn with UpdateLayeredWindow (per-pixel
///   alpha: Windows has no attributes for it, and none for a layered window that never got
///   any, which is not drawn at all) show what is under them, and a click on a transparent
///   pixel of the last two goes to the window below.
/// - A window with a region hides inside its region only: the region's box when it is one
///   rectangle (a maximised window cut to its monitor), nothing when it is made of several.
///
/// These are the rules of Chromium's occlusion tracker (IsWindowVisibleAndFullyOpaque in
/// ui/gfx/win/hwnd_util.cc), without its rule that leaves out popup windows: a full-screen
/// game is one. Before, only a whole-window alpha of 0 was left out. GitHub #327 (0.5.6): the
/// stream of 动态壁纸实时渲染 stayed closed after a game while the user opened icons of a fence
/// with the mouse, so what counted as the cover let the desktop show and a click through: one
/// of the three kinds above. Which program's window it was is not known.
pub fn solid_part(hwnd: HWND) -> Option<RECT> {
    if ex_style(hwnd) & WS_EX_LAYERED as u32 != 0 {
        let (mut alpha, mut flags) = (0u8, 0u32);
        // SAFETY: out values of this frame; a window that is gone by now answers with an error.
        let asked =
            unsafe { GetLayeredWindowAttributes(hwnd, None, Some(&mut alpha), Some(&mut flags)) };
        let opaque = asked.as_bool()
            && flags & LWA_COLORKEY as u32 == 0
            && (flags & LWA_ALPHA as u32 == 0 || alpha == 255);
        if !opaque {
            return None;
        }
    }
    let rect = crate::window::window_rect(hwnd);
    let mut region = RECT::default();
    // SAFETY: out value of this frame. 0: the window has no region; 2: one rectangle, in the
    // window's own coordinates; 1 and 3: an empty region and one of several rectangles.
    match unsafe { GetWindowRgnBox(hwnd, &mut region) } {
        0 => Some(rect),
        2 => Some(RECT {
            left: rect.left + region.left,
            top: rect.top + region.top,
            right: rect.left + region.right,
            bottom: rect.top + region.bottom,
        }),
        _ => None,
    }
}

/// True when this process shows a dialog box (`#32770`) that another thread than the calling
/// one made: a box Windows put up for an open that runs on a thread of its own (a shortcut
/// whose target is gone, a program that cannot be found). Windows makes such a box on a
/// thread of its choice, not always the one that asked.
pub fn box_of_another_thread_shows() -> bool {
    // SAFETY: plain FFI calls; a window handle that is gone by now answers no.
    let (process, thread) = unsafe { (GetCurrentProcessId(), GetCurrentThreadId()) };
    top_level_windows().into_iter().any(|h| {
        let mut pid = 0u32;
        // SAFETY: as above; `pid` is a local out value.
        let owner = unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        pid == process
            && owner != thread
            // SAFETY: as above.
            && unsafe { IsWindowVisible(h).as_bool() }
            && class_name(h) == "#32770"
    })
}

/// The windows of other programs that Windows has to look into whenever it finds the window
/// under the pointer, wherever the pointer is: visible, layered, not transparent to the mouse
/// and as large as the monitor they are on (an overlay: NVIDIA's has two). Class and program
/// file name of each. Windows reads such a window's picture from the graphics card for that,
/// with the window manager's lock held, after every change of a window's place or size.
pub fn layered_covers() -> Vec<(String, String)> {
    let own = crate::process::current_pid();
    top_level_windows()
        .into_iter()
        .filter_map(|h| {
            let ex = ex_style(h);
            // SAFETY: plain query on a window handle that may be gone by now.
            let visible = unsafe { IsWindowVisible(h).as_bool() };
            if ex & WS_EX_LAYERED as u32 == 0
                || ex & WS_EX_TRANSPARENT as u32 != 0
                || !visible
                || is_cloaked(h)
            {
                return None;
            }
            let pid = window_pid(h);
            if pid == own {
                return None;
            }
            let r = crate::window::window_rect(h);
            let monitor =
                crate::monitors::monitor_from_point((r.left + r.right) / 2, (r.top + r.bottom) / 2);
            let b = crate::monitors::query(monitor)?.bounds;
            let covers = (r.right - r.left) * 10 >= (b.right - b.left) * 9
                && (r.bottom - r.top) * 10 >= (b.bottom - b.top) * 9;
            covers.then(|| {
                let module = crate::process::image_path(pid)
                    .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                    .unwrap_or_default();
                (class_name(h), module)
            })
        })
        .collect()
}

/// Enumerates top-level windows in z-order (top to bottom).
pub fn top_level_windows() -> Vec<HWND> {
    let mut out: Vec<HWND> = Vec::new();
    // SAFETY: the callback only runs during this call with a pointer to `out`.
    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut out as *mut Vec<HWND> as isize));
    }
    out
}

unsafe extern "system" fn enum_proc(hwnd: HWND, data: LPARAM) -> windows_core::BOOL {
    // SAFETY: `data` is the Vec pointer from `top_level_windows`.
    unsafe { (*(data.0 as *mut Vec<HWND>)).push(hwnd) };
    windows_core::BOOL(1)
}

/// Resolves the current desktop icon host. Never cache the result across events.
pub fn resolve_icon_host(generation: Generation) -> Option<IconHost> {
    let progman = shell_window();
    if progman.0.is_null() || class_name(progman) != "Progman" {
        return None;
    }
    let def_view_under_progman = find_child(progman, "SHELLDLL_DefView");

    if generation == Generation::Modern {
        // 24H2+: DefView may be absent for a moment during Explorer restart; still anchor to
        // Progman.
        return Some(IconHost {
            host: progman,
            def_view: def_view_under_progman,
            kind: HostKind::Progman,
        });
    }

    if !def_view_under_progman.0.is_null() {
        return Some(IconHost {
            host: progman,
            def_view: def_view_under_progman,
            kind: HostKind::ProgmanNotYetRaised,
        });
    }

    let explorer_pid = window_pid(progman);
    for hwnd in top_level_windows() {
        if class_name(hwnd) != "WorkerW" || window_pid(hwnd) != explorer_pid {
            continue;
        }
        let def_view = find_child(hwnd, "SHELLDLL_DefView");
        if !def_view.0.is_null() {
            return Some(IconHost {
                host: hwnd,
                def_view,
                kind: HostKind::WorkerW,
            });
        }
    }

    // Last resort: locate the FolderView list view anywhere and take its root.
    let list_view = {
        let class = to_wide("SysListView32");
        let title = to_wide("FolderView");
        // SAFETY: strings outlive the call.
        unsafe { FindWindowExW(None, None, PCWSTR(class.as_ptr()), PCWSTR(title.as_ptr())) }
    };
    if !list_view.0.is_null() {
        let root = root_ancestor(list_view);
        return Some(IconHost {
            host: root,
            def_view: find_child(root, "SHELLDLL_DefView"),
            kind: HostKind::ListViewRoot,
        });
    }
    None
}

const ANCHOR_FLAGS: u32 = (SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER) as u32;

/// A foreign window that can actually occlude the desktop. Minimized terminal
/// windows and zero-sized pseudo-console hosts may keep WS_VISIBLE set.
pub fn has_visible_surface(hwnd: HWND) -> bool {
    if !is_visible(hwnd) || is_iconic(hwnd) || is_cloaked(hwnd) {
        return false;
    }
    let mut rect = RECT::default();
    // SAFETY: caller-supplied HWND and a local, correctly sized output rectangle.
    (unsafe { GetWindowRect(hwnd, &mut rect).as_bool() })
        && rect.right > rect.left
        && rect.bottom > rect.top
}

/// `HRESULT_FROM_WIN32(ERROR_ACCESS_DENIED)`: what `SetWindowPos` reports when UIPI refuses it.
const E_ACCESS_DENIED: windows_core::HRESULT = windows_core::HRESULT(0x8007_0005_u32 as i32);

/// Inserts `hwnd` directly above `host` in the z-order: below the lowest window above `host`
/// that paints a surface, or at the top of the normal band when there is none (HWND_BOTTOM
/// would put `hwnd` under a raised `host`) or when that window is topmost while `host` is not:
/// with no app window open it is the taskbar, and a window inserted after a topmost one becomes
/// topmost itself. A topmost `host` (a fence during Peek) keeps `hwnd` right above it.
///
/// Placing a window below one of an elevated process (an app run as administrator, lowest
/// above the desktop) is refused by UIPI, which would leave `hwnd` wherever it is — over every
/// app. When `host` is the bottom-most window (Progman on current Windows), `hwnd` then goes to
/// the bottom and `host` back under it, which references no foreign window; `hwnd` spends well
/// under a millisecond behind the desktop. Above a host with windows under it (the WorkerW of
/// Windows 10), `hwnd` goes directly above the elevated window instead: other apps stay above.
/// Returns that window then, `None` when `hwnd` is directly above `host`.
pub fn insert_above(hwnd: HWND, host: HWND) -> Result<Option<HWND>> {
    // SAFETY: plain FFI calls on caller-supplied handles.
    unsafe {
        let above = surface_window_above(host, hwnd);
        if above == hwnd {
            return Ok(None);
        }
        // A topmost `hwnd` (show desktop just ended) leaves the topmost band in this one move:
        // placed after a normal window it becomes a normal window; at the top of the normal
        // band only HWND_NOTOPMOST takes it there (HWND_TOP keeps it topmost).
        let insert_after = if above.0.is_null() || (is_topmost(above) && !is_topmost(host)) {
            if is_topmost(hwnd) && !is_topmost(host) {
                HWND_NOTOPMOST
            } else {
                HWND_TOP
            }
        } else {
            above
        };
        match SetWindowPos(hwnd, Some(insert_after), 0, 0, 0, 0, ANCHOR_FLAGS).ok() {
            Err(e)
                if e.code() == E_ACCESS_DENIED
                    && GetWindow(host, GW_HWNDNEXT as u32).0.is_null() =>
            {
                tracing::debug!(
                    ?above,
                    "placement under an elevated window refused; anchoring from the bottom"
                );
                SetWindowPos(hwnd, Some(HWND_BOTTOM), 0, 0, 0, 0, ANCHOR_FLAGS).ok()?;
                // Posted to Explorer's thread: a busy desktop would hold this one (and every
                // fence) until it answers. `hwnd` waits behind the desktop meanwhile.
                SetWindowPos(
                    host,
                    Some(HWND_BOTTOM),
                    0,
                    0,
                    0,
                    0,
                    ANCHOR_FLAGS | SWP_ASYNCWINDOWPOS as u32,
                )
                .ok()?;
                Ok(None)
            }
            Err(e) if e.code() == E_ACCESS_DENIED => {
                tracing::debug!(
                    ?above,
                    "placement under an elevated window refused; placing above it"
                );
                place_above_refused(hwnd, above, is_topmost(host))?;
                Ok(Some(above))
            }
            placed => placed.map(|()| None),
        }
    }
}

/// Puts `hwnd` directly above `refused`, a window UIPI does not let us place a window under:
/// below the first window above it we may reference, or at the top of the normal band when the
/// walk reaches a topmost window (unless `topmost` is asked for) or the top of the z-order.
fn place_above_refused(hwnd: HWND, refused: HWND, topmost: bool) -> Result<()> {
    // SAFETY: plain FFI calls on caller-supplied handles.
    unsafe {
        let mut next = GetWindow(refused, GW_HWNDPREV as u32);
        loop {
            if next == hwnd {
                return Ok(());
            }
            if next.0.is_null() || (is_topmost(next) && !topmost) {
                return SetWindowPos(hwnd, Some(HWND_TOP), 0, 0, 0, 0, ANCHOR_FLAGS).ok();
            }
            match SetWindowPos(hwnd, Some(next), 0, 0, 0, 0, ANCHOR_FLAGS).ok() {
                Err(e) if e.code() == E_ACCESS_DENIED => next = GetWindow(next, GW_HWNDPREV as u32),
                placed => return placed,
            }
        }
    }
}

/// Puts windows directly above others in one step (`DeferWindowPos`): each pair is a window
/// and the window of this process it goes directly above, into that window's band (always on
/// top when that one is, ordinary when it is not). A window of `pairs` that
/// stands above another pair's `below` now does not count as what is above it (it is on its
/// way to its own place). Returns how many windows were moved. One by one when Windows
/// refuses the batch.
pub fn insert_each_directly_above(pairs: &[(HWND, HWND)]) -> usize {
    // SAFETY: plain FFI calls on caller-supplied handles.
    unsafe {
        let moves: Vec<(HWND, HWND)> = pairs
            .iter()
            .filter_map(|&(hwnd, below)| {
                let mut above = GetWindow(below, GW_HWNDPREV as u32);
                if above == hwnd {
                    return None;
                }
                while !above.0.is_null() && pairs.iter().any(|(w, _)| *w == above) {
                    above = GetWindow(above, GW_HWNDPREV as u32);
                }
                let on_top = is_topmost(below);
                let insert_after = if above.0.is_null() || is_topmost(above) != on_top {
                    if on_top {
                        HWND_TOPMOST
                    } else if is_topmost(hwnd) {
                        HWND_NOTOPMOST
                    } else {
                        HWND_TOP
                    }
                } else {
                    above
                };
                Some((hwnd, insert_after))
            })
            .collect();
        let mut batch = if moves.len() > 1 {
            BeginDeferWindowPos(moves.len() as i32)
        } else {
            HDWP::default()
        };
        for &(hwnd, insert_after) in &moves {
            if batch.0.is_null() {
                break;
            }
            batch = DeferWindowPos(batch, hwnd, Some(insert_after), 0, 0, 0, 0, ANCHOR_FLAGS);
        }
        if batch.0.is_null() || !EndDeferWindowPos(batch).as_bool() {
            for &(hwnd, insert_after) in &moves {
                let _ = SetWindowPos(hwnd, Some(insert_after), 0, 0, 0, 0, ANCHOR_FLAGS);
            }
        }
        moves.len()
    }
}

/// The lowest window above `host` that paints a surface, which `insert_above` places `hwnd`
/// under; `hwnd` itself when it comes first, a null HWND when there is none.
pub fn surface_window_above(host: HWND, hwnd: HWND) -> HWND {
    // SAFETY: plain FFI calls on caller-supplied handles.
    unsafe {
        let mut above = GetWindow(host, GW_HWNDPREV as u32);
        // Nonvisual windows can sit directly above Progman. A minimized elevated
        // terminal may reject relative placement even though it paints no surface.
        while !above.0.is_null() && above != hwnd && !has_visible_surface(above) {
            above = GetWindow(above, GW_HWNDPREV as u32);
        }
        above
    }
}

/// The window directly above `hwnd` in the z-order (null HWND if none).
pub fn window_above(hwnd: HWND) -> HWND {
    // SAFETY: plain FFI call.
    unsafe { GetWindow(hwnd, GW_HWNDPREV as u32) }
}

/// Inserts `hwnd` directly below `reference` in the z-order.
pub fn insert_after(hwnd: HWND, reference: HWND) -> Result<()> {
    // SAFETY: plain FFI call.
    unsafe { SetWindowPos(hwnd, Some(reference), 0, 0, 0, 0, ANCHOR_FLAGS).ok() }
}

pub fn is_topmost(hwnd: HWND) -> bool {
    ex_style(hwnd) & WS_EX_TOPMOST as u32 != 0
}

/// Moves `hwnd` into (or out of) the topmost band without activating it.
pub fn set_topmost(hwnd: HWND, on: bool) -> Result<()> {
    let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
    // SAFETY: plain FFI call.
    unsafe { SetWindowPos(hwnd, Some(after), 0, 0, 0, 0, ANCHOR_FLAGS).ok() }
}

/// Places a normal window at the bottom of the topmost band without activating it: below the
/// visible topmost windows (the taskbar, a window another program pinned). Hidden helper
/// windows (such as IMEs) can have the topmost style even below ordinary app windows, so they
/// cannot define the insertion point. The window enters the band first: a normal window placed
/// after the last topmost window of all stays a normal window, above the foreground window at
/// best (it became topmost only while a hidden topmost window happened to lie further down).
/// Several of them come in one step (`DeferWindowPos`), the last one on top: one by one, a
/// picture showed some of them and the next one the others.
pub fn raise_below_topmost_windows(hwnds: &[HWND]) -> Result<()> {
    let foreground = root_ancestor(foreground_window());
    let last_topmost = top_level_windows()
        .into_iter()
        .take_while(|&w| w != foreground || is_topmost(w))
        .filter(|&w| is_topmost(w) && has_visible_surface(w))
        .last();
    let all_after = |after: HWND| -> Result<()> {
        // SAFETY: plain FFI calls on caller-supplied handles.
        unsafe {
            let mut batch = BeginDeferWindowPos(hwnds.len() as i32);
            for &hwnd in hwnds {
                if batch.0.is_null() {
                    break;
                }
                batch = DeferWindowPos(batch, hwnd, Some(after), 0, 0, 0, 0, ANCHOR_FLAGS);
            }
            if batch.0.is_null() || !EndDeferWindowPos(batch).as_bool() {
                for &hwnd in hwnds {
                    SetWindowPos(hwnd, Some(after), 0, 0, 0, 0, ANCHOR_FLAGS).ok()?;
                }
            }
        }
        Ok(())
    };
    all_after(HWND_TOPMOST)?;
    last_topmost.map_or(Ok(()), all_after)
}

/// Raises `hwnd` to the top of whichever band (topmost / normal) it is in.
pub fn raise_in_band(hwnd: HWND) -> Result<()> {
    // SAFETY: plain FFI call.
    unsafe { SetWindowPos(hwnd, Some(HWND_TOP), 0, 0, 0, 0, ANCHOR_FLAGS).ok() }
}

/// Pushes `hwnd` to the bottom of the non-topmost band.
pub fn send_to_bottom(hwnd: HWND) -> Result<()> {
    // SAFETY: plain FFI call.
    unsafe { SetWindowPos(hwnd, Some(HWND_BOTTOM), 0, 0, 0, 0, ANCHOR_FLAGS).ok() }
}

/// True when a window of class `class` exists *below* `host` in the z-order — i.e. Explorer
/// has raised the desktop above our (normally just-above-host) windows.
pub fn is_below(host: HWND, class: &str) -> bool {
    let class = to_wide(class);
    // SAFETY: strings outlive the call.
    let found = unsafe { FindWindowExW(None, Some(host), PCWSTR(class.as_ptr()), PCWSTR::null()) };
    !found.0.is_null()
}

pub fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked: u32 = 0;
    // SAFETY: out-pointer sized for a DWORD.
    unsafe {
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED as u32,
            (&mut cloaked as *mut u32).cast(),
            size_of::<u32>() as u32,
        );
    }
    cloaked != 0
}

/// `DWMWA_EXTENDED_FRAME_BOUNDS` (not in the generated bindings).
const EXTENDED_FRAME_BOUNDS: u32 = 9;

/// The rectangle a window is drawn in: `GetWindowRect` of a resizable window also holds its
/// invisible resize borders. `None` when DWM does not answer (a window that is gone).
pub fn frame_rect(hwnd: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    // SAFETY: out-pointer sized for a RECT.
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            EXTENDED_FRAME_BOUNDS,
            (&mut rect as *mut RECT).cast(),
            size_of::<RECT>() as u32,
        )
        .ok()
        .ok()?;
    }
    Some(rect)
}

pub fn set_cloak(hwnd: HWND, cloak: bool) -> Result<()> {
    let value: i32 = cloak as i32;
    // SAFETY: value outlives the call.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_CLOAK as u32,
            (&value as *const i32).cast(),
            size_of::<i32>() as u32,
        )
        .ok()
    }
}

pub fn hide_window(hwnd: HWND) {
    // SAFETY: plain FFI call.
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

/// Minimizes the window, also while a menu of its thread is open: Windows drops an
/// `SC_MINIMIZE` then.
pub fn minimize_window(hwnd: HWND) {
    const SW_MINIMIZE: i32 = 6;
    // SAFETY: plain FFI call.
    unsafe {
        let _ = ShowWindow(hwnd, SW_MINIMIZE);
    }
}

pub fn show_no_activate(hwnd: HWND) {
    // SAFETY: plain FFI call.
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
}

/// Registers (or looks up) the `TaskbarCreated` broadcast message id.
pub fn taskbar_created_message() -> u32 {
    let name = to_wide("TaskbarCreated");
    // SAFETY: string outlives the call.
    unsafe { RegisterWindowMessageW(PCWSTR(name.as_ptr())) }
}

/// Taps the unassigned virtual key 0xE8 while Alt is held, so that releasing Alt is not a lone
/// Alt press for the foreground window (which would open its menu bar). AutoHotkey's
/// `#MenuMaskKey` does the same.
pub fn mask_alt_release() {
    const VK_UNASSIGNED: u8 = 0xE8;
    // SAFETY: plain FFI calls; synthesizes keyboard input for the current session.
    unsafe {
        keybd_event(VK_UNASSIGNED, 0, 0, 0);
        keybd_event(VK_UNASSIGNED, 0, KEYEVENTF_KEYUP as u32, 0);
    }
}

/// Explorer's desktop windows from the top of the z-order down, for the log: every visible
/// top-level `Progman` / `WorkerW` of the shell's process as `Class#handle`, with `(icons)` on
/// the one that holds the icon view and `+N` for N visible windows of other programs directly
/// inside it (a live wallpaper's player). Windows 10 and Windows 11 up to 23H2 make and destroy
/// the `WorkerW` ones when the desktop is raised or lowered and when the wallpaper layer is
/// split off: a log without them could not tell which window a wallpaper that went black for a
/// moment (#187) belonged to. Windows 11 24H2 and later keep all of it inside `Progman` once a
/// player asked for the split: what is in there follows from the top down in `[…]`, the icon
/// view with `layered` (what is under it shows) and `hidden` (its icons), `other` for a window
/// of another program. A player that nobody sees (feedback #393) lies under one that covers
/// it. Class names, handles and counts only.
pub fn describe_desktop_windows() -> String {
    // The windows directly inside `parent`, from the top down.
    let children = |parent: HWND| {
        let mut all = Vec::new();
        let next = |after: Option<HWND>| {
            // SAFETY: plain FFI enumeration of the window's direct children.
            unsafe { FindWindowExW(Some(parent), after, PCWSTR::null(), PCWSTR::null()) }
        };
        let mut child = next(None);
        // (A window that leaves meanwhile ends the walk; one that keeps coming does not go on
        // for ever.)
        while !child.0.is_null() && all.len() < 64 {
            all.push(child);
            child = next(Some(child));
        }
        all
    };
    let explorer = window_pid(shell_window());
    let mut out = String::new();
    for hwnd in top_level_windows() {
        if explorer == 0 || !is_visible(hwnd) || window_pid(hwnd) != explorer {
            continue;
        }
        let class = class_name(hwnd);
        if class != "Progman" && class != "WorkerW" {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&format!("{class}#{:x}", hwnd.0 as usize));
        if !find_child(hwnd, "SHELLDLL_DefView").0.is_null() {
            out.push_str("(icons)");
        }
        let foreign = |w: &HWND| is_visible(*w) && window_pid(*w) != explorer;
        let count = |parent| match children(parent).iter().filter(|w| foreign(w)).count() {
            0 => String::new(),
            n => format!("+{n}"),
        };
        out.push_str(&count(hwnd));
        let inside = children(hwnd);
        if class != "Progman" || !inside.iter().any(|w| class_name(*w) == "WorkerW") {
            continue;
        }
        let parts = inside.iter().filter(|w| is_visible(**w)).map(|&w| {
            let layered = ex_style(w) & WS_EX_LAYERED as u32 != 0;
            match class_name(w).as_str() {
                _ if foreign(&w) => "other".to_string(),
                "SHELLDLL_DefView" => format!(
                    "icons{}{}",
                    if layered { ":layered" } else { "" },
                    match is_visible(find_child(w, "SysListView32")) {
                        true => "",
                        false => ":hidden",
                    }
                ),
                class => format!("{class}{}", count(w)),
            }
        });
        out.push_str(&format!("[{}]", parts.collect::<Vec<_>>().join(" ")));
    }
    out
}

/// Whether Explorer shows its wallpaper layer: a visible top-level `WorkerW` of the shell's
/// process that does not hold the icon view. Windows 10 and Windows 11 up to 23H2 draw the
/// wallpaper there once the icon view has left `Progman` for a `WorkerW` of its own.
pub fn wallpaper_layer_shows() -> bool {
    wallpaper_layer().is_some()
}

/// Explorer's wallpaper layer while it shows (see [`wallpaper_layer_shows`]).
pub fn wallpaper_layer() -> Option<HWND> {
    let explorer = window_pid(shell_window());
    windows_of_class("WorkerW").into_iter().find(|&hwnd| {
        explorer != 0
            && is_visible(hwnd)
            && window_pid(hwnd) == explorer
            && find_child(hwnd, "SHELLDLL_DefView").0.is_null()
    })
}

/// Asks Explorer to show its wallpaper layer: message 0x052C to `Progman` with 0xD and 1, as
/// live wallpaper players send it. Posted, so an Explorer that is busy does not hold the
/// caller. False when there is no `Progman` or the message could not be posted.
pub fn ask_for_wallpaper_layer() -> bool {
    const SPLIT_OFF_WALLPAPER: u32 = 0x052C;
    let progman = shell_window();
    if progman.0.is_null() || class_name(progman) != "Progman" {
        return false;
    }
    // SAFETY: plain FFI call on Explorer's window.
    unsafe { PostMessageW(Some(progman), SPLIT_OFF_WALLPAPER, WPARAM(0xD), LPARAM(1)).as_bool() }
}

/// Whether `hwnd` is maximized.
pub fn is_zoomed(hwnd: HWND) -> bool {
    windows_core::link!("user32.dll" "system" fn IsZoomed(hwnd: HWND) -> windows_core::BOOL);
    // SAFETY: plain FFI call; tolerates stale handles.
    unsafe { IsZoomed(hwnd).as_bool() }
}

/// Human-readable z-order dump around the fences, for spike logs.
pub fn describe_zorder(interesting: &[HWND], all_visible: bool) -> String {
    let mut lines = Vec::new();
    for (i, h) in top_level_windows().into_iter().enumerate() {
        let cls = class_name(h);
        let tagged = interesting.contains(&h);
        let is_shell = cls == "Progman" || (cls == "WorkerW" && is_visible(h));
        if tagged || is_shell || (all_visible && is_visible(h) && !is_cloaked(h)) {
            lines.push(format!(
                "{i:4} {:>18} {:#x} vis={} cloak={} iconic={}{}",
                cls,
                h.0 as usize,
                is_visible(h) as u8,
                is_cloaked(h) as u8,
                is_iconic(h) as u8,
                if tagged { "  <== ours" } else { "" }
            ));
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod anchor_tests {
    use super::*;
    use crate::window::{ClassOptions, WindowBuilder, WindowClass, ZOrder, style, swp};

    #[test]
    fn desktop_placement_skips_hidden_popups() -> Result<()> {
        let class = WindowClass::register("PecoFence.Test.VisibleAnchor", ClassOptions::default())?;
        let make = || {
            WindowBuilder::new(&class)
                .style(style::POPUP)
                .ex_style(style::EX_TOOLWINDOW | style::EX_NOACTIVATE)
                .bounds(-32000, -32000, 1, 1)
                .create(Box::new(|_, _, _, _| None))
        };
        let host = make()?;
        let reference = make()?;
        let hidden_popup = make()?;
        let target = make()?;
        host.show_no_activate();
        reference.show_no_activate();
        target.show_no_activate();
        hidden_popup.set_bounds_z(
            0,
            0,
            0,
            0,
            ZOrder::After(reference.hwnd()),
            swp::NOMOVE | swp::NOSIZE,
        )?;
        host.set_bounds_z(
            0,
            0,
            0,
            0,
            ZOrder::After(hidden_popup.hwnd()),
            swp::NOMOVE | swp::NOSIZE,
        )?;
        assert_eq!(window_above(host.hwnd()), hidden_popup.hwnd());
        insert_above(target.hwnd(), host.hwnd())?;
        assert_eq!(window_above(target.hwnd()), reference.hwnd());
        // Already in the correct visible position: do not try inserting after itself.
        insert_above(target.hwnd(), host.hwnd())?;
        assert_eq!(window_above(target.hwnd()), reference.hwnd());
        Ok(())
    }

    /// Only a window that is opaque as a whole hides what is under it, and one with a region
    /// only inside the region (GitHub #327).
    #[test]
    fn a_window_the_desktop_shows_through_has_no_solid_part() -> Result<()> {
        let class = WindowClass::register("PecoFence.Test.SolidPart", ClassOptions::default())?;
        let make = |ex| {
            WindowBuilder::new(&class)
                .style(style::POPUP)
                .ex_style(style::EX_TOOLWINDOW | style::EX_NOACTIVATE | ex)
                .bounds(-32000, -32000, 80, 60)
                .create(Box::new(|_, _, _, _| None))
        };
        let plain = make(0)?;
        let layered = make(style::EX_LAYERED)?;
        for w in [&plain, &layered] {
            w.show_no_activate();
        }
        let whole = crate::window::window_rect(plain.hwnd());
        assert_eq!(
            solid_part(plain.hwnd()),
            Some(whole),
            "not layered, no region"
        );
        // No attributes (as a window drawn with UpdateLayeredWindow): Windows cannot say that
        // it is opaque.
        assert_eq!(solid_part(layered.hwnd()), None, "layered, no attributes");
        for (alpha, solid) in [(0u8, false), (1, false), (254, false), (255, true)] {
            // SAFETY: our own off-screen fixture.
            unsafe {
                SetLayeredWindowAttributes(layered.hwnd(), COLORREF(0), alpha, LWA_ALPHA as u32)
                    .ok()?
            };
            assert_eq!(solid_part(layered.hwnd()).is_some(), solid, "alpha {alpha}");
        }
        // A colour key: where the window has that colour the desktop shows.
        // SAFETY: as above.
        unsafe {
            SetLayeredWindowAttributes(layered.hwnd(), COLORREF(0), 255, LWA_COLORKEY as u32)
                .ok()?
        };
        assert_eq!(solid_part(layered.hwnd()), None, "colour key");
        // One rectangle as the region: that part hides. Windows owns a region once it is set.
        // SAFETY: our own fixture and regions made here.
        unsafe {
            let part = CreateRectRgn(10, 5, 50, 40);
            SetWindowRgn(plain.hwnd(), Some(part), false);
        }
        let part = RECT {
            left: whole.left + 10,
            top: whole.top + 5,
            right: whole.left + 50,
            bottom: whole.top + 40,
        };
        assert_eq!(
            solid_part(plain.hwnd()),
            Some(part),
            "a region of one rectangle"
        );
        // Two rectangles (a window with a hole or a shape): nothing counts.
        // SAFETY: as above; the second region is only a source and is deleted here.
        unsafe {
            let shape = CreateRectRgn(0, 0, 20, 20);
            let more = CreateRectRgn(40, 30, 80, 60);
            CombineRgn(Some(shape), Some(shape), Some(more), RGN_OR);
            let _ = DeleteObject(HGDIOBJ(more.0));
            SetWindowRgn(plain.hwnd(), Some(shape), false);
        }
        assert_eq!(solid_part(plain.hwnd()), None, "a region of two rectangles");
        Ok(())
    }

    #[test]
    fn desktop_placement_skips_empty_minimized_and_cloaked_windows() -> Result<()> {
        let class =
            WindowClass::register("PecoFence.Test.NonvisualAnchor", ClassOptions::default())?;
        let make = || {
            WindowBuilder::new(&class)
                .style(style::POPUP)
                .ex_style(style::EX_TOOLWINDOW | style::EX_NOACTIVATE)
                .bounds(-32000, -32000, 1, 1)
                .create(Box::new(|_, _, _, _| None))
        };
        for mode in ["empty", "minimized", "cloaked"] {
            let host = make()?;
            let reference = make()?;
            let phantom = make()?;
            let target = make()?;
            for w in [&host, &reference, &phantom, &target] {
                w.show_no_activate();
            }
            match mode {
                "empty" => phantom.set_bounds(-32000, -32000, 0, 0)?,
                "minimized" => {
                    // SAFETY: our own off-screen fixture, without activation.
                    unsafe {
                        windows_sys::Win32::UI::WindowsAndMessaging::ShowWindow(
                            phantom.hwnd().0,
                            windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWMINNOACTIVE,
                        );
                    }
                }
                "cloaked" => set_cloak(phantom.hwnd(), true)?,
                _ => unreachable!(),
            }
            assert!(!has_visible_surface(phantom.hwnd()), "{mode}");
            phantom.set_bounds_z(
                0,
                0,
                0,
                0,
                ZOrder::After(reference.hwnd()),
                swp::NOMOVE | swp::NOSIZE,
            )?;
            host.set_bounds_z(
                0,
                0,
                0,
                0,
                ZOrder::After(phantom.hwnd()),
                swp::NOMOVE | swp::NOSIZE,
            )?;
            insert_above(target.hwnd(), host.hwnd())?;
            assert_eq!(window_above(target.hwnd()), reference.hwnd(), "{mode}");
        }
        Ok(())
    }
}
