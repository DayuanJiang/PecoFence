//! A Windows event object, for one thread to wait until something else has happened.

use crate::bindings::*;

/// An event that is set once and stays set.
pub struct Event(isize);

impl Event {
    pub fn new() -> Option<Self> {
        // SAFETY: plain FFI call; an unnamed manual-reset event.
        let event = unsafe { CreateEventW(None, true, false, windows_core::PCWSTR::null()) };
        (!event.0.is_null()).then_some(Self(event.0 as isize))
    }

    /// The handle, for a call that sets the event. Valid as long as `self`.
    pub fn handle(&self) -> *mut core::ffi::c_void {
        self.0 as *mut core::ffi::c_void
    }

    /// Waits until the event is set, `ms` at most.
    pub fn wait(&self, ms: u32) -> bool {
        // SAFETY: the handle is open as long as `self`.
        unsafe { WaitForSingleObject(HANDLE(self.handle()), ms) == 0 }
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: the event came from CreateEventW and is closed once.
        unsafe {
            let _ = CloseHandle(HANDLE(self.handle()));
        }
    }
}
