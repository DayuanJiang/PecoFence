//! What only the shell helper process (`pecofence-shell.exe`) asks of Windows: the process
//! reference, which tells it that work a command started still runs in it, and the hidden
//! window that owns what its commands open.

use crate::bindings::*;
use crate::wide::to_wide;
use core::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};
use windows_core::{GUID, HRESULT, PCWSTR};

/// The references Windows holds on [`REFERENCE`] right now.
static COUNT: AtomicU32 = AtomicU32::new(0);

/// A COM object that only counts: `IUnknown`, never freed.
#[repr(C)]
struct Reference(&'static ReferenceVtbl);
#[repr(C)]
struct ReferenceVtbl {
    query: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}
// SAFETY: a pointer to a table of functions that never changes.
unsafe impl Sync for Reference {}
static REFERENCE: Reference = Reference(&ReferenceVtbl {
    query,
    add_ref,
    release,
});

unsafe extern "system" fn query(
    this: *mut c_void,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    const IUNKNOWN: GUID = GUID::from_u128(0x00000000_0000_0000_C000_000000000046);
    // SAFETY: COM hands valid pointers.
    unsafe {
        if *iid != IUNKNOWN {
            *out = core::ptr::null_mut();
            return HRESULT(0x80004002_u32 as i32); // E_NOINTERFACE
        }
        *out = this;
    }
    COUNT.fetch_add(1, Ordering::SeqCst);
    HRESULT(0)
}
unsafe extern "system" fn add_ref(_: *mut c_void) -> u32 {
    COUNT.fetch_add(1, Ordering::SeqCst) + 1
}
unsafe extern "system" fn release(_: *mut c_void) -> u32 {
    COUNT.fetch_sub(1, Ordering::SeqCst) - 1
}

/// Gives Windows a counted object as this process's reference (`SHSetInstanceExplorer`, which
/// takes no count itself). Work of Windows that outlives the call that started it holds a
/// count while it runs: a copy from 发送到 (measured: from 23 ms after `InvokeCommand`
/// returned until a 3 GB zip was whole), an open property sheet.
pub fn set_process_reference() {
    windows_core::link!("shell32.dll" "system" fn SHSetInstanceExplorer(unknown: *const c_void));
    // SAFETY: the object is a static.
    unsafe { SHSetInstanceExplorer((&raw const REFERENCE).cast()) };
}

/// How many counts Windows holds on the process reference.
pub fn process_references() -> u32 {
    COUNT.load(Ordering::SeqCst)
}

/// The hidden window that owns what the commands of this process open (a box, a wizard, the
/// UAC prompt), made once on the thread that runs them. It is no fence: an owner in another
/// process ties the two input queues together, and a helper that hangs would freeze the
/// fence. A window of a system class of no size, as `window::OpenOwner`'s.
pub struct HiddenOwner(isize);

impl HiddenOwner {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        let class = to_wide("STATIC");
        let (name, style) = (PCWSTR(class.as_ptr()), WS_EX_TOOLWINDOW as u32);
        // SAFETY: plain FFI call; the class name outlives it.
        let hwnd = unsafe {
            CreateWindowExW(
                style,
                name,
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                None,
                None,
            )
        };
        Self(hwnd.0 as isize)
    }

    pub fn hwnd(&self) -> HWND {
        HWND(self.0 as *mut c_void)
    }

    /// The window goes to a screen point without coming to the front: Windows places the boxes
    /// of a file operation by their owner.
    pub fn place_at(&self, x: i32, y: i32) {
        let flags = (SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) as u32;
        // SAFETY: plain FFI call on this thread's window.
        unsafe {
            let _ = SetWindowPos(self.hwnd(), None, x, y, 0, 0, flags);
        }
    }

    /// Before a command: the window goes to the command's screen point (Windows places a box
    /// by its owner) and takes the foreground, which PecoFence allowed this process: the UAC
    /// prompt of a command comes to the front only when its owner is in front, and waits
    /// minimized in the taskbar otherwise (GitHub #284). False when Windows refused.
    pub fn to_front_at(&self, x: i32, y: i32) -> bool {
        let flags = (SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) as u32;
        // SAFETY: plain FFI calls on this thread's window.
        unsafe {
            let _ = SetWindowPos(self.hwnd(), None, x, y, 0, 0, flags);
            SetForegroundWindow(self.hwnd()).as_bool()
        }
    }

    /// The window still has the foreground: the command that returned opened no window.
    pub fn in_front(&self) -> bool {
        // SAFETY: plain FFI call.
        unsafe { GetForegroundWindow() == self.hwnd() }
    }
}
