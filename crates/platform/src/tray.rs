//! Notification-area icon and popup menus.

use crate::bindings::*;
use crate::wide::to_wide;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
use windows_core::{Error, PCSTR, PCWSTR, Result};

windows_core::link!("user32.dll" "system" fn GetMenuState(hmenu: HMENU, uid: u32, uflags: u32) -> u32);
windows_core::link!("user32.dll" "system" fn GetMenuStringW(hmenu: HMENU, uiditem: u32, lpstring: windows_core::PWSTR, cchmax: i32, flags: u32) -> i32);
windows_core::link!("user32.dll" "system" fn EndMenu() -> windows_core::BOOL);
/// `MFT_RADIOCHECK`: a checked item shows a bullet, as Windows marks one choice of several.
const MFT_RADIOCHECK: u32 = 0x200;
windows_core::link!("user32.dll" "system" fn GetSubMenu(hmenu: HMENU, npos: i32) -> HMENU);
windows_core::link!("user32.dll" "system" fn InsertMenuW(hmenu: HMENU, uposition: u32, uflags: u32, uidnewitem: usize, lpnewitem: PCWSTR) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn IsMenu(hmenu: HMENU) -> windows_core::BOOL);

/// Microseconds spent in [`PopupMenu`]s so far (`TrackPopupMenuEx` waits for the user).
static MENU_TIME_US: AtomicU64 = AtomicU64::new(0);

/// How long this process has waited in popup menus so far, so code timed around one can leave
/// the user's time in it out. The other waits that go on handling this thread's messages
/// count with them (`window::pumping`: a question box, Windows' file and colour dialogs).
pub fn time_in_menus() -> Duration {
    Duration::from_micros(MENU_TIME_US.load(Ordering::Relaxed))
}

/// `window::pumping` has waited that long.
pub(crate) fn add_pumped(waited: Duration) {
    MENU_TIME_US.fetch_add(waited.as_micros() as u64, Ordering::Relaxed);
}

/// `TPM_VERTICAL`: a menu that cannot open at its point without covering the rectangle it
/// keeps clear of goes above or below that rectangle first, then beside it.
const TPM_VERTICAL: u32 = 0x0040;
/// A rectangle named with [`keep_clear_next`] counts for a menu opened within this time.
const KEEP_CLEAR_FOR: Duration = Duration::from_secs(1);

thread_local! {
    /// The rectangle the next menu keeps clear of, and when it was named.
    static KEEP_CLEAR: std::cell::Cell<Option<(RECT, Instant)>> =
        const { std::cell::Cell::new(None) };
}

/// The next menu this thread shows (within a second) opens clear of `rect` (screen px): the
/// icon a menu opened with the keyboard is for. Without it Windows slides a menu that has no
/// room under its point up, over the icon.
pub fn keep_clear_next(rect: RECT) {
    KEEP_CLEAR.with(|k| k.set(Some((rect, Instant::now()))));
}

/// Closes the popup menu this thread shows, if any (its `TrackPopupMenuEx` returns 0).
pub fn end_menu() {
    // SAFETY: plain FFI call.
    unsafe {
        let _ = EndMenu();
    }
}

/// The popup menus are dark ([`set_dark_menus`]): item glyphs take the dark menu's text colours.
static DARK_MENUS: AtomicBool = AtomicBool::new(false);

/// Draws this process's popup menus dark or light from the next one on, the shell's entries
/// and submenus included. Windows documents no switch for this: uxtheme exports it by ordinal
/// only (135 `SetPreferredAppMode`, 136 `FlushMenuThemes`), and before Windows 10 1903 (build
/// 18362) ordinal 135 is another function, so older builds keep their light menus.
pub fn set_dark_menus(dark: bool) {
    // The shell helper takes the same mode before it builds a menu ([`dark_menus`]): Windows
    // and menu extensions make a row's picture for the mode of the process they are in
    // (「共享」: black in a light program, white in a dark one).
    /// `PreferredAppMode::ForceDark` / `ForceLight`.
    const FORCE_DARK: i32 = 2;
    const FORCE_LIGHT: i32 = 3;
    if set_app_mode(if dark { FORCE_DARK } else { FORCE_LIGHT }) {
        DARK_MENUS.store(dark, Ordering::Relaxed);
        crate::windows_icons::prepare();
    }
}

/// Windows' own boxes in this process (delete, replace, the progress of a copy, their menus)
/// are dark when Windows' mode for apps is, as File Explorer's are. A process that says
/// nothing gets them half dark: a dark title over a light box (GitHub #359).
pub fn follow_apps_mode() {
    /// `PreferredAppMode::AllowDark`, which File Explorer takes.
    const ALLOW_DARK: i32 = 1;
    set_app_mode(ALLOW_DARK);
}

/// False: this Windows has no such mode.
fn set_app_mode(mode: i32) -> bool {
    if crate::desktop::os_build() < 18362 {
        return false;
    }
    let name = to_wide("uxtheme.dll");
    // SAFETY: loading a system DLL from System32 and looking up two exports by ordinal; the
    // transmutes match their signatures on every build that has them (checked above).
    unsafe {
        let dll = LoadLibraryExW(
            PCWSTR(name.as_ptr()),
            None,
            LOAD_LIBRARY_SEARCH_SYSTEM32 as u32,
        );
        if dll.0.is_null() {
            return false;
        }
        let (Some(set_mode), Some(flush)) = (
            GetProcAddress(dll, PCSTR(135 as *const u8)),
            GetProcAddress(dll, PCSTR(136 as *const u8)),
        ) else {
            return false;
        };
        let set_mode = std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            unsafe extern "system" fn(i32) -> i32,
        >(set_mode);
        let flush = std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            unsafe extern "system" fn(),
        >(flush);
        set_mode(mode);
        flush();
    }
    true
}

/// Creates a 32-bit icon from premultiplied BGRA pixels.
pub fn icon_from_bgra(width: i32, height: i32, bgra: &[u8]) -> Result<HICON> {
    // SAFETY: the pixel buffer matches width*height*4; GDI copies it.
    unsafe {
        let color = CreateBitmap(width, height, 1, 32, Some(bgra.as_ptr().cast()));
        let mask = CreateBitmap(width, height, 1, 1, None);
        let info = ICONINFO {
            fIcon: windows_core::BOOL(1),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        };
        let icon = CreateIconIndirect(&info);
        let _ = DeleteObject(HGDIOBJ(color.0));
        let _ = DeleteObject(HGDIOBJ(mask.0));
        if icon.0.is_null() {
            return Err(Error::from_thread());
        }
        Ok(icon)
    }
}

/// An HICON destroyed on drop (window caption icons and the like).
pub struct OwnedIcon(HICON);

impl OwnedIcon {
    pub fn from_bgra(size: i32, bgra: &[u8]) -> Result<Self> {
        icon_from_bgra(size, size, bgra).map(Self)
    }

    /// Raw handle value for `WM_SETICON`.
    pub fn raw(&self) -> isize {
        self.0.0 as isize
    }
}

impl Drop for OwnedIcon {
    fn drop(&mut self) {
        destroy_icon(self.0);
    }
}

pub fn destroy_icon(icon: HICON) {
    // SAFETY: plain FFI call.
    unsafe {
        let _ = DestroyIcon(icon);
    }
}

/// A hidden icon that came back for a notification stays at least this long: the end of an
/// earlier notification is reported right after the next one went up.
const LOAN_MIN: Duration = Duration::from_secs(1);
/// And at most this long, when Windows never reports the notification's end (it does not for
/// one it keeps back, as during 请勿打扰).
const LOAN_MAX_MS: u32 = 30_000;

/// The longest the end of the program waits for the tray thread to take the icon out.
const END_WAIT: Duration = Duration::from_secs(2);

/// One `Shell_NotifyIcon` for the tray thread. That call waits for Explorer's taskbar (0.4 s
/// measured while Explorer was busy), so the thread that owns the windows never makes it: it
/// queues the call, and the tray thread makes the calls in the order they were asked for.
struct Call {
    what: &'static str,
    /// `NIM_ADD`, `NIM_MODIFY` or `NIM_DELETE`.
    message: u32,
    /// Not 0: a failure is told to the icon's window ([`TRAY_EVENT_ADD_FAILED`]) with this
    /// number, the milliseconds its asker wants before the next try.
    retry_ms: u32,
    data: NOTIFYICONDATAW,
    asked: Instant,
}

// SAFETY: the window and icon handles in `data` are only passed on to Explorer.
unsafe impl Send for Call {}

impl Call {
    fn make(mut self) {
        let queued_ms = self.asked.elapsed().as_millis() as u64;
        let begun = Instant::now();
        // SAFETY: fully initialized structure.
        let (ok, code) = unsafe {
            let mut ok = Shell_NotifyIconW(self.message, &self.data).as_bool();
            let refused = Error::from_thread().code();
            if self.message == NIM_ADD as u32 {
                // Already present (`TaskbarCreated` also comes on other occasions) is success.
                ok = ok || Shell_NotifyIconW(NIM_MODIFY as u32, &self.data).as_bool();
                if ok {
                    self.data.Anonymous.uVersion = NOTIFYICON_VERSION_4 as u32;
                    let _ = Shell_NotifyIconW(NIM_SETVERSION as u32, &self.data);
                }
            }
            (ok, if ok { Default::default() } else { refused })
        };
        // `what`: a field name whose text the shareable log keeps (share_log's code text).
        let what = self.what;
        tracing::info!(
            what,
            ok,
            error = %code,
            queued_ms,
            took_ms = begun.elapsed().as_millis() as u64,
            "tray: the taskbar answered"
        );
        if !ok && self.retry_ms > 0 {
            let (to, message) = (self.data.hWnd, self.data.uCallbackMessage);
            let event = TRAY_EVENT_ADD_FAILED as isize;
            crate::window::post_message(to, message, self.retry_ms as usize, event);
        }
    }
}

/// The tray thread: makes the queued calls one after the other until the queue is closed.
/// Dropping `_ended` tells [`TrayIcon`]'s drop that the last call is made.
fn tray_thread(calls: Receiver<Call>, _ended: Sender<()>) {
    tracing::debug!("tray: thread started");
    for call in calls {
        call.make();
    }
    tracing::debug!("tray: thread ends, its queue is closed");
}

/// A notification-area icon; removed on drop. Keeps what it was added with, so it can be
/// added again when Explorer restarts.
pub struct TrayIcon {
    hwnd: HWND,
    id: u32,
    callback_message: u32,
    icon: HICON,
    tip: String,
    /// False keeps the icon out of the notification area ([`Self::set_wanted`]).
    wanted: Cell<bool>,
    /// Since when an unwanted icon is in the notification area for a notification.
    lent: Cell<Option<Instant>>,
    /// Timer on `hwnd` that ends such a loan after [`LOAN_MAX_MS`]; its owner calls
    /// [`Self::end_loan`] then.
    loan_timer: usize,
    /// The tray thread's queue (None: no thread could be started, the calls are made here).
    calls: Option<Sender<Call>>,
    /// Disconnected once the tray thread has ended.
    ended: Receiver<()>,
}

impl TrayIcon {
    /// An icon for `hwnd`, not in the notification area until [`Self::show`]. Notifications
    /// arrive as `callback_message` on `hwnd` (NOTIFYICON_VERSION_4: `LOWORD(lParam)` = event
    /// such as `WM_CONTEXTMENU`/`NIN_SELECT`, x/y in wParam; [`TRAY_EVENT_ADD_FAILED`] comes
    /// from the tray thread). `icon` must outlive the tray icon.
    pub fn new(hwnd: HWND, id: u32, callback_message: u32, icon: HICON, tip: &str) -> Self {
        let (calls, queue) = channel();
        let (ended_tx, ended) = channel();
        let calls = std::thread::Builder::new()
            .name("pecofence-tray".into())
            .spawn(move || tray_thread(queue, ended_tx))
            .map_err(|e| tracing::error!(error = %e, "tray: no thread, calls stay on this one"))
            .ok()
            .map(|_| calls);
        Self {
            calls,
            ended,
            hwnd,
            id,
            callback_message,
            icon,
            tip: tip.to_string(),
            wanted: Cell::new(true),
            lent: Cell::new(None),
            loan_timer: 0,
        }
    }

    /// The timer of `hwnd` that ends the stay of an unwanted icon (see [`Self::end_loan`]).
    pub fn with_loan_timer(mut self, timer: usize) -> Self {
        self.loan_timer = timer;
        self
    }

    /// The user wants the icon in the notification area or not. Not wanted, it is taken out
    /// now and [`Self::show`] adds nothing; a notification still brings it for as long as it
    /// shows ([`Self::show_info`]). Wanted, it is added now (`retry_ms`: see [`Self::show`]).
    pub fn set_wanted(&self, wanted: bool, retry_ms: u32) {
        self.wanted.set(wanted);
        self.lent.set(None);
        crate::window::kill_timer(self.hwnd, self.loan_timer);
        if wanted {
            self.add(retry_ms);
        } else {
            self.remove();
        }
    }

    /// What the last [`Self::set_wanted`] said (true before the first).
    pub fn wanted(&self) -> bool {
        self.wanted.get()
    }

    /// Adds the icon to the notification area, unless the user does not want it there. Call it
    /// again on `TaskbarCreated`: a restarted Explorer starts without anyone's icons. A taskbar
    /// that does not take it says so with [`TRAY_EVENT_ADD_FAILED`], whose wParam is
    /// `retry_ms`: how long the caller wants to wait before it tries again.
    pub fn show(&self, retry_ms: u32) {
        if !self.wanted.get() {
            // A new taskbar has neither the lent icon nor its notification.
            self.lent.set(None);
            return;
        }
        self.add(retry_ms);
    }

    /// Queues `call` for the tray thread.
    fn call(&self, what: &'static str, message: i32, retry_ms: u32, data: NOTIFYICONDATAW) {
        let call = Call {
            what,
            message: message as u32,
            retry_ms,
            data,
            asked: Instant::now(),
        };
        match &self.calls {
            // A thread that is gone hands the call back.
            Some(queue) => queue.send(call).unwrap_or_else(|back| back.0.make()),
            None => call.make(),
        }
    }

    /// `retry_ms` 0: the icon comes for a notice, and nobody is told when it does not.
    fn add(&self, retry_ms: u32) {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: self.id,
            uFlags: (NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP) as u32,
            uCallbackMessage: self.callback_message,
            hIcon: self.icon,
            ..Default::default()
        };
        copy_tip(&mut data.szTip, &self.tip);
        let what = if retry_ms > 0 {
            "add"
        } else {
            "add for a notice"
        };
        self.call(what, NIM_ADD, retry_ms, data);
    }

    /// Shows a toast/balloon notification. Windows shows one only for an icon that is in the
    /// notification area, so an unwanted icon is added for as long as the notification shows:
    /// until [`Self::balloon_gone`] or [`Self::end_loan`]. An empty `text` takes the
    /// notification on screen away.
    pub fn show_info(&self, title: &str, text: &str, warning: bool) {
        if !self.wanted.get() && !text.is_empty() {
            self.add(0);
            self.lent.set(Some(Instant::now()));
            crate::window::set_timer(self.hwnd, self.loan_timer, LOAN_MAX_MS);
            tracing::debug!("hidden tray icon shown while a notification is up");
        }
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: self.id,
            uFlags: NIF_INFO as u32,
            dwInfoFlags: if warning {
                NIIF_WARNING as u32
            } else {
                NIIF_INFO as u32
            },
            ..Default::default()
        };
        copy_wide(&mut data.szInfoTitle, title);
        copy_wide(&mut data.szInfo, text);
        self.call("notice", NIM_MODIFY, 0, data);
    }

    /// Windows reported that a notification went away (timed out, closed or clicked): an icon
    /// that was only there for it leaves again.
    pub fn balloon_gone(&self) {
        if self.lent.get().is_some_and(|at| at.elapsed() >= LOAN_MIN) {
            self.end_loan();
        }
    }

    /// Takes an icon that was only there for a notification out again.
    pub fn end_loan(&self) {
        crate::window::kill_timer(self.hwnd, self.loan_timer);
        if self.lent.take().is_some() && !self.wanted.get() {
            tracing::debug!("hidden tray icon taken out again after its notification");
            self.remove();
        }
    }

    fn remove(&self) {
        let data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: self.id,
            ..Default::default()
        };
        self.call("remove", NIM_DELETE, 0, data);
    }
}

impl Drop for TrayIcon {
    /// The icon is out of the notification area before the program ends: the queue closes
    /// behind the removal, and the tray thread gets [`END_WAIT`] for what is still in it.
    fn drop(&mut self) {
        self.remove();
        self.calls = None;
        let begun = Instant::now();
        let ended = self.ended.recv_timeout(END_WAIT) == Err(RecvTimeoutError::Disconnected);
        let waited_ms = begun.elapsed().as_millis() as u64;
        let limit_ms = END_WAIT.as_millis() as u64;
        if ended {
            tracing::info!(
                waited_ms,
                limit_ms,
                "tray: icon dropped, its removal is done"
            );
        } else {
            // Explorer takes the icon out itself when it finds its window gone (as the pointer
            // passes over it), or when it gets to the removal that is still queued.
            tracing::warn!(
                waited_ms,
                limit_ms,
                "tray: icon dropped, the taskbar did not answer: going on without its removal done"
            );
        }
    }
}

fn copy_tip(dst: &mut [u16; 128], s: &str) {
    copy_wide(dst, s);
}

fn copy_wide<const N: usize>(dst: &mut [u16; N], s: &str) {
    let w = to_wide(s);
    let n = w.len().min(N - 1);
    dst[..n].copy_from_slice(&w[..n]);
    dst[n] = 0;
}

/// Tray callback decoding for NOTIFYICON_VERSION_4.
pub struct TrayEvent {
    pub event: u32,
    pub x: i32,
    pub y: i32,
}

pub fn decode_tray_message(wparam: usize, lparam: isize) -> TrayEvent {
    TrayEvent {
        event: (lparam & 0xffff) as u32,
        x: (wparam & 0xffff) as u16 as i16 as i32,
        y: ((wparam >> 16) & 0xffff) as u16 as i16 as i32,
    }
}

pub const TRAY_EVENT_CONTEXTMENU: u32 = WM_CONTEXTMENU as u32;
pub const TRAY_EVENT_SELECT: u32 = NIN_SELECT as u32;
pub const TRAY_EVENT_KEYSELECT: u32 = NIN_KEYSELECT as u32;
/// The `show_info` balloon was clicked / went away unclicked (timed out or replaced).
pub const TRAY_EVENT_BALLOONUSERCLICK: u32 = NIN_BALLOONUSERCLICK as u32;
pub const TRAY_EVENT_BALLOONTIMEOUT: u32 = NIN_BALLOONTIMEOUT as u32;
pub const TRAY_EVENT_BALLOONHIDE: u32 = NIN_BALLOONHIDE as u32;
/// From the tray thread, never from Explorer: the taskbar did not take the icon. wParam: the
/// milliseconds the one who asked for the add wants before the next try.
pub const TRAY_EVENT_ADD_FAILED: u32 = 0xffff;

/// Draws the Segoe Fluent Icons `glyph` into a `px`-square top-down 32-bit DIB section in
/// `color` (a COLORREF) with premultiplied alpha, the format themed menus alpha-blend as an
/// item bitmap. GDI renders white-on-black grayscale coverage that becomes the alpha.
fn glyph_bitmap(glyph: char, px: i32, color: u32) -> Option<HBITMAP> {
    // SAFETY: the DC, font and bitmap created here are deselected and freed before return
    // (the bitmap is handed to the caller); `bits` spans px*px 4-byte pixels of the DIB and
    // is read only after `GdiFlush`.
    unsafe {
        let mem = CreateCompatibleDC(None);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: px,
                biHeight: -px,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB as u32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = core::ptr::null_mut();
        let dib = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS as u32, &mut bits, None, 0);
        if dib.0.is_null() || bits.is_null() {
            let _ = DeleteDC(mem);
            return None;
        }
        let face = to_wide(crate::fonts::icon_face());
        let font = CreateFontW(
            -px,
            0,
            0,
            0,
            FW_NORMAL,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            ANTIALIASED_QUALITY as u32,
            (DEFAULT_PITCH | FF_DONTCARE) as u32,
            PCWSTR(face.as_ptr()),
        );
        let old_bitmap = SelectObject(mem, HGDIOBJ(dib.0));
        let old_font = SelectObject(mem, HGDIOBJ(font.0));
        let _ = SetBkColor(mem, COLORREF(0));
        let _ = SetTextColor(mem, COLORREF(0xFF_FFFF));
        let mut buf = [0u16; 2];
        let text = glyph.encode_utf16(&mut buf);
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: px,
            bottom: px,
        };
        DrawTextW(
            mem,
            PCWSTR(text.as_ptr()),
            text.len() as i32,
            &mut rect,
            (DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX) as u32,
        );
        let _ = GdiFlush();
        SelectObject(mem, old_font);
        SelectObject(mem, old_bitmap);
        let _ = DeleteObject(HGDIOBJ(font.0));
        let _ = DeleteDC(mem);
        let pixels = core::slice::from_raw_parts_mut(bits.cast::<[u8; 4]>(), (px * px) as usize);
        let [r, g, b] = [color & 0xFF, (color >> 8) & 0xFF, (color >> 16) & 0xFF];
        for p in pixels {
            let a = p[0].max(p[1]).max(p[2]) as u32;
            *p = [
                (b * a / 255) as u8,
                (g * a / 255) as u8,
                (r * a / 255) as u8,
                a as u8,
            ];
        }
        Some(dib)
    }
}

/// A bitmap of the picture `icon` (width, height and that many top-down BGRA pixels, colour
/// premultiplied by alpha) at its own size, as the menu extension made it: Windows draws a
/// row's bitmap as large as it is, and so did PecoFence when it showed Windows' menu itself (a
/// 16 px picture on a 150 % monitor stays 16 px). The format of [`glyph_bitmap`].
fn picture_bitmap((w, h, bgra): &(u32, u32, Vec<u8>)) -> Option<HBITMAP> {
    let (w, h) = (*w as usize, *h as usize);
    if w == 0 || h == 0 || bgra.len() != w * h * 4 {
        return None;
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w as i32,
            biHeight: -(h as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB as u32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut core::ffi::c_void = core::ptr::null_mut();
    // SAFETY: `bits` spans w*h 4-byte pixels of the DIB section made here, which the caller
    // owns from now on.
    unsafe {
        let dib = CreateDIBSection(None, &info, DIB_RGB_COLORS as u32, &mut bits, None, 0);
        if dib.0.is_null() || bits.is_null() {
            return None;
        }
        core::slice::from_raw_parts_mut(bits.cast::<u8>(), bgra.len()).copy_from_slice(bgra);
        Some(dib)
    }
}

/// The menu built next opens at this point: its icons get the size of that monitor. Without it,
/// and after a menu has closed, they get the size of the pointer's monitor, which for a menu
/// asked for with the keyboard may be another one.
pub fn menu_opens_at(x: i32, y: i32) {
    MENU_AT.with(|at| at.set(Some((x, y))));
}

/// The small-icon size of the monitor the menu opens on.
fn menu_icon_px() -> i32 {
    let mut cursor = POINT::default();
    // SAFETY: the out-pointer references a local; the other call is plain FFI.
    unsafe {
        let _ = GetCursorPos(&mut cursor);
        let (x, y) = MENU_AT.with(|at| at.get()).unwrap_or((cursor.x, cursor.y));
        let dpi = crate::monitors::query(crate::monitors::monitor_from_point(x, y))
            .map_or(USER_DEFAULT_SCREEN_DPI as u32, |m| m.dpi);
        GetSystemMetricsForDpi(SM_CXSMICON, dpi)
    }
}

/// The icon `glyph` for a menu that opens at the pointer. In Windows 11's look it is the picture
/// File Explorer's own menu has for it, where there is one, else the glyph in the grey of those
/// pictures' lines; in Windows' classic menus it has the menu's text colour.
fn menu_glyph(glyph: char, disabled: bool) -> Option<HBITMAP> {
    let (px, dark) = (menu_icon_px(), DARK_MENUS.load(Ordering::Relaxed));
    let w11 = windows_11_menus();
    if w11 && let Some(mut picture) = crate::windows_icons::picture(glyph, px) {
        if disabled {
            picture.2.iter_mut().for_each(|v| *v = *v / 5 * 2);
        }
        return picture_bitmap(&picture);
    }
    // A dark menu's text is white, its disabled text grey; the system colours stay the light
    // menu's.
    // SAFETY: plain FFI calls.
    let color = unsafe {
        match (dark, disabled) {
            (true, false) if w11 => 0xDF_DFE0,
            (false, false) if w11 => 0x55_5555,
            (true, false) => 0xFF_FFFF,
            (true, true) => 0x6D_6D6D,
            (false, true) => GetSysColor(COLOR_GRAYTEXT),
            (false, false) => GetSysColor(COLOR_MENUTEXT),
        }
    };
    glyph_bitmap(glyph, px, color)
}

/// Whether a menu with [`PopupMenu::windows_11_look`] opens in that look now: the setting
/// 菜单样式, and nothing in the way of it.
pub fn windows_11_menus() -> bool {
    crate::menu_w11::classic_reason().is_none()
}

/// Whether this process's menus are dark ([`set_dark_menus`]).
pub fn dark_menus() -> bool {
    DARK_MENUS.load(Ordering::Relaxed)
}

/// One row of a part of a menu that comes as data: Windows' entries for an icon, which the
/// shell helper reads in its own process ([`PopupMenu::set_rows`]).
#[derive(Default)]
pub struct MenuRow {
    pub id: u32,
    /// With its `&` and its tab, as a menu takes it.
    pub text: String,
    pub separator: bool,
    pub grey: bool,
    pub checked: bool,
    /// The check mark is a bullet.
    pub radio: bool,
    pub default: bool,
    /// Width, height and that many top-down BGRA pixels, colour premultiplied by alpha.
    pub icon: Option<(u32, u32, Vec<u8>)>,
    /// A glyph of the icon font for a row without a picture, in the menu's text colour.
    pub glyph: Option<char>,
    /// The icon stands where the check mark would (one set the old way,
    /// `SetMenuItemBitmaps`: Windows measures and places such a row by it).
    pub mark: bool,
    /// A submenu: its number (not 0) and the rows it has so far.
    pub sub: Option<(u32, Vec<MenuRow>)>,
}

/// A hash of all a row shows; of its submenu only the number.
fn row_key(row: &MenuRow) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    let flags = (row.separator, row.grey, row.checked, row.radio, row.default);
    let sub = row.sub.as_ref().map(|s| s.0);
    (
        row.id, &row.text, flags, &row.icon, row.glyph, row.mark, sub,
    )
        .hash(&mut hasher);
    hasher.finish()
}

/// A popup menu built from items; destroyed on drop.
pub struct PopupMenu {
    hmenu: HMENU,
    /// Where the rows of `set_rows(0, ..)` are in this menu: position and count.
    part: Cell<Option<(u32, u32)>>,
    /// The submenus rows brought, by their numbers. Rows that change keep a submenu they still
    /// name; one that no row names any more stays here until the menu goes.
    subs: Rc<RefCell<Vec<(u32, HMENU)>>>,
    /// Told the number of such a submenu when it opens ([`PopupMenu::on_submenu`]).
    opens: RefCell<Option<Rc<dyn Fn(u32)>>>,
    /// What `set_rows` put where last: per level (0: this menu) each row's id and a hash of
    /// all it shows.
    shown: RefCell<Vec<(u32, Vec<(u32, u64)>)>>,
    /// Item bitmaps from `icon`, its submenus' included: a menu does not own them.
    bitmaps: RefCell<Vec<HBITMAP>>,
    /// Item tooltips from `tip`: the item id and its text.
    tips: RefCell<Vec<(u32, String)>>,
    /// Access keys from `key`: the letter, and the item's command id or its submenu.
    keys: RefCell<Vec<(char, MenuKey)>>,
    /// Set by `windows_11_look` until the menu is shown.
    windows_11_look: Cell<bool>,
    /// The rows that are the menu's command row (`command_row`): the command of the first and
    /// their count.
    command_row: Cell<(u32, u32)>,
    /// The least width in pixels of the menu (`at_least_wide`); 0: none.
    least_width: Cell<i32>,
    /// The menu is a drop-down's list (`drop_down`): the size of its field's text in pixels.
    drop_down: Cell<Option<i32>>,
    /// Where the next item goes (`insert_from`); None appends.
    at: Cell<Option<u32>>,
    /// The position of the item added last, for `icon`, `tip` and `radio`.
    last: Cell<Option<u32>>,
}

/// The tooltips of the menu shown now, with the tip window, while its `TrackPopupMenuEx` runs
/// (the hook that sees the menu's highlight moving reads them).
struct MenuTips {
    tips: Vec<(u32, String)>,
    tooltip: crate::tooltip::Tooltip,
    /// The tip of a button of the command row, for the moment the pointer has rested on it:
    /// its text, place and the timer.
    waits: Option<(String, (i32, i32, i32), usize)>,
}

/// The pointer has rested on a button of the command row: its tip shows.
unsafe extern "system" fn button_tip_due(_: HWND, _: u32, timer: usize, _: u32) {
    // SAFETY: plain FFI call on the timer that is running this.
    unsafe {
        let _ = KillTimer(None, timer);
    }
    MENU_TIPS.with(|t| {
        if let Ok(mut t) = t.try_borrow_mut()
            && let Some(t) = t.as_mut()
            && let Some((text, (x, y, above), _)) = t.waits.take()
        {
            t.tooltip.show(&text, x, y, above);
        }
    });
}

thread_local! {
    static MENU_TIPS: RefCell<Option<MenuTips>> = const { RefCell::new(None) };
    /// Where the menu being built opens ([`menu_opens_at`]).
    static MENU_AT: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
    /// The access keys of the menu shown now (`PopupMenu::key`), for [`menu_char`].
    static MENU_KEYS: RefCell<Vec<(char, MenuKey)>> = const { RefCell::new(Vec::new()) };
    /// The submenus the rows of the menu shown now brought, and who hears that one opens.
    static ROW_SUBMENUS: RefCell<Option<RowSubmenus>> = const { RefCell::new(None) };
}

type RowSubmenus = (Rc<RefCell<Vec<(u32, HMENU)>>>, Rc<dyn Fn(u32)>);

/// `WM_INITMENUPOPUP` of the open menu: the submenu `wparam` opens. One that a row of
/// [`PopupMenu::set_rows`] brought is filled now by whoever [`PopupMenu::on_submenu`] named.
pub(crate) fn submenu_opens(wparam: usize) {
    let found = ROW_SUBMENUS.with(|shown| {
        let shown = shown.try_borrow().ok()?;
        let (subs, tell) = shown.as_ref()?;
        let subs = subs.borrow();
        let (number, _) = subs.iter().find(|(_, h)| h.0 as usize == wparam)?;
        Some((*number, tell.clone()))
    });
    // Called with nothing borrowed: it changes the submenu's rows.
    if let Some((number, tell)) = found {
        tell(number);
    }
}

/// What an access key of [`PopupMenu::key`] stands for.
#[derive(Clone, Copy, PartialEq)]
enum MenuKey {
    Command(u32),
    /// A submenu's handle.
    Submenu(usize),
}

/// `WM_MENUCHAR` of the open menu: a letter was pressed that no entry has as its access key.
/// When it is the letter of one of our own entries in that menu (`PopupMenu::key`), the
/// answer chooses the entry (`MNC_EXECUTE` with its position), as the letter would with an
/// underlined access key: after a right-click, M renames and D deletes, as in Explorer.
/// None for any other letter and for a greyed entry.
pub fn menu_char(wparam: usize, lparam: isize) -> Option<isize> {
    const MNC_EXECUTE: isize = 2;
    const MNC_SELECT: isize = 3;
    // The command row's arrow keys name the item to highlight.
    let ch = (wparam & 0xFFFF) as u32;
    if let Some(pos) = crate::menu_w11::item_named(ch, lparam as *mut core::ffi::c_void) {
        return Some((MNC_SELECT << 16) | pos as isize);
    }
    let pressed = char::from_u32(ch)?.to_uppercase().next()?;
    let hmenu = HMENU(lparam as *mut core::ffi::c_void);
    let keys = MENU_KEYS.with(|k| k.try_borrow().map(|k| k.clone()).unwrap_or_default());
    // SAFETY: plain FFI calls on the menu Windows names in the message.
    unsafe {
        let count = GetMenuItemCount(Some(hmenu)).max(0);
        for pos in 0..count {
            let here = if GetSubMenu(hmenu, pos).0.is_null() {
                MenuKey::Command(GetMenuItemID(hmenu, pos))
            } else {
                MenuKey::Submenu(GetSubMenu(hmenu, pos).0 as usize)
            };
            if !keys.iter().any(|(c, key)| *c == pressed && *key == here) {
                continue;
            }
            let greyed =
                GetMenuState(hmenu, pos as u32, MF_BYPOSITION as u32) & MF_GRAYED as u32 != 0;
            tracing::debug!(key = %pressed, pos, greyed, "popup menu: an access key of our own entry");
            if greyed {
                return None;
            }
            return Some((MNC_EXECUTE << 16) | pos as isize);
        }
    }
    None
}

/// `WH_CALLWNDPROC` while a menu with tooltips is open: `WM_MENUSELECT` (sent to the menu's
/// owner as the highlight moves, a disabled item's too) shows the item's tip beside it, or hides
/// the tip.
unsafe extern "system" fn menu_tip_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: for WH_CALLWNDPROC, lParam points to a CWPSTRUCT for the call.
        let cwp = unsafe { &*(lparam.0 as *const CWPSTRUCT) };
        if cwp.message == WM_MENUSELECT as u32 {
            let id = (cwp.wParam.0 & 0xFFFF) as u32;
            let flags = ((cwp.wParam.0 >> 16) & 0xFFFF) as u32;
            let hmenu = HMENU(cwp.lParam.0 as *mut core::ffi::c_void);
            let _ = MENU_TIPS.try_with(|t| {
                if let Ok(mut t) = t.try_borrow_mut()
                    && let Some(t) = t.as_mut()
                {
                    t.select(id, flags, hmenu);
                }
            });
        }
    }
    // SAFETY: passes the call on, as a hook must.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

impl MenuTips {
    fn select(&mut self, id: u32, flags: u32, hmenu: HMENU) {
        if let Some((.., timer)) = self.waits.take() {
            // SAFETY: plain FFI call on our own timer.
            unsafe {
                let _ = KillTimer(None, timer);
            }
        }
        let tip = (flags & MF_POPUP as u32 == 0 && !hmenu.0.is_null())
            .then(|| self.tips.iter().find(|(i, _)| *i == id))
            .flatten();
        let Some((_, text)) = tip else {
            self.tooltip.hide();
            return;
        };
        // SAFETY: plain FFI calls on the menu being shown; the rect is a local.
        unsafe {
            let count = GetMenuItemCount(Some(hmenu)).max(0);
            for pos in 0..count {
                if GetMenuItemID(hmenu, pos) == id {
                    let mut r = RECT::default();
                    if let Some((x, top, bottom, first)) =
                        crate::menu_w11::button_place(hmenu.0, pos)
                    {
                        // Clear of the menu's rows: over the row of buttons when it is the
                        // menu's first, else under it.
                        let monitor = crate::monitors::monitor_from_point(x, top);
                        let area = crate::monitors::query(monitor).map(|m| m.work_area);
                        let below = match area {
                            Some(area) if first && top - (bottom - top) > area.top => {
                                area.bottom - 1
                            }
                            _ => bottom + 4,
                        };
                        self.tooltip.hide();
                        let delay = crate::tooltip::Tooltip::hover_delay_ms();
                        let timer = SetTimer(None, 0, delay, Some(button_tip_due));
                        self.waits = Some((text.clone(), (x, below, top - 4), timer));
                    } else if GetMenuItemRect(None, hmenu, pos as u32, &mut r).as_bool() {
                        let text = text.clone();
                        // Beside the row; with no room below, its bottom edge at the row's.
                        self.tooltip.show(&text, r.right + 4, r.top, r.bottom);
                    }
                    return;
                }
            }
        }
    }
}

impl Default for PopupMenu {
    fn default() -> Self {
        Self::new()
    }
}

impl PopupMenu {
    pub fn new() -> Self {
        // SAFETY: plain FFI call.
        Self {
            hmenu: unsafe { CreatePopupMenu() },
            part: Cell::new(None),
            subs: Rc::default(),
            opens: RefCell::new(None),
            shown: RefCell::default(),
            bitmaps: RefCell::default(),
            tips: RefCell::default(),
            keys: RefCell::default(),
            windows_11_look: Cell::new(false),
            command_row: Cell::new((0, 0)),
            least_width: Cell::new(0),
            drop_down: Cell::new(None),
            at: Cell::new(None),
            last: Cell::new(None),
        }
    }

    /// The items added from now on go in at position `pos` and after one another, above what
    /// the menu holds there already (the item menu's own entries above Windows' part).
    pub fn insert_from(&self, pos: u32) -> &Self {
        self.at.set(Some(pos));
        self
    }

    /// The items added from now on go to the end again.
    pub fn append_again(&self) -> &Self {
        self.at.set(None);
        self
    }

    /// Adds one row where the next item goes and notes its position.
    fn add(&self, flags: u32, id: usize, text: PCWSTR) {
        let pos = self.at.get().unwrap_or_else(|| self.len());
        // SAFETY: plain FFI call on a menu we own; the caller's string outlives the call.
        unsafe {
            let _ = InsertMenuW(self.hmenu, pos, flags | MF_BYPOSITION as u32, id, text);
        }
        self.last.set(Some(pos));
        if self.at.get().is_some() {
            self.at.set(Some(pos + 1));
        }
        // A row above the rows of `set_rows` moves them down.
        if let Some((start, count)) = self.part.get()
            && (pos < start || (pos == start && self.at.get().is_some()))
        {
            self.part.set(Some((start + 1, count)));
        }
    }

    /// Puts `rows` in place of the rows this call put there before: with `sub` 0 into this
    /// menu (the first time where the next item would go), else into the submenu of that
    /// number, which a row brought. Works on a menu that is open: Windows resizes and redraws
    /// it at every row that is put in or taken out, so only the rows that differ are touched,
    /// and one whose state alone changed is changed in place. False: no submenu has that number.
    pub fn set_rows(&self, sub: u32, rows: &[MenuRow]) -> bool {
        let known = self
            .subs
            .borrow()
            .iter()
            .find(|(n, _)| *n == sub)
            .map(|s| s.1);
        let (hmenu, start) = match (sub, known) {
            (0, _) => {
                let part = self.part.get();
                let start = part.map_or_else(|| self.at.get().unwrap_or(self.len()), |p| p.0);
                self.part.set(Some((start, rows.len() as u32)));
                (self.hmenu, start)
            }
            (_, Some(h)) => (h, 0),
            (_, None) => return false,
        };
        let separators = rows.iter().filter(|r| r.separator).count() as i32;
        let icons = rows
            .iter()
            .any(|r| r.icon.is_some() || r.glyph.is_some() || r.checked);
        crate::menu_w11::expect_rows(hmenu.0, rows.len() as i32 - separators, separators, icons);
        let now: Vec<(u32, u64)> = rows.iter().map(|r| (r.id, row_key(r))).collect();
        let mut shown = self.shown.borrow_mut();
        let slot = shown
            .iter()
            .position(|(n, _)| *n == sub)
            .unwrap_or(shown.len());
        if slot == shown.len() {
            shown.push((sub, Vec::new()));
        }
        let was = std::mem::replace(&mut shown[slot].1, now.clone());
        drop(shown);
        // The rows at both ends that stay as they are, and what lies between.
        let same = |a: &(&(u32, u64), &(u32, u64))| a.0 == a.1;
        let head = was.iter().zip(&now).take_while(same).count();
        let (was, now) = (&was[head..], &now[head..]);
        let tail = was
            .iter()
            .rev()
            .zip(now.iter().rev())
            .take_while(same)
            .count();
        let (gone, new) = (was.len() - tail, now.len() - tail);
        let in_place = gone == new
            && was
                .iter()
                .zip(now)
                .take(new)
                .all(|(a, b)| a.0 == b.0 && a.0 != 0);
        let at = start + head as u32;
        for (i, row) in rows[head..head + new].iter().enumerate() {
            self.put_row(hmenu, at + i as u32, row, in_place);
        }
        // Taken out after the new rows are in: an open menu is never without a row.
        for _ in 0..if in_place { 0 } else { gone } {
            // SAFETY: plain FFI call on a menu we own. `RemoveMenu` leaves a row's submenu
            // alive: a row that still names it has it.
            unsafe {
                let _ = RemoveMenu(hmenu, at + new as u32, MF_BYPOSITION as u32);
            }
        }
        true
    }

    /// One row into `hmenu` at `pos`, or in place of the row there.
    fn put_row(&self, hmenu: HMENU, pos: u32, row: &MenuRow, in_place: bool) {
        const MIIM_SUBMENU: u32 = 4;
        const MIIM_CHECKMARKS: u32 = 8;
        const MIIM_DATA: u32 = 0x20;
        const MFT_OWNERDRAW: u32 = 0x100;
        const MFS_GRAYED: u32 = 3;
        let mut text = to_wide(&row.text);
        let mut info = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: (MIIM_FTYPE | MIIM_STATE | MIIM_ID | MIIM_STRING | MIIM_BITMAP) as u32
                | MIIM_CHECKMARKS,
            fType: if row.separator {
                MFT_SEPARATOR as u32
            } else {
                0
            } | if row.radio { MFT_RADIOCHECK } else { 0 },
            fState: if row.grey { MFS_GRAYED } else { 0 }
                | if row.checked { MFS_CHECKED as u32 } else { 0 }
                | if row.default { MFS_DEFAULT as u32 } else { 0 },
            wID: row.id,
            dwTypeData: windows_core::PWSTR(text.as_mut_ptr()),
            ..Default::default()
        };
        // An icon set the old way keeps the check mark's place.
        let bitmap = (row.icon.as_ref().and_then(picture_bitmap))
            .or_else(|| row.glyph.and_then(|glyph| menu_glyph(glyph, row.grey)));
        if let Some(bitmap) = bitmap {
            match row.mark {
                true => (info.hbmpChecked, info.hbmpUnchecked) = (bitmap, bitmap),
                false => info.hbmpItem = bitmap,
            }
            self.bitmaps.borrow_mut().push(bitmap);
        }
        if let Some((number, rows)) = &row.sub {
            let known = self
                .subs
                .borrow()
                .iter()
                .find(|(n, _)| n == number)
                .map(|s| s.1);
            // SAFETY: plain FFI call; the new menu is owned through `subs`.
            let sub = known.unwrap_or_else(|| unsafe { CreatePopupMenu() });
            if known.is_none() {
                self.subs.borrow_mut().push((*number, sub));
                self.set_rows(*number, rows);
            }
            info.fMask |= MIIM_SUBMENU;
            info.hSubMenu = sub;
        }
        // A menu in Windows 11's look that is open already: the row is drawn as its others.
        let kind = (row.separator, row.radio, row.sub.is_some());
        let icon = bitmap.map_or(core::ptr::null_mut(), |b| b.0);
        if let Some(data) = crate::menu_w11::late_row(hmenu.0, &row.text, icon, kind) {
            info.fMask |= MIIM_DATA;
            info.fType |= MFT_OWNERDRAW;
            info.dwItemData = data;
            (info.hbmpItem, info.hbmpChecked, info.hbmpUnchecked) = Default::default();
        }
        // SAFETY: plain FFI calls on a menu we own; `text` outlives them.
        unsafe {
            let _ = match in_place {
                true => SetMenuItemInfoW(hmenu, pos, true, &info),
                false => InsertMenuItemW(hmenu, pos, true, &info),
            };
        }
    }

    /// `tell` hears the number of a submenu that rows brought ([`PopupMenu::set_rows`]) each
    /// time it opens, before it is on screen: the moment to fill it.
    pub fn on_submenu(&self, tell: impl Fn(u32) + 'static) {
        *self.opens.borrow_mut() = Some(Rc::new(tell));
    }

    pub fn handle(&self) -> HMENU {
        self.hmenu
    }

    /// Number of items currently in the menu (= the insertion index for appending).
    pub fn len(&self) -> u32 {
        // SAFETY: plain FFI call on a menu we own.
        unsafe { GetMenuItemCount(Some(self.hmenu)).max(0) as u32 }
    }

    pub fn item(&self, id: u32, text: &str, checked: bool, disabled: bool) -> &Self {
        let w = to_wide(text);
        let mut flags = MF_STRING as u32;
        if checked {
            flags |= MF_CHECKED as u32;
        }
        if disabled {
            flags |= (MF_GRAYED | MF_DISABLED) as u32;
        }
        self.add(flags, id as usize, PCWSTR(w.as_ptr()));
        self
    }

    /// Gives the item added last an access key that does not show: the letter chooses the
    /// entry while this menu is open ([`menu_char`]), as the underlined letter of Explorer's
    /// entry of the same name does. Windows' own entries keep their letters: the system asks
    /// for ours only when no entry of the menu has the letter.
    pub fn key(&self, letter: char) -> &Self {
        let Some(pos) = self.last.get() else {
            return self;
        };
        // SAFETY: plain FFI calls on a menu we own.
        let key = unsafe {
            let sub = GetSubMenu(self.hmenu, pos as i32);
            if sub.0.is_null() {
                MenuKey::Command(GetMenuItemID(self.hmenu, pos as i32))
            } else {
                MenuKey::Submenu(sub.0 as usize)
            }
        };
        self.keys
            .borrow_mut()
            .push((letter.to_ascii_uppercase(), key));
        self
    }

    /// Where Windows 11 draws its own menus in its new look, the rows of this menu and of its
    /// submenus are drawn in that look too (`menu_w11`); with 菜单样式 set to 紧凑, on Windows 10, under a high-contrast theme and
    /// with `PECOFENCE_CLASSIC_MENUS` set they stay Windows' to draw.
    pub fn windows_11_look(&self) -> &Self {
        self.windows_11_look.set(true);
        self
    }

    /// The `n` rows added last are the menu's command row in Windows 11's look: buttons side by
    /// side, each an icon over its label, as in File Explorer's menu for a file.
    pub fn command_row(&self, n: u32) -> &Self {
        let first = (self.last.get().map_or(0, |last| last + 1)).saturating_sub(n);
        // SAFETY: plain FFI call on a menu we own.
        let id = unsafe { GetMenuItemID(self.hmenu, first as i32) };
        self.command_row.set((id, n));
        // The shortcuts, which the buttons do not show: 重命名 (F2), as File Explorer has them.
        let labels = self.labels();
        for pos in first..first + n {
            let (text, shortcut) = crate::menu_w11::plain_label(&labels[pos as usize]);
            if !shortcut.is_empty() {
                // SAFETY: as above.
                let id = unsafe { GetMenuItemID(self.hmenu, pos as i32) };
                let tip = format!("{text} ({shortcut})");
                self.tips.borrow_mut().push((id, tip));
            }
        }
        self
    }

    /// Where the menu, which has all its rows but those of its command row, gets that row when it
    /// opens at `(x, y)`: `Some(true)` at its bottom, for it has no room under that point and
    /// comes up over it, `Some(false)` at its top. None: no buttons, the commands are rows like
    /// all others. A menu that scrolls would scroll the buttons away in parts, and a screen
    /// reader and what works with it (touch, the braille display) go by the items' places, which
    /// for buttons are not where they are drawn.
    pub fn command_row_place(&self, (x, y): (i32, i32)) -> Option<bool> {
        let monitor = crate::monitors::query(crate::monitors::monitor_from_point(x, y))?;
        let room = monitor.work_area.bottom - monitor.work_area.top;
        let (height, least) =
            crate::menu_w11::heights_with_band(self.hmenu.0, monitor.scale(), room);
        let fits = least <= room;
        let screen_reader = crate::sysparams::screen_reader();
        // Without room below it the menu comes up over the point, and without room there either
        // it stands at the bottom of the screen: its end that is nearer to the point.
        let area = monitor.work_area;
        let upwards =
            y + height > area.bottom && (y - area.top >= height || y > area.bottom - height / 2);
        tracing::info!(
            fits,
            screen_reader,
            upwards,
            "popup menu: its row of buttons"
        );
        (fits && !screen_reader).then_some(upwards)
    }

    /// The menu is at least `px` pixels wide when it opens: a drop-down's list under its
    /// field (`menu_w11::pad_to_width`). For a menu Windows draws itself, not with
    /// [`Self::windows_11_look`].
    pub fn at_least_wide(&self, px: i32) -> &Self {
        self.least_width.set(px);
        self
    }

    /// The menu is a drop-down's list under its field, at least `px` pixels wide. Where
    /// PecoFence draws its menus in Windows 11's look the rows are drawn as WinUI's ComboBox
    /// draws its choices (`menu_w11::Look::list`); else Windows draws the menu, padded to the
    /// width.
    pub fn drop_down(&self, px: i32, text_px: i32) -> &Self {
        self.windows_11_look.set(true);
        self.drop_down.set(Some(text_px));
        self.least_width.set(px);
        self
    }

    /// Hands the rows to `menu_w11` for a menu about to open at `(x, y)`, or logs why not.
    fn apply_look(&self, x: i32, y: i32) {
        if !self.windows_11_look.replace(false) {
            return;
        }
        // 菜单样式 is about menus: a drop-down's list is a control's flyout and stays one, except
        // where the look cannot be drawn at all.
        let forced = crate::menu_w11::forced_classic().is_some();
        let classic =
            crate::menu_w11::classic_reason().filter(|_| forced || self.drop_down.get().is_none());
        if let Some(reason) = classic {
            // `forced`: the menus are classic whatever 菜单样式 says.
            tracing::info!(look = "classic", reason, forced, "popup menu look");
            return;
        }
        let monitor = crate::monitors::query(crate::monitors::monitor_from_point(x, y));
        let dpi = monitor
            .as_ref()
            .map_or(USER_DEFAULT_SCREEN_DPI as u32, |m| m.dpi);
        let dark = DARK_MENUS.load(Ordering::Relaxed);
        let colors = crate::menu_w11::colors(dark);
        // A drop-down's list has its width from its rows here: no padding of its text later.
        let list = (self.drop_down.get()).map(|text_px| (self.least_width.replace(0), text_px));
        let scaled = |dip: f32| (dip * dpi as f32 / 96.0).round() as i32;
        let small = scaled(crate::menu_w11::SMALL_GLYPH);
        let marks = [
            glyph_bitmap('\u{E73E}', small, colors.text),
            glyph_bitmap('\u{E915}', scaled(16.0), colors.text),
            glyph_bitmap('\u{E76C}', small, colors.second),
        ];
        let handle = |b: &Option<HBITMAP>| b.map_or(core::ptr::null_mut(), |b| b.0);
        let (first, n) = self.command_row.get();
        // SAFETY: plain FFI call on a menu we own.
        let at = (0..self.len()).find(|p| unsafe { GetMenuItemID(self.hmenu, *p as i32) } == first);
        let band = at
            .filter(|_| n > 0)
            .map_or((0, 0), |at| (at as i32, n as i32));
        let objects = crate::menu_w11::begin(
            self.hmenu.0,
            &crate::menu_w11::Look {
                dpi,
                dark,
                han_face: crate::fonts::han_menu_face(),
                check: handle(&marks[0]),
                dot: handle(&marks[1]),
                arrow: handle(&marks[2]),
                max_height: monitor.map_or(i32::MAX, |m| m.work_area.bottom - m.work_area.top),
                band,
                list,
            },
        );
        let mut bitmaps = self.bitmaps.borrow_mut();
        bitmaps.extend(marks.into_iter().flatten());
        bitmaps.extend(objects.into_iter().map(HBITMAP));
    }

    /// Marks the item added last as one choice of several: checked, it shows a bullet instead
    /// of a check mark, as Explorer's 查看 and 排序方式 do.
    pub fn radio(&self) -> &Self {
        let Some(pos) = self.last.get() else {
            return self;
        };
        let info = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_FTYPE as u32,
            fType: MFT_RADIOCHECK,
            ..Default::default()
        };
        // SAFETY: plain FFI call on a menu we own.
        unsafe {
            let _ = SetMenuItemInfoW(self.hmenu, pos, true, &info);
        }
        self
    }

    /// A tooltip for the item added last, shown beside it while it is highlighted: why a
    /// disabled item is off, say.
    pub fn tip(&self, text: &str) -> &Self {
        let Some(pos) = self.last.get() else {
            return self;
        };
        // SAFETY: plain FFI call on a menu we own.
        let id = unsafe { GetMenuItemID(self.hmenu, pos as i32) };
        self.tips.borrow_mut().push((id, text.to_string()));
        self
    }

    /// Marks `id` as the default item (drawn bold; Enter / double-click pick it), as the shell's
    /// right-drag menu does for the effect the modifiers would have produced.
    pub fn default_item(&self, id: u32) -> &Self {
        windows_core::link!("user32.dll" "system" fn SetMenuDefaultItem(hmenu: HMENU, uitem: u32, fbypos: u32) -> windows_core::BOOL);
        // SAFETY: plain FFI call on a menu we own; `fbypos` = FALSE means `uitem` is an id.
        unsafe {
            let _ = SetMenuDefaultItem(self.hmenu, id, 0);
        }
        self
    }

    /// Shows the Segoe Fluent Icons `glyph` beside the item added last, in the menu text
    /// colour (grey for a disabled item) at the system small-icon size for the monitor under
    /// the cursor, where context and tray menus open: 16 DIP, the size the font is drawn
    /// crisp at. Like Windows' own menu icons it follows the DPI, not Settings › Text size.
    pub fn icon(&self, glyph: char) -> &Self {
        let Some(pos) = self.last.get() else {
            return self;
        };
        // SAFETY: plain FFI calls on a menu we own; the bitmap outlives the menu (`Drop`).
        unsafe {
            let disabled =
                GetMenuState(self.hmenu, pos, MF_BYPOSITION as u32) & MF_GRAYED as u32 != 0;
            let Some(bitmap) = menu_glyph(glyph, disabled) else {
                return self;
            };
            let info = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_BITMAP as u32,
                hbmpItem: bitmap,
                ..Default::default()
            };
            let _ = SetMenuItemInfoW(self.hmenu, pos, true, &info);
            self.bitmaps.borrow_mut().push(bitmap);
        }
        self
    }

    pub fn separator(&self) -> &Self {
        self.add(MF_SEPARATOR as u32, 0, PCWSTR::null());
        self
    }

    /// Adds `sub` as a submenu (ownership transfers to this menu).
    pub fn submenu(&self, text: &str, sub: PopupMenu) -> &Self {
        let w = to_wide(text);
        let h = sub.hmenu;
        // `take` leaves `sub` an empty Vec without a buffer for `forget` to leak.
        self.bitmaps.borrow_mut().extend(sub.bitmaps.take());
        // The hook of the menu shown looks a highlighted item's tip up by id, submenus' too.
        self.tips.borrow_mut().extend(sub.tips.take());
        self.keys.borrow_mut().extend(sub.keys.take());
        std::mem::forget(sub);
        // The submenu handle is now owned by the parent.
        self.add(
            (MF_STRING | MF_POPUP) as u32,
            h.0 as usize,
            PCWSTR(w.as_ptr()),
        );
        self
    }

    /// Removes the item with command `id`; nothing happens when the menu has none.
    pub fn remove(&self, id: u32) {
        // SAFETY: plain FFI call on a menu we own; MF_BYCOMMAND looks `id` up as a command.
        unsafe {
            let _ = RemoveMenu(self.hmenu, id, MF_BYCOMMAND as u32);
        }
    }

    /// Top-level labels in order, separators as `-` (test dumps).
    pub fn labels(&self) -> Vec<String> {
        let mut out = Vec::new();
        for pos in 0..self.len() {
            if self.is_separator(pos) {
                out.push("-".to_string());
                continue;
            }
            // SAFETY: plain FFI call on a menu we own; the buffer size is passed in chars.
            unsafe {
                let mut buf = [0u16; 256];
                let n = GetMenuStringW(
                    self.hmenu,
                    pos,
                    windows_core::PWSTR(buf.as_mut_ptr()),
                    buf.len() as i32,
                    MF_BYPOSITION as u32,
                );
                out.push(String::from_utf16_lossy(&buf[..n.max(0) as usize]));
            }
        }
        out
    }

    /// For an item that opens a submenu, the high byte of `GetMenuState` is the number of
    /// the submenu's entries, and `MF_SEPARATOR` (0x800) is a bit of that byte: a submenu of
    /// 8 to 15 entries read as a separator, and `tidy_separators` took it out of the menu
    /// when a real one stood next to it (Bandizip's cascaded entry, feedback #275; our own
    /// 移动到栅栏 with that many fences).
    fn is_separator(&self, pos: u32) -> bool {
        // SAFETY: plain FFI calls on a menu we own.
        unsafe {
            GetSubMenu(self.hmenu, pos as i32).0.is_null()
                && GetMenuState(self.hmenu, pos, MF_BYPOSITION as u32) & MF_SEPARATOR as u32 != 0
        }
    }

    /// Drops separators at either end and all but one of any run (left behind when items
    /// between them were removed, e.g. filtered shell verbs).
    pub fn tidy_separators(&self) {
        let (items, mut removed) = (self.len(), 0u32);
        let mut after_is_separator = true; // the end counts as one: trailing ones go
        for pos in (0..self.len()).rev() {
            if !self.is_separator(pos) {
                after_is_separator = false;
            } else if after_is_separator {
                // SAFETY: plain FFI call on a menu we own; separators own no submenu.
                unsafe {
                    let _ = RemoveMenu(self.hmenu, pos, MF_BYPOSITION as u32);
                }
                removed += 1;
                // The rows of `set_rows` are one fewer, or one higher.
                match self.part.get() {
                    Some((start, n)) if pos < start => self.part.set(Some((start - 1, n))),
                    Some((start, n)) if pos < start + n => self.part.set(Some((start, n - 1))),
                    _ => {}
                }
            } else {
                after_is_separator = true;
            }
        }
        if self.len() > 0 && self.is_separator(0) {
            // SAFETY: as above.
            unsafe {
                let _ = RemoveMenu(self.hmenu, 0, MF_BYPOSITION as u32);
            }
            removed += 1;
            // The rows of `set_rows` are one higher.
            if let Some((start, n)) = self.part.get().filter(|(start, _)| *start > 0) {
                self.part.set(Some((start - 1, n)));
            }
        }
        tracing::debug!(
            items,
            removed,
            "popup menu: separators at the ends and doubled ones removed"
        );
    }

    /// Shows the menu at screen coordinates and returns the chosen command id (0 = dismissed).
    /// `owner` is brought to the foreground first: a menu without it gets no Esc and no click
    /// outside it. When another window keeps the foreground (a Windows toast lets no call take
    /// it), the menu opens all the same and [`OutsidePress`] and the timer close it at the first
    /// press outside it or at Esc; a menu that loses the foreground while it opens closes.
    pub fn show(&self, owner: HWND, x: i32, y: i32) -> u32 {
        self.show_aligned(owner, x, y, true)
    }

    /// Context-menu placement: opens downwards from the click point (Explorer-style).
    pub fn show_context(&self, owner: HWND, x: i32, y: i32) -> u32 {
        self.show_aligned(owner, x, y, false)
    }

    fn show_aligned(&self, owner: HWND, x: i32, y: i32, bottom_align: bool) -> u32 {
        let mut flags = (TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_LEFTALIGN) as u32;
        if bottom_align {
            flags |= TPM_BOTTOMALIGN as u32;
        }
        // A rectangle to keep clear of (`keep_clear_next`), named for this menu a moment ago.
        let keep_clear = KEEP_CLEAR
            .with(|k| k.take())
            .filter(|(_, at)| at.elapsed() < KEEP_CLEAR_FOR)
            .map(|(rect, _)| rect);
        if let Some(r) = keep_clear {
            flags |= TPM_VERTICAL;
            tracing::debug!(
                rect = ?(r.left, r.top, r.right, r.bottom),
                "popup menu keeps clear of a rectangle"
            );
        }
        // A menu with a command row opens beside the pointer, at its left where it has no room at
        // the right. Windows slides a menu under the pointer there, onto a button (删除).
        let pointer = (self.command_row.get().1 > 0).then_some(RECT {
            left: x - 1,
            top: y - 1,
            right: x + 1,
            bottom: y + 1,
        });
        let keep_clear = keep_clear.or(pointer).map(|rect| TPMPARAMS {
            cbSize: size_of::<TPMPARAMS>() as u32,
            rcExclude: rect,
        });
        // A word being composed in a window of this thread (Peek's search box, an icon's name
        // box) is dropped first. Its window loses the keyboard to the menu, the input method
        // then puts the word's letters in, and the menu took them as the letters of its rows:
        // pinyin "bao" in Peek's search box and a right-click on an icon, and the "a" ran
        // 复制为路径 in a menu that was on screen for 19 ms.
        if crate::ime::drop_composition_in_focus() {
            tracing::info!(
                "popup menu: a word being composed was dropped before the menu took the keyboard"
            );
        }
        // A menu opened while another thread has the foreground never gets Esc, and clicks
        // outside it go to the other window: it stays open until an item is chosen, and the
        // UI thread waits in it all that time (a Windows Security toast took the foreground
        // right at a right-click, and PecoFence stood still for 20 minutes).
        let foreground_step = take_foreground(owner);
        // A toast notification that has the foreground keeps it against every call (Windows 11
        // gives a toast the foreground when the window in front closes; measured there:
        // SetForegroundWindow returns 0 also after an Alt press, AttachThreadInput to the
        // toast's thread is refused with error 5). The menu then opens without the foreground:
        // it still gets the clicks on its own entries, a hook closes it at a press elsewhere,
        // and the timer below reads Esc from the key state.
        let outside = match foreground_step {
            Some(_) => None,
            None => {
                let class = crate::desktop::class_name(crate::desktop::foreground_window());
                let Some(watch) = OutsidePress::start() else {
                    tracing::warn!(
                        class = %class,
                        "popup menu not opened: another window keeps the foreground"
                    );
                    return 0;
                };
                tracing::debug!(
                    class = %class,
                    "popup menu opens without the foreground; a press outside it or Esc closes it"
                );
                // Forgets an Esc pressed before the menu.
                let _ = crate::window::key_pressed_async(VK_ESCAPE as u32);
                Some(watch)
            }
        };
        MENU_WITHOUT_FOREGROUND.with(|w| w.set(outside.is_some()));
        MENU_FOREGROUND_LOST.with(|n| n.set(0));
        // A menu that starts while this thread's key state still has a mouse button down takes
        // no key until a click in it (the tray menu of Windows 10 1809 after a right-click on
        // the icon, #219): see `sync_mouse_buttons`.
        let buttons_before = button_states();
        let queue_read = crate::window::sync_mouse_buttons();
        tracing::debug!(
            buttons_before,
            queue_read,
            buttons_now = button_states(),
            "popup menu: mouse buttons as this thread has them / as they are"
        );
        // Items with tooltips: a hook on this thread sees the highlight move for as long as
        // the menu is open.
        MENU_KEYS.with(|k| *k.borrow_mut() = self.keys.borrow().clone());
        let opens = self.opens.borrow().clone();
        ROW_SUBMENUS.with(|s| *s.borrow_mut() = opens.map(|tell| (self.subs.clone(), tell)));
        self.apply_look(x, y);
        let least = self.least_width.replace(0);
        if least > 0 {
            let monitor = crate::monitors::query(crate::monitors::monitor_from_point(x, y));
            let dpi = monitor.map_or(USER_DEFAULT_SCREEN_DPI as u32, |m| m.dpi);
            crate::menu_w11::pad_to_width(self.hmenu.0, least, dpi);
        }
        let tips = self.tips.borrow().clone();
        let hook = if tips.is_empty() {
            None
        } else {
            match crate::tooltip::Tooltip::create(owner, DARK_MENUS.load(Ordering::Relaxed)) {
                Ok(tooltip) => {
                    MENU_TIPS.with(|t| {
                        *t.borrow_mut() = Some(MenuTips {
                            tips,
                            tooltip,
                            waits: None,
                        })
                    });
                    // SAFETY: a hook of this thread, removed below before the state goes.
                    let hook = unsafe {
                        SetWindowsHookExW(
                            WH_CALLWNDPROC,
                            Some(menu_tip_hook),
                            None,
                            GetCurrentThreadId(),
                        )
                    };
                    (!hook.0.is_null()).then_some(hook)
                }
                Err(_) => None,
            }
        };
        // Before Windows 11 a menu has no border of the compositor's, and nothing to wait for.
        let at_once = crate::desktop::os_build() >= crate::desktop::WINDOWS_11_BUILD
            && !crate::sysparams::menu_animation();
        // SAFETY: a hook of this thread, removed below.
        let hold_back = at_once.then(|| unsafe {
            SetWindowsHookExW(
                WH_CALLWNDPROC,
                Some(hold_back_hook),
                None,
                GetCurrentThreadId(),
            )
        });
        // SAFETY: plain FFI calls; WM_NULL nudge is the documented tray-menu workaround. The
        // timer's procedure runs on this thread inside the menu's message loop.
        let cmd = unsafe {
            let timer = SetTimer(
                Some(owner),
                MENU_FOREGROUND_TIMER,
                MENU_FOREGROUND_CHECK_MS,
                Some(check_menu_foreground),
            );
            MENU_ON_SCREEN.with(|at| at.set(None));
            let menu = self.hmenu.0 as isize;
            MENU_SIZE.with(|size| {
                size.set(MenuSize {
                    menu,
                    ..MenuSize::default()
                })
            });
            let shown = Instant::now();
            let cmd = TrackPopupMenuEx(
                self.hmenu,
                flags,
                x,
                y,
                owner,
                keep_clear.as_ref().map(|p| p as *const TPMPARAMS),
            );
            let open = shown.elapsed();
            // A button of the command row ends the menu itself.
            let button = crate::menu_w11::chosen();
            let cmd = match cmd.0 as u32 {
                0 => button,
                cmd => cmd,
            };
            // The menu's loop ran the handlers of a shell menu in it (crate::fpu).
            crate::fpu::restore("TrackPopupMenuEx");
            if timer != 0 {
                let _ = KillTimer(Some(owner), MENU_FOREGROUND_TIMER);
            }
            MENU_TIME_US.fetch_add(open.as_micros() as u64, Ordering::Relaxed);
            let _ = PostMessageW(Some(owner), WM_NULL as u32, WPARAM(0), LPARAM(0));
            let lost = MENU_FOREGROUND_LOST.with(|n| n.get()) >= MENU_FOREGROUND_CHECKS;
            // From the call to the menu's first idle moment: drawn, with nothing left to do.
            let on_screen_ms = menu_on_screen_at().map_or(-1, |at| {
                at.saturating_duration_since(shown).as_millis() as i64
            });
            // The menu's size at its last idle moment ([`menu_size`]); zeros when it closed
            // before the first. `rows_outside` above 0: the menu was taller than the screen.
            let size = MENU_SIZE.with(|size| size.get());
            tracing::info!(
                cmd,
                open_ms = open.as_millis() as u64,
                on_screen_ms,
                foreground_step = foreground_step.unwrap_or(0),
                check_timer = timer != 0,
                closed_for_lost_foreground = lost,
                rows = size.rows,
                rows_outside = size.rows_outside,
                height = size.height,
                screen_height = size.screen_height,
                "popup menu closed"
            );
            cmd
        };
        drop(outside);
        HELD_BACK.with(|h| h.borrow_mut().clear());
        for hook in hold_back.into_iter().filter(|hook| !hook.0.is_null()) {
            // SAFETY: the hook set above.
            unsafe {
                let _ = UnhookWindowsHookEx(hook);
            }
        }
        if let Some(hook) = hook {
            // SAFETY: the hook set above.
            unsafe {
                let _ = UnhookWindowsHookEx(hook);
            }
        }
        // The tip window goes with the state.
        MENU_TIPS.with(|t| t.borrow_mut().take());
        MENU_AT.with(|at| at.set(None));
        MENU_KEYS.with(|k| k.borrow_mut().clear());
        ROW_SUBMENUS.with(|s| s.borrow_mut().take());
        crate::menu_w11::end();
        cmd
    }
}

thread_local! {
    /// When the popup menu this thread showed last was idle for the first time; `None` while
    /// it is still being made ready and when it closed before that.
    static MENU_ON_SCREEN: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
}

thread_local! {
    /// The popup windows of the open menu that wait off the screen until they are drawn
    /// ([`hold_back_hook`]), and since when.
    static HELD_BACK: RefCell<Vec<(HWND, Instant)>> = const { RefCell::new(Vec::new()) };
}

/// `WH_CALLWNDPROC` while a popup menu is open that Windows shows at once, without its menu
/// animation: a popup window of the menu that is being made (a submenu's too) is kept off the
/// screen (cloaked) until the menu has drawn itself ([`menu_idle`]). Windows shows a new window
/// a frame before what was painted in it: every menu stood there for that frame as its border
/// and shadow around the picture of what lies under it. With the animation Windows draws the
/// menu first and fades the whole in.
unsafe extern "system" fn hold_back_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: for WH_CALLWNDPROC, lParam points to a CWPSTRUCT for the call.
        let cwp = unsafe { &*(lparam.0 as *const CWPSTRUCT) };
        if cwp.message == WM_CREATE as u32
            && crate::desktop::class_name(cwp.hwnd) == "#32768"
            && crate::desktop::set_cloak(cwp.hwnd, true).is_ok()
        {
            HELD_BACK.with(|h| h.borrow_mut().push((cwp.hwnd, Instant::now())));
        }
    }
    // SAFETY: passes the call on, as a hook must.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Shows the popup windows of the open menu that have been held back for `least` or longer.
/// Windows takes a frame to put what was painted into a window's picture; shown without that
/// wait the window came up as its border alone after all. The menu is whole as soon as it was
/// before: that frame is the one in which it stood there empty.
fn show_held_back(least: Duration) {
    let due = HELD_BACK.with(|h| {
        let mut held = h.borrow_mut();
        let due: Vec<_> = (held.iter().copied())
            .filter(|(_, since)| since.elapsed() >= least)
            .collect();
        held.retain(|window| !due.contains(window));
        due
    });
    if due.is_empty() {
        return;
    }
    crate::dwm::wait_for_frame();
    for (window, since) in due {
        let _ = crate::desktop::set_cloak(window, false);
        tracing::debug!(
            held_ms = since.elapsed().as_secs_f64() * 1000.0,
            drawn = least.is_zero(),
            "popup menu window: held back until the menu had drawn itself"
        );
    }
}

/// The open popup menu has nothing left to do (its owner's `WM_ENTERIDLE`, which names the
/// menu's window). The first time: it is on screen, and what the user waited for after the
/// click is over.
pub(crate) fn menu_idle(menu_window: HWND) {
    crate::menu_w11::paint_outline(menu_window.0);
    show_held_back(Duration::ZERO);
    if MENU_ON_SCREEN.with(|at| at.get()).is_none() {
        MENU_ON_SCREEN.with(|at| at.set(Some(Instant::now())));
    }
    MENU_SIZE.with(|size| {
        if let Some(now) = menu_size(menu_window, size.get()) {
            size.set(now);
        }
    });
}

/// A popup menu's size on screen, for the log: its rows (separators too), how many of them
/// are not inside its window, its window's height and its monitor's. A menu taller than the
/// screen shows the rows that fit and an arrow to the rest (feedback #372: 「檔案右鍵清單沒有
/// 全部出現」, with nothing in the log to tell such a menu from a whole one). `menu`: the
/// handle of the menu that is shown, whose window is the one to measure.
#[derive(Clone, Copy, Default)]
struct MenuSize {
    menu: isize,
    rows: i32,
    rows_outside: i32,
    height: i32,
    screen_height: i32,
}

thread_local! {
    /// [`menu_size`] of the popup menu this thread showed last, at its last idle moment:
    /// Windows' part can change a moment after the menu is on screen (a packaged program's
    /// command that answers late), and Windows lays the menu out again.
    static MENU_SIZE: Cell<MenuSize> = const {
        Cell::new(MenuSize {
            menu: 0,
            rows: 0,
            rows_outside: 0,
            height: 0,
            screen_height: 0,
        })
    };
}

/// [`MenuSize`] of the menu in `window`; none when that is a submenu's window, and when the
/// rows and the height are as `known` has them (an idle moment follows every move of the
/// pointer). Windows gives every row's place as if the menu showed them all, so a row
/// outside the window is one the menu has to scroll to.
fn menu_size(window: HWND, known: MenuSize) -> Option<MenuSize> {
    const MN_GETHMENU: u32 = 0x01E1;
    let mut win = RECT::default();
    // SAFETY: plain FFI calls on the menu window Windows named; the rects are locals.
    unsafe {
        let hmenu = SendMessageW(window, MN_GETHMENU, WPARAM(0), LPARAM(0)).0;
        if hmenu == 0 || hmenu != known.menu || !GetWindowRect(window, &mut win).as_bool() {
            return None;
        }
        let hmenu = HMENU(hmenu as *mut core::ffi::c_void);
        let rows = GetMenuItemCount(Some(hmenu)).max(0);
        let height = win.bottom - win.top;
        if rows == known.rows && height == known.height {
            return None;
        }
        let outside = |pos: &i32| {
            let mut row = RECT::default();
            GetMenuItemRect(None, hmenu, *pos as u32, &mut row).as_bool()
                && (row.top < win.top || row.bottom > win.bottom)
        };
        let monitor = crate::monitors::query(crate::monitors::monitor_from_window(window));
        Some(MenuSize {
            menu: known.menu,
            rows,
            rows_outside: (0..rows).filter(outside).count() as i32,
            height,
            screen_height: monitor.map_or(0, |m| m.bounds.bottom - m.bounds.top),
        })
    }
}

/// When the popup menu this thread showed last was on screen (see [`menu_idle`]); `None`
/// when it closed before that.
pub fn menu_on_screen_at() -> Option<Instant> {
    MENU_ON_SCREEN.with(|at| at.get())
}

/// The mouse buttons for the log: as this thread's key state has them / as they are.
fn button_states() -> String {
    let state = |vk: i32| {
        format!(
            "{}/{}",
            if crate::window::key_down(vk as u32) {
                "down"
            } else {
                "up"
            },
            if crate::window::key_down_async(vk as u32) {
                "down"
            } else {
                "up"
            }
        )
    };
    format!("left {} right {}", state(VK_LBUTTON), state(VK_RBUTTON))
}

/// How often an open popup menu checks that this thread still has the foreground, and how many
/// checks in a row must find another thread's window there before the menu is closed.
const MENU_FOREGROUND_CHECK_MS: u32 = 100;
const MENU_FOREGROUND_CHECKS: u32 = 2;
/// The check's timer id on the menu's owner (its own procedure, so the owner never sees it).
const MENU_FOREGROUND_TIMER: usize = 0x5046_4D43;

thread_local! {
    /// Checks in a row that found another thread's window in the foreground while a menu is
    /// open (see [`check_menu_foreground`]).
    static MENU_FOREGROUND_LOST: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// The open menu was opened without the foreground (see [`OutsidePress`]).
    static MENU_WITHOUT_FOREGROUND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// While it lives, the first mouse button press outside this thread's popup menus closes the
/// open menu (a low-level mouse hook on this thread; the menu's own loop pumps its messages).
/// For a menu opened while another program keeps the foreground: such a menu sees the presses
/// on its own windows only, so one elsewhere would leave it open.
struct OutsidePress(HHOOK);

impl OutsidePress {
    fn start() -> Option<Self> {
        // SAFETY: a low-level hook needs no module handle.
        let hook = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(outside_press_proc), None, 0) };
        (!hook.0.is_null()).then_some(Self(hook))
    }
}

impl Drop for OutsidePress {
    fn drop(&mut self) {
        // SAFETY: balances SetWindowsHookExW.
        unsafe {
            let _ = UnhookWindowsHookEx(self.0);
        }
    }
}

unsafe extern "system" fn outside_press_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let m = wparam.0 as u32;
    if code >= 0
        && [
            WM_LBUTTONDOWN as u32,
            WM_RBUTTONDOWN as u32,
            WM_MBUTTONDOWN as u32,
            WM_XBUTTONDOWN as u32,
        ]
        .contains(&m)
    {
        // SAFETY: for WH_MOUSE_LL, lParam points to an MSLLHOOKSTRUCT, which starts with the
        // pointer's position; plain FFI calls.
        let on_menu = unsafe {
            let under = WindowFromPoint(*(lparam.0 as *const POINT));
            GetWindowThreadProcessId(under, None) == GetCurrentThreadId()
                && crate::desktop::class_name(under) == "#32768"
        };
        if !on_menu {
            tracing::debug!(
                wm = m,
                "press outside a popup menu without the foreground; closing it"
            );
            end_menu();
        }
    }
    // SAFETY: passes the event on unchanged.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Whether the foreground window belongs to this thread: only then does an open menu get Esc
/// and the clicks outside it that close it.
fn foreground_is_ours() -> bool {
    // SAFETY: plain FFI calls.
    unsafe {
        let fg = GetForegroundWindow();
        !fg.0.is_null() && GetWindowThreadProcessId(fg, None) == GetCurrentThreadId()
    }
}

/// Brings `owner` to the foreground before its menu opens. Returns the step that made this
/// thread the foreground one: 1 a plain SetForegroundWindow, 2 the same after an empty input
/// event (the foreground lock refuses a process that did not get the last input, as for a
/// menu the CLI opens). None when another thread still has it. (Attaching to the foreground
/// thread's input for the call was tried as well: the fence menu it opened ignored Esc, and a
/// toast's thread refuses it.)
fn take_foreground(owner: HWND) -> Option<u32> {
    // SAFETY: plain FFI calls; the injected event has no flags, so it moves and presses nothing.
    unsafe {
        let _ = SetForegroundWindow(owner);
        if foreground_is_ours() {
            return Some(1);
        }
        mouse_event(0, 0, 0, 0, 0);
        let _ = SetForegroundWindow(owner);
        foreground_is_ours().then_some(2)
    }
}

/// Timer procedure while a popup menu is open: when another program took the foreground
/// between [`take_foreground`] and the menu's start, nothing could close the menu any more, so
/// it is closed here once the foreground stayed elsewhere for two checks. (Measured: a
/// foreground change after the menu opened closes it by itself.)
unsafe extern "system" fn check_menu_foreground(_: HWND, _: u32, _: usize, _: u32) {
    // A menu whose thread never comes to rest is not left invisible.
    show_held_back(Duration::from_millis(u64::from(MENU_FOREGROUND_CHECK_MS)));
    if MENU_WITHOUT_FOREGROUND.with(|w| w.get()) {
        // The keys go to the program that has the foreground, so the menu never sees Esc.
        if crate::window::key_pressed_async(VK_ESCAPE as u32) {
            tracing::debug!("Esc while a popup menu is open without the foreground; closing it");
            end_menu();
        }
        return;
    }
    let lost = if foreground_is_ours() {
        0
    } else {
        MENU_FOREGROUND_LOST.with(|n| n.get()) + 1
    };
    MENU_FOREGROUND_LOST.with(|n| n.set(lost));
    if lost == MENU_FOREGROUND_CHECKS {
        let class = crate::desktop::class_name(crate::desktop::foreground_window());
        tracing::warn!(
            class = %class,
            "popup menu without the foreground; closing it"
        );
        end_menu();
    }
}

impl Drop for PopupMenu {
    fn drop(&mut self) {
        // SAFETY: we own the menu and its item bitmaps; the menu goes first, and with it the
        // submenus its rows still name. One that no row names any more is still a menu.
        unsafe {
            let _ = DestroyMenu(self.hmenu);
            for (_, sub) in self.subs.take() {
                if IsMenu(sub).as_bool() {
                    let _ = DestroyMenu(sub);
                }
            }
            for bitmap in self.bitmaps.take() {
                let _ = DeleteObject(HGDIOBJ(bitmap.0));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    windows_core::link!("gdi32.dll" "system" fn GetDIBits(hdc: HDC, hbm: HBITMAP, start: u32, lines: u32, bits: *mut core::ffi::c_void, info: *mut BITMAPINFO, usage: u32) -> i32);

    /// The glyph lands centred in its square with premultiplied colour: no channel above
    /// its alpha, which themed menus would otherwise blend as a brightened halo.
    #[test]
    fn glyph_bitmaps_are_centred_and_premultiplied() {
        for px in [16, 24, 32] {
            let bitmap = glyph_bitmap('\u{E713}', px, 0x0000_00FF).expect("bitmap");
            let mut bits = vec![[0u8; 4]; (px * px) as usize];
            // SAFETY: the bitmap is a px*px 32-bit DIB section; the buffer matches.
            unsafe {
                let mem = CreateCompatibleDC(None);
                let mut info = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: px,
                        biHeight: -px,
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB as u32,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                GetDIBits(
                    mem,
                    bitmap,
                    0,
                    px as u32,
                    bits.as_mut_ptr().cast(),
                    &mut info,
                    DIB_RGB_COLORS as u32,
                );
                let _ = DeleteDC(mem);
                let _ = DeleteObject(HGDIOBJ(bitmap.0));
            }
            let (mut x0, mut y0, mut x1, mut y1) = (px, px, 0, 0);
            for (i, p) in bits.iter().enumerate() {
                assert!(p[0] == 0 && p[1] == 0 && p[2] <= p[3], "{p:?}");
                if p[3] > 0 {
                    let (x, y) = (i as i32 % px, i as i32 / px);
                    (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
                }
            }
            assert!(
                x1 - x0 >= px / 2 && y1 - y0 >= px / 2,
                "glyph drawn at {px}"
            );
            assert!((x0 - (px - 1 - x1)).abs() <= 1, "x {x0}..{x1} of {px}");
            assert!((y0 - (px - 1 - y1)).abs() <= 1, "y {y0}..{y1} of {px}");
        }
    }

    /// A submenu of 8 to 15 entries is no separator (the high byte of its `GetMenuState` is
    /// the number of its entries): it stays beside a real separator, and the separators at
    /// the ends and the doubled ones still go (feedback #275).
    #[test]
    fn a_submenu_is_never_taken_for_a_separator() {
        for entries in [1u32, 7, 8, 9, 12, 15, 16, 24] {
            let menu = PopupMenu::new();
            let sub = PopupMenu::new();
            for i in 0..entries {
                sub.item(100 + i, "entry", false, false);
            }
            menu.separator();
            menu.item(1, "first", false, false);
            menu.separator();
            menu.submenu("cascade", sub);
            menu.separator();
            menu.separator();
            menu.item(2, "last", false, false);
            menu.separator();
            menu.tidy_separators();
            assert_eq!(
                menu.labels(),
                ["first", "-", "cascade", "-", "last"],
                "a submenu of {entries} entries"
            );
        }
    }
}
