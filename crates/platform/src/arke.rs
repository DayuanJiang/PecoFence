//! Arke windows for 对话框跳转 (#361): an Arke window is no Explorer window, so the ShellWindows
//! object does not know its folder. Arke's own integration API answers which folder its active
//! pane shows: the `state` query goes to the window as `WM_COPYDATA` (`dwData` "ARKE") and Arke
//! replies the same way to the window whose handle the message passed as `wParam`, with a UTF-8
//! JSON state document (`pecofence_core::arke::state_folder`). Arke answers on its window
//! thread, so the request waits no longer than [`ANSWER_MS`].

use crate::bindings::*;
use crate::desktop::{class_name, is_visible};
use crate::wide::to_wide;
use crate::window::{MessageHandler, WindowBuilder, WindowClass};
use std::cell::RefCell;
use std::path::PathBuf;
use std::time::Instant;
use windows_core::PCWSTR;

const WINDOW_CLASS: &str = "ArkeWindow";
/// `dwData` of the requests and replies of Arke's integration API: "ARKE".
const ARKE_DW_DATA: usize = 0x454B_5241;
/// `{"v":1,"cmd":"state","selection":false}`: a dialog jump needs no selection.
const STATE_REQUEST: &[u8] = br#"{"v":1,"cmd":"state","selection":false}"#;
/// A busy Arke must not hold the jump for long; its state is in memory and answers in a few ms.
const ANSWER_MS: u32 = 500;

thread_local! {
    /// The reply of Arke's API, left by the answer window's message handler.
    static REPLY: RefCell<Option<Vec<u8>>> = const { RefCell::new(None) };
}

/// `hwnd` is an Arke window (`ArkeWindow.Popup` menus and tooltips are not).
pub fn is_window(hwnd: HWND) -> bool {
    !hwnd.0.is_null() && class_name(hwnd) == WINDOW_CLASS
}

/// The topmost visible Arke window, if Arke has one open.
pub fn topmost_window() -> Option<HWND> {
    let class = to_wide(WINDOW_CLASS);
    // SAFETY: plain FFI call with a NUL-terminated class name.
    let h = unsafe { FindWindowW(PCWSTR(class.as_ptr()), PCWSTR::null()) };
    (!h.0.is_null() && is_visible(h)).then_some(h)
}

/// The folder of the active pane of `window`, asked through Arke's integration API. Blocks for
/// up to [`ANSWER_MS`]: call it on a worker thread. `None` (with the reason in the log) when
/// Arke does not answer, or its active pane shows no folder (This PC, Home, a search, ...).
pub fn window_folder(window: HWND) -> Option<PathBuf> {
    let started = Instant::now();
    let found = read_folder(window);
    let ms = started.elapsed().as_millis() as u64;
    match found {
        Ok(path) => {
            tracing::info!(
                window = window.0 as isize,
                ms,
                path = %path.display(),
                "Arke folder read"
            );
            Some(path)
        }
        Err(why) => {
            tracing::info!(window = window.0 as isize, ms, why, "Arke folder not read");
            None
        }
    }
}

fn read_folder(window: HWND) -> Result<PathBuf, &'static str> {
    let reply = state_reply(window).ok_or("no answer from Arke in time")?;
    let text = std::str::from_utf8(&reply).map_err(|_| "the reply is not UTF-8")?;
    pecofence_core::arke::state_folder(text).ok_or("the active pane shows no folder")
}

/// Sends the `state` query to `window`; the UTF-8 JSON reply, if one comes in time.
fn state_reply(window: HWND) -> Option<Vec<u8>> {
    REPLY.with(|reply| reply.borrow_mut().take());
    let class = WindowClass::shared("PecoFenceArkeReply").ok()?;
    let handler: MessageHandler = Box::new(|_hwnd, message, _wparam, lparam| {
        if message != WM_COPYDATA as u32 {
            return None;
        }
        if let Some((kind, bytes)) = crate::everything::copydata(lparam)
            && kind == ARKE_DW_DATA
        {
            REPLY.with(|reply| *reply.borrow_mut() = Some(bytes));
            return Some(1);
        }
        Some(0)
    });
    // A message-only window takes the reply: Arke sends it to the window whose handle was passed
    // as `wParam`. The system calls this thread's window procedure with it while the thread
    // waits in SendMessageTimeoutW below.
    let reply = WindowBuilder::new(&class)
        .style(0)
        .parent(HWND_MESSAGE)
        .bounds(0, 0, 0, 0)
        .create(handler)
        .ok()?;
    let data = COPYDATASTRUCT {
        dwData: ARKE_DW_DATA,
        cbData: STATE_REQUEST.len() as u32,
        lpData: STATE_REQUEST.as_ptr() as *mut core::ffi::c_void,
    };
    let mut result = 0usize;
    // SAFETY: the buffers outlive the call; the system copies `STATE_REQUEST` into Arke's
    // process. SMTO_ABORTIFHUNG keeps a hung Arke from holding the worker thread past
    // ANSWER_MS.
    let sent = unsafe {
        SendMessageTimeoutW(
            window,
            WM_COPYDATA as u32,
            WPARAM(reply.hwnd().0 as usize),
            LPARAM(&data as *const COPYDATASTRUCT as isize),
            SMTO_ABORTIFHUNG as u32,
            ANSWER_MS,
            Some(&mut result),
        )
    };
    drop(reply);
    if sent.0 == 0 || result == 0 {
        return None;
    }
    REPLY.with(|reply| reply.borrow_mut().take())
}
