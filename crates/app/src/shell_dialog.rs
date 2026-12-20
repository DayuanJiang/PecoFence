//! Windows' file and folder dialogs for PecoFence, each shown by a single-shot process of the
//! shell helper (`--verb dialog`, `crate::shell_shot`): the icon overlay handlers and menu
//! extensions of other programs that a dialog's folder view loads are in that process, and one
//! that crashes or hangs there ends that dialog and nothing else.
//!
//! `pecofence_platform::filedialog` hands every dialog here ([`install`]). What the person
//! had with a dialog inside PecoFence is done by hand, because no window of the helper is
//! owned by a window of PecoFence:
//!
//! * The window that asked is switched off at the ask, before any process exists, and on
//!   again when the answer came or the process ended, however it ended. A click on it brings
//!   the dialog to the front (`filedialog::Behind`).
//! * The dialog stands where it stood: the helper's hidden owner is at the corner of the
//!   inside of the window that asked.
//! * When the dialog closes with the person in it, the window that asked has the keyboard again.
//! * While a dialog opens (asked for, not yet on screen) a second ask opens none.
//!
//! The wait is a message loop on the thread that asked: the fences work meanwhile, as they
//! did inside Windows' own loop. It ends when the dialog's process has not started
//! [`START_LIMIT`] after the ask, or when no dialog is on screen [`SHOWN_LIMIT`] after that
//! start; a dialog that stands waits for the person, and so does one that another program
//! shows in place of Windows' (the helper says `foreign`: feedback #379 and #343, where the
//! picker of the file manager rustyfiles was ended after five seconds with the person in it).

use crate::shell_host::Event;
use crate::shell_shot::{self, Came, SHOWN_LIMIT, START_LIMIT, Shot, Shots};
use pecofence_ipc::shell::{self, Dialog, Line};
use pecofence_platform::filedialog::{self, Behind};
use pecofence_platform::{HWND, POINT, window};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// A dialog was asked for and is not on screen yet.
static OPENING: AtomicBool = AtomicBool::new(false);

/// From here on every dialog of `filedialog` is shown by a process of the helper.
pub fn install(shots: Shots) {
    filedialog::set_remote(Box::new(move |dialog, owner| ask(&shots, dialog, owner)));
}

/// How a dialog in the helper ended.
enum End {
    /// The person's answer, and whether the dialog was in front when it closed.
    Answer(Option<PathBuf>, bool),
    /// The process ended, or was ended, without an answer: as cancelled, and it is not kept.
    Lost,
    /// No process could be created: nothing was shown, the dialog opens in this process.
    NoHelper,
}

/// Shows `dialog` for `owner` in a process of the helper and waits for the person. `None`:
/// no such process could be created, the caller shows the dialog itself.
fn ask(shots: &Shots, dialog: &Dialog, owner: Option<HWND>) -> Option<Option<PathBuf>> {
    if OPENING.swap(true, Ordering::SeqCst) {
        tracing::info!("file dialog asked for while another one opens: not opened");
        return Some(None);
    }
    // Windows places a dialog at the corner of its owner's inside (under a title bar).
    let corner = owner
        .map(|o| window::client_to_screen(o, POINT { x: 0, y: 0 }))
        .map(|p| (p.x, p.y));
    let request = Dialog {
        version: shell::VERSION,
        at: dialog.at.or(corner),
        ..dialog.clone()
    };
    let behind = owner.map(Behind::new);
    let (owned, placed) = (owner.is_some(), request.at.is_some());
    tracing::info!(owned, placed, "file dialog: asked of the helper");
    let shot = shots.start(shell::VERB_DIALOG, "dialog", &request, owner);
    let end = window::pumping(|| wait(shots, &shot, behind.as_ref()));
    OPENING.store(false, Ordering::SeqCst);
    filedialog::note_helper(shot.pid(), false);
    match end {
        End::Answer(answer, front) => {
            // The window that asked works again and has the keyboard the dialog had.
            let back = behind.map(|b| b.done(front));
            let (picked, reused) = (answer.is_some(), shot.reused());
            tracing::info!(
                picked,
                front,
                ?back,
                reused,
                "file dialog: answered by the helper"
            );
            // Its process has loaded what a dialog needs: the next one comes faster from it.
            shot.keep();
            Some(answer)
        }
        End::Lost => {
            drop(behind);
            Some(None)
        }
        End::NoHelper => {
            drop(behind);
            shell_shot::done_here("dialog");
            None
        }
    }
}

/// Waits for the dialog's end with this thread's messages handled.
fn wait(shots: &Shots, shot: &Shot, behind: Option<&Behind>) -> End {
    let asked = Instant::now();
    let mut started: Option<Instant> = None;
    let mut shown = false;
    // The helper's steps before the dialog shows, ms after it took the request.
    let (mut made_ms, mut prepared_ms) = (None, None);
    loop {
        // Until the dialog is on screen the wait has an end; then it waits for the person.
        // The time to "on screen" runs from the start of the dialog's process: Windows can
        // take seconds to make it (the helper's first run after an update, held by a virus
        // scanner: 3 to 10 s), and a dialog asked for then comes when the process is there.
        // Counted from the ask, a start held 6 s gave the notice at 5 s and the dialog at
        // 6.5 s, with nobody waiting for it.
        let limit = (!shown).then(|| match started {
            Some(at) => SHOWN_LIMIT.saturating_sub(at.elapsed()),
            None => START_LIMIT.saturating_sub(asked.elapsed()),
        });
        match shot.next(limit) {
            Came::NotStarted => return End::NoHelper,
            Came::Started => {
                started = Some(Instant::now());
                let start_ms = crate::share_log::millis(asked.elapsed());
                tracing::info!(
                    pid = shot.pid(),
                    start_ms,
                    "file dialog: its process is there, the time to the dialog runs from here"
                );
                filedialog::note_helper(shot.pid(), true);
                if let Some(behind) = behind {
                    behind.helper(shot.pid());
                }
            }
            Came::Line(Line::Shown) => {
                shown = true;
                OPENING.store(false, Ordering::SeqCst);
                let ms = crate::share_log::millis(asked.elapsed());
                let outcome = filedialog::bring_forward(shot.pid());
                tracing::info!(
                    pid = shot.pid(),
                    ms,
                    ?made_ms,
                    ?prepared_ms,
                    outcome,
                    "file dialog: on screen in the helper"
                );
            }
            Came::Line(Line::Stage { what, ms }) => match what.as_str() {
                "made" => made_ms = Some(ms),
                "prepared" => prepared_ms = Some(ms),
                // Another program shows the dialog in place of Windows' (the helper's line
                // `file dialog: made by` names its module): it is a window of that program,
                // which this wait cannot see, so from here the wait is the person's.
                "foreign" => {
                    shown = true;
                    OPENING.store(false, Ordering::SeqCst);
                    tracing::info!(
                        pid = shot.pid(),
                        "file dialog: another program's dialog stands in for Windows'; it is not looked for on screen"
                    );
                }
                _ => {}
            },
            Came::Line(Line::Picked { path, in_front }) => {
                shot.ran("picked");
                return End::Answer(Some(PathBuf::from(path)), in_front);
            }
            Came::Line(Line::Cancelled { in_front }) => {
                shot.ran("cancelled");
                return End::Answer(None, in_front);
            }
            Came::Line(Line::VerbFailed { error }) => {
                tracing::warn!(pid = shot.pid(), %error, "file dialog: the helper could not show it: as cancelled");
                return End::Lost;
            }
            Came::Line(_) => {}
            Came::Ended(code) => {
                tracing::warn!(
                    pid = shot.pid(),
                    code,
                    shown,
                    "file dialog: the helper's process ended before its answer: as cancelled"
                );
                // One notice: a dialog that goes without a word leaves the person guessing.
                // The front is not taken: the person may be in another program by now (a
                // fence that asked gets it back by the anchor's own rule for its dialogs).
                shots.0.tell(Event::DialogLost);
                return End::Lost;
            }
            Came::Late => {
                // Which step the helper did not get past: no dialog object (made_ms None),
                // its folder and options (prepared_ms None), or Windows' Show itself.
                tracing::info!(
                    pid = shot.pid(),
                    process_started = started.is_some(),
                    ?made_ms,
                    ?prepared_ms,
                    waited_ms = asked.elapsed().as_millis() as u64,
                    "file dialog: none on screen within the limit; how far the helper came (made: Windows' dialog object; prepared: Show is called next)"
                );
                shot.end(if started.is_some() {
                    "no dialog on screen within the limit"
                } else {
                    "its process did not start within the limit"
                });
                shots.0.tell(Event::DialogLost);
                return End::Lost;
            }
            Came::Quit => {
                shot.end("PecoFence quits");
                return End::Lost;
            }
        }
    }
}
