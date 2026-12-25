//! Raw mouse input sink, registered only while the desktop is in the foreground (plan §5.4).

use crate::bindings::*;
use windows_core::Result;

/// Presses and releases of the primary button (the right one when the buttons are swapped),
/// and releases of the secondary one (the one that opens a context menu).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MouseButtons {
    pub left_down: bool,
    pub left_up: bool,
    pub right_up: bool,
    /// Where the report puts the pointer (screen px), when the report says so itself: a
    /// remote session, a tablet or injected input gives a place on the screen. A mouse says
    /// how far it moved, and Windows works out the place after it has handed out the report.
    pub moved_to: Option<(i32, i32)>,
}

const MOUSE_MOVE_ABSOLUTE: u16 = 1;
const MOUSE_VIRTUAL_DESKTOP: u16 = 2;
const SM_XVIRTUALSCREEN: i32 = 76;
const SM_YVIRTUALSCREEN: i32 = 77;
const SM_CXVIRTUALSCREEN: i32 = 78;
const SM_CYVIRTUALSCREEN: i32 = 79;

/// Registers `hwnd` to receive `WM_INPUT` for all mouse devices, even when not in the foreground.
pub fn register_mouse_sink(hwnd: HWND) -> Result<()> {
    let device = RAWINPUTDEVICE {
        usUsagePage: HID_USAGE_PAGE_GENERIC.0,
        usUsage: HID_USAGE_GENERIC_MOUSE.0,
        dwFlags: RIDEV_INPUTSINK as u32,
        hwndTarget: hwnd,
    };
    // SAFETY: the slice outlives the call.
    unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32).ok() }
}

/// Stops raw mouse delivery for this process.
pub fn unregister_mouse_sink() -> Result<()> {
    let device = RAWINPUTDEVICE {
        usUsagePage: HID_USAGE_PAGE_GENERIC.0,
        usUsage: HID_USAGE_GENERIC_MOUSE.0,
        dwFlags: RIDEV_REMOVE as u32,
        hwndTarget: HWND::default(),
    };
    // SAFETY: the slice outlives the call.
    unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32).ok() }
}

/// Decodes a `WM_INPUT` message's button flags. Returns `None` for non-mouse input or errors.
pub fn mouse_buttons_from_wm_input(lparam: isize) -> Option<MouseButtons> {
    let handle = HRAWINPUT(lparam as *mut core::ffi::c_void);
    // SAFETY: RAWINPUT is plain old data; all-zero is a valid (empty) packet.
    let mut raw: RAWINPUT = unsafe { core::mem::zeroed() };
    let mut size = size_of::<RAWINPUT>() as u32;
    // SAFETY: `raw` is large enough for a mouse packet; `size` is in/out.
    let copied = unsafe {
        GetRawInputData(
            handle,
            RID_INPUT as u32,
            Some((&mut raw as *mut RAWINPUT).cast()),
            &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if copied == u32::MAX || raw.header.dwType != RIM_TYPEMOUSE as u32 {
        return None;
    }
    // SAFETY: dwType says this is a mouse packet, so the `mouse` union member is valid; the
    // button flags live in the low word of `ulButtons`.
    let mouse = unsafe { raw.data.mouse };
    let flags = unsafe { mouse.Anonymous.ulButtons } & 0xffff;
    // An absolute report counts 0 to 65535 across the primary screen, or across all the
    // monitors together.
    let moved_to = (mouse.usFlags & MOUSE_MOVE_ABSOLUTE != 0).then(|| {
        // SAFETY: plain metric reads.
        let (x0, y0, w, h) = unsafe {
            if mouse.usFlags & MOUSE_VIRTUAL_DESKTOP != 0 {
                (
                    GetSystemMetrics(SM_XVIRTUALSCREEN),
                    GetSystemMetrics(SM_YVIRTUALSCREEN),
                    GetSystemMetrics(SM_CXVIRTUALSCREEN),
                    GetSystemMetrics(SM_CYVIRTUALSCREEN),
                )
            } else {
                (
                    0,
                    0,
                    GetSystemMetrics(SM_CXSCREEN),
                    GetSystemMetrics(SM_CYSCREEN),
                )
            }
        };
        (
            x0 + ((mouse.lLastX as i64 * w as i64) >> 16) as i32,
            y0 + ((mouse.lLastY as i64 * h as i64) >> 16) as i32,
        )
    });
    // Raw input reports physical buttons.
    let (down, up, menu_up) = if buttons_swapped() {
        (
            RI_MOUSE_RIGHT_BUTTON_DOWN,
            RI_MOUSE_RIGHT_BUTTON_UP,
            RI_MOUSE_LEFT_BUTTON_UP,
        )
    } else {
        (
            RI_MOUSE_LEFT_BUTTON_DOWN,
            RI_MOUSE_LEFT_BUTTON_UP,
            RI_MOUSE_RIGHT_BUTTON_UP,
        )
    };
    Some(MouseButtons {
        left_down: flags & down as u32 != 0,
        left_up: flags & up as u32 != 0,
        right_up: flags & menu_up as u32 != 0,
        moved_to,
    })
}

/// Registers `hwnd` to receive `WM_INPUT` for keyboards even when not in the foreground (双击
/// Ctrl 打开搜索). Only listens: the keys still reach the window they were typed into.
pub fn register_keyboard_sink(hwnd: HWND) -> Result<()> {
    let device = RAWINPUTDEVICE {
        usUsagePage: HID_USAGE_PAGE_GENERIC.0,
        usUsage: HID_USAGE_GENERIC_KEYBOARD.0,
        dwFlags: RIDEV_INPUTSINK as u32,
        hwndTarget: hwnd,
    };
    // SAFETY: the slice outlives the call.
    unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32).ok() }
}

/// Stops raw keyboard delivery for this process.
pub fn unregister_keyboard_sink() -> Result<()> {
    let device = RAWINPUTDEVICE {
        usUsagePage: HID_USAGE_PAGE_GENERIC.0,
        usUsage: HID_USAGE_GENERIC_KEYBOARD.0,
        dwFlags: RIDEV_REMOVE as u32,
        hwndTarget: HWND::default(),
    };
    // SAFETY: the slice outlives the call.
    unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32).ok() }
}

/// The window this process's raw keyboard input goes to, when one is registered. Windows keeps
/// one registration a process for the keyboard: code in the process that registers it again
/// takes the input away from the window registered before.
pub fn keyboard_sink() -> Option<HWND> {
    windows_core::link!("user32.dll" "system" fn GetRegisteredRawInputDevices(devices: *mut RAWINPUTDEVICE, count: *mut u32, size: u32) -> u32);
    let mut devices = [RAWINPUTDEVICE::default(); 16];
    let mut count = devices.len() as u32;
    // SAFETY: the buffer holds `count` entries of the size given.
    let got = unsafe {
        GetRegisteredRawInputDevices(
            devices.as_mut_ptr(),
            &mut count,
            size_of::<RAWINPUTDEVICE>() as u32,
        )
    };
    if got == u32::MAX {
        return None;
    }
    (devices.iter().take(got as usize))
        .find(|d| {
            d.usUsagePage == HID_USAGE_PAGE_GENERIC.0 && d.usUsage == HID_USAGE_GENERIC_KEYBOARD.0
        })
        .map(|d| d.hwndTarget)
}

/// A key of a `WM_INPUT` keyboard packet: its virtual key and whether it went up.
pub fn key_from_wm_input(lparam: isize) -> Option<(u16, bool)> {
    let handle = HRAWINPUT(lparam as *mut core::ffi::c_void);
    // SAFETY: RAWINPUT is plain old data; all-zero is a valid (empty) packet.
    let mut raw: RAWINPUT = unsafe { core::mem::zeroed() };
    let mut size = size_of::<RAWINPUT>() as u32;
    // SAFETY: `raw` is large enough for a keyboard packet; `size` is in/out.
    let copied = unsafe {
        GetRawInputData(
            handle,
            RID_INPUT as u32,
            Some((&mut raw as *mut RAWINPUT).cast()),
            &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if copied == u32::MAX || raw.header.dwType != RIM_TYPEKEYBOARD as u32 {
        return None;
    }
    // SAFETY: dwType says this is a keyboard packet, so the `keyboard` member is valid.
    let kb = unsafe { raw.data.keyboard };
    Some((kb.VKey, kb.Flags as u32 & RI_KEY_BREAK as u32 != 0))
}

thread_local! {
    static MOUSE_USED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Notes mouse button presses and wheel turns while it lives (a low-level mouse hook on this
/// thread, which must pump messages). Used only while Ctrl is held, so Ctrl+click or Ctrl+wheel
/// is not taken for a tap of Ctrl.
pub struct MouseWatch(HHOOK);

impl MouseWatch {
    pub fn start() -> Option<Self> {
        MOUSE_USED.with(|m| m.set(false));
        // SAFETY: a low-level hook needs no module handle; the procedure only sets a flag.
        let hook = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_watch_proc), None, 0) };
        (!hook.0.is_null()).then_some(Self(hook))
    }

    /// A button was pressed or the wheel turned since `start`.
    pub fn used(&self) -> bool {
        MOUSE_USED.with(|m| m.get())
    }
}

impl Drop for MouseWatch {
    fn drop(&mut self) {
        // SAFETY: balances SetWindowsHookExW.
        unsafe {
            let _ = UnhookWindowsHookEx(self.0);
        }
    }
}

unsafe extern "system" fn mouse_watch_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let m = wparam.0 as u32;
    if code >= 0
        && [
            WM_LBUTTONDOWN as u32,
            WM_RBUTTONDOWN as u32,
            WM_MBUTTONDOWN as u32,
            WM_XBUTTONDOWN as u32,
            WM_MOUSEWHEEL as u32,
            WM_MOUSEHWHEEL as u32,
        ]
        .contains(&m)
    {
        MOUSE_USED.with(|u| u.set(true));
    }
    // SAFETY: passes the event on unchanged.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Hands wheel turns to this thread's window under the pointer while it lives (a message hook
/// on this thread only). For a drag out of our own windows: OLE's drag loop runs on this
/// thread and takes every mouse message out of its queue, the wheel's too, so a fence under
/// the dragged icons never saw the wheel, while File Explorer scrolls its list during the
/// same drag. The hook sees the wheel message as the loop takes it and calls the window's
/// procedure with it. Windows of other programs get their wheel messages as always. (A
/// low-level mouse hook did the same but held every mouse event of the system until this
/// thread answered: a release was noticed a third of a second late in one drag of a hundred.)
pub struct DragWheel(HHOOK);

impl DragWheel {
    pub fn start() -> Option<Self> {
        /// WH_GETMESSAGE: messages a thread takes from its queue.
        const WH_GETMESSAGE: i32 = 3;
        // SAFETY: a hook of this thread alone needs no module handle.
        let hook = unsafe {
            SetWindowsHookExW(
                WH_GETMESSAGE,
                Some(drag_wheel_proc),
                None,
                GetCurrentThreadId(),
            )
        };
        (!hook.0.is_null()).then_some(Self(hook))
    }
}

impl Drop for DragWheel {
    fn drop(&mut self) {
        // SAFETY: balances SetWindowsHookExW.
        unsafe {
            let _ = UnhookWindowsHookEx(self.0);
        }
    }
}

unsafe extern "system" fn drag_wheel_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // A message taken off the queue (not only looked at): wParam holds PeekMessage's flags,
    // PM_REMOVE among others (PM_NOYIELD, the queue-status bits).
    if code >= 0 && (wparam.0 as u32 & PM_REMOVE as u32) != 0 {
        // SAFETY: for WH_GETMESSAGE, lParam points to the MSG; plain FFI calls. The window is
        // one of this thread, so SendMessage is a direct call of its procedure.
        unsafe {
            let msg = &*(lparam.0 as *const MSG);
            // Only while a button still carries the drag. After the release the drop goes on
            // on this thread (a right-button drag asks what to do in a menu): the wheel then
            // is the menu's, and the fence behind it stays where the icons were let go.
            let held = crate::window::key_down_async(VK_LBUTTON as u32)
                || crate::window::key_down_async(VK_RBUTTON as u32);
            if msg.message == WM_MOUSEWHEEL as u32 && !held {
                tracing::debug!(
                    "wheel after the release of a drag: left to the drop's own windows"
                );
            }
            if msg.message == WM_MOUSEWHEEL as u32 && held {
                let under = GetAncestor(WindowFromPoint(msg.pt), GA_ROOT as u32);
                let ours = !under.0.is_null()
                    && GetWindowThreadProcessId(under, None) == GetCurrentThreadId();
                tracing::debug!(
                    delta = (msg.wParam.0 >> 16) as i16,
                    ours,
                    "wheel during a drag out of our windows: handed to our window under the pointer"
                );
                if ours {
                    // No key state: Ctrl is the drag's "copy" key here, not Ctrl+wheel.
                    let turn = msg.wParam.0 & 0xFFFF_0000;
                    let at = (msg.pt.x as u16 as u32 | ((msg.pt.y as u16 as u32) << 16)) as isize;
                    let _ = SendMessageW(under, WM_MOUSEWHEEL as u32, WPARAM(turn), LPARAM(at));
                }
            }
        }
    }
    // SAFETY: passes the message on unchanged.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Is the primary mouse button the right one (Settings › Mouse › Primary button)?
pub fn buttons_swapped() -> bool {
    // SAFETY: plain FFI call.
    unsafe { GetSystemMetrics(SM_SWAPBUTTON) != 0 }
}

/// Half the system double-click rectangle (pixels) — the max distance between the two clicks.
pub fn double_click_slop_px() -> (i32, i32) {
    // SAFETY: plain FFI calls.
    unsafe {
        (
            GetSystemMetrics(SM_CXDOUBLECLK) / 2,
            GetSystemMetrics(SM_CYDOUBLECLK) / 2,
        )
    }
}
