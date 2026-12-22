//! One single-shot process of the shell helper for a request that is more than a selection:
//! a file or folder dialog of Windows, a file operation on a folder, a paste or drop of shell
//! items. Windows loads other programs' code for each of these (icon overlay handlers, copy
//! hooks, drag-and-drop handlers) into the process that asks: that process is the helper's.
//! The lines are in `pecofence_ipc::shell`.
//!
//! What every user of [`Shot`] keeps to:
//!
//! * The thing is done in `pecofence.exe` only after [`Came::NotStarted`]: the process could
//!   not be created and nothing was sent ([`done_here`] writes the line the tests look for).
//!   Once [`Came::Started`] came it is never done here and never asked again, whatever follows.
//! * Every wait has an end: for a dialog and for a drop target [`START_LIMIT`] from the ask
//!   to the process's start and [`SHOWN_LIMIT`] from there to [`Line::Shown`] or to the
//!   target; for a file operation and a drop 30 s in which the process shows no window and
//!   does nothing with files, 10 s once it has shown one ([`Quiet`]). Past a limit the caller
//!   ends the process ([`Shot::end`]). A window that stands waits for the person.
//! * A process that Windows is still making when its ask is given up gets no request: it is
//!   ended the moment it is there. Nothing of it comes on screen after the notice.
//! * The process is started, written to and read on a thread of its own. [`Shot::next`]
//!   handles the calling thread's messages while it waits: on the UI thread the fences work
//!   meanwhile, as inside a dialog of Windows.
//! * The process ends with its [`Shot`] (its standard input closes) and with PecoFence.
//! * One process is kept: a `dialog` or `files` process that has answered is handed back
//!   ([`Shot::keep`]) and takes the next request of either verb ([`Shots::start`] asks it
//!   first). A process's first dialog or folder operation loads what the second finds loaded
//!   (Windows' dialog code, the copy hooks of other programs): kept, a dialog comes as fast
//!   as a second one did inside PecoFence. A process that is busy is not waited for: the
//!   request starts a new one. The kept one stays until PecoFence quits (a person deletes a
//!   folder or opens a dialog now and then, mostly more than a few minutes apart); one that
//!   has ended is replaced by a new process at the next request.

use crate::shell_host::{self, Shared};
use pecofence_ipc::shell::{self, Line};
use pecofence_platform::com::{self, NoItem, StaReceiver};
use pecofence_platform::{HWND, desktop, process, window};
use std::io::{BufRead, BufReader, Write};
use std::process::ChildStdin;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// From the process's start to the helper's word that its window is on screen (a dialog) or
/// to its drop target.
pub const SHOWN_LIMIT: Duration = shell_host::BUILD_LIMIT;
/// From the ask to the process's start, for a caller whose [`SHOWN_LIMIT`] runs from that
/// start. Windows makes the process, and that can be held: a virus scanner checks a program
/// file at its first run, and after every update the helper is a new file (Microsoft
/// Defender's cloud check takes up to ten seconds); a busy disk adds to it. Past this limit
/// the ask is given up.
pub const START_LIMIT: Duration = Duration::from_secs(30);
/// How long an operation's process may do nothing before it has shown a window ([`Quiet`]).
const SILENT_LIMIT: Duration = Duration::from_secs(30);
/// The same once a window of it was on screen: the person answered it, or stopped it there.
const CANCEL_LIMIT: Duration = Duration::from_secs(10);
/// How long [`Shot::end`] waits for the process to be gone, to say in the log whether it is:
/// one that ends as it should is gone within a few milliseconds.
const GONE_WAIT_MS: u32 = 100;

/// The verbs whose process serves one request after the other.
const KEPT_VERBS: [&str; 2] = [shell::VERB_DIALOG, shell::VERB_FILES];
/// The process that has answered a request and waits for the next, and when it was asked last.
static KEPT: Mutex<Option<(Shot, Instant)>> = Mutex::new(None);

/// Watches the process of an operation for the time in which it does nothing: no window of it
/// is on screen, and Windows' count of its file operations stands still. A module of another
/// program that hangs in it looks so. A bin of a hundred thousand files is emptied for longer
/// than [`CANCEL_LIMIT`] after the question, without a window: ended for that alone, the files
/// stayed (GitHub #355).
pub struct Quiet {
    since: Instant,
    operations: Option<u64>,
    /// A window of the process was on screen at some time.
    shown: bool,
    /// One was on screen at the last look.
    pub window: bool,
}

impl Quiet {
    pub fn new() -> Self {
        Self {
            since: Instant::now(),
            operations: None,
            shown: false,
            window: false,
        }
    }

    /// A look at process `pid`: the reason to end it, once it has done nothing for its limit.
    pub fn look(&mut self, pid: u32) -> Option<&'static str> {
        let on_screen = |w: &HWND| desktop::window_pid(*w) == pid && desktop::is_visible(*w);
        self.window = desktop::top_level_windows().iter().any(on_screen);
        self.shown |= self.window;
        let operations = process::io_operations(pid);
        if self.window || operations != self.operations {
            self.operations = operations;
            self.since = Instant::now();
        }
        let (limit, why) = match self.shown {
            true => (
                CANCEL_LIMIT,
                "no window, no work with files and no answer for 10 s",
            ),
            false => (
                SILENT_LIMIT,
                "no window, no work with files and no answer for 30 s",
            ),
        };
        (self.since.elapsed() >= limit).then_some(why)
    }
}

/// What [`Shot::next`] came back with.
#[derive(Debug, PartialEq)]
pub enum Came {
    /// The process could not be created. Nothing was sent: the caller does the thing itself.
    NotStarted,
    /// The process runs and its request line is written.
    Started,
    /// A line of the verb ([`Line::Log`] and [`Line::Ready`] are handled here).
    Line(Line),
    /// The process ended, with its exit code.
    Ended(Option<i32>),
    /// The limit of this wait passed.
    Late,
    /// The calling thread was told to quit while it waited.
    Quit,
}

/// The single-shot processes of this PecoFence; a clone for every thread that starts them.
#[derive(Clone)]
pub struct Shots(pub(crate) Arc<Shared>);

/// One single-shot process. Dropped, the process ends.
pub struct Shot {
    /// The operation's name in the log lines: `dialog`, `files`, `drop`.
    what: &'static str,
    asked: Instant,
    pid: Arc<AtomicU32>,
    came: StaReceiver<Came>,
    /// The other end of `came`: a kept process that is asked again says [`Came::Started`] here.
    send: Arc<com::StaSender<Came>>,
    /// The process served a request before this one.
    reused: bool,
    /// The process's standard input, kept open while it may run: closed, the process ends itself.
    input: Arc<Mutex<Option<ChildStdin>>>,
    /// The ask is over ([`Shot::end`], or the shot is dropped): a process that Windows is
    /// still making then is ended as soon as it is there, without its request.
    given_up: Arc<AtomicBool>,
}

impl Shots {
    /// The kept process, asked for `request`: `None` when there is none, it waited too long
    /// or it is gone (dropped here, it ends).
    fn kept<T: serde::Serialize>(
        &self,
        verb: &'static str,
        what: &'static str,
        request: &T,
        fence: isize,
    ) -> Option<Shot> {
        if !KEPT_VERBS.contains(&verb) {
            return None;
        }
        let (mut shot, at) = KEPT.lock().unwrap_or_else(|e| e.into_inner()).take()?;
        let (pid, idle_s) = (shot.pid(), at.elapsed().as_secs());
        // What it said after its last answer (a late `shown`) is not this request's; that
        // it has ended is: a new process takes the request.
        let mut gone = false;
        while let Ok(came) = shot.came.recv_within(Some(Duration::ZERO)) {
            gone |= matches!(came, Came::Ended(_));
        }
        // Its window (a dialog, a question of Windows) may come to the front.
        window::allow_foreground(pid);
        let taken = !gone && shot.ask(&shell::again(verb, request));
        tracing::info!(
            what,
            pid,
            idle_s,
            gone,
            taken,
            "single-shot: the kept process is asked"
        );
        if !taken {
            return None;
        }
        if let Some(at) = self.0.lock().verbs.iter_mut().find(|(p, _)| *p == pid) {
            at.1 = fence;
        }
        (shot.what, shot.reused) = (what, true);
        shot.send.send(Came::Started);
        Some(shot)
    }

    /// Has a process of the helper do `request`: the kept one when there is one, else
    /// `pecofence-shell.exe --verb <verb>` is started and `request` written as its first line,
    /// on a thread of its own. Returns at once. `fence`: the fence window the keyboard returns
    /// to when the window of that process is closed.
    pub fn start<T: serde::Serialize>(
        &self,
        verb: &'static str,
        what: &'static str,
        request: &T,
        fence: Option<HWND>,
    ) -> Shot {
        let fence = fence.map_or(0, |f| f.0 as isize);
        if let Some(shot) = self.kept(verb, what, request, fence) {
            return shot;
        }
        let (send, came) = com::sta_channel();
        let send = Arc::new(send);
        let shot = Shot {
            what,
            asked: Instant::now(),
            pid: Arc::default(),
            came,
            send: send.clone(),
            reused: false,
            input: Arc::default(),
            given_up: Arc::default(),
        };
        let (shared, line) = (self.0.clone(), shell::to_line(request));
        let (pid_out, input_out, asked) = (shot.pid.clone(), shot.input.clone(), shot.asked);
        let given_up = shot.given_up.clone();
        let failed = send.clone();
        let spawned = std::thread::Builder::new()
            .name("pecofence-shell-shot".into())
            .spawn(move || {
                let mut child = match shell_host::helper_command(&[shell::ARG_VERB, verb]) {
                    Ok(child) => child,
                    Err(e) => {
                        tracing::warn!(error = %e, what, "single-shot process could not be started");
                        return send.send(Came::NotStarted);
                    }
                };
                let pid = child.id();
                pid_out.store(pid, Ordering::SeqCst);
                // The ask was given up while Windows was still making the process (the id is
                // stored before this look, and `Shot::end` sets the word before it reads the
                // id: one of the two ends the process). It gets no request: a dialog or an
                // operation that came after the notice would have nobody waiting for it.
                if given_up.load(Ordering::SeqCst) {
                    let ended = child.kill().is_ok();
                    let _ = child.wait();
                    let ms = crate::share_log::millis(asked.elapsed());
                    tracing::warn!(
                        what,
                        pid,
                        ended,
                        ms,
                        "single-shot process came after its ask was given up: ended, nothing was sent"
                    );
                    return send.send(Came::Ended(None));
                }
                shared.lock().verbs.push((pid, fence));
                // Its window (a dialog, a question of Windows) may come to the front.
                window::allow_foreground(pid);
                let mut input = child.stdin.take();
                let written = input
                    .as_mut()
                    .is_some_and(|i| i.write_all(line.as_bytes()).is_ok());
                *input_out.lock().unwrap_or_else(|e| e.into_inner()) = input;
                let ms = crate::share_log::millis(asked.elapsed());
                tracing::info!(what, pid, written, ms, "single-shot process started");
                send.send(Came::Started);
                let output = child.stdout.take();
                for raw in output
                    .into_iter()
                    .flat_map(|o| BufReader::new(o).split(b'\n'))
                {
                    let Ok(raw) = raw else { break };
                    match shell_host::parse(&String::from_utf8_lossy(&raw)) {
                        Ok(Line::Log { level, text }) => shell_host::log_helper(pid, &level, &text),
                        Ok(Line::Ready { version, .. }) => {
                            tracing::debug!(what, pid, version, "single-shot process took its request")
                        }
                        Ok(line) => send.send(Came::Line(line)),
                        Err(error) => {
                            tracing::info!(what, pid, %error, "single-shot process: a line that is no line skipped")
                        }
                    }
                }
                let code = child.wait().ok().and_then(|s| s.code());
                input_out.lock().unwrap_or_else(|e| e.into_inner()).take();
                shared.lock().verbs.retain(|(p, _)| *p != pid);
                let outcome = match code {
                    Some(shell::EXIT_OK) => "ended",
                    Some(shell::EXIT_FAILED) => "failed",
                    Some(shell::EXIT_VERSION) => "refused the request: another version",
                    Some(_) => "crashed or was ended",
                    None => "ended without a code",
                };
                let ms = crate::share_log::millis(asked.elapsed());
                tracing::info!(what, pid, code, ms, outcome, "single-shot process ended");
                send.send(Came::Ended(code));
            });
        if let Err(e) = spawned {
            tracing::warn!(error = %e, what, "single-shot process: no thread for it");
            failed.send(Came::NotStarted);
        }
        shot
    }
}

impl Shot {
    /// The process's id; 0 before [`Came::Started`].
    pub fn pid(&self) -> u32 {
        self.pid.load(Ordering::SeqCst)
    }

    /// What the process sends next, waited for `limit` at most (`None`: as long as it
    /// takes). The calling thread's messages are handled meanwhile.
    pub fn next(&self, limit: Option<Duration>) -> Came {
        match self.came.recv_within(limit) {
            Ok(came) => came,
            Err(NoItem::Late) => Came::Late,
            Err(NoItem::Quit) => Came::Quit,
        }
    }

    /// Ends the process now, whatever it is inside: its input closes, and Windows ends it as
    /// well. A process whose threads all stand still (a module that hangs while the process
    /// starts) reads no input: with the input closed alone it stayed after its limit.
    pub fn end(&self, reason: &'static str) {
        self.given_up.store(true, Ordering::SeqCst);
        let open = self
            .input
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .is_some();
        let ms = crate::share_log::millis(self.asked.elapsed());
        let (what, pid) = (self.what, self.pid());
        if pid == 0 {
            tracing::warn!(
                what,
                open,
                ms,
                reason,
                "single-shot process is ended before it started"
            );
            return;
        }
        // The process ends itself when its input closes, so Windows often refuses the end
        // (error 5: it is ending already). What counts is that it is gone: a short wait says.
        let end = process::end_other(pid, 1, GONE_WAIT_MS);
        let (ended, error, gone, code) = (end.ended, end.error, end.gone, end.code);
        let outcome = match (end.opened, ended, gone) {
            (false, _, true) => "no such process is left",
            (false, _, false) => "Windows did not open the process",
            (true, true, true) => "Windows ended it",
            (true, false, true) => "it had ended itself",
            (true, true, false) => "Windows took the end, the process is still there",
            (true, false, false) => "Windows refused the end, the process is still there",
        };
        tracing::warn!(
            what,
            pid,
            open,
            ended,
            error,
            gone,
            code,
            ms,
            reason,
            outcome,
            "single-shot process is ended"
        );
    }

    /// Writes one more line to the process, for a verb whose process takes more than its
    /// first line (`files`: the next request; `drop`: the word that its target is let go
    /// of). The times in the log count from here. False when the process is gone.
    pub fn ask<T: serde::Serialize>(&mut self, line: &T) -> bool {
        self.asked = Instant::now();
        let mut input = self.input.lock().unwrap_or_else(|e| e.into_inner());
        let line = shell::to_line(line);
        (input.as_mut()).is_some_and(|i| i.write_all(line.as_bytes()).is_ok())
    }

    /// The process has answered and is idle: it is kept for the next request of a kept verb
    /// (the one kept before ends). Not for a process whose answer did not come.
    pub fn keep(self) {
        let (what, pid) = (self.what, self.pid());
        tracing::debug!(
            what,
            pid,
            "single-shot: the process is kept for the next request"
        );
        *KEPT.lock().unwrap_or_else(|e| e.into_inner()) = Some((self, Instant::now()));
    }

    /// The process served a request before this one.
    pub fn reused(&self) -> bool {
        self.reused
    }

    /// The line that says the operation ran in the helper: the tests look for it.
    pub fn ran(&self, outcome: &'static str) {
        let ms = crate::share_log::millis(self.asked.elapsed());
        let (what, pid) = (self.what, self.pid());
        tracing::info!(what, pid, ms, outcome, "ran in helper");
    }
}

impl Drop for Shot {
    fn drop(&mut self) {
        // A process Windows is still making has nobody to answer to any more.
        self.given_up.store(true, Ordering::SeqCst);
        self.input.lock().unwrap_or_else(|e| e.into_inner()).take();
    }
}

/// PecoFence leaves only its process behind for a while (`App::leave_the_process`: an open is
/// still with Windows, or the new version is to be started): the kept process goes now, as
/// the menus' helper does, and not up to ten seconds later with the process. It is idle: its
/// input closes and it ends itself.
pub fn let_kept_go() {
    let kept = KEPT.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some((shot, _)) = kept {
        let (what, pid) = (shot.what, shot.pid());
        tracing::info!(
            what,
            pid,
            "single-shot: the kept process is let go, PecoFence leaves only its process"
        );
    }
}

/// The line that says the operation is done inside `pecofence.exe` because no helper process
/// could be created. A run of the tests must not show it.
pub fn done_here(what: &'static str) {
    tracing::warn!(what, "done in pecofence.exe: the helper did not start");
}
