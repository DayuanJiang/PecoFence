//! `SetWinEventHook` wrapper (out-of-context, callbacks arrive on this thread's message loop).

use crate::bindings::*;
use std::cell::RefCell;
use std::collections::HashMap;
use windows_core::{Error, Result};

pub type EventCallback = Box<dyn FnMut(u32, HWND)>;

thread_local! {
    static CALLBACKS: RefCell<HashMap<isize, EventCallback>> = RefCell::new(HashMap::new());
}

pub const SYSTEM_FOREGROUND: u32 = EVENT_SYSTEM_FOREGROUND as u32;
pub const SYSTEM_MINIMIZESTART: u32 = EVENT_SYSTEM_MINIMIZESTART as u32;
pub const SYSTEM_MINIMIZEEND: u32 = EVENT_SYSTEM_MINIMIZEEND as u32;
/// A menu started in a window (the event names that window): a menu bar's, or a context menu.
pub const SYSTEM_MENUSTART: u32 = 0x0004;
/// A popup menu opened, closed. The event names the menu window's client area (`OBJID_CLIENT`).
pub const SYSTEM_MENUPOPUPSTART: u32 = 0x0006;
pub const SYSTEM_MENUPOPUPEND: u32 = 0x0007;
/// A window changed the z-order of its children; for top-level windows the desktop window
/// reports it (`OBJID_CLIENT`), once per change, from the thread that made it.
pub const OBJECT_REORDER: u32 = 0x8004;
/// The selection inside a window changed: one item took it (`OBJECT_SELECTION`), or one of the
/// three kinds after it (an item more, an item less, many at once). The event names the list
/// (`OBJID_CLIENT`), a hidden one too.
pub const OBJECT_SELECTION: u32 = 0x8006;
pub const OBJECT_SELECTIONWITHIN: u32 = 0x8009;

/// An installed hook; unhooked on drop.
pub struct WinEventHook {
    hook: HWINEVENTHOOK,
}

impl WinEventHook {
    /// Installs an out-of-context hook for `[event_min, event_max]` that skips our own
    /// process. The thread must pump messages for callbacks to be delivered.
    pub fn install(event_min: u32, event_max: u32, callback: EventCallback) -> Result<Self> {
        Self::install_for(event_min, event_max, 0, callback)
    }

    /// Like [`install`](Self::install), for the events that the threads of process `pid`
    /// cause (0: every process).
    pub fn install_for(
        event_min: u32,
        event_max: u32,
        pid: u32,
        callback: EventCallback,
    ) -> Result<Self> {
        let flags = (WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS) as u32;
        Self::hook(event_min, event_max, pid, flags, callback)
    }

    /// An out-of-context hook for the events that the threads of this process cause (the
    /// other hooks skip them): a window Windows makes inside this process, such as a file
    /// operation's progress window, reports only here.
    pub fn install_own(event_min: u32, event_max: u32, callback: EventCallback) -> Result<Self> {
        let pid = std::process::id();
        Self::hook(
            event_min,
            event_max,
            pid,
            WINEVENT_OUTOFCONTEXT as u32,
            callback,
        )
    }

    fn hook(
        event_min: u32,
        event_max: u32,
        pid: u32,
        flags: u32,
        callback: EventCallback,
    ) -> Result<Self> {
        // SAFETY: the callback is a `extern "system"` fn with the documented signature.
        let hook =
            unsafe { SetWinEventHook(event_min, event_max, None, Some(event_proc), pid, 0, flags) };
        if hook.0.is_null() {
            return Err(Error::from_thread());
        }
        CALLBACKS.with(|c| c.borrow_mut().insert(hook.0 as isize, callback));
        Ok(Self { hook })
    }
}

impl Drop for WinEventHook {
    fn drop(&mut self) {
        // SAFETY: balances SetWinEventHook.
        unsafe {
            let _ = UnhookWinEvent(self.hook);
        }
        CALLBACKS.with(|c| c.borrow_mut().remove(&(self.hook.0 as isize)));
    }
}

unsafe extern "system" fn event_proc(
    hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    // OBJID_WINDOW == 0: only whole-window events (a reorder names the parent's client area,
    // a popup menu its own, a selection change its list's).
    if id_object != 0
        && !matches!(
            event,
            OBJECT_REORDER | SYSTEM_MENUPOPUPSTART | SYSTEM_MENUPOPUPEND | OBJECT_SELECTION
                ..=OBJECT_SELECTIONWITHIN
        )
    {
        tracing::debug!(
            event,
            id_object,
            window = hwnd.0 as isize,
            "win event skipped: not a whole window"
        );
        return;
    }
    // Take the callback out while running it so a re-entrant event cannot alias it.
    let taken = CALLBACKS.with(|c| c.borrow_mut().remove(&(hook.0 as isize)));
    if taken.is_none() {
        tracing::debug!(
            event,
            window = hwnd.0 as isize,
            "win event skipped: its callback is running"
        );
    }
    if let Some(mut cb) = taken {
        let started = std::time::Instant::now();
        cb(event, hwnd);
        crate::busy::note_event(event, started.elapsed());
        CALLBACKS.with(|c| {
            // Only restore if the hook was not dropped inside the callback.
            let mut map = c.borrow_mut();
            map.entry(hook.0 as isize).or_insert(cb);
        });
    }
}
