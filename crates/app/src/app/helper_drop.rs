//! A drop or a paste of data that is no plain list of files, played on a drop target that
//! lives in a process of the shell helper (`pecofence-shell.exe --verb drop`). A folder's own
//! drop target loads the drag-and-drop handlers of other programs into its process: one that
//! crashes or hangs there takes that process, and PecoFence stays.
//! `pecofence_platform::dragdrop::shell_folder_drop` asks [`target`] for the target and calls
//! it through COM on the UI thread; the rules of the wait are those of `crate::shell_shot`.

use crate::shell_shot::{self, Came, SHOWN_LIMIT, START_LIMIT, Shot, Shots};
use pecofence_ipc::shell::{self, DropRequest, Line, Request};
use pecofence_platform::dragdrop::{self, DropSession, IDropTarget};
use pecofence_platform::shell::E_HELPER_LOST;
use pecofence_platform::{Error, HWND, com, desktop, process, window};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// After `DragEnter`: no window of the helper on screen for this long.
const SILENT_LIMIT: Duration = Duration::from_secs(30);
/// After the last window of the helper went.
const CANCEL_LIMIT: Duration = Duration::from_secs(10);
/// How often the watch looks.
const LOOK: Duration = Duration::from_millis(250);

static SHOTS: OnceLock<Shots> = OnceLock::new();
/// Posts the message after which the UI thread asks [`take_lost`].
static WAKE: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
/// A drop's helper process ended without the drop being over: the notice is due.
static LOST: AtomicBool = AtomicBool::new(false);

/// At PecoFence's start: from here on the drop target of a drop through the shell lives in
/// the helper.
pub fn install(shots: Shots, wake: impl Fn() + Send + Sync + 'static) {
    let _ = SHOTS.set(shots);
    let _ = WAKE.set(Box::new(wake));
    dragdrop::set_drop_outside(Box::new(target));
}

/// Whether a drop ended with its helper process gone since the last call: the UI thread
/// shows the notice and reads the folders again.
pub fn take_lost() -> bool {
    LOST.swap(false, Ordering::Relaxed)
}

fn lost(why: &str) -> Error {
    LOST.store(true, Ordering::Relaxed);
    if let Some(wake) = WAKE.get() {
        wake();
    }
    Error::new(E_HELPER_LOST, why)
}

/// What keeps the helper's drop target for one drop: its process, the message loop inside
/// the calls, and the watch that ends the process past a limit.
struct RemoteDrop {
    shot: Option<Shot>,
    pid: u32,
    asked: Instant,
    /// When the target had taken `DragEnter` (`None`: not yet), for the watch.
    entered: Arc<Mutex<Option<Instant>>>,
    /// The calls are over: the watch ends.
    over: Arc<AtomicBool>,
    /// A call into the helper failed on the way (the helper ended, or was ended): what the
    /// drop did is not known.
    broken: AtomicBool,
    _pump: Option<com::CallsPump>,
}

impl DropSession for RemoteDrop {
    fn entered(&self) {
        let (pid, ms) = (self.pid, crate::share_log::millis(self.asked.elapsed()));
        tracing::info!(
            pid,
            ms,
            "drop: the folder's drop target in the helper has the data"
        );
        *self.entered.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    }

    fn over(&self, error: Option<&Error>) {
        // An error of the call itself (COM's own: the other side is gone or faulted), not one
        // the folder's drop target answered with.
        let code = error.map_or(0, |e| e.code().0 as u32);
        let of_the_call = code >> 16 == 0x8001 || (0x8007_06A4..=0x8007_0778).contains(&code);
        // RPC_E_CALL_CANCELED at a quit: the loop inside the call gave it up
        // (`com::CallsPump`), and the helper ends with PecoFence.
        if code == 0x8001_0002 && window::quit_posted() {
            let pid = self.pid;
            tracing::info!(
                pid,
                "drop: the call into the helper was given up, PecoFence quits: the helper is ended, without a notice"
            );
        } else if of_the_call {
            let pid = self.pid;
            tracing::warn!(
                pid,
                code,
                "drop: a call into the helper did not come back: what the drop did is not known"
            );
            self.broken.store(true, Ordering::Relaxed);
        }
    }
}

impl Drop for RemoteDrop {
    /// The drop is over, however it went: the helper is told that the target is let go of,
    /// and ends by itself when nothing the drop started is left (Windows may still be writing
    /// a large item). A thread keeps its input open until then.
    fn drop(&mut self) {
        self.over.store(true, Ordering::Relaxed);
        let Some(mut shot) = self.shot.take() else {
            return;
        };
        if window::quit_posted() {
            shot.end("PecoFence quits");
            return;
        }
        // Gone already, or a call did not come back: a handler of another program ended the
        // helper, or the watch did. What the drop did is not known then: one notice.
        let told = shot.ask(&Request::Retire);
        let broken = self.broken.load(Ordering::Relaxed);
        tracing::info!(
            pid = self.pid,
            told,
            broken,
            "drop: the target is let go of"
        );
        if broken || !told {
            shot.end("a call into it did not come back");
            let _ = lost("the helper ended before the drop was over");
            return;
        }
        shot.ran("dropped");
        let wait = move || {
            while !matches!(
                shot.next(None),
                Came::Ended(_) | Came::NotStarted | Came::Quit
            ) {}
        };
        let _ = std::thread::Builder::new()
            .name("pecofence-shell-drop".into())
            .stack_size(128 * 1024)
            .spawn(wait);
    }
}

/// The calls of a drop are made by the UI thread, which is inside them: this thread ends the
/// helper when the target has not taken `DragEnter` 5 s after its process started, or when, after
/// that, no window of the helper is on screen for 30 s (10 s once one was). A window on
/// screen waits for the person.
fn watch(pid: u32, asked: Instant, over: Arc<AtomicBool>, entered: Arc<Mutex<Option<Instant>>>) {
    let on_screen = move |w: &HWND| desktop::window_pid(*w) == pid && desktop::is_visible(*w);
    let mut window_at: Option<Instant> = None;
    while !over.load(Ordering::Relaxed) {
        std::thread::sleep(LOOK);
        if desktop::top_level_windows().iter().any(&on_screen) {
            window_at = Some(Instant::now());
            continue;
        }
        let entered = *entered.lock().unwrap_or_else(|e| e.into_inner());
        let why = match (entered, window_at) {
            (None, _) if asked.elapsed() >= SHOWN_LIMIT => {
                "the drop target did not take the data within 5 s"
            }
            (Some(_), Some(at)) if at.elapsed() >= CANCEL_LIMIT => {
                "no answer for 10 s after its window went"
            }
            (Some(at), None) if at.elapsed() >= SILENT_LIMIT => "no window and no answer for 30 s",
            _ => continue,
        };
        if over.load(Ordering::Relaxed) {
            return;
        }
        let ended = process::end_other(pid, 1, 0).ended;
        let ms = crate::share_log::millis(asked.elapsed());
        tracing::warn!(
            pid,
            ms,
            why,
            ended,
            "drop: the helper process is ended: what it did is not known"
        );
        return;
    }
}

/// `dragdrop::set_drop_outside`: the drop target of `folder` in a process of its own, for a
/// drop or a paste that the UI thread then plays on it. `None`: the process could not be
/// created, the drop is played in `pecofence.exe`. `Err`: the helper gave no target.
fn target(
    folder: &Path,
) -> Option<pecofence_platform::Result<(IDropTarget, Box<dyn DropSession>)>> {
    let shots = SHOTS.get()?;
    let request = DropRequest {
        version: shell::VERSION,
        folder: folder.to_string_lossy().into_owned(),
    };
    let asked = Instant::now();
    // The 5 s to the drop target run from the start of its process, as a dialog's do
    // (`crate::shell_dialog`): Windows can take seconds to make the process (the helper's
    // first run after an update, held by a virus scanner). Counted from the ask, a start held
    // 6 s gave "nothing was dropped" and the notice at 5 s; the program the data comes from
    // waits in its drop either way.
    let mut started: Option<Instant> = None;
    let shot = shots.start(shell::VERB_DROP, "drop", &request, None);
    let packet = loop {
        let limit = match started {
            Some(at) => SHOWN_LIMIT.saturating_sub(at.elapsed()),
            None => START_LIMIT.saturating_sub(asked.elapsed()),
        };
        match shot.next(Some(limit)) {
            Came::NotStarted => {
                shell_shot::done_here("drop");
                return None;
            }
            Came::Line(Line::Target { packet }) => break shell::text_to_bytes(&packet),
            Came::Line(Line::VerbFailed { error }) => {
                let pid = shot.pid();
                tracing::warn!(pid, %error, "drop: the helper has no drop target, nothing was done");
                return Some(Err(lost("the helper gave no drop target")));
            }
            Came::Started => {
                started = Some(Instant::now());
                let (pid, start_ms) = (shot.pid(), crate::share_log::millis(asked.elapsed()));
                tracing::info!(
                    pid,
                    start_ms,
                    "drop: its process is there, the time to the drop target runs from here"
                );
            }
            Came::Line(_) => {}
            Came::Ended(_) | Came::Quit => {
                return Some(Err(lost("the helper process ended without its answer")));
            }
            Came::Late if started.is_some() => {
                shot.end("no drop target within 5 s");
                return Some(Err(lost("the helper gave no drop target within 5 s")));
            }
            Came::Late => {
                shot.end("its process did not start within the limit");
                return Some(Err(lost("the helper's process did not start within 30 s")));
            }
        }
    };
    let pid = shot.pid();
    let target = match dragdrop::unmarshal_drop_target(&packet.unwrap_or_default()) {
        Ok(target) => target,
        Err(error) => {
            tracing::warn!(pid, %error, "drop: the helper's drop target did not come over");
            shot.end("its drop target did not come over");
            let _ = lost("the helper's drop target did not come over");
            return Some(Err(error));
        }
    };
    let pump = com::CallsPump::start();
    if let Err(error) = &pump {
        tracing::warn!(%error, "drop: no message loop inside the calls to the helper");
    }
    let ms = crate::share_log::millis(asked.elapsed());
    tracing::info!(pid, ms, "drop: the helper's drop target is here");
    let (entered, over) = (Arc::new(Mutex::new(None)), Arc::new(AtomicBool::new(false)));
    let (at, done) = (entered.clone(), over.clone());
    let _ = std::thread::Builder::new()
        .name("pecofence-shell-drop-watch".into())
        .stack_size(128 * 1024)
        .spawn(move || watch(pid, started.unwrap_or(asked), done, at));
    let session = RemoteDrop {
        shot: Some(shot),
        pid,
        asked,
        entered,
        over,
        broken: AtomicBool::new(false),
        _pump: pump.ok(),
    };
    Some(Ok((target, Box::new(session))))
}
