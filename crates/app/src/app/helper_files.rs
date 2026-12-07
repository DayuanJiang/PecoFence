//! Windows' operations on a folder, done by a process of the shell helper
//! (`pecofence-shell.exe --verb files`). Windows asks the copy hooks of other programs about
//! a folder inside the process that runs the operation: one that crashes or hangs there takes
//! that process, and PecoFence stays. `pecofence_platform::shell` calls [`run`] for a copy,
//! move, delete, recycle or rename with a folder among its sources, and for the Recycle Bin
//! emptied; the rules of the wait are those of `crate::shell_shot`.

use crate::shell_shot::{self, Came, Shot, Shots};
use pecofence_ipc::shell::{self, FilesRequest, Line};
use pecofence_platform::shell::{self as winshell, FilesDone};
use pecofence_platform::{Error, HWND, desktop, window};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, UNIX_EPOCH};

/// An operation that shows no window of Windows at all.
const SILENT_LIMIT: Duration = Duration::from_secs(30);
/// From the moment the last window of the process went to its last line.
const CANCEL_LIMIT: Duration = Duration::from_secs(10);
/// How often the wait looks at its limits.
const LOOK: Duration = Duration::from_millis(250);
/// The process kept after an operation ends itself five minutes after its last one: it is
/// asked again within four.
const KEPT_FOR: Duration = Duration::from_secs(240);

static SHOTS: OnceLock<Shots> = OnceLock::new();
/// The process that has finished an operation and waits for the next one, with the time of
/// its last request. It has the copy hooks of the installed programs loaded, which a new
/// process loads again: on a test PC with twelve programs a Delete on a folder takes 0.15 s
/// in a new process and 0.04 s in this one.
static KEPT: Mutex<Option<(Shot, Instant)>> = Mutex::new(None);
/// The operations that run: the process of each and the fence window it was asked from.
static ASKED: Mutex<Vec<(u32, isize)>> = Mutex::new(Vec::new());

fn asked() -> MutexGuard<'static, Vec<(u32, isize)>> {
    ASKED.lock().unwrap_or_else(|e| e.into_inner())
}

/// At PecoFence's start: from here on Windows' operations on folders run in the helper.
pub fn install(shots: Shots) {
    let _ = SHOTS.set(shots);
    winshell::set_files_outside(Box::new(run));
}

/// A window of PecoFence came to the front (the hook of `fileops`). When it is the fence
/// whose operation waits at a question of Windows (inside `pecofence.exe` that box kept the
/// fence from taking input), the question gets the foreground again. The progress of an
/// operation stays where it is, over the fences, and the fence keeps the keyboard, as before.
pub fn fence_in_front(front: HWND) {
    let pids: Vec<u32> = (asked().iter())
        .filter(|(_, fence)| *fence == front.0 as isize)
        .map(|(pid, _)| *pid)
        .collect();
    for pid in pids {
        let question = |w: &HWND| {
            desktop::window_pid(*w) == pid
                && desktop::is_visible(*w)
                && desktop::class_name(*w) == "#32770"
        };
        if let Some(box_) = desktop::top_level_windows().into_iter().find(question) {
            let given = window::claim_foreground(box_);
            tracing::info!(
                pid,
                given,
                "the fence of an operation that asks came to the front: Windows' question gets the foreground again"
            );
        }
    }
}

/// A window of the process is on screen: a question, the progress. It waits for the person.
fn has_window(pid: u32) -> Option<HWND> {
    let on_screen = |w: &HWND| desktop::window_pid(*w) == pid && desktop::is_visible(*w);
    desktop::top_level_windows().into_iter().find(on_screen)
}

/// A window of the process is new on screen. Inside `pecofence.exe` a question or the
/// progress of Windows came to the front when PecoFence had the foreground; a process in the
/// background may not take it (after the next key or click Windows no longer lets it), so
/// PecoFence, which has it, gives it.
fn to_front(pid: u32) {
    let ours = desktop::window_pid(desktop::foreground_window()) == std::process::id();
    let given = ours && has_window(pid).is_some_and(window::claim_foreground);
    tracing::info!(
        pid,
        // false: another program is in front, or the window is in front by itself.
        ours,
        given,
        "files: a window of Windows is on screen; while PecoFence has the foreground it gets it"
    );
}

/// The fence the keyboard returns to when a window of the kept process `pid` is closed: the
/// one of this operation.
fn set_fence(shots: &Shots, pid: u32, fence: isize) {
    let mut state = shots.0.lock();
    if let Some(at) = state.verbs.iter_mut().find(|(p, _)| *p == pid) {
        at.1 = fence;
    }
}

/// `shell::set_files_outside`: one operation, on the thread that runs it (the file operation
/// worker, a plugin's thread). `None`: the process could not be created, the operation is
/// done in `pecofence.exe`.
fn run(request: &FilesRequest, owner: Option<HWND>) -> Option<FilesDone> {
    let shots = SHOTS.get()?;
    let (verb, fence) = (request.verb.as_str(), owner.map_or(0, |h| h.0 as isize));
    let asked_at = Instant::now();
    // The process kept after the operation before, when it still takes a line.
    let mut waiting = KEPT.lock().unwrap_or_else(|e| e.into_inner()).take();
    let reused =
        (waiting.as_mut()).is_some_and(|(shot, at)| at.elapsed() < KEPT_FOR && shot.ask(request));
    let mut shot = match waiting.filter(|_| reused) {
        Some((shot, _)) => {
            set_fence(shots, shot.pid(), fence);
            // A question or the progress of Windows may come to the front.
            window::allow_foreground(shot.pid());
            asked().push((shot.pid(), fence));
            shot
        }
        None => shots.start(shell::VERB_FILES, "files", request, owner),
    };
    tracing::info!(verb, reused, "files: the helper is asked, once");
    let outcome = wait(&mut shot, verb, fence, asked_at);
    asked().retain(|(pid, _)| *pid != shot.pid());
    match outcome {
        Wait::Done(done) => {
            *KEPT.lock().unwrap_or_else(|e| e.into_inner()) = Some((shot, asked_at));
            Some(done)
        }
        Wait::Lost(why) => Some(FilesDone {
            result: Err(Error::new(winshell::E_HELPER_LOST, why)),
            recycled: false,
            made: Vec::new(),
        }),
        Wait::NotStarted => None,
    }
}

/// How the wait for one operation ended.
enum Wait {
    Done(FilesDone),
    /// The process ended, or was ended, without its answer: what it did is not known.
    Lost(&'static str),
    /// The process could not be created: nothing was asked of it.
    NotStarted,
}

fn wait(shot: &mut Shot, verb: &str, fence: isize, asked_at: Instant) -> Wait {
    let mut made = Vec::new();
    // When a window of the process was last seen on screen.
    let mut window_at: Option<Instant> = None;
    loop {
        let pid = shot.pid();
        match shot.next(Some(LOOK)) {
            Came::NotStarted => {
                shell_shot::done_here("files");
                return Wait::NotStarted;
            }
            Came::Started => asked().push((shot.pid(), fence)),
            Came::Line(Line::Item { path, born }) => {
                let born = (born != 0).then(|| UNIX_EPOCH + Duration::from_nanos(born));
                made.push((PathBuf::from(path), born));
            }
            Came::Line(Line::Finished {
                outcome,
                code,
                error,
                recycled,
                left,
            }) => {
                let (result, outcome) = match outcome.as_str() {
                    "done" => (Ok(true), "done"),
                    "cancelled" => (Ok(false), "cancelled"),
                    _ => (
                        Err(Error::new(windows_core::HRESULT(code), error)),
                        "failed",
                    ),
                };
                let (made_n, ms) = (made.len(), crate::share_log::millis(asked_at.elapsed()));
                tracing::info!(
                    verb,
                    pid,
                    outcome,
                    code,
                    made = made_n,
                    recycled,
                    left,
                    ms,
                    "files: the helper's answer"
                );
                shot.ran(outcome);
                return Wait::Done(FilesDone {
                    result,
                    recycled,
                    made,
                });
            }
            Came::Line(Line::Shown) => to_front(pid),
            Came::Line(Line::VerbFailed { error }) => {
                tracing::warn!(verb, pid, %error, "files: the helper did not take the request, nothing was done");
                return Wait::Lost("the helper did not take the request");
            }
            Came::Line(_) | Came::Quit => {}
            Came::Ended(code) => {
                tracing::warn!(
                    verb,
                    pid,
                    code,
                    "files: the helper ended without its answer: what it did is not known"
                );
                return Wait::Lost("the helper process ended without its answer");
            }
            Came::Late => {
                if has_window(pid).is_some() {
                    window_at = Some(Instant::now());
                    continue;
                }
                let why = match window_at {
                    None if asked_at.elapsed() >= SILENT_LIMIT => {
                        "no window and no answer for 30 s"
                    }
                    Some(at) if at.elapsed() >= CANCEL_LIMIT => {
                        "no answer for 10 s after its window went"
                    }
                    _ => continue,
                };
                shot.end(why);
                return Wait::Lost(why);
            }
        }
    }
}
