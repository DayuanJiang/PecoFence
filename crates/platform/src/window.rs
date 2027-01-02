//! Top-level window creation with a per-window message handler closure.
//!
//! This replaces `windows-window` because fence windows need full control over class
//! registration (double clicks, no background brush), initial placement, show behaviour
//! (never activate) and multi-window lifetime (`WM_DESTROY` must not quit the process).

use crate::bindings::*;
use crate::wide::to_wide;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use windows_core::{Error, PCWSTR, Result};

/// Per-window message handler. Return `Some(result)` to handle the message, `None` to fall
/// through to `DefWindowProcW`.
///
/// Handlers are `Fn` (not `FnMut`) and may be invoked re-entrantly: a handler that calls
/// `SetWindowPos`/`ShowWindow`/`ReleaseCapture` receives the resulting messages synchronously
/// while it is still running. Keep per-window state in `Rc<RefCell<_>>` and release borrows
/// before calling such APIs.
pub type MessageHandler = Box<dyn Fn(HWND, u32, usize, isize) -> Option<isize>>;

pub fn set_title(hwnd: HWND, title: &str) {
    let wide = to_wide(title);
    // SAFETY: the UTF-16 buffer is null-terminated and valid throughout the call.
    unsafe {
        let _ = SetWindowTextW(hwnd, PCWSTR(wide.as_ptr()));
    }
}

struct State {
    handler: std::rc::Rc<dyn Fn(HWND, u32, usize, isize) -> Option<isize>>,
}

/// Window style bits as `u32`, independent of the generated constant types.
pub mod style {
    use crate::bindings as b;
    pub const POPUP: u32 = b::WS_POPUP;
    pub const VISIBLE: u32 = b::WS_VISIBLE as u32;
    pub const THICKFRAME: u32 = b::WS_THICKFRAME as u32;
    pub const CLIPCHILDREN: u32 = b::WS_CLIPCHILDREN as u32;
    pub const CLIPSIBLINGS: u32 = b::WS_CLIPSIBLINGS as u32;
    pub const CAPTION: u32 = b::WS_CAPTION as u32;
    pub const SYSMENU: u32 = b::WS_SYSMENU as u32;
    pub const OVERLAPPEDWINDOW: u32 = b::WS_OVERLAPPEDWINDOW as u32;

    pub const EX_NOACTIVATE: u32 = b::WS_EX_NOACTIVATE as u32;
    pub const EX_TOOLWINDOW: u32 = b::WS_EX_TOOLWINDOW as u32;
    pub const EX_NOREDIRECTIONBITMAP: u32 = b::WS_EX_NOREDIRECTIONBITMAP as u32;
    pub const EX_LAYERED: u32 = b::WS_EX_LAYERED as u32;
    pub const EX_TRANSPARENT: u32 = b::WS_EX_TRANSPARENT as u32;
    pub const EX_TOPMOST: u32 = b::WS_EX_TOPMOST as u32;
}

/// `SetWindowPos` flags as `u32`.
pub mod swp {
    use crate::bindings as b;
    pub const NOACTIVATE: u32 = b::SWP_NOACTIVATE as u32;
    pub const NOMOVE: u32 = b::SWP_NOMOVE as u32;
    pub const NOSIZE: u32 = b::SWP_NOSIZE as u32;
    pub const NOZORDER: u32 = b::SWP_NOZORDER as u32;
    pub const NOOWNERZORDER: u32 = b::SWP_NOOWNERZORDER as u32;
    pub const SHOWWINDOW: u32 = b::SWP_SHOWWINDOW as u32;
    pub const HIDEWINDOW: u32 = b::SWP_HIDEWINDOW as u32;
    pub const FRAMECHANGED: u32 = b::SWP_FRAMECHANGED as u32;
    pub const NOSENDCHANGING: u32 = b::SWP_NOSENDCHANGING as u32;
    pub const NOREDRAW: u32 = b::SWP_NOREDRAW as u32;
    pub const ASYNCWINDOWPOS: u32 = b::SWP_ASYNCWINDOWPOS as u32;
}

/// Z-order insertion targets for `set_bounds_z`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZOrder {
    Keep,
    Bottom,
    Top,
    NoTopMost,
    After(HWND),
}

/// Opts in to per-monitor-v2 DPI awareness. Call once, before creating any window.
pub fn set_process_dpi_awareness_v2() -> bool {
    // SAFETY: plain FFI call.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2).as_bool() }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ClassOptions {
    /// Receive `WM_LBUTTONDBLCLK` and friends.
    pub double_clicks: bool,
    /// Solid class background (COLORREF 0x00BBGGRR); `None` = no background painting.
    pub background: Option<u32>,
}

/// A registered window class; keep it alive while windows of this class exist.
pub struct WindowClass {
    name: Vec<u16>,
}

impl WindowClass {
    /// A plain class for several windows of this thread: registered with the first of them, gone
    /// with the last.
    pub fn shared(name: &'static str) -> Result<Rc<Self>> {
        thread_local! {
            static SHARED: RefCell<HashMap<&'static str, Weak<WindowClass>>> = RefCell::default();
        }
        SHARED.with_borrow_mut(|all| {
            if let Some(class) = all.get(name).and_then(Weak::upgrade) {
                return Ok(class);
            }
            let class = Rc::new(Self::register(name, ClassOptions::default())?);
            all.insert(name, Rc::downgrade(&class));
            Ok(class)
        })
    }

    pub fn register(name: &str, options: ClassOptions) -> Result<Self> {
        let name = to_wide(name);
        let mut style = 0u32;
        if options.double_clicks {
            style |= CS_DBLCLKS as u32;
        }
        // SAFETY: the class struct is fully initialized and `name` outlives the call.
        unsafe {
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style,
                lpfnWndProc: Some(wndproc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: HINSTANCE::default(),
                hIcon: HICON::default(),
                hCursor: LoadCursorW(None, IDC_ARROW),
                hbrBackground: match options.background {
                    Some(c) => CreateSolidBrush(COLORREF(c)),
                    None => HBRUSH::default(),
                },
                lpszMenuName: PCWSTR::null(),
                lpszClassName: PCWSTR(name.as_ptr()),
                hIconSm: HICON::default(),
            };
            if RegisterClassExW(&wc).0 == 0 {
                return Err(Error::from_thread());
            }
        }
        Ok(Self { name })
    }

    fn name_ptr(&self) -> PCWSTR {
        PCWSTR(self.name.as_ptr())
    }
}

impl Drop for WindowClass {
    fn drop(&mut self) {
        // SAFETY: the class was registered by us; failure (windows still alive) is ignored.
        unsafe {
            let _ = UnregisterClassW(self.name_ptr(), None);
        }
    }
}

pub struct WindowBuilder<'a> {
    class: &'a WindowClass,
    title: Vec<u16>,
    style: u32,
    ex_style: u32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    parent: Option<HWND>,
}

impl<'a> WindowBuilder<'a> {
    pub fn new(class: &'a WindowClass) -> Self {
        Self {
            class,
            title: to_wide(""),
            style: style::POPUP,
            ex_style: 0,
            x: CW_USEDEFAULT,
            y: CW_USEDEFAULT,
            width: CW_USEDEFAULT,
            height: CW_USEDEFAULT,
            parent: None,
        }
    }

    pub fn title(mut self, title: &str) -> Self {
        self.title = to_wide(title);
        self
    }

    pub fn style(mut self, style: u32) -> Self {
        self.style = style;
        self
    }

    pub fn ex_style(mut self, ex_style: u32) -> Self {
        self.ex_style = ex_style;
        self
    }

    /// Outer window rectangle in physical pixels (screen coordinates).
    pub fn bounds(mut self, x: i32, y: i32, width: i32, height: i32) -> Self {
        self.x = x;
        self.y = y;
        self.width = width;
        self.height = height;
        self
    }

    pub fn parent(mut self, parent: HWND) -> Self {
        self.parent = Some(parent);
        self
    }

    /// Creates the window (hidden). Call `show_no_activate` to display it.
    pub fn create(self, handler: MessageHandler) -> Result<Window> {
        // SAFETY: all string buffers outlive the call; the state box is owned by the window
        // and freed in WM_NCDESTROY.
        unsafe {
            let hwnd = CreateWindowExW(
                self.ex_style,
                self.class.name_ptr(),
                PCWSTR(self.title.as_ptr()),
                self.style & !style::VISIBLE,
                self.x,
                self.y,
                self.width,
                self.height,
                self.parent,
                None,
                None,
                None,
            );
            if hwnd.0.is_null() {
                return Err(Error::from_thread());
            }
            let state = Box::new(State {
                handler: std::rc::Rc::from(handler),
            });
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
            Ok(Window { hwnd })
        }
    }
}

/// An owned top-level window. Destroyed on drop.
pub struct Window {
    hwnd: HWND,
}

impl Window {
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn show_no_activate(&self) {
        // SAFETY: valid HWND.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
    }

    pub fn hide(&self) {
        // SAFETY: valid HWND.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    pub fn is_visible(&self) -> bool {
        // SAFETY: valid HWND.
        unsafe { IsWindowVisible(self.hwnd).as_bool() }
    }

    /// Moves/resizes without activating or changing z-order.
    pub fn set_bounds(&self, x: i32, y: i32, width: i32, height: i32) -> Result<()> {
        self.set_bounds_z(x, y, width, height, ZOrder::Keep, 0)
    }

    /// Re-run nonclient layout after installing a custom frame handler. `create` installs
    /// its handler after CreateWindowEx, so the first NCCALCSIZE used DefWindowProc.
    pub fn recalculate_frame(&self) -> Result<()> {
        self.set_bounds_z(
            0,
            0,
            0,
            0,
            ZOrder::Keep,
            swp::NOMOVE | swp::NOSIZE | swp::FRAMECHANGED,
        )
    }

    pub fn set_bounds_z(
        &self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        z: ZOrder,
        extra_flags: u32,
    ) -> Result<()> {
        let mut flags = swp::NOACTIVATE | swp::NOOWNERZORDER | extra_flags;
        let insert_after = match z {
            ZOrder::Keep => {
                flags |= swp::NOZORDER;
                None
            }
            ZOrder::Bottom => Some(HWND_BOTTOM),
            ZOrder::Top => Some(HWND_TOP),
            ZOrder::NoTopMost => Some(HWND_NOTOPMOST),
            ZOrder::After(h) => Some(h),
        };
        // SAFETY: valid HWND.
        unsafe { SetWindowPos(self.hwnd, insert_after, x, y, width, height, flags).ok() }
    }

    /// Outer rectangle in screen pixels.
    pub fn window_rect(&self) -> RECT {
        let mut rect = RECT::default();
        // SAFETY: valid HWND, out-pointer to a local.
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut rect);
        }
        rect
    }

    /// Client size in pixels.
    pub fn client_size(&self) -> (i32, i32) {
        let mut rect = RECT::default();
        // SAFETY: valid HWND, out-pointer to a local.
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rect);
        }
        (rect.right - rect.left, rect.bottom - rect.top)
    }

    pub fn dpi(&self) -> u32 {
        // SAFETY: valid HWND.
        unsafe { GetDpiForWindow(self.hwnd) }
    }

    pub fn set_timer(&self, id: usize, interval_ms: u32) {
        // SAFETY: valid HWND; timer messages arrive through the window procedure.
        unsafe {
            let _ = SetTimer(Some(self.hwnd), id, interval_ms, None);
        }
    }

    /// Timer that the scheduler may delay by up to `tolerance_ms` to batch wakeups.
    pub fn set_coalescable_timer(&self, id: usize, interval_ms: u32, tolerance_ms: u32) {
        // SAFETY: valid HWND.
        unsafe {
            let _ = SetCoalescableTimer(Some(self.hwnd), id, interval_ms, None, tolerance_ms);
        }
    }

    pub fn kill_timer(&self, id: usize) {
        // SAFETY: valid HWND.
        unsafe {
            let _ = KillTimer(Some(self.hwnd), id);
        }
    }

    pub fn post_message(&self, msg: u32, wparam: usize, lparam: isize) {
        // SAFETY: valid HWND.
        unsafe {
            let _ = PostMessageW(Some(self.hwnd), msg, WPARAM(wparam), LPARAM(lparam));
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: destroying a window we created; IsWindow guards double destruction.
        unsafe {
            if IsWindow(Some(self.hwnd)).as_bool() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

/// Posts a message to any window (thread-safe).
/// Constant per-window alpha for a `WS_EX_LAYERED` window (0 = invisible, 255 = opaque).
pub fn set_layered_alpha(hwnd: HWND, alpha: u8) {
    // SAFETY: plain FFI call.
    unsafe {
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA as u32);
    }
}

/// Synchronous `SendMessageW`.
pub fn send_message(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: plain FFI call.
    unsafe { SendMessageW(hwnd, msg, WPARAM(wparam), LPARAM(lparam)).0 }
}

/// Lets Windows run the calls other threads sent to this thread's windows (`SendMessage` from
/// another thread waits until the window's thread asks for messages). No posted message is
/// taken out or handled. For a thread that waits for something else with its windows up: the
/// UI thread while it waits for the shell helper's answer.
pub fn answer_sent_messages() {
    const PM_NOREMOVE: u32 = 0;
    const PM_QS_SENDMESSAGE: u32 = 0x0040 << 16;
    let mut msg = MSG::default();
    // SAFETY: a live out value; with these flags Windows only delivers sent messages.
    unsafe {
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE | PM_QS_SENDMESSAGE);
    }
}

/// A flag another thread sets and the UI thread waits for. While it waits it answers what
/// others ask of it: the calls other threads send to its windows, and COM calls into its
/// apartment. The shell helper builds a menu in its own process and asks this thread on the
/// way for the files a copy in a fence put on the clipboard: left unanswered, every icon menu
/// after a Ctrl+C waited its whole limit. The thread's own posted messages stay in its queue.
pub struct Signal(HANDLE);

// SAFETY: an event handle may be set and waited for on any thread.
unsafe impl Send for Signal {}
unsafe impl Sync for Signal {}

impl Signal {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        windows_core::link!("kernel32.dll" "system" fn CreateEventW(security: *const core::ffi::c_void, manual: i32, set: i32, name: PCWSTR) -> HANDLE);
        // SAFETY: plain FFI call; the handle is closed when this value goes.
        Self(unsafe { CreateEventW(core::ptr::null(), 0, 0, PCWSTR::null()) })
    }

    pub fn set(&self) {
        // SAFETY: plain FFI call on a handle we own.
        unsafe {
            let _ = SetEvent(self.0);
        }
    }

    /// Waits until it is set, `ms` at most; true when it was set. On a thread with a
    /// single-threaded apartment, which the UI thread is.
    pub fn wait_answering(&self, ms: u32) -> bool {
        windows_core::link!("ole32.dll" "system" fn CoWaitForMultipleHandles(flags: u32, timeout: u32, count: u32, handles: *const HANDLE, index: *mut u32) -> windows_core::HRESULT);
        /// The time-out of COM's wait. (It was written as 0x8001010A here, which is
        /// RPC_E_SERVERCALL_RETRYLATER: every time-out was then taken for "no apartment" and
        /// followed by a second, plain wait of the same length, so a wait of 150 ms took 202
        /// and the 5 s of a menu 5.07 to 5.12 s.)
        const RPC_S_CALLPENDING: i32 = 0x8001_0115_u32 as i32;
        let mut index = 0u32;
        // SAFETY: one live handle and an out value. In a single-threaded apartment the call
        // runs COM's own wait, which lets calls into the apartment through.
        let waited = unsafe { CoWaitForMultipleHandles(0, ms, 1, &self.0, &mut index) };
        answer_sent_messages();
        if waited.is_err() && waited.0 != RPC_S_CALLPENDING {
            tracing::debug!(
                code = format_args!("{:#010x}", waited.0),
                ms,
                "wait_answering: COM's wait did not wait; a plain wait follows"
            );
            // No apartment on this thread: a plain wait, so that the caller's loop does not spin.
            // SAFETY: plain FFI call on a handle we own.
            return unsafe { WaitForSingleObject(self.0, ms) } == 0;
        }
        waited.is_ok()
    }

    /// Waits until it is set, `ms` at most, the way a popup menu waits for the person: this
    /// thread's messages are handled meanwhile, so its windows go on painting, animating and
    /// answering the pointer, and what other threads send and COM calls are answered as in
    /// [`Signal::wait_answering`]. For the wait before a menu that a click or a key asked for.
    /// `Err(what)`: the person did something else first, for which a menu that is open would
    /// close: a mouse button or the wheel, a key going down (not one that is held), a hotkey,
    /// or another window in front than `front` ([`own_foreground`] when the wait began). The
    /// message that says so stays in the queue for the loop that runs next, which handles it
    /// as at any other time; Esc alone is taken, as a menu takes it. `keys_wait`: the menu was
    /// asked for with the keyboard, and the keys that follow are meant for it (the Menu key,
    /// then Down): no key message is looked at, they all stay in the queue for the menu.
    pub fn wait_pumping(
        &self,
        ms: u32,
        front: Option<HWND>,
        keys_wait: bool,
    ) -> std::result::Result<bool, &'static str> {
        windows_core::link!("user32.dll" "system" fn MsgWaitForMultipleObjectsEx(count: u32, handles: *const HANDLE, ms: u32, mask: u32, flags: u32) -> u32);
        const QS_ALLINPUT: u32 = 0x04FF;
        /// Also for messages a look has seen and left in the queue.
        const MWMO_INPUTAVAILABLE: u32 = 0x0004;
        const PM_NOREMOVE: u32 = 0;
        /// A key message in the queue wakes the wait.
        const QS_KEY: u32 = 0x0001;
        // The messages looked at: all of them, or those below and above the key messages
        // (WM_KEYDOWN 0x100 to WM_UNICHAR 0x109), which then wake nothing either.
        let (ranges, wake): (&[(u32, u32)], u32) = if keys_wait {
            (&[(0x10A, u32::MAX), (0, 0xFF)], QS_ALLINPUT & !QS_KEY)
        } else {
            (&[(0, 0)], QS_ALLINPUT)
        };
        let until = std::time::Instant::now() + std::time::Duration::from_millis(ms.into());
        let mut msg = MSG::default();
        loop {
            // SAFETY: a live out value for each look; a message is handled as the thread's own
            // loop handles it.
            unsafe {
                let mut range = 0;
                while range < ranges.len() {
                    let (low, high) = ranges[range];
                    if !PeekMessageW(&mut msg, None, low, high, PM_NOREMOVE).as_bool() {
                        range += 1;
                        continue;
                    }
                    range = 0;
                    let means = in_menu_wait(&msg);
                    if let InMenuWait::Ends(what) = means {
                        return Err(what);
                    }
                    // The same message, taken out: none of its kind stands in front of it (a
                    // WM_NULL, kind 0, cannot be asked for alone: the first of its range).
                    let kind = msg.message;
                    let (low, high) = if kind == 0 { (low, high) } else { (kind, kind) };
                    if !PeekMessageW(&mut msg, None, low, high, PM_REMOVE as u32).as_bool() {
                        continue;
                    }
                    match in_menu_wait(&msg) {
                        InMenuWait::EndsTaken(what) => return Err(what),
                        InMenuWait::Dropped => {}
                        means => {
                            let _ = TranslateMessage(&msg);
                            DispatchMessageW(&msg);
                            // Only when another message came in front in this very moment.
                            if let InMenuWait::Ends(what) = means {
                                return Err(what);
                            }
                        }
                    }
                    // Looked at after every message: a queue that never runs empty (frames
                    // of an animation, a pointer that keeps moving) must not keep the menu.
                    if WaitForSingleObject(self.0, 0) == 0 {
                        return Ok(true);
                    }
                }
                let now = GetForegroundWindow();
                if front.is_some_and(|front| !now.0.is_null() && now != front) {
                    return Err("another window in front");
                }
                let left = until.saturating_duration_since(std::time::Instant::now());
                let waited = MsgWaitForMultipleObjectsEx(
                    1,
                    &self.0,
                    left.as_millis() as u32,
                    wake,
                    MWMO_INPUTAVAILABLE,
                );
                match waited {
                    0 => return Ok(true),
                    1 => {}
                    _ => return Ok(false),
                }
            }
        }
    }
}

/// What a message means while a menu is being built ([`Signal::wait_pumping`]).
#[derive(Debug, PartialEq)]
enum InMenuWait {
    /// Handled as at any other time.
    Handled,
    /// Something the person does for which an open menu would close: the wait ends and the
    /// message stays in the queue.
    Ends(&'static str),
    /// Esc: the wait ends and the key is taken, as a menu takes it.
    EndsTaken(&'static str),
    /// A key that is held (the Shift of a Shift+right-click, the F10 of Shift+F10): its
    /// repeats go nowhere, as an open menu takes them; handled, each repeat of Shift+F10
    /// would ask for the menu again.
    Dropped,
}

fn in_menu_wait(msg: &MSG) -> InMenuWait {
    // The buttons going down in a window and on its frame, their double clicks.
    const BUTTONS: [u32; 12] = [
        0x00A1, 0x00A4, 0x00A7, 0x00AB, 0x0201, 0x0203, 0x0204, 0x0206, 0x0207, 0x0209, 0x020B,
        0x020D,
    ];
    /// Bit 30 of a key message: the key was down before.
    const HELD: isize = 1 << 30;
    let kind = msg.message;
    if BUTTONS.contains(&kind) {
        InMenuWait::Ends("a mouse button")
    } else if kind == WM_MOUSEWHEEL as u32 || kind == WM_MOUSEHWHEEL as u32 {
        InMenuWait::Ends("the wheel")
    } else if kind == WM_KEYDOWN as u32 || kind == WM_SYSKEYDOWN as u32 {
        if msg.lParam.0 & HELD != 0 {
            InMenuWait::Dropped
        } else if msg.wParam.0 == VK_ESCAPE as usize {
            InMenuWait::EndsTaken("Esc")
        } else {
            InMenuWait::Ends("a key")
        }
    } else if kind == WM_HOTKEY as u32 {
        InMenuWait::Ends("a hotkey")
    } else if kind == WM_QUIT as u32 {
        InMenuWait::Ends("the program ends")
    } else {
        InMenuWait::Handled
    }
}

/// The window in front, when it is one of this thread's.
pub fn own_foreground() -> Option<HWND> {
    // SAFETY: plain FFI calls.
    unsafe {
        let front = GetForegroundWindow();
        let ours = GetWindowThreadProcessId(front, None) == GetCurrentThreadId();
        (!front.0.is_null() && ours).then_some(front)
    }
}

impl Drop for Signal {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and closed once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Lets process `pid` bring a window of its own to the front: a shell helper, for the window
/// a command opens. Windows takes it from this process only while this process could take
/// the foreground itself, which it can right after the user's click or key.
pub fn allow_foreground(pid: u32) {
    // SAFETY: plain FFI call.
    let _ = unsafe { crate::store_bindings::AllowSetForegroundWindow(pid) };
}

pub fn post_message(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) {
    // SAFETY: plain FFI call.
    unsafe {
        let _ = PostMessageW(Some(hwnd), msg, WPARAM(wparam), LPARAM(lparam));
    }
}

/// Lets a program without administrator rights post `msg` to `hwnd`, a window of this process,
/// when this process has them: Windows holds such messages back otherwise.
pub fn allow_message(hwnd: HWND, msg: u32) {
    windows_core::link!("user32.dll" "system" fn ChangeWindowMessageFilterEx(hwnd: HWND, message: u32, action: u32, status: *mut core::ffi::c_void) -> windows_core::BOOL);
    const MSGFLT_ALLOW: u32 = 1;
    // SAFETY: plain FFI call; no status is asked for.
    let _ = unsafe { ChangeWindowMessageFilterEx(hwnd, msg, MSGFLT_ALLOW, std::ptr::null_mut()) };
}

/// The owner handed to the shell for one open (`ShellExecuteEx`'s `hwnd`): a hidden window
/// made for that open.
///
/// Windows hangs two things on the owner. A box it shows for the open (「快捷方式存在问题」 for
/// a shortcut whose target is gone) is owned by it: without an owner the box stood in the
/// taskbar as a window of its own, and owned by a fence it switches that fence off until it
/// is closed. And the UAC prompt of a program that asks for administrator rights comes to the
/// front only when the owner is the foreground window or belongs to it: with PecoFence's own
/// hidden window as the owner the prompt waited minimized in the taskbar while a fence was in
/// front (GitHub #284, 0.5.2 and 0.5.3).
///
/// So the hidden window belongs to the foreground window when that is a window of the calling
/// thread (a fence, the Peek's dimmer), which stays in front. When it is not (a search row
/// was opened: the Peek has ended and the window in front before it is back), the hidden
/// window takes the foreground itself, which Windows allows the program the last key or click
/// went to. Made on the UI thread and used on the thread that opens; dropped (on either
/// thread) it asks the hidden window to close, which the UI thread's message loop then does.
pub struct OpenOwner {
    hwnd: isize,
    hidden: bool,
    /// The hidden window belongs to the foreground window.
    of_front: bool,
    /// The hidden window took the foreground.
    took_front: bool,
}

impl OpenOwner {
    /// `fallback`: the owner when the hidden window cannot be made; the hidden window is at
    /// its place, so that a box Windows places by its owner comes up where it did with
    /// `fallback` as the owner. `from`: the window the open is asked from, for a fallback
    /// that is not on screen: the hidden window is at the same place of that window's monitor.
    pub fn new(fallback: HWND, from: Option<HWND>) -> Self {
        let class = to_wide("STATIC");
        // SAFETY: plain FFI calls; the class name outlives them. The window is of a system
        // class, whose window procedure destroys it on WM_CLOSE.
        unsafe {
            let front = GetForegroundWindow();
            let of_front =
                !front.0.is_null() && GetWindowThreadProcessId(front, None) == GetCurrentThreadId();
            let mut at = RECT::default();
            let _ = GetWindowRect(fallback, &mut at);
            // A fallback that is not on screen (PecoFence's control window, at the primary
            // monitor's corner) has no place a person knows. The hidden window is then at the
            // corner of the monitor the open is asked from: the monitor of `from` (the fence
            // of the icon, the Peek's search box), else the pointer's. Windows puts its "open
            // with" window in the middle of its owner's monitor: for an icon on a second
            // monitor it stood on the primary one. (The window in front does not say the
            // monitor: a fence is never the active window.)
            if !IsWindowVisible(fallback).as_bool() {
                let mut pointer = POINT::default();
                let _ = GetCursorPos(&mut pointer);
                let monitor = match from {
                    Some(from) => MonitorFromWindow(from, MONITOR_DEFAULTTONEAREST as u32),
                    None => MonitorFromPoint(pointer, MONITOR_DEFAULTTONEAREST as u32),
                };
                if let Some(on) = crate::monitors::query(monitor) {
                    let (width, height) = (at.right - at.left, at.bottom - at.top);
                    at = RECT {
                        left: on.bounds.left,
                        top: on.bounds.top,
                        right: on.bounds.left + width,
                        bottom: on.bounds.top + height,
                    };
                }
            }
            let hidden = CreateWindowExW(
                WS_EX_TOOLWINDOW as u32,
                PCWSTR(class.as_ptr()),
                PCWSTR::null(),
                WS_POPUP,
                at.left,
                at.top,
                at.right - at.left,
                at.bottom - at.top,
                of_front.then_some(front),
                None,
                None,
                None,
            );
            let (x, y, asked_from) = (at.left, at.top, from.is_some());
            tracing::debug!(
                x,
                y,
                asked_from,
                made = !hidden.0.is_null(),
                "open: the hidden owner's place (a fallback that is not on screen: the corner of the monitor the open is asked from)"
            );
            if hidden.0.is_null() {
                return Self {
                    hwnd: fallback.0 as isize,
                    hidden: false,
                    of_front: false,
                    took_front: false,
                };
            }
            Self {
                hwnd: hidden.0 as isize,
                hidden: true,
                of_front,
                took_front: !of_front && SetForegroundWindow(hidden).as_bool(),
            }
        }
    }

    pub fn hwnd(&self) -> HWND {
        HWND(self.hwnd as *mut core::ffi::c_void)
    }

    /// For the log: the hidden window belongs to the foreground window.
    pub fn of_front(&self) -> bool {
        self.of_front
    }

    /// For the log: the hidden window took the foreground (the foreground window was not this
    /// thread's). Both false: the UAC prompt of this open may wait in the taskbar.
    pub fn took_front(&self) -> bool {
        self.took_front
    }
}

/// The longest the hidden window of an [`OpenOwner`] stays after the open's call has come
/// back, and how often its thread looks.
const OPEN_OWNER_BOUND: std::time::Duration = std::time::Duration::from_secs(3);
const OPEN_OWNER_LOOK: std::time::Duration = std::time::Duration::from_millis(30);

/// A window of another program is in front.
fn other_program_in_front() -> bool {
    // SAFETY: plain FFI calls; the out-pointer is a local.
    unsafe {
        let (front, mut pid) = (GetForegroundWindow(), 0u32);
        GetWindowThreadProcessId(front, Some(&mut pid));
        !front.0.is_null() && pid != GetCurrentProcessId()
    }
}

impl Drop for OpenOwner {
    /// The hidden window closes when a window of another program is in front: the program
    /// that was opened, or Windows' "open with" window. That window is a program of its own,
    /// which the call gives no handle of. It is running when the call comes back and reads
    /// the owner's monitor before its window is there, 134 to 853 ms later (measured, 36
    /// opens): with the owner closed when the call came back it stood on the primary monitor
    /// 7 times in 24 for an owner on a second monitor, with the owner closed once it was in
    /// front, 0 in 12. An open that brings nothing to the front has the owner for
    /// [`OPEN_OWNER_BOUND`]. With the opened program in front already, the owner closes at
    /// once, as before.
    fn drop(&mut self) {
        if !self.hidden {
            return;
        }
        // A hidden window that is in front itself (it took the foreground for a Peek search
        // row) closes at once as well: while it stays, the keys go to nothing.
        // SAFETY: plain FFI call.
        let in_front = unsafe { GetForegroundWindow() } == self.hwnd();
        if in_front || other_program_in_front() {
            post_message(self.hwnd(), WM_CLOSE as u32, 0, 0);
            return;
        }
        let hwnd = self.hwnd;
        let later = std::thread::Builder::new()
            .name("pecofence-open-owner".into())
            .stack_size(64 * 1024)
            .spawn(move || {
                let began = std::time::Instant::now();
                let mut other = false;
                while !other && began.elapsed() < OPEN_OWNER_BOUND {
                    std::thread::sleep(OPEN_OWNER_LOOK);
                    other = other_program_in_front();
                }
                let ms = began.elapsed().as_millis() as u64;
                tracing::debug!(
                    ms,
                    other,
                    "open: the hidden owner stayed until another program's window was in front (other), or for its longest time"
                );
                post_message(HWND(hwnd as *mut core::ffi::c_void), WM_CLOSE as u32, 0, 0);
            });
        if let Err(error) = later {
            tracing::warn!(%error, "open: no thread to close the hidden owner later; it closes now");
            post_message(self.hwnd(), WM_CLOSE as u32, 0, 0);
        }
    }
}

/// The hidden window of an [`OpenOwner`] that belongs to a window which is about to go (the
/// Peek's, when a search result was opened): it lets go of that window, which would take it
/// along, and takes the foreground itself. So what Windows shows for the open afterwards (the
/// UAC prompt) still has an owner that is the foreground window. True: it has the foreground.
/// Called on the UI thread, which made the window.
pub fn open_owner_stands_alone(hidden: HWND) -> bool {
    /// `SetWindowLongPtrW`: the window's owner.
    const GWLP_HWNDPARENT: i32 = -8;
    // SAFETY: plain FFI calls on a window of this thread.
    unsafe {
        SetWindowLongPtrW(hidden, GWLP_HWNDPARENT, 0);
    }
    claim_foreground(hidden)
}

/// Captures the mouse for `hwnd`.
pub fn set_capture(hwnd: HWND) {
    // SAFETY: plain FFI call.
    unsafe {
        let _ = SetCapture(hwnd);
    }
}

/// The window that currently owns mouse capture on this thread (null if none).
pub fn get_capture() -> HWND {
    // SAFETY: plain FFI call.
    unsafe { GetCapture() }
}

pub fn release_capture() {
    // SAFETY: plain FFI call.
    unsafe {
        let _ = ReleaseCapture();
    }
}

/// Requests `WM_MOUSELEAVE` for `hwnd`.
pub fn track_mouse_leave(hwnd: HWND) {
    let mut tme = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE as u32,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    // SAFETY: struct outlives the call.
    unsafe {
        let _ = TrackMouseEvent(&mut tme);
    }
}

/// Runs `wait`, a call that handles this thread's messages until it is done (a question box,
/// a file or folder dialog, the colour dialog wait for the user): the windows go on working
/// meanwhile, so its time is no time a command kept them waiting (`tray::time_in_menus`
/// takes it, and the App leaves that out of a command's time). A stall inside it is still one
/// to the hang watch.
pub fn pumping<T>(wait: impl FnOnce() -> T) -> T {
    let started = std::time::Instant::now();
    let out = wait();
    crate::tray::add_pumped(started.elapsed());
    out
}

/// Modal Yes / No warning box owned by `owner`; true only for Yes. No is the default button,
/// so a stray Enter keeps things as they are. Pumps messages like any modal loop: call it
/// with no `RefCell` borrow of window state held.
pub fn confirm(owner: HWND, text: &str, caption: &str) -> bool {
    let text = to_wide(text);
    let caption = to_wide(caption);
    let flags = MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2 | MB_SETFOREGROUND;
    // SAFETY: both strings are NUL-terminated and outlive the call.
    pumping(|| unsafe {
        MessageBoxW(
            Some(owner),
            PCWSTR(text.as_ptr()),
            PCWSTR(caption.as_ptr()),
            flags as u32,
        ) == IDYES
    })
}

/// Modal warning box with OK owned by `owner`, for something the user did that cannot be done.
/// Pumps messages like [`confirm`].
pub fn warn(owner: Option<HWND>, text: &str, caption: &str) {
    let text = to_wide(text);
    let caption = to_wide(caption);
    let flags = MB_OK | MB_ICONWARNING | MB_SETFOREGROUND;
    // SAFETY: both strings are NUL-terminated and outlive the call.
    pumping(|| unsafe {
        MessageBoxW(
            owner,
            PCWSTR(text.as_ptr()),
            PCWSTR(caption.as_ptr()),
            flags as u32,
        );
    })
}

/// Presses and releases `vk` as if typed (the modifiers held stay as they are): a shortcut
/// PecoFence registered but does not want this time goes on to the window in front.
pub fn send_key(vk: u32) {
    // SAFETY: plain FFI calls injecting one key press.
    unsafe {
        keybd_event(vk as u8, 0, 0, 0);
        keybd_event(vk as u8, 0, KEYEVENTF_KEYUP as u32, 0);
    }
}

/// Presses and releases `vk` with `modifier` held around it, as if both were typed: a
/// shortcut that goes on to the window in front after the person has let its modifier go.
pub fn send_key_held(modifier: u32, vk: u32) {
    // SAFETY: plain FFI calls injecting one key combination.
    unsafe {
        keybd_event(modifier as u8, 0, 0, 0);
        keybd_event(vk as u8, 0, 0, 0);
        keybd_event(vk as u8, 0, KEYEVENTF_KEYUP as u32, 0);
        keybd_event(modifier as u8, 0, KEYEVENTF_KEYUP as u32, 0);
    }
}

/// Is the given virtual key currently down?
pub fn key_down(vk: u32) -> bool {
    // SAFETY: plain FFI call.
    unsafe { (GetKeyState(vk as i32) as u16 & 0x8000) != 0 }
}

/// Is the given virtual key physically down right now? Unlike [`key_down`] this does not
/// depend on the thread's message-queue key state, so it also sees modifiers pressed while
/// another application has the keyboard focus (fences never activate).
pub fn key_down_async(vk: u32) -> bool {
    // SAFETY: plain FFI call.
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

/// Brings this thread's key state up to date when it still has a mouse button down that is up
/// by now; true when that was the case. Windows ignores the keyboard in a popup menu for as
/// long as a button counts as held, so a menu that starts in that state takes neither Esc nor
/// the arrow keys until a click in it. On Windows 10 1809 that happened to the tray menu after
/// a right-click on the tray icon (#219): the button went up in Explorer's window and this
/// thread had not read that yet. Reading the queue once does it (nothing is removed from it).
pub fn sync_mouse_buttons() -> bool {
    /// `PeekMessageW`: look, leave the message in the queue.
    const PM_NOREMOVE: u32 = 0;
    let stale = |vk: i32| key_down(vk as u32) && !key_down_async(vk as u32);
    if !stale(VK_LBUTTON) && !stale(VK_RBUTTON) {
        return false;
    }
    let mut msg = MSG::default();
    // SAFETY: plain FFI call with a valid out-pointer.
    unsafe {
        let _ = PeekMessageW(
            &mut msg,
            None,
            WM_MOUSEMOVE as u32,
            WM_MOUSEMOVE as u32,
            PM_NOREMOVE,
        );
    }
    true
}

/// Is `vk` down now, or was it pressed since the previous call? The "since" part is best
/// effort (another program's query can take it), but it catches a press shorter than the
/// caller's polling interval most of the time. Call once to forget earlier presses.
pub fn key_pressed_async(vk: u32) -> bool {
    // SAFETY: plain FFI call.
    let state = unsafe { GetAsyncKeyState(vk as i32) };
    state < 0 || state & 1 != 0
}

/// Is the primary mouse button physically down ([`key_down_async`] sees physical buttons)?
pub fn primary_button_down_async() -> bool {
    let vk = if crate::rawinput::buttons_swapped() {
        VK_RBUTTON
    } else {
        VK_LBUTTON
    };
    key_down_async(vk as u32)
}

/// Is the secondary mouse button physically down (see [`primary_button_down_async`])?
pub fn secondary_button_down_async() -> bool {
    let vk = if crate::rawinput::buttons_swapped() {
        VK_LBUTTON
    } else {
        VK_RBUTTON
    };
    key_down_async(vk as u32)
}

/// Was the secondary mouse button pressed since this was asked last, or is it down now?
/// `GetAsyncKeyState` also tells of a press that began after the previous call (its lowest
/// bit), so a press shorter than the time between two polls still counts. Another program
/// that asks for the same button takes that bit away; the button being down is seen anyway.
pub fn secondary_button_pressed_async() -> bool {
    let vk = if crate::rawinput::buttons_swapped() {
        VK_LBUTTON
    } else {
        VK_RBUTTON
    };
    // SAFETY: plain FFI call.
    let state = unsafe { GetAsyncKeyState(vk) } as u16;
    state & 0x8001 != 0
}

thread_local! {
    /// Where [`PressWatch`] posts the presses it sees, and with which message.
    static PRESS_TARGET: std::cell::Cell<(HWND, u32)> =
        const { std::cell::Cell::new((HWND(std::ptr::null_mut()), 0)) };
}

/// While it lives, every press of a mouse button anywhere on the screen is posted to the
/// target window: `lparam` is the screen point (x in the low word, y in the high word, both
/// signed), `wparam` the button message. A low-level mouse hook on this thread, so a quick tap
/// on a touchpad, pressed and released between two looks at the button state, counts too.
pub struct PressWatch(HHOOK);

impl PressWatch {
    pub fn start(target: HWND, message: u32) -> Option<Self> {
        PRESS_TARGET.set((target, message));
        // SAFETY: a low-level hook needs no module handle.
        let hook = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(press_watch_proc), None, 0) };
        (!hook.0.is_null()).then_some(Self(hook))
    }
}

impl Drop for PressWatch {
    fn drop(&mut self) {
        // SAFETY: balances SetWindowsHookExW.
        unsafe {
            let _ = UnhookWindowsHookEx(self.0);
        }
    }
}

unsafe extern "system" fn press_watch_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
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
        let pt = unsafe { *(lparam.0 as *const POINT) };
        // A press on one of this thread's popup menus (a fence's menu) is the menu's.
        let on_menu = unsafe {
            let under = WindowFromPoint(pt);
            GetWindowThreadProcessId(under, None) == GetCurrentThreadId()
                && crate::desktop::class_name(under) == "#32768"
        };
        if !on_menu {
            let (target, message) = PRESS_TARGET.get();
            let packed = (pt.x as u16 as u32 | ((pt.y as u16 as u32) << 16)) as isize;
            post_message(target, message, m as usize, packed);
        }
    }
    // SAFETY: passes the event on unchanged.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Gives `hwnd` the keyboard focus (a no-op unless this thread owns the foreground queue).
pub fn set_focus(hwnd: HWND) {
    // SAFETY: plain FFI call.
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

/// System drag threshold in pixels (SM_CXDRAG / SM_CYDRAG).
pub fn drag_threshold() -> (i32, i32) {
    // SAFETY: plain FFI calls.
    unsafe {
        (
            GetSystemMetrics(SM_CXDRAG).max(4),
            GetSystemMetrics(SM_CYDRAG).max(4),
        )
    }
}

/// Windows' "working in background" pointer (the arrow with the busy ring); not among the
/// generated bindings.
const IDC_APPSTARTING: PCWSTR = PCWSTR(32650 as _);

/// Has Windows ask the window under the pointer for its cursor again (WM_SETCURSOR): what
/// decides the cursor changed and the mouse did not move.
pub fn refresh_cursor() {
    let pt = cursor_pos();
    // SAFETY: plain FFI call; the pointer stays where it is.
    unsafe {
        let _ = SetCursorPos(pt.x, pt.y);
    }
}

/// Sets the cursor to a standard shape.
pub fn set_standard_cursor(kind: StandardCursor) {
    let id = match kind {
        StandardCursor::Arrow => IDC_ARROW,
        StandardCursor::SizeAll => IDC_SIZEALL,
        StandardCursor::SizeWE => IDC_SIZEWE,
        StandardCursor::Hand => IDC_HAND,
        StandardCursor::IBeam => IDC_IBEAM,
        StandardCursor::AppStarting => IDC_APPSTARTING,
        StandardCursor::No => IDC_NO,
    };
    // SAFETY: loading a shared system cursor.
    unsafe {
        let c = LoadCursorW(None, id);
        let _ = SetCursor(Some(c));
    }
}

/// Sets the cursor to `cursor`, an `HCURSOR` another component made (a web page's).
pub fn set_cursor_handle(cursor: *mut core::ffi::c_void) {
    if !cursor.is_null() {
        // SAFETY: a cursor handle; SetCursor only reads it.
        unsafe {
            let _ = SetCursor(Some(HICON(cursor)));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StandardCursor {
    Arrow,
    SizeAll,
    SizeWE,
    Hand,
    IBeam,
    /// The arrow with the busy ring: something works in the background, clicks still count.
    AppStarting,
    /// The "not allowed" sign.
    No,
}

/// Requests `WM_NCMOUSELEAVE` for `hwnd` (non-client hover tracking).
pub fn track_mouse_leave_nc(hwnd: HWND) {
    let mut tme = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: (TME_LEAVE | TME_NONCLIENT) as u32,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    // SAFETY: struct outlives the call.
    unsafe {
        let _ = TrackMouseEvent(&mut tme);
    }
}

pub fn set_timer(hwnd: HWND, id: usize, interval_ms: u32) {
    // SAFETY: plain FFI call.
    unsafe {
        let _ = SetTimer(Some(hwnd), id, interval_ms, None);
    }
}

pub fn kill_timer(hwnd: HWND, id: usize) {
    // SAFETY: plain FFI call.
    unsafe {
        let _ = KillTimer(Some(hwnd), id);
    }
}

/// Outer size of any window in pixels.
pub fn window_rect_size(hwnd: HWND) -> (i32, i32) {
    let r = window_rect(hwnd);
    (r.right - r.left, r.bottom - r.top)
}

/// Paints what is waiting to be painted in the window and its children now, instead of when
/// the message loop is next idle (`UpdateWindow`).
pub fn paint_now(hwnd: HWND) {
    // SAFETY: plain FFI call.
    unsafe {
        let _ = UpdateWindow(hwnd);
    }
}

/// Brings a window to the foreground (activating it).
pub fn bring_to_front(hwnd: HWND) {
    // SAFETY: plain FFI call.
    unsafe {
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Like [`bring_to_front`], for when the triggering input went to another process (a drag on
/// Explorer's desktop), so the foreground lock refuses the switch. An empty injected mouse
/// event (no movement, no buttons) makes this process the source of the last input, after
/// which the retry is allowed; PowerToys' WindowHelpers do the same. Returns whether `hwnd`
/// is now in the foreground.
pub fn claim_foreground(hwnd: HWND) -> bool {
    // SAFETY: plain FFI calls; the injected event carries no flags, so it has no effect.
    unsafe {
        if SetForegroundWindow(hwnd).as_bool() {
            return true;
        }
        mouse_event(0, 0, 0, 0, 0);
        SetForegroundWindow(hwnd).as_bool()
    }
}

/// How [`claim_foreground_from_shell`] went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellClaim {
    /// Windows gave the foreground at once, as over any ordinary window.
    Granted,
    /// Refused with an ordinary window in front: nothing more was tried.
    Refused,
    /// A window of Windows' shell was in front and gave the foreground when asked; nothing was
    /// sent to it.
    HandedOver,
    /// A window of Windows' shell was in front: it was closed with Esc and the foreground taken.
    ShellClosed,
    /// A window of Windows' shell was in front and still is: a key stayed held, or Esc did not
    /// close it.
    ShellStayed,
}

/// The foreground for a window that the user's own key opened (a hotkey), also while the
/// Start menu, Search, the notification center or Quick settings is in front.
///
/// Windows gives the program whose hotkey was pressed the foreground over any ordinary
/// window, and refuses it over a window of its own shell (the bands above the ordinary one,
/// `desktop::window_band`). Measured on build 26100 with the Start menu, Search and the
/// notification center in front: SetForegroundWindow fails inside the hotkey's own message
/// (error 1300) and on another thread, after an injected mouse event or Alt key, with the
/// input queues attached (refused, error 5), through SwitchToThisWindow, SetActiveWindow, a
/// minimize and restore, SC_HOTKEY and UI Automation. PowerToys Run has the same and leaves
/// it ("Start menu is special ... we can't steal focus from it", PowerToys issue 8192). The
/// shell window has to close first, and it closes at Esc, as when the user presses it: 5 to
/// 30 ms later another window is in front and the foreground is granted.
///
/// So: the usual claim first. Refused with a shell window in front that is no CoreWindow,
/// the window is asked to hand the foreground over (SC_HOTKEY). Else this waits until no key
/// is held (with Ctrl or Alt still down an injected Esc would be Ctrl+Esc, which opens the
/// Start menu, or Alt+Esc, which goes to the next window), sends that window one Esc and asks
/// for the foreground again until Windows gives it. One Esc: a second one would go to the
/// window that comes to the front next (the taskbar once Quick settings closed). A toast that
/// has the foreground does not close at Esc and stays. It waits (up to 1 s for the keys, 1 s
/// for the foreground): call it off the UI thread.
pub fn claim_foreground_from_shell(hwnd: HWND) -> ShellClaim {
    use crate::desktop::{class_name, foreground_window, window_band};
    use std::time::{Duration, Instant};
    const KEYS_UP: Duration = Duration::from_millis(1000);
    const CLOSES: Duration = Duration::from_millis(1000);
    let ours = || foreground_window() == hwnd;
    if claim_foreground(hwnd) || ours() {
        return ShellClaim::Granted;
    }
    let front = foreground_window();
    let band = window_band(front);
    let class = class_name(front);
    // Hidden by Windows itself for now (a shell window that is coming up or is put away).
    let cloaked = crate::desktop::is_cloaked(front);
    if band <= 1 {
        tracing::info!(%class, band, "foreground for a hotkey's window: refused with an ordinary window in front");
        return ShellClaim::Refused;
    }
    // A shell window that is an ordinary window of Explorer's is asked to hand the foreground
    // over, with the system command Windows itself sends for a window's hot key: the thread
    // that has the foreground may give it away. The window that holds the keyboard after a
    // sign-in while nothing is open (StartAndCortanaFocusHoldingTank, no size) does, 5 to 6 ms
    // later, and at an Esc it does nothing; Quick settings does, and closes. The windows of
    // the Start menu, Search and the notification center (CoreWindow) do not answer it.
    if class != "Windows.UI.Core.CoreWindow" {
        const HANDS_OVER: Duration = Duration::from_millis(80);
        const SC_HOTKEY: usize = 0xF150;
        post_message(front, WM_SYSCOMMAND as u32, SC_HOTKEY, hwnd.0 as isize);
        let asked = Instant::now();
        while asked.elapsed() < HANDS_OVER && !ours() {
            std::thread::sleep(Duration::from_millis(2));
        }
        let got = ours();
        tracing::info!(%class, band, cloaked, got, ms = asked.elapsed().as_millis() as u64, "foreground for a hotkey's window: the window of Windows' shell in front was asked to hand it over");
        if got {
            return ShellClaim::HandedOver;
        }
    }
    // The modifiers, and the keys a hotkey is made of (a held Space would repeat into the
    // shell window's search box). The input method's mode keys are left out: some keyboards
    // report them as down for good.
    let held = || {
        let keys = [0x10u32, 0x11, 0x12, 0x5B, 0x5C].into_iter();
        let mut keys = keys
            .chain(0x20..=0x5A)
            .chain(0x60..=0x87)
            .chain(0xBA..=0xDF);
        keys.find(|&vk| key_down_async(vk))
    };
    let began = Instant::now();
    let mut key = held();
    while key.is_some() && began.elapsed() < KEYS_UP {
        std::thread::sleep(Duration::from_millis(10));
        key = held();
    }
    let keys_ms = began.elapsed().as_millis() as u64;
    if let Some(vk) = key {
        tracing::info!(%class, band, cloaked, vk, keys_ms, "foreground for a hotkey's window: a window of Windows' shell is in front and a key stays held; it keeps the keyboard");
        return ShellClaim::ShellStayed;
    }
    // The window this is for went away meanwhile (the hotkey pressed again while its keys were
    // held), or the person closed the shell window: nothing is sent.
    if !crate::desktop::is_visible(hwnd) {
        tracing::info!(%class, band, keys_ms, "foreground for a hotkey's window: the window is gone; the window of Windows' shell stays");
        return ShellClaim::Refused;
    }
    let closing = Instant::now();
    let cloaked_at_esc = crate::desktop::is_cloaked(front);
    let mut escapes = 0;
    if foreground_window() == front {
        // SAFETY: plain FFI calls; one Esc press and release, which go to the window in front.
        unsafe {
            keybd_event(VK_ESCAPE as u8, 0, 0, 0);
            keybd_event(VK_ESCAPE as u8, 0, KEYEVENTF_KEYUP as u32, 0);
        }
        escapes = 1;
    }
    // The claim itself says when Windows gives the foreground, whatever is in front then:
    // another window (the usual case, 5 to 30 ms later, 0.2 s where the Start menu closes with
    // an animation), the taskbar still in a band of the shell (once Quick settings closed), or
    // the very window of the Start menu, hidden by now but left with the foreground (the
    // first Start menu of a session on Windows 11 26300). So the claim is asked again until
    // it is granted; what was in front when it was, and whether that window was hidden, is
    // logged.
    let mut got = false;
    let mut hidden_at = None;
    let mut asked = 0;
    while !got && closing.elapsed() < CLOSES {
        std::thread::sleep(Duration::from_millis(if asked < 10 { 5 } else { 20 }));
        if hidden_at.is_none() && foreground_window() == front && crate::desktop::is_cloaked(front)
        {
            hidden_at = Some(closing.elapsed().as_millis() as u64);
        }
        got = claim_foreground(hwnd) || ours();
        asked += 1;
    }
    let got_ms = closing.elapsed().as_millis() as u64;
    let after = foreground_window();
    tracing::info!(%class, band, cloaked, cloaked_at_esc, keys_ms, escapes, ?hidden_at, asked, got_ms, got, same_window = after == front, after = %class_name(after), "foreground for a hotkey's window: a window of Windows' shell was in front and got Esc");
    if got {
        ShellClaim::ShellClosed
    } else if after == front {
        ShellClaim::ShellStayed
    } else {
        ShellClaim::Refused
    }
}

pub fn set_coalescable_timer(hwnd: HWND, id: usize, interval_ms: u32, tolerance_ms: u32) {
    // SAFETY: plain FFI call.
    unsafe {
        let _ = SetCoalescableTimer(Some(hwnd), id, interval_ms, None, tolerance_ms);
    }
}

/// Set once [`post_quit`] or [`quit_after`] posted WM_QUIT: a nested message loop that took it
/// can tell its caller to quit after all.
static QUIT_POSTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether this process asked its UI thread to quit.
pub fn quit_posted() -> bool {
    QUIT_POSTED.load(std::sync::atomic::Ordering::Relaxed)
}

/// Posts WM_QUIT to the calling (UI) thread after `ms` milliseconds (test tooling, and 退出
/// once the fences have faded out).
pub fn quit_after(ms: u32) {
    // SAFETY: plain FFI call.
    let thread = unsafe { GetCurrentThreadId() };
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(ms as u64));
        QUIT_POSTED.store(true, std::sync::atomic::Ordering::Relaxed);
        // SAFETY: posting to a thread id obtained above.
        unsafe {
            let _ = PostThreadMessageW(thread, WM_QUIT as u32, WPARAM(0), LPARAM(0));
        }
    });
}

/// A named mutex that guarantees a single running instance per session.
pub struct SingleInstance(HANDLE);

impl SingleInstance {
    /// Returns `None` when another instance already holds the mutex.
    pub fn acquire(name: &str) -> Option<Self> {
        let w = to_wide(name);
        // SAFETY: plain FFI calls; the handle is released on drop.
        unsafe {
            let h = CreateMutexW(None, false, PCWSTR(w.as_ptr()));
            if h.0.is_null() {
                return None;
            }
            if GetLastError() == ERROR_ALREADY_EXISTS as u32 {
                let _ = CloseHandle(h);
                return None;
            }
            Some(Self(h))
        }
    }

    /// Whether a running instance holds `name`. Never creates it: a mutex held even for a
    /// moment would turn away an instance starting then.
    pub fn is_held(name: &str) -> bool {
        windows_core::link!("kernel32.dll" "system" fn OpenMutexW(access: u32, inherit: windows_core::BOOL, name: PCWSTR) -> HANDLE);
        const SYNCHRONIZE: u32 = 0x0010_0000;
        const ERROR_ACCESS_DENIED: u32 = 5;
        let w = to_wide(name);
        // SAFETY: plain FFI calls; the handle is closed at once.
        unsafe {
            let h = OpenMutexW(SYNCHRONIZE, false.into(), PCWSTR(w.as_ptr()));
            if h.0.is_null() {
                // An elevated instance's mutex can exist without granting this process access.
                return GetLastError() == ERROR_ACCESS_DENIED;
            }
            let _ = CloseHandle(h);
            true
        }
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        // SAFETY: we own the handle.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Client size of `hwnd` in pixels.
pub fn client_size_of(hwnd: HWND) -> (i32, i32) {
    let mut rect = RECT::default();
    // SAFETY: out-pointer to a local; a window that is gone leaves it empty.
    unsafe {
        let _ = GetClientRect(hwnd, &mut rect);
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

/// Explicitly shows an interactive window, restoring it only if minimized.
/// SetWindowPos is intentional: a process started hidden must still be able to open
/// settings later, and reopening an already maximized window must preserve its size.
pub fn show_normal(hwnd: HWND) {
    const SW_RESTORE: i32 = 9;
    // SAFETY: plain FFI call.
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            (SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER) as u32,
        );
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Limits where `hwnd` draws and takes clicks to the union of `rects` (window-relative px; an
/// empty list leaves it no area at all). None gives it its whole rectangle again.
pub fn set_window_region(hwnd: HWND, rects: Option<&[RECT]>) {
    windows_core::link!("gdi32.dll" "system" fn CreateRectRgn(x1: i32, y1: i32, x2: i32, y2: i32) -> isize);
    windows_core::link!("gdi32.dll" "system" fn CombineRgn(dst: isize, a: isize, b: isize, mode: i32) -> i32);
    windows_core::link!("gdi32.dll" "system" fn DeleteObject(object: isize) -> windows_core::BOOL);
    windows_core::link!("user32.dll" "system" fn SetWindowRgn(hwnd: HWND, rgn: isize, redraw: windows_core::BOOL) -> i32);
    const RGN_OR: i32 = 2;
    // SAFETY: plain GDI calls on regions created here; the window owns the region once
    // SetWindowRgn succeeds, else it is deleted here.
    unsafe {
        let Some(rects) = rects else {
            SetWindowRgn(hwnd, 0, windows_core::BOOL(1));
            return;
        };
        let rgn = CreateRectRgn(0, 0, 0, 0);
        if rgn == 0 {
            return;
        }
        for r in rects {
            let part = CreateRectRgn(r.left, r.top, r.right, r.bottom);
            if part != 0 {
                CombineRgn(rgn, rgn, part, RGN_OR);
                let _ = DeleteObject(part);
            }
        }
        if SetWindowRgn(hwnd, rgn, windows_core::BOOL(1)) == 0 {
            let _ = DeleteObject(rgn);
        }
    }
}

/// Outer rectangle of any window in screen pixels.
pub fn window_rect(hwnd: HWND) -> RECT {
    let mut rect = RECT::default();
    // SAFETY: out-pointer to a local; an invalid HWND just leaves it zeroed.
    unsafe {
        let _ = GetWindowRect(hwnd, &mut rect);
    }
    rect
}

/// The window gets another place and another size: Windows takes the two over one after the other.
pub fn place_and_size_change(hwnd: HWND, x: i32, y: i32, size: (i32, i32)) -> bool {
    let r = window_rect(hwnd);
    (x, y) != (r.left, r.top) && size != (r.right - r.left, r.bottom - r.top)
}

/// Moves/resizes any window without activating it or changing its z-order. A new place with a
/// new size keeps clear of the next refresh (`dwm::clear_of_refresh`): both are on screen in
/// one picture.
pub fn set_window_bounds(hwnd: HWND, x: i32, y: i32, width: i32, height: i32) -> Result<()> {
    if place_and_size_change(hwnd, x, y, (width, height)) {
        crate::dwm::late_change();
        crate::dwm::clear_of_refresh(1);
    }
    // SAFETY: plain FFI call on a caller-supplied HWND.
    unsafe {
        SetWindowPos(
            hwnd,
            None,
            x,
            y,
            width,
            height,
            swp::NOACTIVATE | swp::NOZORDER | swp::NOOWNERZORDER,
        )
        .ok()
    }
}

/// A window's new place in a batch ([`set_window_positions`]); without `size` it keeps its own.
#[derive(Clone, Copy, Debug)]
pub struct WindowPos {
    pub hwnd: HWND,
    pub x: i32,
    pub y: i32,
    pub size: Option<(i32, i32)>,
}

/// Moves/resizes several top-level windows of this thread in one step (`DeferWindowPos`):
/// Windows applies every position before any of the windows hears of its own. No composed frame
/// shows one of them at its new place beside another at its old one when the caller keeps clear
/// of the next refresh (`dwm::clear_of_refresh`). Activation and z-order stay. One
/// `SetWindowPos` per window when the batch cannot be built.
pub fn set_window_positions(positions: &[WindowPos]) {
    let flags = |p: &WindowPos| {
        let keep = swp::NOACTIVATE | swp::NOZORDER | swp::NOOWNERZORDER;
        if p.size.is_some() {
            keep
        } else {
            keep | swp::NOSIZE
        }
    };
    // SAFETY: plain FFI calls on caller-supplied HWNDs. A failed DeferWindowPos returns null
    // and has freed the batch; the windows then move one by one.
    unsafe {
        let mut batch = if positions.len() > 1 {
            BeginDeferWindowPos(positions.len() as i32)
        } else {
            HDWP::default()
        };
        for p in positions {
            if batch.0.is_null() {
                break;
            }
            let (w, h) = p.size.unwrap_or_default();
            batch = DeferWindowPos(batch, p.hwnd, None, p.x, p.y, w, h, flags(p));
        }
        if !batch.0.is_null() && EndDeferWindowPos(batch).as_bool() {
            return;
        }
        if positions.len() > 1 {
            tracing::debug!(
                windows = positions.len(),
                "window positions applied one by one: the batch was refused"
            );
        }
        for p in positions {
            let (w, h) = p.size.unwrap_or_default();
            let _ = SetWindowPos(p.hwnd, None, p.x, p.y, w, h, flags(p));
        }
    }
}

/// Presses the primary (or secondary) button once more where the pointer is: a window that took a
/// press and has turned click-through since hands it on to the one below. From the first press
/// to the last release Windows sends everything to the window that took the press, so this one
/// is let go before the button goes down again; the user's release then follows the new press.
/// A release that is over already comes with it.
pub fn press_again(secondary: bool) {
    // Windows swaps the buttons of a simulated press as it does those of a real one.
    let right = secondary != crate::rawinput::buttons_swapped();
    let (vk, down, up) = if right {
        (VK_RBUTTON, 0x08, 0x10)
    } else {
        (VK_LBUTTON, 0x02, 0x04)
    };
    let steps = if key_down_async(vk as u32) {
        [up, down]
    } else {
        [down, up]
    };
    for step in steps {
        // SAFETY: plain FFI call.
        unsafe { mouse_event(step, 0, 0, 0, 0) }
    }
}

/// Moves any window's top-left to (`x`, `y`), keeping its size, activation and z-order.
pub fn move_window_to(hwnd: HWND, x: i32, y: i32) -> Result<()> {
    // SAFETY: plain FFI call on a caller-supplied HWND.
    unsafe {
        SetWindowPos(
            hwnd,
            None,
            x,
            y,
            0,
            0,
            swp::NOACTIVATE | swp::NOZORDER | swp::NOOWNERZORDER | swp::NOSIZE,
        )
        .ok()
    }
}

/// Inside a `WM_GETMINMAXINFO` handler: sets the minimum tracking size in pixels.
///
/// # Safety
/// `lparam` must be the `MINMAXINFO*` of the message being processed.
pub unsafe fn minmaxinfo_set_min_track(lparam: isize, min_w: i32, min_h: i32) {
    let info = lparam as *mut MINMAXINFO;
    if !info.is_null() {
        // SAFETY: caller guarantees a live MINMAXINFO.
        unsafe {
            (*info).ptMinTrackSize = POINT { x: min_w, y: min_h };
        }
    }
}

/// Inside a `WM_WINDOWPOSCHANGING` handler: forbids z-order changes not initiated by us.
///
/// # Safety
/// `lparam` must be the `WINDOWPOS*` of a `WM_WINDOWPOSCHANGING` message being processed.
pub unsafe fn windowpos_deny_zorder_change(lparam: isize) {
    let pos = lparam as *mut WINDOWPOS;
    if !pos.is_null() {
        // SAFETY: caller guarantees a live WINDOWPOS.
        unsafe { (*pos).flags |= swp::NOZORDER };
    }
}

/// Inside a `WM_WINDOWPOSCHANGED` handler: the window has another place or size, or was shown
/// or hidden. False when it only went to another place among the windows.
///
/// # Safety
/// `lparam` must be the `WINDOWPOS*` of a `WM_WINDOWPOSCHANGED` message being processed.
pub unsafe fn windowpos_place_changed(lparam: isize) -> bool {
    // SAFETY: caller guarantees a live WINDOWPOS.
    let Some(pos) = (unsafe { (lparam as *const WINDOWPOS).as_ref() }) else {
        return true;
    };
    let still = swp::NOMOVE | swp::NOSIZE;
    pos.flags & still != still || pos.flags & (swp::SHOWWINDOW | swp::HIDEWINDOW) != 0
}

/// Inside a `WM_WINDOWPOSCHANGED` handler: the window was shown (it was hidden before).
///
/// # Safety
/// `lparam` must be the `WINDOWPOS*` of a `WM_WINDOWPOSCHANGED` message being processed.
pub unsafe fn windowpos_shown(lparam: isize) -> bool {
    // SAFETY: caller guarantees a live WINDOWPOS.
    unsafe { (lparam as *const WINDOWPOS).as_ref() }
        .is_some_and(|pos| pos.flags & swp::SHOWWINDOW != 0)
}

/// Inside a `WM_WINDOWPOSCHANGED` handler: the window went to another place among the windows
/// (its z-order changed, whatever else did).
///
/// # Safety
/// `lparam` must be the `WINDOWPOS*` of a `WM_WINDOWPOSCHANGED` message being processed.
pub unsafe fn windowpos_order_changed(lparam: isize) -> bool {
    // SAFETY: caller guarantees a live WINDOWPOS.
    unsafe { (lparam as *const WINDOWPOS).as_ref() }
        .is_some_and(|pos| pos.flags & swp::NOZORDER == 0)
}

/// A pending pure move of a top-level window, in screen pixels.
///
/// # Safety
/// `lparam` must be the live `WINDOWPOS*` of `WM_WINDOWPOSCHANGING`.
pub unsafe fn windowpos_move_rect(lparam: isize, current: RECT) -> Option<RECT> {
    let pos = unsafe { (lparam as *const WINDOWPOS).as_ref()? };
    if pos.flags & swp::NOMOVE != 0
        || (pos.flags & swp::NOSIZE == 0
            && (pos.cx != current.right - current.left || pos.cy != current.bottom - current.top))
        || (pos.x == current.left && pos.y == current.top)
    {
        return None;
    }
    Some(RECT {
        left: pos.x,
        top: pos.y,
        right: pos.x + current.right - current.left,
        bottom: pos.y + current.bottom - current.top,
    })
}

windows_core::link!("user32.dll" "system" fn GetMouseMovePointsEx(size: u32, point: *const MouseMovePoint, buffer: *mut MouseMovePoint, count: i32, resolution: u32) -> i32);

/// Windows' MOUSEMOVEPOINT.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct MouseMovePoint {
    x: i32,
    y: i32,
    time: u32,
    extra: usize,
}

/// The pointer's last reports up to its place `now`, newest first: the time of each
/// (`GetTickCount` milliseconds) and where it was. Windows keeps 64 of them, for every
/// program, and hands them out from a report it is given the place of. For a pointer that
/// reports whole-screen places (a remote session, a tablet, injected input) the report often
/// lies one pixel right of or below where the cursor is, since Windows rounds the two
/// differently (84 of 120 places in a test), so the places around `now` are asked for too and
/// the newest report among them leads. Also returns how far from `now` that report lies;
/// empty when none is found.
pub fn pointer_history(now: POINT) -> (Vec<(u32, POINT)>, (i32, i32)) {
    let ticks = tick_count();
    let mut best: Option<(u32, [MouseMovePoint; 64], usize, (i32, i32))> = None;
    for dy in [0, 1, -1] {
        for dx in [0, 1, -1] {
            // Windows compares the low 16 bits, and gives places left of or above the main
            // screen back as numbers over 32767.
            let ask = MouseMovePoint {
                x: (now.x + dx) & 0xFFFF,
                y: (now.y + dy) & 0xFFFF,
                ..Default::default()
            };
            let mut buf = [MouseMovePoint::default(); 64];
            // SAFETY: in- and out-pointers to locals of the sizes given; 1 =
            // GMMP_USE_DISPLAY_POINTS.
            let n = unsafe {
                GetMouseMovePointsEx(
                    std::mem::size_of::<MouseMovePoint>() as u32,
                    &ask,
                    buf.as_mut_ptr(),
                    buf.len() as i32,
                    1,
                )
            };
            if n <= 0 {
                continue;
            }
            let age = ticks.wrapping_sub(buf[0].time);
            if best.as_ref().is_none_or(|b| age < b.0) {
                best = Some((age, buf, n as usize, (dx, dy)));
            }
        }
    }
    let Some((_, buf, n, beside)) = best else {
        return (Vec::new(), (0, 0));
    };
    let signed = |v: i32| if v > 32767 { v - 65536 } else { v };
    let reports = buf[..n]
        .iter()
        .map(|p| {
            (
                p.time,
                POINT {
                    x: signed(p.x),
                    y: signed(p.y),
                },
            )
        })
        .collect();
    (reports, beside)
}

/// The time the pointer's reports carry (`GetTickCount`), now.
pub fn tick_count() -> u32 {
    uptime_ms() as u32
}

/// Monotonic Windows clock shared by the CLI and app processes.
pub fn uptime_ms() -> u64 {
    // SAFETY: no arguments.
    unsafe { GetTickCount64() }
}

/// Sets the pointer to where it is. Nothing moves; Windows takes it as mouse input and looks
/// at its input queue again (see `settings_host::TitlePress`). False when Windows refused.
pub fn set_cursor_where_it_is() -> bool {
    let at = cursor_pos();
    // SAFETY: plain FFI call.
    unsafe { SetCursorPos(at.x, at.y).as_bool() }
}

/// Windows suppresses the mouse cursor while the user is touching the screen or using a pen.
pub fn cursor_suppressed() -> bool {
    let mut info = CURSORINFO {
        cbSize: size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: the output buffer is a local with its size set.
    unsafe { GetCursorInfo(&mut info).as_bool() && info.flags & CURSOR_SUPPRESSED as u32 != 0 }
}

/// Screen-space cursor position.
pub fn cursor_pos() -> POINT {
    let mut pt = POINT::default();
    // SAFETY: out-pointer to a local.
    unsafe {
        let _ = GetCursorPos(&mut pt);
    }
    pt
}

/// Converts a screen point to client coordinates of `hwnd`.
pub fn screen_to_client(hwnd: HWND, mut pt: POINT) -> POINT {
    // SAFETY: valid HWND, in/out pointer to a local.
    unsafe {
        let _ = ScreenToClient(hwnd, &mut pt);
    }
    pt
}

/// Converts a captured mouse message's client point back to screen coordinates.
pub fn client_to_screen(hwnd: HWND, mut pt: POINT) -> POINT {
    // SAFETY: valid HWND, in/out pointer to a local.
    unsafe {
        let _ = ClientToScreen(hwnd, &mut pt);
    }
    pt
}

/// Default `DefWindowProcW` dispatch for use inside handlers that want to pre/post-process.
pub fn def_window_proc(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: forwarding a message we are already processing.
    unsafe { DefWindowProcW(hwnd, msg, WPARAM(wparam), LPARAM(lparam)).0 }
}

thread_local! {
    static QUEUE_IDLE: std::cell::RefCell<Option<Box<dyn Fn()>>> =
        const { std::cell::RefCell::new(None) };
}

/// `hook` runs on this thread each time [`run_message_loop`] finds its queue empty, before
/// it waits for the next message. Must be cheap.
pub fn set_queue_idle_hook(hook: impl Fn() + 'static) {
    QUEUE_IDLE.with(|h| *h.borrow_mut() = Some(Box::new(hook)));
}

/// Whether the message being handled came from [`run_message_loop`] itself, not from a loop
/// that runs inside another message (a popup menu, a drag).
pub fn outermost_message() -> bool {
    MESSAGE_DEPTH.with(|d| d.get()) == 1
}

/// Takes the thread's messages for as long as `more` says, `limit` at most. For a wait after
/// the message loop has ended: other threads still call into this thread's windows (an open
/// that Windows was handed with one of them as the owner does), and a thread that only
/// sleeps keeps them waiting.
pub fn pump_while(more: impl Fn() -> bool, limit: std::time::Duration) {
    windows_core::link!("user32.dll" "system" fn MsgWaitForMultipleObjects(count: u32, handles: *const HANDLE, all: windows_core::BOOL, ms: u32, mask: u32) -> u32);
    const PM_REMOVE: u32 = 1;
    const QS_ALLINPUT: u32 = 0x04FF;
    let began = std::time::Instant::now();
    // SAFETY: a standard message pump; no handle is waited for, only the queue and the time.
    unsafe {
        let mut msg = MSG::default();
        while more() && began.elapsed() < limit {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            MsgWaitForMultipleObjects(0, core::ptr::null(), false.into(), 20, QS_ALLINPUT);
        }
    }
}

/// The calling thread's top-level windows, hidden ones too.
pub fn thread_windows() -> Vec<HWND> {
    windows_core::link!("user32.dll" "system" fn EnumThreadWindows(thread: u32, each: WNDENUMPROC, lparam: LPARAM) -> windows_core::BOOL);
    unsafe extern "system" fn each(hwnd: HWND, list: LPARAM) -> windows_core::BOOL {
        // SAFETY: `list` is the Vec of the call below, which outlives the enumeration.
        unsafe { (*(list.0 as *mut Vec<HWND>)).push(hwnd) };
        true.into()
    }
    let mut all: Vec<HWND> = Vec::new();
    // SAFETY: the callback only runs during this call with a pointer to `all`.
    unsafe {
        let _ = EnumThreadWindows(
            GetCurrentThreadId(),
            Some(each),
            LPARAM(&mut all as *mut Vec<HWND> as isize),
        );
    }
    all
}

/// Destroys the calling thread's top-level windows whose class name begins with `prefix`
/// (their child windows go with them); how many went. What Windows keeps for a window goes
/// with it: its hotkeys, timers, raw input and notifications. Without `cloaked`, the ones that
/// were taken off the screen by a cloak stay.
pub fn destroy_thread_windows(prefix: &str, cloaked: bool) -> usize {
    thread_windows()
        .into_iter()
        .filter(|&hwnd| crate::desktop::class_name(hwnd).starts_with(prefix))
        .filter(|&hwnd| cloaked || !crate::desktop::is_cloaked(hwnd))
        // SAFETY: a window of this thread; one that went with its owner a moment ago is
        // refused by Windows.
        .filter(|&hwnd| unsafe { DestroyWindow(hwnd) }.as_bool())
        .count()
}

/// Runs the thread's message loop until `WM_QUIT`.
pub fn run_message_loop() -> i32 {
    /// `PeekMessageW`: take the message out of the queue.
    const PM_REMOVE: u32 = 1;
    // SAFETY: standard message pump.
    unsafe {
        let mut msg = MSG::default();
        loop {
            if !PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                // Nothing waits, the messages of low priority that Windows makes up included.
                QUEUE_IDLE.with(|h| {
                    if let Some(hook) = h.borrow().as_ref() {
                        hook();
                    }
                });
                if !GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    break;
                }
            } else if msg.message == WM_QUIT as u32 {
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        msg.wParam.0 as i32
    }
}

/// Whether the session is signing out or shutting down (`SM_SHUTTINGDOWN`).
pub fn session_ending() -> bool {
    // SAFETY: plain FFI call.
    unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
}

pub fn post_quit(code: i32) {
    QUIT_POSTED.store(true, std::sync::atomic::Ordering::Relaxed);
    // SAFETY: plain FFI calls. The empty message wakes a loop inside a call to another
    // thread or process (`com::CallsPump`), which gives the call up at a quit.
    unsafe {
        PostQuitMessage(code);
        let _ = PostThreadMessageW(GetCurrentThreadId(), 0, WPARAM(0), LPARAM(0));
    }
}

thread_local! {
    /// How many window messages are being handled inside one another on this thread.
    static MESSAGE_DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Whether the thread's processor time is read before a message, for `cpu_ms` of the line
/// "slow message": before the outermost one, and before no raw input message (`wndproc`).
fn times_cpu(depth: u32, msg: u32) -> bool {
    depth == 0 && msg != crate::msg::WM_INPUT
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: GWLP_USERDATA holds either null or a `Box<State>` we installed. The handler is
    // an `Rc<dyn Fn>` cloned before the call, so re-entrant messages (and even destruction of
    // the window inside the handler) cannot invalidate the closure while it runs.
    unsafe {
        let state = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
        let mut handled = None;

        // The hang watch's posted probe (the desktop tests): taken from the queue, it is answered.
        if crate::hangwatch::answer_probe(msg, wparam.0) {
            return LRESULT(0);
        }
        // Our code runs with exceptions masked, whatever a menu extension left (crate::fpu).
        crate::fpu::restore("window message");
        // A row of the fence menu or the tray menu, drawn in Windows 11's look.
        if let Some(result) = crate::menu_w11::owner_draw(msg, lparam.0) {
            return LRESULT(result);
        }
        // The popup menu this window owns has drawn itself and waits for the user.
        const WM_ENTERIDLE: u32 = 0x0121;
        const MSGF_MENU: usize = 2;
        if msg == WM_ENTERIDLE && wparam.0 == MSGF_MENU {
            crate::tray::menu_idle(HWND(lparam.0 as *mut core::ffi::c_void));
        }
        // A submenu of the open popup menu opens: one whose rows come from the shell helper
        // is filled now. No menu extension of another program is in this process to pass a
        // menu message to.
        if msg == WM_INITMENUPOPUP as u32 {
            crate::tray::submenu_opens(wparam.0);
        }
        // A letter that is no entry's access key in the open menu: one of our own entries may
        // answer to it (`PopupMenu::key`).
        const WM_MENUCHAR: u32 = 0x0120;
        if msg == WM_MENUCHAR
            && let Some(result) = crate::tray::menu_char(wparam.0, lparam.0)
        {
            return LRESULT(result);
        }

        if !state.is_null() {
            let handler = (*state).handler.clone();
            // How long the outermost message kept the thread: what a user waits for.
            let depth = MESSAGE_DEPTH.with(|d| d.replace(d.get() + 1));
            let started = std::time::Instant::now();
            // The thread's own processor time over the message: far less than the time that
            // passed says it waited (for the processor, a disk, a lock, another process)
            // and did not work. Windows counts it in steps of its clock (up to 16 ms).
            // Not around a raw input message: Windows 10 and Server 2022 send one for every
            // report of the mouse, up to thousands a second, and each read is a system call.
            let cpu_before = times_cpu(depth, msg)
                .then(crate::busy::own_thread_cpu)
                .flatten();
            handled = handler(hwnd, msg, wparam.0, lparam.0);
            MESSAGE_DEPTH.with(|d| d.set(depth));
            let spent = started.elapsed();
            if depth == 0 {
                crate::busy::note_message(msg, wparam.0, spent);
            }
            if depth == 0 && spent >= std::time::Duration::from_millis(4) {
                let cpu_ms = cpu_before
                    .zip(crate::busy::own_thread_cpu())
                    .map(|(before, after)| after.saturating_sub(before).as_millis() as u64);
                tracing::debug!(
                    ms = (spent.as_secs_f64() * 10000.0).round() / 10.0,
                    msg = format_args!("{msg:#06x}"),
                    cpu_ms,
                    "slow message"
                );
            }
        }

        if msg == WM_NCDESTROY as u32 {
            let state = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
            if !state.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(state));
            }
        }

        match handled {
            Some(result) => LRESULT(result),
            None => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

/// A 1x1 layered popup that the mouse passes through and that never takes focus: the base of
/// the drop preview, the marquee, the drag guides and the fence shadows.
pub fn create_click_through(class: &WindowClass, title: &str) -> Result<Window> {
    let handler: MessageHandler = Box::new(|_hwnd, message, _wparam, _lparam| match message {
        crate::msg::WM_MOUSEACTIVATE => Some(crate::msg::MA_NOACTIVATE),
        crate::msg::WM_NCHITTEST => Some(crate::msg::HTTRANSPARENT),
        crate::msg::WM_DESTROY => Some(0),
        _ => None,
    });
    WindowBuilder::new(class)
        .title(title)
        .style(style::POPUP)
        .ex_style(
            style::EX_LAYERED | style::EX_TRANSPARENT | style::EX_NOACTIVATE | style::EX_TOOLWINDOW,
        )
        .bounds(0, 0, 1, 1)
        .create(handler)
}

#[cfg(test)]
mod frame_tests {
    use super::*;

    #[test]
    fn the_processor_time_is_read_for_the_outermost_message_but_no_raw_input() {
        // A timer, a mouse move over a fence, a command: read.
        assert!(times_cpu(0, crate::msg::WM_TIMER));
        assert!(times_cpu(0, crate::msg::WM_MOUSEMOVE));
        assert!(times_cpu(0, crate::msg::WM_APP + 1));
        // A message handled inside another one: its time is the outer one's.
        assert!(!times_cpu(1, crate::msg::WM_TIMER));
        // Raw input (0x00FF): one per report of the mouse on Windows 10 and Server 2022.
        assert_eq!(crate::msg::WM_INPUT, 0x00FF);
        assert!(!times_cpu(0, crate::msg::WM_INPUT));
        assert!(!times_cpu(1, crate::msg::WM_INPUT));
    }

    #[test]
    fn what_ends_the_wait_for_a_menu_that_is_being_built() {
        let means = |message: i32, wparam: usize, lparam: isize| {
            in_menu_wait(&MSG {
                message: message as u32,
                wParam: WPARAM(wparam),
                lParam: LPARAM(lparam),
                ..MSG::default()
            })
        };
        // A press, the wheel, a key that goes down, a hotkey: no menu, and the message stays.
        let ends = InMenuWait::Ends;
        assert_eq!(means(WM_LBUTTONDOWN, 1, 0), ends("a mouse button"));
        assert_eq!(means(WM_RBUTTONDOWN, 2, 0), ends("a mouse button"));
        assert_eq!(means(WM_NCLBUTTONDOWN, 2, 0), ends("a mouse button"));
        assert_eq!(means(WM_LBUTTONDBLCLK, 1, 0), ends("a mouse button"));
        assert_eq!(means(WM_MOUSEWHEEL, 0, 0), ends("the wheel"));
        assert_eq!(means(WM_KEYDOWN, 0x4D, 0x0032_0001), ends("a key"));
        assert_eq!(means(WM_SYSKEYDOWN, 0x12, 0x2038_0001), ends("a key"));
        assert_eq!(means(WM_HOTKEY, 1, 0), ends("a hotkey"));
        // Esc is taken; a key that is held (bit 30) goes nowhere.
        let esc = means(WM_KEYDOWN, VK_ESCAPE as usize, 0x0001_0001);
        assert_eq!(esc, InMenuWait::EndsTaken("Esc"));
        assert_eq!(means(WM_KEYDOWN, 0x10, 0x402A_0001), InMenuWait::Dropped);
        // The pointer moving, a button or a key coming up, painting and timers go on.
        for message in [
            WM_MOUSEMOVE,
            WM_RBUTTONUP,
            WM_LBUTTONUP,
            WM_KEYUP,
            WM_PAINT,
            WM_TIMER,
        ] {
            assert_eq!(means(message, 0, 0), InMenuWait::Handled, "{message:#x}");
        }
    }

    #[test]
    fn custom_frame_has_no_native_inset_before_its_first_paint() -> Result<()> {
        let class = WindowClass::register("PecoFence.Test.CustomFrame", ClassOptions::default())?;
        let window = WindowBuilder::new(&class)
            .style(style::POPUP | style::THICKFRAME)
            .ex_style(style::EX_NOREDIRECTIONBITMAP | style::EX_TOOLWINDOW)
            .bounds(100, 100, 272, 282)
            .create(Box::new(|_, message, _, _| {
                (message == WM_NCCALCSIZE as u32).then_some(0)
            }))?;
        let before = window.client_size();
        window.recalculate_frame()?;
        println!(
            "native frame: before={before:?}, after={:?}",
            window.client_size()
        );
        assert_eq!(window.client_size(), (272, 282));
        for height in [72, 74, 80, 94, 96, 112, 178, 248, 282, 120, 72] {
            window.set_bounds(100, 100, 272, height)?;
            assert_eq!(window.client_size(), (272, height), "height={height}");
            let origin = screen_to_client(window.hwnd(), POINT { x: 100, y: 100 });
            assert_eq!((origin.x, origin.y), (0, 0), "client origin moved");
        }
        Ok(())
    }
}
