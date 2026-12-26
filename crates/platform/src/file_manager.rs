//! Asks the window of another file manager for its folder (对话框跳转 with a file manager's plugin,
//! #361): the question goes to it as `WM_COPYDATA`, and it answers the same way, while it handles
//! the message, to the window whose handle came with it as `wParam`. Arke, Total Commander and
//! XYplorer do.

use crate::bindings::*;
use crate::everything::{copydata, copydata_len};
use crate::window::{ClassOptions, MessageHandler, WindowBuilder, WindowClass, allow_message};
use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, Ordering};

/// The longest answer taken: Arke's names every tab of every window.
const MAX_ANSWER: usize = 1024 * 1024;

type Answer = Result<Vec<u8>, &'static str>;

thread_local! {
    /// The answer, left by the answer window's message handler.
    static ANSWER: RefCell<Option<Answer>> = const { RefCell::new(None) };
}

/// Sends `question` with `kind` as its `dwData` to `window`; its answer, or why there is none.
/// Waits `ms` at most: call it on a worker thread.
pub fn ask(window: HWND, kind: u32, question: &[u8], ms: u32) -> Answer {
    ANSWER.with(|a| a.borrow_mut().take());
    // (A name of its own for each question: two threads may ask at the same time.)
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let name = format!(
        "PecoFence.FolderAnswer{}",
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    let class = WindowClass::register(&name, ClassOptions::default());
    let class = class.map_err(|_| "no window class for the answer")?;
    let asked = window.0 as usize;
    let handler: MessageHandler = Box::new(move |_hwnd, message, from, lparam| {
        if message != WM_COPYDATA as u32 {
            return None;
        }
        // The first message of the window that was asked, and no other's.
        let first = ANSWER.with(|a| a.borrow().is_none());
        if from != asked || !first {
            return Some(0);
        }
        let answer = match copydata_len(lparam) {
            0..=MAX_ANSWER => Ok(copydata(lparam)?.1),
            _ => Err("the answer is longer than 1 MB"),
        };
        ANSWER.with(|a| *a.borrow_mut() = Some(answer));
        Some(1)
    });
    // A window for messages only. The system calls its handler while this thread waits below.
    let to = WindowBuilder::new(&class)
        .style(0)
        .parent(HWND_MESSAGE)
        .bounds(0, 0, 0, 0)
        .create(handler)
        .map_err(|_| "no window for the answer")?;
    // With PecoFence run as administrator and the file manager not, Windows would hold the
    // answer back.
    allow_message(to.hwnd(), WM_COPYDATA as u32);
    let data = COPYDATASTRUCT {
        dwData: kind as usize,
        cbData: question.len() as u32,
        lpData: question.as_ptr() as *mut core::ffi::c_void,
    };
    // SAFETY: WM_COPYDATA with a structure and buffer that outlive the call; the system copies
    // the bytes into the other process.
    let sent = unsafe {
        SendMessageTimeoutW(
            window,
            WM_COPYDATA as u32,
            WPARAM(to.hwnd().0 as usize),
            LPARAM(&data as *const COPYDATASTRUCT as isize),
            SMTO_ABORTIFHUNG as u32,
            ms,
            None,
        )
    };
    drop(to);
    // (What a window returns says nothing: Total Commander answers and returns 0.)
    match ANSWER.with(|a| a.borrow_mut().take()) {
        Some(answer) => answer,
        None if sent.0 == 0 => Err("no answer (busy, closed, or it runs as administrator)"),
        None => Err("the window took the question and did not answer"),
    }
}
