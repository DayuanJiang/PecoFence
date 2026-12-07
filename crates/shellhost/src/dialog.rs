//! `--verb dialog`: one of Windows' file or folder dialogs, shown here for PecoFence.
//!
//! The dialog holds a folder view of Explorer's kind, and that view loads other programs'
//! icon overlay handlers and, at a right-click in it, their menu extensions: into this
//! process. One that crashes or hangs takes this process and its dialog with it; PecoFence
//! takes that as the dialog cancelled. The request is `shell::Dialog`, the lines back are
//! `shown` when the dialog is on screen and `picked` or `cancelled` at its end.

use crate::Out;
use pecofence_ipc::shell::{self, Dialog, Line};
use pecofence_platform::shell_helper::HiddenOwner;
use pecofence_platform::shell_menu::LoadWatch;
use pecofence_platform::{filedialog, hangwatch, process};
use std::time::{Duration, Instant};

pub fn run(line: &str, out: &Out) -> ! {
    let request: Dialog = match shell::single_request(line) {
        Ok(request) => request,
        Err(error) => crate::refuse(shell::VERB_DIALOG, &error, out),
    };
    crate::ready(out);
    hangwatch::running(Some("FileDialog"));
    let (watch, started) = (LoadWatch::new("FileDialog"), Instant::now());
    // The dialog's owner is a hidden window of this process at the corner of the window the
    // dialog is for: Windows places the dialog by its owner. It takes the foreground, which
    // PecoFence allowed this process, so the dialog comes up in front. No window of PecoFence
    // owns anything here: a hang in this process must not hold PecoFence's input.
    let owner = request.at.map(|(x, y)| {
        let owner = HiddenOwner::new();
        let took_front = owner.to_front_at(x, y);
        (owner, took_front)
    });
    let took_front = owner.as_ref().map(|(_, took)| *took);
    let shown = out.clone();
    std::thread::spawn(move || {
        while !filedialog::on_screen() {
            std::thread::sleep(Duration::from_millis(10));
        }
        let ms = started.elapsed().as_millis() as u64;
        tracing::info!(ms, ?took_front, "dialog: on screen");
        shown.send(&Line::Shown);
    });
    let picked = filedialog::show(&request, owner.as_ref().map(|(o, _)| o.hwnd()));
    // The dialog is closed. With the hidden owner in front, the person was in the dialog to
    // the end: the window that asked takes the keyboard back, which this process allows.
    let in_front = owner.as_ref().is_some_and(|(o, _)| o.in_front());
    process::allow_foreground_handoff();
    let by = "FileDialog";
    for file in watch.names() {
        tracing::info!(module = %file, by, "in" = "helper", "shell extension loaded");
    }
    let (ms, error) = (
        started.elapsed().as_millis() as u64,
        picked.as_ref().err().map(|e| e.to_string()),
    );
    let answer = match picked {
        Ok(Some(path)) => Line::Picked {
            path: path.to_string_lossy().into_owned(),
            in_front,
        },
        Ok(None) => Line::Cancelled { in_front },
        Err(e) => Line::VerbFailed {
            error: e.to_string(),
        },
    };
    let picked = matches!(answer, Line::Picked { .. });
    let verb = shell::VERB_DIALOG;
    tracing::info!(verb, picked, in_front, ms, ?error, "single-shot ends");
    out.send(&answer);
    process::end_now(shell::EXIT_OK as u32)
}
