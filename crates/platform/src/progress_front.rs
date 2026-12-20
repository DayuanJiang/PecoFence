//! The hidden progress window of a file operation, kept from the keyboard: for the process
//! that runs Windows' file operations, which is `pecofence.exe` for files and its helper
//! (`pecofence-shell.exe --verb files`) for folders.

use crate::bindings::HWND;
use crate::winevent::{self, WinEventHook};
use crate::{desktop, window};
use std::cell::RefCell;
use std::sync::Mutex;
use std::time::Instant;

/// The window in which Windows shows the progress of a file operation.
const PROGRESS_CLASS: &str = "OperationStatusWindow";

/// Windows makes the progress window of a file operation as the operation starts, hidden, and
/// puts it in front of the fence that had the foreground. It shows itself only when the
/// operation takes long; a short one ends about a third of a second later. Until then a key
/// went to the hidden window: Esc there ended PecoFence with an access violation inside
/// Windows' DUI70.dll (0.5.1, build 26100: a paste, an icon dropped on a folder, Delete), any
/// other key was lost. This hook hears every foreground change inside this process and gives
/// the foreground back to the window that had it (`on_own_foreground`), for every file
/// operation Windows runs here, whoever started it. A progress window that shows keeps the
/// foreground.
///
/// Only the first time a progress window comes to the front is it the hidden one of the
/// operation's start. An operation that takes more than a second brings the same window to
/// the front again to show it, and for a few milliseconds the window is in front and not yet
/// on screen (the event comes 1 ms before the window is in front, the window shows 3 to 20 ms
/// later). A look in that moment took the foreground back for the fence (0.5.2 to 0.5.5: the
/// UI thread had been busy for some milliseconds), and from then on the fence was the window
/// in front without being the active one: the progress window showed behind it, and when the
/// copy was over the fence kept its selection colour while Ctrl+C, Delete and F2 went nowhere
/// until a click. So a window gives the foreground back once.
///
/// `note_front` hears every other window of this process that comes to the front;
/// `front_before` says which window was in front before the progress window. The thread that
/// calls this must pump messages: the hook reports there.
pub fn watch(note_front: fn(HWND), front_before: fn() -> HWND) -> Option<WinEventHook> {
    let hook = WinEventHook::install_own(
        winevent::SYSTEM_FOREGROUND,
        winevent::SYSTEM_FOREGROUND,
        Box::new(move |_event, front| on_own_foreground(front, note_front, front_before)),
    );
    if let Err(error) = &hook {
        tracing::warn!(%error, "hidden progress windows are not watched: the hook failed");
    }
    hook.ok()
}

/// When Windows last showed a window of a file operation of this process: its question (for
/// an administrator's permission, for a file in use) or its progress.
static SHOWN_AT: Mutex<Option<Instant>> = Mutex::new(None);

/// Whether Windows showed a window of a file operation of this process since `started`: for
/// the log line of an operation that was refused (`shell::log_refused`).
pub fn window_shown_since(started: Instant) -> bool {
    SHOWN_AT
        .lock()
        .is_ok_and(|at| at.is_some_and(|at| at >= started))
}

thread_local! {
    /// The progress windows that came to the front already (`first_coming`).
    static CAME_TO_FRONT: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
}

/// Whether `window` comes to the front for the first time. `seen` holds the windows that came
/// before; the ones that are gone (`alive`) leave it.
pub fn first_coming(seen: &mut Vec<isize>, window: isize, alive: impl Fn(isize) -> bool) -> bool {
    seen.retain(|&w| alive(w));
    let first = !seen.contains(&window);
    if first {
        seen.push(window);
    }
    first
}

/// A window of this process came to the front (`watch`). A hidden progress window gives the
/// foreground to the window that was in front right before it, ours or another program's (a
/// file dropped from File Explorer leaves Explorer in front), if that window still shows and
/// takes input; else to the window that owns the operation, else to the desktop. A progress
/// window that comes to the front again is being shown by Windows and keeps the foreground.
fn on_own_foreground(front: HWND, note_front: fn(HWND), front_before: fn() -> HWND) {
    if desktop::class_name(front) != PROGRESS_CLASS {
        note_front(front);
        return;
    }
    let first = CAME_TO_FRONT.with_borrow_mut(|seen| {
        first_coming(seen, front.0 as isize, |w| {
            desktop::is_window(HWND(w as *mut core::ffi::c_void))
        })
    });
    let shows = desktop::is_visible(front);
    if (!first || shows)
        && let Ok(mut at) = SHOWN_AT.lock()
    {
        *at = Some(Instant::now());
    }
    let still_front = desktop::foreground_window() == front;
    let candidates = [
        front_before(),
        desktop::owner_window(front),
        desktop::shell_window(),
    ];
    // (shows, takes input) of each candidate.
    let states = candidates.map(|w| {
        let shown = !w.0.is_null() && desktop::is_window(w) && desktop::is_visible(w);
        (shown, shown && desktop::is_enabled(w))
    });
    let to = foreground_after_progress(states);
    let given = first
        && !shows
        && still_front
        && to.is_some_and(|i| window::claim_foreground(candidates[i]));
    tracing::info!(
        // false: this window came to the front before; Windows is showing it now.
        first,
        shows,
        still_front,
        // 0: the window in front before, 1: the operation's owner, 2: the desktop.
        to = ?to,
        // The fence was there but Windows had it disabled for the operation's question.
        question_coming = to.is_none() && states.iter().any(|s| s.0),
        ours = to.is_some_and(|i| desktop::window_pid(candidates[i]) == std::process::id()),
        given,
        "a file operation's progress window came to the front; a hidden one gives the foreground back"
    );
}

/// Which of the three candidates of `on_own_foreground` (the window in front before, the
/// operation's owner, the desktop) gets the foreground from a hidden progress window, by
/// (shows, takes input) of each: the first that takes input. A fence that shows but takes no
/// input has been disabled by Windows for the operation's own question (永久删除 asks first):
/// the question comes to the front by itself, and the desktop must not get the keyboard
/// meanwhile (it ended the fence's selection, so 否 left nothing selected).
pub fn foreground_after_progress(states: [(bool, bool); 3]) -> Option<usize> {
    let to = states.iter().position(|s| s.1)?;
    let question_coming = states[..2].iter().any(|s| s.0 && !s.1);
    (to < 2 || !question_coming).then_some(to)
}
