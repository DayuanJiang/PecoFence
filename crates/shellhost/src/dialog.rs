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
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// One request: the dialog and its lines. The process is kept afterwards for the next request
/// (`kept_mode`): a process's first dialog takes a third of a second longer than its second.
pub fn one(line: &str, owner: &HiddenOwner, out: &Out) {
    let request: Dialog = match shell::single_request(line) {
        Ok(request) => request,
        Err(error) => crate::refuse(shell::VERB_DIALOG, &error, out),
    };
    crate::ready(out);
    hangwatch::running(Some("FileDialog"));
    let (watch, started) = (LoadWatch::new("FileDialog"), Instant::now());
    // The dialog's owner is the hidden window of this process, at the corner of the window
    // the dialog is for: Windows places the dialog by its owner. It takes the foreground,
    // which PecoFence allowed this process, so the dialog comes up in front. No window of
    // PecoFence owns anything here: a hang in this process must not hold PecoFence's input.
    let took_front = request.at.map(|(x, y)| owner.to_front_at(x, y));
    // `shown` when the dialog is on screen; the look ends with the dialog.
    let (closed, shown) = (Arc::new(AtomicBool::new(false)), out.clone());
    let over = closed.clone();
    std::thread::spawn(move || {
        while !filedialog::on_screen() {
            if over.load(Ordering::Relaxed) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let ms = started.elapsed().as_millis() as u64;
        tracing::info!(ms, ?took_front, "dialog: on screen");
        shown.send(&Line::Shown);
    });
    let picked = filedialog::show(&request, took_front.map(|_| owner.hwnd()), &|what| {
        out.send(&Line::Stage {
            what: what.into(),
            ms: started.elapsed().as_millis() as u64,
        })
    });
    closed.store(true, Ordering::Relaxed);
    // The dialog is closed. With the hidden owner in front, the person was in the dialog to
    // the end: the window that asked takes the keyboard back, which this process allows.
    let in_front = took_front.is_some() && owner.in_front();
    process::allow_foreground_handoff();
    crate::log_loaded(watch, "FileDialog");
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
    tracing::info!(verb, picked, in_front, ms, ?error, "dialog: answered");
    hangwatch::running(None);
    out.send(&answer);
}
