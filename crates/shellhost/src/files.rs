//! `pecofence-shell --verb files`: one copy, move, delete, recycle or rename of a folder with
//! Windows' own file operation, for PecoFence. Windows asks the copy hooks of other programs
//! about a folder inside the process that runs the operation: here, where one that crashes or
//! hangs takes this process and PecoFence stays. The lines are in `pecofence_ipc::shell`.

use super::{Out, Work};
use pecofence_ipc::shell::{self, FilesRequest, Line};
use pecofence_platform::shell as winshell;
use pecofence_platform::shell_helper::{self, HiddenOwner};
use pecofence_platform::shell_menu::LoadWatch;
use pecofence_platform::{HWND, com, hangwatch, process, progress_front};
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant, UNIX_EPOCH};

/// The window that had the foreground when PecoFence asked ([`FilesRequest::front`]).
static FRONT: AtomicIsize = AtomicIsize::new(0);

fn front_before() -> HWND {
    HWND(FRONT.load(Ordering::Relaxed) as *mut core::ffi::c_void)
}

/// Its own thread, which pumps messages while the main thread is inside the operation: the
/// hidden progress window gives the foreground back to the window that had it (once, and
/// only while it has it: `progress_front`), and `shown` is written when a window of this
/// process is on screen.
fn watch_windows(out: Out) {
    std::thread::spawn(move || {
        let _hook = progress_front::watch(|_| {}, front_before);
        let (work, queue) = com::sta_channel();
        super::set_pace(&super::start_ticker(Arc::new(work)), 50);
        let mut seen = Vec::new();
        loop {
            let Work::Tick = queue.recv() else { continue };
            super::TICK_QUEUED.store(false, Ordering::Release);
            // One `shown` for each window that is new on screen: PecoFence brings it to the
            // front when the foreground is its own.
            let now = super::windows_on_screen();
            if now.iter().any(|w| !seen.contains(w)) {
                tracing::info!(
                    windows = now.len(),
                    "files: a window of Windows is new on screen"
                );
                out.send(&Line::Shown);
            }
            seen = now;
        }
    });
}

/// This process ends itself when no request came for this long: it is kept after an
/// operation because the next one finds the copy hooks loaded (a Delete on a folder takes a
/// third of the time), and five minutes later nobody is in the middle of anything.
const KEPT_FOR: Duration = Duration::from_secs(300);

pub fn run(first: &str, input: BufReader<std::fs::File>, out: &Out) -> ! {
    // The next request lines come through this thread's message loop; the end of the input
    // (PecoFence is gone) ends the process, also in the middle of an operation.
    let (lines, queue) = com::sta_channel::<String>();
    std::thread::spawn(move || {
        for line in input.lines() {
            let Ok(line) = line else { break };
            lines.send(line);
        }
        process::end_now(shell::EXIT_OK as u32)
    });
    shell_helper::set_process_reference();
    let owner = HiddenOwner::new();
    watch_windows(out.clone());
    let mut line = Some(first.to_string());
    while let Some(text) = line {
        one(&text, &owner, out);
        line = queue.recv_within(Some(KEPT_FOR)).ok();
    }
    tracing::info!("files: no request for five minutes: this process ends");
    process::end_now(shell::EXIT_OK as u32)
}

/// One request: the operation and its lines.
fn one(line: &str, owner: &HiddenOwner, out: &Out) {
    let request = match shell::single_request::<FilesRequest>(line) {
        Ok(request) => request,
        Err(error) => super::refuse(shell::VERB_FILES, &error, out),
    };
    super::ready(out);
    hangwatch::running(Some("FileOp"));
    let (watch, started) = (LoadWatch::new("FileOp"), Instant::now());
    owner.place_at(request.x, request.y);
    FRONT.store(request.front as isize, Ordering::Relaxed);
    let (verb, sources) = (request.verb.as_str(), request.sources.len());
    tracing::info!(
        verb,
        sources,
        record_undo = request.record_undo,
        flag = request.flag,
        "files: begun"
    );
    let done = winshell::run_files(&request, owner.hwnd());
    for (path, born) in &done.made {
        let born = born.and_then(|t| t.duration_since(UNIX_EPOCH).ok());
        out.send(&Line::Item {
            path: path.to_string_lossy().into_owned(),
            born: born.map_or(0, |d| d.as_nanos() as u64),
        });
    }
    let left = request
        .sources
        .iter()
        .filter(|s| Path::new(s).exists())
        .count() as u32;
    let (outcome, code, error) = match &done.result {
        Ok(true) => ("done", 0, String::new()),
        Ok(false) => ("cancelled", 0, String::new()),
        Err(e) => ("failed", e.code().0, e.message()),
    };
    super::log_loaded(watch, "FileOp");
    let (made, recycled, ms) = (done.made.len(), done.recycled, super::millis(started));
    tracing::info!(verb, outcome, code, made, recycled, left, ms, "files: done");
    hangwatch::running(None);
    out.send(&Line::Finished {
        outcome: outcome.into(),
        code,
        error,
        recycled,
        left,
    });
}
