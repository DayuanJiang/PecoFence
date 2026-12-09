//! `pecofence-shell --verb drop`: the own drop target of a folder, for a drop or a paste of
//! data that is no plain list of files (a file inside a zip, a picture from a browser, a mail,
//! a program of the Start menu). That target loads the drag-and-drop handlers of other
//! programs into the process it lives in: here, where one that crashes or hangs takes this
//! process and PecoFence stays. PecoFence gets the target as a marshalled interface and calls
//! it through COM. The lines are in `pecofence_ipc::shell`.

use super::{Out, Work};
use pecofence_ipc::shell::{self, DropRequest, Line, Request};
use pecofence_platform::shell_menu::LoadWatch;
use pecofence_platform::{com, dragdrop, hangwatch, process, shell_helper};
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// PecoFence wrote `retire`: it has let go of the target.
static RETIRED: AtomicBool = AtomicBool::new(false);

pub fn run(line: &str, input: BufReader<std::fs::File>, out: &Out) -> ! {
    let request = match shell::single_request::<DropRequest>(line) {
        Ok(request) => request,
        Err(error) => super::refuse(shell::VERB_DROP, &error, out),
    };
    super::ready(out);
    // The input says when PecoFence has let go of the target, and its end ends this process.
    std::thread::spawn(move || {
        for line in input.lines() {
            let Ok(line) = line else { break };
            if shell::from_line::<Request>(&line) == Ok(Request::Retire) {
                RETIRED.store(true, Ordering::Relaxed);
            }
        }
        process::end_now(shell::EXIT_OK as u32)
    });
    shell_helper::set_process_reference();
    // A handler that crashes inside one of PecoFence's calls ends this process, as one that
    // crashes in a menu does: COM would catch the fault and go on.
    let crashes_left = com::leave_crashes_in_calls();
    hangwatch::running(Some("ShellDrop"));
    let (watch, started) = (LoadWatch::new("ShellDrop"), Instant::now());
    let target = dragdrop::folder_drop_target(Path::new(&request.folder));
    let packet = (target.as_ref().map_err(Clone::clone)).and_then(dragdrop::marshal_drop_target);
    let packet = match packet {
        Ok(packet) => packet,
        Err(error) => {
            tracing::warn!(%error, "drop: single-shot ends: no drop target for the folder");
            out.send(&Line::VerbFailed {
                error: error.to_string(),
            });
            process::end_now(shell::EXIT_FAILED as u32)
        }
    };
    let (ms, bytes) = (super::millis(started), packet.len());
    tracing::info!(
        ms,
        bytes,
        crashes_left,
        "drop: the folder's drop target is handed to PecoFence"
    );
    out.send(&Line::Target {
        packet: shell::bytes_to_text(&packet),
    });
    // PecoFence's calls come in through this thread's message loop. Windows may still be
    // writing a large item when the drop has returned and PecoFence has let go: it holds the
    // process reference, or a window, meanwhile.
    let (work, queue) = com::sta_channel();
    super::set_pace(&super::start_ticker(Arc::new(work)), 100);
    let mut quiet_since = Instant::now();
    while quiet_since.elapsed() < super::VERB_ENDS_AFTER {
        let Work::Tick = queue.recv() else { continue };
        super::TICK_QUEUED.store(false, Ordering::Release);
        if !RETIRED.load(Ordering::Relaxed) || super::still_working() {
            quiet_since = Instant::now();
        }
    }
    drop(target);
    super::log_loaded(watch, "ShellDrop");
    tracing::info!(
        ms = super::millis(started),
        "drop: single-shot ends: PecoFence let go and nothing is left"
    );
    process::end_now(shell::EXIT_OK as u32)
}
