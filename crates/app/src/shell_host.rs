//! PecoFence's side of the shell helper `pecofence-shell.exe`: Windows' part of an icon menu
//! comes from it as data, a chosen Windows entry runs in it, and 属性 and 以管理员身份运行 of a
//! Store app's shortcut each run in a process of their own. No other program's menu extension
//! or property sheet page is loaded into PecoFence. The lines and the rules of the two sides are
//! in `pecofence_ipc::shell`.
//!
//! What this module keeps to, whatever the helper does:
//!
//! * The UI thread waits for the helper only inside [`ShellHost::build`] and
//!   [`ShellHost::expand`], until the deadline it is given and no longer; the deadline starts
//!   at the click and covers a helper that has to be started first. The wait for a menu that
//!   will be shown is a loop that handles the thread's messages, as the menu's own loop does
//!   after it (`Signal::wait_pumping`): the fences go on painting, animating and answering the
//!   pointer, and the menu belongs to the click or key that asked for it: a press, a key or
//!   another window in front before it shows and no menu comes ([`Without::Cancelled`]); the
//!   keys that follow the key that asked for it wait for the menu ([`Asked::Keys`]). In
//!   the other waits (a submenu that opens inside the menu's loop, the test script's list of a
//!   menu's rows) it answers the calls other threads send to its windows and the COM calls
//!   into its apartment (`Signal::wait_answering`): the helper makes some on its way. The
//!   wait for a submenu is a short one ([`EXPAND_LIMIT`]): after it the submenu opens with a
//!   grey row, and its rows go into it when the helper has them.
//!   Starting and ending processes and every write to a pipe happen on threads of this module.
//! * Late is not dead: at a deadline the menu shows without Windows' entries and the helper is
//!   kept; its late answer is dropped. A helper is replaced when it is still busy at the next
//!   request, and ended only when it has been busy with a build or an expand for 30 seconds.
//!   Only a helper that ended by itself or was ended that way counts as a death.
//! * Three deaths in ten minutes: no helper until the user turns Windows' entries back on.
//! * A menu belongs to the helper that built it ([`MenuId`]). A chosen entry goes to that
//!   helper or nowhere; an invoke that was written is never written again.
//! * A helper inside a command (a copy that 发送到 started, a wizard) gets no further request:
//!   it is retired, ends itself when it is idle, and the next menu comes from a new one.
//! * Every process of this module ends with PecoFence: its standard input closes.
//!
//! Each helper has two threads: one starts the process and writes its lines, one reads its
//! answers into [`State`]. A single-shot process has one thread for all of it.

use pecofence_ipc::shell::{self, Entry, Line, Request, Selection};
use pecofence_platform::{HWND, window};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::time::{Duration, Instant};

/// How long the UI thread waits for Windows' part of a menu, from the click.
pub const BUILD_LIMIT: Duration = Duration::from_secs(5);
/// How long it waits for a submenu that fills when it opens: longer than the helper takes as
/// a rule (under a millisecond; 96 ms was the most with twelve real programs), and short
/// enough that the menu never stands still for a person to see (the grey row is on screen
/// 0.16 s after the click). Rows that come later go into the open submenu
/// ([`State::expanding`]).
pub const EXPAND_LIMIT: Duration = Duration::from_millis(150);
/// A helper that has been busy with a prewarm, a build or an expand this long is ended.
const BUSY_LIMIT: Duration = Duration::from_secs(30);
/// A helper that said it is crashing and has not ended this long after is ended: writing the
/// dump takes up to two seconds, and its writer, which stops the other threads, can wait
/// for good for a lock one of them holds.
const CRASH_LIMIT: Duration = Duration::from_secs(10);
/// This many deaths within this time turn Windows' entries off.
const DEATHS: usize = 3;
const DEATHS_WITHIN: Duration = Duration::from_secs(600);
/// A helper says `idle` a second after a command returned (`done`) at the earliest. A menu
/// does not wait for that: this long after `done` the helper knows whether what the command
/// started holds it (a copy, a window), and is asked. It builds, warm, or says that it is busy.
const AFTER_DONE: Duration = Duration::from_millis(150);
/// A menu asked for at the press of the right button is shown at the release this long after it
/// at the most: a button held longer asks again, what the menu says may have changed.
const EARLY_FOR: Duration = Duration::from_secs(3);
/// A helper that has not answered it this long after the press hangs, or is close to it.
const EARLY_HANGS: Duration = Duration::from_secs(1);
/// The longest single wait of the UI thread on the answer; an answer ends it at once.
const WAIT_STEP: Duration = Duration::from_millis(100);
/// The log target of the lines a helper sends for the log. They are written by the helper's
/// code with whatever its fields hold, so the shareable log leaves them out (`share_log`).
pub const LOG_TARGET: &str = "pecofence::helper";

/// A menu of Windows' entries: the helper that built it (this module's number for that
/// process) and that build's request id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuId {
    pub helper: u32,
    pub build: u32,
}

/// What a build came back with.
#[derive(Debug)]
pub enum Built {
    /// Windows' entries in their order, with ids in the range that was asked for; `ms`: how
    /// long the helper took.
    Menu {
        menu: MenuId,
        entries: Vec<Entry>,
        ms: u32,
    },
    /// The menu shows with PecoFence's own entries only.
    Without(Without),
}

/// Why a menu has no Windows part, for the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Without {
    /// Windows' entries are off (three deaths, or the marker of an earlier run).
    Off,
    /// The helper beside this program speaks another version of the protocol.
    Version,
    /// No answer by the deadline; the helper is kept.
    Late,
    /// The helper ended while it built the menu, or could not be started.
    Ended,
    /// The helper answered that it could not build it.
    Failed,
    /// No menu at all: before it was built the person did something else, for which an open
    /// menu would close (what, for the log). The helper is kept as one that is late: its
    /// answer is dropped, and it is replaced when it is still busy at the next menu.
    Cancelled(&'static str),
}

/// How the UI thread waits for an answer.
#[derive(Clone, Copy)]
enum Wait {
    /// Calls from other threads and COM calls are answered, nothing else is handled.
    Answering,
    /// As `Answering`, for the rows of this submenu: an answer after the deadline is kept for
    /// the open submenu ([`State::expanding`]).
    Submenu(u32),
    /// As a menu's loop: every message is handled, and what the person does ends the wait.
    /// `front`: the window that was in front when it began, if it is one of this thread's.
    /// `keys`: the menu was asked for with the keyboard, the keys that follow wait for it.
    Menu { front: Option<HWND>, keys: bool },
}

/// How a menu was asked for ([`ShellHost::build`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// With the pointer (a right-click): the menu will be shown, so the wait handles the
    /// thread's messages, and it ends with [`Without::Cancelled`] when the person does
    /// something else first, a key included.
    Pointer,
    /// With the keyboard (the Menu key, Shift+F10): as `Pointer`, but the keys that follow
    /// are meant for the menu (the Menu key, then Down and Enter) and wait for it in the
    /// queue, as they did when the thread took no message at all.
    Keys,
    /// For a list of its rows alone (the test script): no menu is shown, the wait answers
    /// calls and handles nothing else.
    Rows,
}

/// What happened since the last [`ShellHost::events`], for the UI thread.
#[derive(Debug, PartialEq)]
pub enum Event {
    /// A chosen entry has returned. `in_front`: it opened no window, the fence it was
    /// chosen in (`fence`, 0: none) takes the keyboard back. `denied`: Windows refused it
    /// with "access is denied" (0x80070005), as it does 固定到“开始” from every program but
    /// Explorer.
    Done {
        in_front: bool,
        fence: isize,
        denied: bool,
    },
    /// A chosen entry did not run (the helper refused it or ended before it began): the
    /// notice 「这一项没有执行，请再试一次」.
    NotRun,
    /// A helper died. `crash`: the last `CRASH` line a helper logged, which names the
    /// module. `off`: it was the third death in ten minutes, Windows' entries are off now.
    Died { crash: Option<String>, off: bool },
    /// A single-shot process ended with a failure: the notice for that verb.
    VerbFailed { verb: &'static str },
    /// The process that showed a file or folder dialog ended before the person answered (an
    /// extension crashed in it, it was ended), or no dialog came: the notice
    /// 「文件对话框意外关闭了，请再试一次」.
    DialogLost,
}

/// One menu helper process.
struct Helper {
    /// This module's number for it ([`MenuId::helper`]); `pid` is 0 until it runs.
    key: u32,
    pid: u32,
    /// Lines for its standard input: its own thread writes them.
    lines: mpsc::Sender<String>,
    started: Instant,
    /// Prewarm, build and expand requests it has not answered, when the oldest began, and
    /// what the one asked last was.
    pending: u32,
    since: Instant,
    asked: &'static str,
    /// One of them missed its deadline and is still out.
    late: bool,
    /// The entry it runs, from the invoke until `idle`: the build, the entry, the invoke's id.
    command: Option<(u32, u32, u32)>,
    accepted: bool,
    /// When that entry returned with work still going on (`done` with `busy`).
    done_at: Option<Instant>,
    /// The fence of its last invoke (0: none), and what its last build was for.
    fence: isize,
    by: &'static str,
    retired: bool,
    /// Its end is a death whatever else is true of it: this module ended it after
    /// [`BUSY_LIMIT`], or it said that it is crashing.
    killed: bool,
    /// When it said so.
    crashing: Option<Instant>,
}

impl Helper {
    fn new(key: u32, lines: mpsc::Sender<String>) -> Self {
        let now = Instant::now();
        Self {
            key,
            pid: 0,
            lines,
            started: now,
            pending: 0,
            since: now,
            asked: "none",
            late: false,
            command: None,
            accepted: false,
            done_at: None,
            fence: 0,
            by: "ItemMenu",
            retired: false,
            killed: false,
            crashing: None,
        }
    }

    /// It said that it is crashing [`CRASH_LIMIT`] ago and is still there.
    fn stuck(&self, now: Instant) -> bool {
        self.crashing
            .is_some_and(|at| now.duration_since(at) >= CRASH_LIMIT)
    }

    fn send(&self, request: &Request) -> bool {
        self.lines.send(shell::to_line(request)).is_ok()
    }

    /// No request follows: it ends itself when it is idle.
    fn retire(&mut self, reason: &'static str) {
        self.retired = true;
        let sent = self.send(&Request::Retire);
        tracing::info!(pid = self.pid, reason, sent, "shell helper retired");
    }

    fn asked(&mut self, what: &'static str) {
        self.pending += 1;
        self.asked = what;
        if self.pending == 1 {
            self.since = Instant::now();
        }
    }

    /// It has nothing to answer and nothing to run, and will not end.
    fn free(&self) -> bool {
        self.pending == 0 && self.command.is_none() && !self.retired && !self.killed
    }

    /// Nothing was asked of it yet: the prewarm is for a helper like that.
    fn unasked(&self) -> bool {
        self.asked == "none" && !self.retired
    }

    /// The request it has not answered, for the log: the one asked last, or the entry it runs.
    fn open(&self) -> &'static str {
        match (self.pending > 0, self.command.is_some()) {
            (true, _) => self.asked,
            (false, true) => "invoke",
            (false, false) => "none",
        }
    }

    /// Its command has returned and it has not said `idle` yet: from when a menu may be asked
    /// of it all the same (see [`AFTER_DONE`]).
    fn after_done(&self) -> Option<Instant> {
        let returned = self.command.is_some() && !self.late && !self.retired;
        self.done_at
            .filter(|_| returned)
            .map(|done| done + AFTER_DONE)
    }

    /// One of its requests is answered: the next one, if any, runs from now.
    fn answered(&mut self) {
        self.pending = self.pending.saturating_sub(1);
        self.since = Instant::now();
        self.late &= self.pending > 0;
    }
}

/// A menu that was asked for at the press of the right button ([`ShellHost::ask_early`]), and
/// its answer once it is there. The release shows it when it asks for the same menu.
struct Early {
    helper: u32,
    id: u32,
    paths: Vec<String>,
    extended: bool,
    asked: Instant,
    answer: Option<Result<Line, Without>>,
}

/// What the threads of this module and the UI thread share.
#[derive(Default)]
pub(crate) struct State {
    /// The live helper processes, the newest last.
    helpers: Vec<Helper>,
    /// The last number handed out: request ids and helpers' numbers.
    last_id: u32,
    /// The request the UI thread waits for and its helper, and the answer once it is there.
    waiting: Option<(u32, u32)>,
    answer: Option<Result<Line, Without>>,
    /// The menu asked for when the right button went down.
    early: Option<Early>,
    /// The menu on screen, and its rows that changed since they were sent (submenu, rows).
    live: Option<MenuId>,
    changes: Vec<(u32, Vec<Entry>)>,
    /// The request for a submenu's rows that missed [`EXPAND_LIMIT`], and that submenu: its
    /// answer is no late one to drop, the rows go into the open submenu.
    expanding: Option<(u32, u32)>,
    events: Vec<Event>,
    deaths: Vec<Instant>,
    crash: Option<String>,
    off: bool,
    mismatch: bool,
    /// The single-shot processes that run: process id and the fence each came from.
    pub(crate) verbs: Vec<(u32, isize)>,
}

impl State {
    fn id(&mut self) -> u32 {
        self.last_id += 1;
        self.last_id
    }

    fn helper(&mut self, key: u32) -> Option<&mut Helper> {
        self.helpers.iter_mut().find(|h| h.key == key)
    }

    /// The menu asked for at the press, when it is the one the release asks for.
    fn take_early(&mut self, paths: &[String], extended: bool) -> Option<Early> {
        let early = self.early.take_if(|e| {
            e.paths == paths && e.extended == extended && e.asked.elapsed() < EARLY_FOR
        });
        if early.is_none() {
            self.drop_early();
        }
        early
    }

    /// No release takes the menu asked for at the press any more (the icon was dragged, the
    /// button came up elsewhere): nothing of it is kept.
    fn expire_early(&mut self) {
        if (self.early.as_ref()).is_some_and(|e| e.asked.elapsed() >= EARLY_FOR) {
            self.drop_early();
        }
    }

    /// No release took the menu asked for at the press: its answer is dropped. A helper that is
    /// still at it after [`EARLY_HANGS`] is as one that missed its deadline; before that the
    /// next menu waits for it, since a new helper would load every extension again.
    fn drop_early(&mut self) {
        let Some(early) = self.early.take() else {
            return;
        };
        let (helper, build) = (early.helper, early.id);
        tracing::info!(
            id = build,
            answered = early.answer.is_some(),
            "shell helper: a menu asked for when the button went down is not shown"
        );
        self.live.take_if(|m| *m == MenuId { helper, build });
        if early.answer.is_none()
            && early.asked.elapsed() >= EARLY_HANGS
            && let Some(h) = self.helper(helper)
        {
            h.late = true;
        }
    }

    /// The helper the next menu is asked from; a busy one is retired on the way.
    fn free_helper(&mut self) -> Option<u32> {
        let h = self
            .helpers
            .last_mut()
            .filter(|h| !h.retired && !h.killed)?;
        // Late with an answer, or inside a command that has not returned.
        if h.late || (h.command.is_some() && h.done_at.is_none()) {
            h.retire("busy at the next menu");
            return None;
        }
        Some(h.key)
    }

    /// One line of helper `key`. True: the UI thread has something to take.
    fn on_line(&mut self, key: u32, raw: &str) -> bool {
        let line = match parse(raw) {
            Ok(line) => line,
            Err(error) => {
                tracing::debug!(helper = key, bytes = raw.len(), %error, "shell helper: a line is no message");
                dropped(
                    key,
                    "a line that does not parse",
                    "no message of the protocol",
                );
                return false;
            }
        };
        let waiting = self.waiting.filter(|(_, k)| *k == key).map(|(id, _)| id);
        let live = self.live.filter(|m| m.helper == key).map(|m| m.build);
        let Some(h) = self.helpers.iter_mut().find(|h| h.key == key) else {
            return false;
        };
        let id = match &line {
            Line::Log { level, text } => {
                log_helper(h.pid, level, text);
                if text.contains("CRASH (unhandled exception)") {
                    self.crash = Some(text.clone());
                }
                return false;
            }
            Line::Ready {
                version,
                pid,
                packaged,
                elevated,
            } => {
                let ms = crate::share_log::millis(h.started.elapsed());
                tracing::info!(pid, version, packaged, elevated, ms, "shell helper ready");
                if *version != shell::VERSION {
                    let (helper, ours) = (*version, shell::VERSION);
                    tracing::warn!(
                        helper,
                        ours,
                        "shell helper not used: another protocol version"
                    );
                    h.retire("another version");
                    self.mismatch = true;
                    if waiting.is_some() {
                        self.answer = Some(Err(Without::Version));
                    }
                }
                return false;
            }
            Line::Idle => {
                tracing::info!(pid = h.pid, retired = h.retired, "shell helper idle");
                (h.command, h.done_at) = (None, None);
                return false;
            }
            // The lines of the single-shot verbs (`crate::shell_shot`) are no menu helper's.
            Line::Shown
            | Line::Stage { .. }
            | Line::VerbFailed { .. }
            | Line::Picked { .. }
            | Line::Cancelled { .. } => {
                dropped(h.pid, "a single-shot line", "this is the menu helper");
                return false;
            }
            // Nor are the lines of the verbs `files` and `drop` (`crate::app::helper_files`,
            // `helper_drop`).
            Line::Item { .. } | Line::Finished { .. } | Line::Target { .. } => {
                dropped(
                    h.pid,
                    "a line of the verb files or drop",
                    "this is the menu helper",
                );
                return false;
            }
            Line::Changed { menu, sub, entries } => {
                if live != Some(*menu) {
                    dropped(h.pid, "changed", "its menu is not on screen");
                    return false;
                }
                self.changes.push((*sub, entries.clone()));
                return true;
            }
            Line::Done {
                menu,
                entry,
                error,
                in_front,
                busy,
            } => {
                if !h.command.is_some_and(|(m, e, _)| m == *menu && e == *entry) {
                    dropped(h.pid, "done", "its entry does not run");
                    return false;
                }
                tracing::info!(
                    pid = h.pid,
                    menu,
                    entry,
                    in_front,
                    busy,
                    error = error.as_deref(),
                    "shell helper: the chosen entry returned"
                );
                // Busy from here: `idle` follows about a second after the work is over.
                h.done_at = busy.then(Instant::now);
                if !busy {
                    h.command = None;
                }
                self.events.push(Event::Done {
                    in_front: *in_front,
                    fence: h.fence,
                    denied: error.as_deref().is_some_and(|e| e.contains("0x80070005")),
                });
                return true;
            }
            Line::Accepted { id } => {
                h.accepted = true;
                tracing::debug!(pid = h.pid, id, "shell helper: the chosen entry runs");
                return false;
            }
            Line::Prewarmed { ms, modules, .. } => {
                // Nobody waits for it: the prewarm is answered when it is, and that is all.
                tracing::info!(pid = h.pid, ms, in = %"helper", "shell menu prewarmed");
                log_modules(modules, "Prewarm");
                h.answered();
                return false;
            }
            Line::Built {
                id, ms, modules, ..
            } => {
                tracing::debug!(pid = h.pid, id, ms, "shell helper: menu built");
                log_modules(modules, h.by);
                *id
            }
            Line::Expanded { id, .. } => *id,
            Line::Failed { id, error } => {
                tracing::info!(pid = h.pid, id, %error, "shell helper: a request failed");
                // Its first word of a crash, before the dump is written: nothing more is
                // asked of it, and the UI thread does not wait for the process to end.
                if error == shell::ERROR_CRASHING {
                    (h.killed, h.crashing) = (true, Some(Instant::now()));
                }
                if h.command.is_some_and(|(_, _, invoke)| invoke == *id) {
                    h.command = None;
                    not_run("the helper refused it");
                    self.events.push(Event::NotRun);
                    return true;
                }
                *id
            }
        };
        h.answered();
        let crashing = h.killed;
        let early = self
            .early
            .as_mut()
            .filter(|e| (e.helper, e.id) == (key, id));
        if waiting != Some(id) && early.is_none() {
            let pid = h.pid;
            // A submenu's rows that missed the short wait, the menu still open: a change.
            if let Line::Expanded { entries, .. } = &line
                && let Some((_, sub)) = self.expanding.take_if(|(asked, _)| *asked == id)
                && live.is_some()
            {
                let rows = entries.len();
                tracing::info!(
                    pid,
                    id,
                    sub,
                    rows,
                    "shell helper: a submenu's rows came after the wait; they go into the open submenu"
                );
                // None yet (发送到 gets its rows a moment later, as changes): the grey row stays.
                if rows > 0 {
                    self.changes.push((sub, entries.clone()));
                }
                return rows > 0;
            }
            dropped(pid, "an answer", "it came after its deadline");
            return false;
        }
        // In the same moment as the answer: rows that change next must find the menu live.
        if matches!(line, Line::Built { .. }) {
            self.live = Some(MenuId {
                helper: key,
                build: id,
            });
            self.changes.clear();
        }
        let answer = Some(if crashing {
            Err(Without::Ended)
        } else {
            Ok(line)
        });
        match early {
            Some(early) => early.answer = answer,
            None => self.answer = answer,
        }
        false
    }

    /// Helper `key` has ended (`code`: its exit code; `None`: it could not be started). True:
    /// the UI thread has something to take.
    fn on_end(&mut self, key: u32, code: Option<i32>, now: Instant) -> bool {
        let Some(at) = self.helpers.iter().position(|h| h.key == key) else {
            return false;
        };
        let h = self.helpers.remove(at);
        let (death, open) = (!h.retired || h.killed, h.open());
        if death {
            self.deaths
                .retain(|d| now.duration_since(*d) < DEATHS_WITHIN);
            self.deaths.push(now);
        }
        let (pid, deaths) = (h.pid, self.deaths.len());
        tracing::info!(
            pid,
            code,
            death,
            open,
            deaths,
            retired = h.retired,
            killed = h.killed,
            "shell helper ended"
        );
        if open == "prewarm" {
            tracing::warn!(pid, "shell menu prewarm failed");
        }
        // It died while a chosen entry ran in it (Windows' own 删除 asks the copy hooks as a
        // Delete in a fence does): Windows' file change notices, which a file operation of
        // the dead process may have held back, flow again.
        if death && open == "invoke" {
            let resumed = pecofence_platform::shell_notify::resume_after_lost_operation();
            tracing::info!(
                pid,
                resumed,
                "shell helper: it ended inside a chosen entry: Windows' file change notices flow again"
            );
        }
        if self.waiting.is_some_and(|(_, k)| k == key) {
            self.answer = Some(Err(Without::Ended));
        }
        if let Some(early) = self.early.as_mut().filter(|e| e.helper == key) {
            early.answer = Some(Err(Without::Ended));
        }
        if self.live.is_some_and(|m| m.helper == key) {
            self.live = None;
        }
        let before = self.events.len();
        if h.command.is_some() && !h.accepted {
            not_run("the helper ended before it began");
            self.events.push(Event::NotRun);
        }
        if death {
            let off = deaths >= DEATHS && !self.off;
            self.off |= off;
            self.events.push(Event::Died {
                crash: self.crash.clone(),
                off,
            });
        }
        self.events.len() > before
    }
}

/// A line of a helper. One that does not parse is tried again from the last `{"line":` in it:
/// a menu extension may have printed in front of it.
pub(crate) fn parse(raw: &str) -> Result<Line, String> {
    shell::from_line(raw).or_else(|error| match raw.rfind("{\"line\":") {
        Some(at) if at > 0 => {
            tracing::info!(
                skipped = at,
                "shell helper: bytes in front of a line skipped"
            );
            shell::from_line(&raw[at..])
        }
        _ => Err(error),
    })
}

/// The helper's answer to a build that it did not build: what a command started still runs
/// in it, or a window of its own is open.
fn says_busy(line: &Line) -> bool {
    matches!(line, Line::Failed { error, .. } if error == shell::ERROR_BUSY)
}

/// A line of helper `pid` that is not used.
fn dropped(pid: u32, what: &'static str, why: &'static str) {
    tracing::info!(pid, what, why, "shell helper: a line dropped");
}

/// A chosen Windows entry runs nowhere: the notice follows.
fn not_run(reason: &'static str) {
    tracing::warn!(reason, "a chosen Windows entry did not run");
}

/// The modules of other programs a request loaded into a helper, as the loads into PecoFence
/// itself are logged (`shell_menu::LoadWatch`): once per module per run.
fn log_modules(modules: &[String], by: &'static str) {
    static LOGGED: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let mut logged = LOGGED.lock().unwrap_or_else(|e| e.into_inner());
    for module in modules {
        if !logged.iter().any(|l| l.eq_ignore_ascii_case(module)) {
            logged.push(module.clone());
            // As the line of a load into PecoFence itself, with where it was.
            tracing::info!(module = %module, by, in = %"helper", "shell extension loaded");
        }
    }
}

/// A log line of helper process `pid`, into the log file.
pub(crate) fn log_helper(pid: u32, level: &str, text: &str) {
    use tracing::Level;
    match level {
        "error" => tracing::event!(target: LOG_TARGET, Level::ERROR, helper = pid, "{text}"),
        "warn" => tracing::event!(target: LOG_TARGET, Level::WARN, helper = pid, "{text}"),
        "debug" => tracing::event!(target: LOG_TARGET, Level::DEBUG, helper = pid, "{text}"),
        _ => tracing::event!(target: LOG_TARGET, Level::INFO, helper = pid, "{text}"),
    }
}

/// What the exit code of a single-shot process means (`None`: it could not be started), and
/// whether the notice is due.
fn verb_outcome(code: Option<i32>) -> (&'static str, bool) {
    match code {
        Some(shell::EXIT_OK) => ("done", false),
        Some(shell::EXIT_FAILED) => ("failed", true),
        Some(shell::EXIT_CANCELLED) => ("refused at Windows' prompt", false),
        Some(shell::EXIT_NO_VERB) => ("the item has no such entry", false),
        Some(_) => ("crashed", false),
        None => ("not started", true),
    }
}

/// Every process of the helper is in this job from its start: Windows ends them all when
/// PecoFence's process is gone, however it went and whatever their threads are inside. (A
/// helper also ends itself when its input closes, which takes a thread of it that runs.) Only
/// the helpers are in it: a program opened from a menu or a dialog of theirs stays.
static HELPERS: std::sync::OnceLock<Option<pecofence_platform::job::KillOnCloseJob>> =
    std::sync::OnceLock::new();

/// The helpers' state, for [`end_at_quit`]: nothing else of PecoFence is left then.
static AT_QUIT: std::sync::OnceLock<Arc<Shared>> = std::sync::OnceLock::new();
/// How long [`end_at_quit`] waits: the time a helper gives its main thread after its input
/// closed (500 ms), and its end.
const QUIT_WAIT: Duration = Duration::from_millis(600);

/// The last thing PecoFence does before its process ends: the input of every menu helper
/// closes, and their ends are waited for. Windows ends what is left of the helpers the moment
/// this process is gone (the job, [`HELPERS`]), and a helper needs a moment before that: it
/// lets go of the menu it keeps, within milliseconds when it is idle. Ended with the menu
/// alive, the processes Windows started for the menu's packaged commands (dllhost.exe) stay
/// for minutes. True when a line was written to the log.
pub fn end_at_quit() -> bool {
    let Some(shared) = AT_QUIT.get() else {
        return false;
    };
    let asked = Instant::now();
    let helpers = {
        let mut state = shared.lock();
        for h in state.helpers.iter_mut() {
            // Its end is no death from here on. Its thread finds the queue of its lines
            // closed and lets go of its input.
            h.retired = true;
            h.lines = mpsc::channel().0;
        }
        state.helpers.len()
    };
    if helpers == 0 {
        return false;
    }
    while asked.elapsed() < QUIT_WAIT && !shared.lock().helpers.is_empty() {
        std::thread::sleep(Duration::from_millis(5));
    }
    let left = shared.lock().helpers.len();
    let ms = crate::share_log::millis(asked.elapsed());
    tracing::info!(
        helpers,
        left,
        ms,
        "shell helper: PecoFence quits: the helpers' inputs are closed and their ends waited for"
    );
    true
}

/// The helper program beside this one, started in `mode` with pipes and no window.
pub(crate) fn helper_command(mode: &[&str]) -> std::io::Result<Child> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let exe = std::env::current_exe()?.with_file_name(shell::EXE);
    let mut command = Command::new(exe);
    command.args(mode);
    if let Some(dumps) = crate::log_dir() {
        command.arg(shell::ARG_DUMPS).arg(dumps);
    }
    let child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    let pid = child.id();
    let job = HELPERS.get_or_init(|| {
        let job = pecofence_platform::job::KillOnCloseJob::alone();
        if job.is_none() {
            let error = std::io::Error::last_os_error();
            tracing::warn!(%error, "shell helper: Windows gave no job object: a helper ends by its closed input alone");
        }
        job
    });
    if let Some(job) = job {
        if job.assign(&child) {
            tracing::info!(pid, "shell helper: in the job that ends it with PecoFence");
        } else {
            let error = std::io::Error::last_os_error();
            tracing::warn!(pid, %error, "shell helper: not taken into the job: it ends by its closed input alone");
        }
    }
    // Its crash dump is written from here, from outside the crashing process, and a helper
    // whose dump does not finish is ended (`process::attend`).
    let attended = std::thread::Builder::new()
        .name("pecofence-shell-attend".into())
        .stack_size(128 * 1024)
        .spawn(move || pecofence_platform::process::attend(pid));
    if let Err(e) = attended {
        tracing::warn!(error = %e, pid, "shell helper: no thread to attend it");
    }
    Ok(child)
}

pub(crate) struct Shared {
    state: Mutex<State>,
    /// Set when [`State::answer`] may be there: at every change a thread of this module makes.
    answered: window::Signal,
    /// Posts the message after which the UI thread calls [`ShellHost::events`].
    wake: Box<dyn Fn() + Send + Sync>,
    /// When this was made, with the App: the log counts the helper's start and the prewarm
    /// from here.
    made: Instant,
}

impl Shared {
    pub(crate) fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// One more thing for [`ShellHost::events`], from any thread.
    pub(crate) fn tell(&self, event: Event) {
        self.update(|s| {
            s.events.push(event);
            true
        });
    }

    /// Runs `change` on the state from a thread of this module and tells the UI thread.
    fn update(&self, change: impl FnOnce(&mut State) -> bool) {
        let wake = change(&mut self.lock());
        self.answered.set();
        if wake {
            (self.wake)();
        }
    }

    /// A new helper process: its number. The process starts on its own thread.
    fn start_helper(self: &Arc<Self>, state: &mut State, why: &'static str) -> u32 {
        let key = state.id();
        let (lines, queue) = mpsc::channel();
        state.helpers.push(Helper::new(key, lines));
        let helpers = state.helpers.len();
        tracing::info!(helper = key, why, helpers, "shell helper: starting one");
        let shared = self.clone();
        let spawned = std::thread::Builder::new()
            .name("pecofence-shell-helper".into())
            .spawn(move || shared.run_helper(key, queue));
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "shell helper: no thread for it");
            state.on_end(key, None, Instant::now());
        }
        key
    }

    /// The thread of helper `key`: starts the process, writes its lines, and ends it when it
    /// has been busy for [`BUSY_LIMIT`]. Its answers are read on a second thread.
    fn run_helper(self: Arc<Self>, key: u32, queue: mpsc::Receiver<String>) {
        let started = Instant::now();
        let mut child = match helper_command(&[shell::ARG_MENU]) {
            Ok(child) => child,
            Err(e) => {
                tracing::warn!(error = %e, "shell helper could not be started");
                return self.update(|s| s.on_end(key, None, Instant::now()));
            }
        };
        let (pid, input, output) = (child.id(), child.stdin.take(), child.stdout.take());
        let ms = crate::share_log::millis(started.elapsed());
        tracing::info!(pid, helper = key, ms, "shell helper started");
        if let Some(h) = self.lock().helper(key) {
            h.pid = pid;
        }
        let child = Arc::new(Mutex::new(child));
        let (shared, reader_child) = (self.clone(), child.clone());
        let reader = std::thread::Builder::new()
            .name("pecofence-shell-lines".into())
            .spawn(move || {
                let lines = output
                    .into_iter()
                    .flat_map(|o| BufReader::new(o).split(b'\n'));
                for raw in lines {
                    let Ok(raw) = raw else { break };
                    let taking = Instant::now();
                    shared.update(|s| s.on_line(key, &String::from_utf8_lossy(&raw)));
                    // A menu's rows with their pictures are a long line (175 KB for 40 rows
                    // at 200 %, read in 0.4 ms): said when reading one takes far longer.
                    let ms = taking.elapsed().as_secs_f32() * 1000.0;
                    if ms >= 5.0 {
                        let bytes = raw.len();
                        tracing::info!(
                            helper = key,
                            bytes,
                            ms,
                            "shell helper: a line took long to read"
                        );
                    }
                }
                // Its output is closed: it has ended, or is ending.
                let status = reader_child
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .wait();
                let code = status.ok().and_then(|s| s.code());
                shared.update(|s| s.on_end(key, code, Instant::now()));
            });
        if reader.is_err() {
            let _ = child.lock().unwrap_or_else(|e| e.into_inner()).kill();
            return self.update(|s| s.on_end(key, None, Instant::now()));
        }
        let Some(mut input) = input else { return };
        loop {
            match queue.recv_timeout(Duration::from_secs(1)) {
                Ok(line) => {
                    if input.write_all(line.as_bytes()).is_err() {
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    let mut state = self.lock();
                    state.expire_early();
                    let Some(h) = state.helper(key) else { break };
                    let stuck = h.stuck(Instant::now());
                    if stuck || (h.pending > 0 && h.since.elapsed() >= BUSY_LIMIT && !h.killed) {
                        (h.killed, h.crashing) = (true, None);
                        let open = h.open();
                        if stuck {
                            tracing::warn!(
                                pid,
                                "shell helper still there 10 s after it said that it is crashing: ended"
                            );
                        } else {
                            tracing::warn!(
                                pid,
                                open,
                                "shell helper busy with a menu for 30 s: ended"
                            );
                        }
                        drop(state);
                        // The reader may be inside `wait` already: then it has ended anyway.
                        if let Ok(mut child) = child.try_lock() {
                            let _ = child.kill();
                        }
                    }
                }
                // The helper is no longer in the list: it has ended.
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    }

    /// The thread of one single-shot process, until it has ended. True: the notice for the
    /// verb is due.
    fn run_verb(&self, verb: &'static str, selection: &Selection, fence: isize) -> bool {
        let started = Instant::now();
        let mut child = match helper_command(&[shell::ARG_VERB, verb]) {
            Ok(child) => child,
            Err(e) => {
                tracing::warn!(error = %e, verb, "shell verb process could not be started");
                return verb_outcome(None).1;
            }
        };
        let pid = child.id();
        self.lock().verbs.push((pid, fence));
        // Its window (a property sheet, the UAC prompt's owner) may come to the front.
        window::allow_foreground(pid);
        // Kept open until the process has ended: a closed input ends it.
        let mut input = child.stdin.take();
        let written = input
            .as_mut()
            .is_some_and(|i| i.write_all(shell::to_line(selection).as_bytes()).is_ok());
        let items = selection.paths.len();
        tracing::info!(verb, pid, items, written, "shell verb process started");
        let output = child.stdout.take();
        for raw in output
            .into_iter()
            .flat_map(|o| BufReader::new(o).split(b'\n'))
        {
            let Ok(raw) = raw else { break };
            if let Ok(Line::Log { level, text }) = parse(&String::from_utf8_lossy(&raw)) {
                log_helper(pid, &level, &text);
            }
        }
        let code = child.wait().ok().and_then(|s| s.code());
        drop(input);
        self.lock().verbs.retain(|(p, _)| *p != pid);
        let (outcome, notice) = verb_outcome(code);
        let ms = crate::share_log::millis(started.elapsed());
        tracing::info!(
            verb,
            pid,
            code,
            ms,
            outcome,
            notice,
            "shell verb process ended"
        );
        notice
    }
}

/// The helper and the single-shot processes of this PecoFence. Lives on the UI thread.
pub struct ShellHost {
    shared: Arc<Shared>,
}

impl ShellHost {
    /// `off`: Windows' entries are off from the start (the marker of an earlier run). `wake`
    /// is called on a thread of this module when [`ShellHost::events`] or
    /// [`ShellHost::changes`] has something: it posts a message to the UI thread.
    pub fn new(off: bool, wake: Box<dyn Fn() + Send + Sync>) -> Self {
        let state = State {
            off,
            ..State::default()
        };
        Self {
            shared: Arc::new(Shared {
                state: Mutex::new(state),
                answered: window::Signal::new(),
                wake,
                made: Instant::now(),
            }),
        }
    }

    /// Starts the helper process now, with PecoFence: the process and its `ready`, nothing of
    /// another program is loaded by that. A right-click in the first seconds finds it running,
    /// where starting it for that click cost the click 25 ms. Not while Windows' entries are off.
    pub fn start(&mut self) {
        let _ = AT_QUIT.set(self.shared.clone());
        let mut state = self.shared.lock();
        if !state.off && state.helpers.is_empty() {
            self.shared.start_helper(&mut state, "start");
        }
    }

    /// For the thread that picks the file of the prewarm two seconds after the start: called
    /// with that file (none: no prewarm), it has the helper of the start build one menu
    /// unseen. Not when a right-click came first and that helper has built a menu already, when
    /// it is gone, or while Windows' entries are off.
    pub fn prewarmer(&self) -> impl FnOnce(Vec<PathBuf>) + Send + 'static {
        let shared = self.shared.clone();
        move |prewarm| {
            let mut state = shared.lock();
            let (id, off, helpers) = (state.id(), state.off || state.mismatch, state.helpers.len());
            let Some(h) = state.helpers.last_mut().filter(|h| !off && h.unasked()) else {
                tracing::info!(
                    off,
                    helpers,
                    "shell menu not prewarmed: Windows' part is off, or a right-click has asked the helper first"
                );
                return;
            };
            if prewarm.is_empty() {
                return;
            }
            let since = |at: Instant| crate::share_log::millis(at.duration_since(shared.made));
            let (helper_started_ms, prewarm_sent_ms) = (since(h.started), since(Instant::now()));
            tracing::info!(
                helper_started_ms,
                prewarm_sent_ms,
                "shell helper: the prewarm is asked of the helper that came up with PecoFence"
            );
            h.asked("prewarm");
            h.send(&Request::Prewarm {
                id,
                paths: strings(&prewarm),
                dark: pecofence_platform::tray::dark_menus(),
            });
        }
    }

    /// One wait of the UI thread for a thread of this module, `until` at most. The helper may
    /// ask this thread on its way: for the files a copy in a fence put on the clipboard, say.
    /// Those calls are answered while it waits. `Some`: what the person did that ends the wait
    /// for a menu ([`Wait::Menu`]).
    fn pause<'a>(
        &'a self,
        state: MutexGuard<'a, State>,
        until: Instant,
        wait: Wait,
    ) -> (MutexGuard<'a, State>, Option<&'static str>) {
        drop(state);
        let left = until.saturating_duration_since(Instant::now());
        let step = left.min(WAIT_STEP).as_millis() as u32 + 1;
        let ended = match wait {
            Wait::Answering | Wait::Submenu(_) => {
                self.shared.answered.wait_answering(step);
                None
            }
            // The windows work meanwhile: no time a command kept them waiting.
            Wait::Menu { front, keys } => {
                window::pumping(|| self.shared.answered.wait_pumping(step, front, keys)).err()
            }
        };
        (self.shared.lock(), ended)
    }

    /// Sends helper `key` the request `make` gives for its id (a `what`, for the log) and waits
    /// for the answer until `deadline`.
    fn ask<'a>(
        &'a self,
        mut state: MutexGuard<'a, State>,
        key: u32,
        what: &'static str,
        make: impl FnOnce(u32) -> Request,
        deadline: Instant,
        wait: Wait,
    ) -> Result<(u32, Line), Without> {
        let id = state.id();
        let h = state.helper(key).ok_or(Without::Ended)?;
        h.asked(what);
        if !h.send(&make(id)) {
            return Err(Without::Ended);
        }
        state.waiting = Some((id, key));
        state.answer = None;
        self.wait_for(state, (id, key), deadline, wait)
    }

    /// Waits for the answer to request `id` of helper `key` until `deadline`.
    fn wait_for<'a>(
        &'a self,
        mut state: MutexGuard<'a, State>,
        (id, key): (u32, u32),
        deadline: Instant,
        wait: Wait,
    ) -> Result<(u32, Line), Without> {
        let asked = Instant::now();
        loop {
            if let Some(answer) = state.answer.take() {
                state.waiting = None;
                return answer.map(|line| (id, line));
            }
            if Instant::now() >= deadline {
                state.waiting = None;
                if let Wait::Submenu(sub) = wait {
                    state.expanding = Some((id, sub));
                }
                if let Some(h) = state.helper(key) {
                    h.late = true;
                    let (pid, open) = (h.pid, h.open());
                    tracing::warn!(
                        pid,
                        id,
                        open,
                        "shell helper: no answer by the deadline; it is kept"
                    );
                }
                return Err(Without::Late);
            }
            let (guard, ended) = self.pause(state, deadline, wait);
            state = guard;
            if let Some(by) = ended {
                // Nobody waits for the answer any more, and no menu of it is on screen. The
                // helper is as one that missed its deadline: kept, and replaced when it is
                // still at this request at the next menu.
                (state.waiting, state.live) = (None, None);
                let pid = state.helper(key).map_or(0, |h| {
                    h.late = true;
                    h.pid
                });
                tracing::info!(
                    pid,
                    id,
                    by,
                    waited_ms = crate::share_log::millis(asked.elapsed()),
                    "shell helper: the wait for a menu ended by what the person did; the helper is kept, its answer will be dropped"
                );
                return Err(Without::Cancelled(by));
            }
        }
    }

    /// The right button went down on `paths`: the helper builds their menu while the button is
    /// held, and [`ShellHost::build`] at the release takes it when it asks for the same one. The
    /// first menu of a kind has the programs behind its entries to start (照片 and 画图 for a
    /// picture, 0.2 s), and a click holds the button for about 0.1 s. Asked of a helper that is
    /// free: none is started or given up for a press that may never be released here.
    pub fn ask_early(
        &mut self,
        paths: &[PathBuf],
        extended: bool,
        (first, last): (u32, u32),
        at: (i32, i32),
    ) {
        let mut state = self.shared.lock();
        state.drop_early();
        let on_screen = state.live.is_some() || state.waiting.is_some();
        if state.off || state.mismatch || on_screen || paths.is_empty() {
            return;
        }
        let (id, paths) = (state.id(), strings(paths));
        let Some(h) = state.helpers.last_mut().filter(|h| h.free()) else {
            return;
        };
        h.by = "ItemMenu";
        h.asked("build");
        let sent = h.send(&Request::Build {
            id,
            paths: paths.clone(),
            extended,
            first,
            last,
            at: Some(at),
            dark: pecofence_platform::tray::dark_menus(),
        });
        let helper = h.key;
        tracing::debug!(id, sent, "shell helper: a menu is asked for");
        state.early = Some(Early {
            helper,
            id,
            paths,
            extended,
            asked: Instant::now(),
            answer: None,
        });
    }

    /// Windows' entries for `paths` (the first is the item under the pointer) with command ids
    /// in `first..=last`; `extended`: Shift is held; `by`: `ItemMenu` or `SearchMenu`, for the
    /// log; `at`: the screen point the menu opens at ([`Request::Build`]), none for a menu
    /// that is not shown. Waits until `deadline` at most, the way `asked` says.
    pub fn build(
        &mut self,
        paths: &[PathBuf],
        extended: bool,
        (first, last): (u32, u32),
        by: &'static str,
        at: Option<(i32, i32)>,
        deadline: Instant,
        asked: Asked,
    ) -> Built {
        let wait = match asked {
            Asked::Rows => Wait::Answering,
            _ => Wait::Menu {
                front: window::own_foreground(),
                keys: asked == Asked::Keys,
            },
        };
        let built = self.built(
            strings(paths),
            extended,
            (first, last),
            by,
            at,
            deadline,
            wait,
        );
        if let Built::Without(without) = &built {
            let menu = if by == "SearchMenu" { "search" } else { "icon" };
            let reason = match without {
                Without::Off => "off",
                Without::Version => "version",
                Without::Late => "late",
                Without::Ended => "ended",
                Without::Failed => "failed",
                Without::Cancelled(by) => {
                    tracing::info!(
                        by,
                        menu,
                        "item menu not shown: the person did something else before it was built"
                    );
                    return built;
                }
            };
            tracing::info!(reason, menu, "item menu: without the Windows part");
        }
        built
    }

    fn built(
        &mut self,
        paths: Vec<String>,
        extended: bool,
        (first, last): (u32, u32),
        by: &'static str,
        at: Option<(i32, i32)>,
        deadline: Instant,
        wait: Wait,
    ) -> Built {
        let mut state = self.shared.lock();
        state.expanding = None;
        if let Some(early) = state.take_early(&paths, extended) {
            let (key, id, answered) = (early.helper, early.id, early.answer.is_some());
            let held_ms = crate::share_log::millis(early.asked.elapsed());
            let helper_ms = match &early.answer {
                Some(Ok(Line::Built { ms, .. })) => Some(*ms),
                _ => None,
            };
            tracing::info!(
                id,
                held_ms,
                answered,
                helper_ms,
                "shell helper: the menu was asked for when the button went down"
            );
            let answer = match early.answer {
                Some(answer) => {
                    drop(state);
                    answer.map(|line| (id, line))
                }
                None => {
                    (state.waiting, state.answer) = (Some((id, key)), None);
                    self.wait_for(state, (id, key), deadline, wait)
                }
            };
            return self.menu_of(key, answer);
        }
        // From here to the helper's line "build: begun" (or to the start of another helper) is
        // what a menu waits before its build begins (the suite's line shellhost-busy reads both).
        tracing::debug!("shell helper: a menu is asked for");
        state.live = None;
        if state.off || state.mismatch {
            return Built::Without(if state.off {
                Without::Off
            } else {
                Without::Version
            });
        }
        // A helper whose command has just returned is asked again, a moment after `done`: a
        // click before that waits for the moment.
        let after_done = state.helpers.last().and_then(Helper::after_done);
        let from = after_done.map_or_else(Instant::now, |from| from.min(deadline));
        while Instant::now() < from {
            let (guard, ended) = self.pause(state, from, wait);
            state = guard;
            if let Some(by) = ended {
                tracing::info!(
                    by,
                    "shell helper: the wait for a menu ended by what the person did, before the helper was asked"
                );
                return Built::Without(Without::Cancelled(by));
            }
        }
        let free = state.free_helper();
        let key = free.unwrap_or_else(|| self.shared.start_helper(&mut state, "a menu"));
        if let Some(h) = state.helper(key) {
            h.by = by;
        }
        let again = paths.clone();
        let build = |id| Request::Build {
            id,
            paths,
            extended,
            first,
            last,
            at,
            dark: pecofence_platform::tray::dark_menus(),
        };
        let answer = self.ask(state, key, "build", build, deadline, wait);
        let busy = matches!(&answer, Ok((_, line)) if says_busy(line)) && after_done.is_some();
        if after_done.is_some() {
            tracing::info!(busy, "shell helper: asked again right after its command");
        }
        // What its command started holds it: it is left to that, and a new helper builds
        // this menu inside the same deadline.
        if busy {
            if let Some(h) = self.shared.lock().helper(key) {
                h.retire("busy with what its command started");
            }
            return self.built(again, extended, (first, last), by, at, deadline, wait);
        }
        self.menu_of(key, answer)
    }

    /// What helper `key` answered to a build.
    fn menu_of(&self, key: u32, answer: Result<(u32, Line), Without>) -> Built {
        match answer {
            Ok((build, Line::Built { entries, ms, .. })) => {
                // Rows of the menu itself that changed since it was built (a packaged command
                // answered while the button was held).
                let changes = std::mem::take(&mut self.shared.lock().changes);
                let newer = changes.into_iter().rfind(|(sub, _)| *sub == 0);
                Built::Menu {
                    menu: MenuId { helper: key, build },
                    entries: newer.map_or(entries, |(_, rows)| rows),
                    ms,
                }
            }
            Ok(_) => Built::Without(Without::Failed),
            Err(without) => Built::Without(without),
        }
    }

    /// The rows of submenu `sub` of `menu` as it opens; `None`: one grey row. Waits until
    /// `deadline` at most. Rows that come later arrive through [`ShellHost::changes`], and so
    /// does the answer itself when it comes after the deadline.
    pub fn expand(&mut self, menu: MenuId, sub: u32, deadline: Instant) -> Option<Vec<Entry>> {
        let state = self.shared.lock();
        if state.live != Some(menu) {
            tracing::info!(
                sub,
                "shell helper: a submenu of a menu that is not live is not asked for"
            );
            return None;
        }
        let expand = |id| Request::Expand {
            id,
            menu: menu.build,
            sub,
        };
        // Inside the menu's own loop: a loop of this module's would take the menu's input.
        let wait = Wait::Submenu(sub);
        match self.ask(state, menu.helper, "expand", expand, deadline, wait) {
            Ok((_, Line::Expanded { entries, .. })) => Some(entries),
            other => {
                tracing::info!(
                    sub,
                    late = matches!(other, Err(Without::Late)),
                    "shell helper: a submenu without its rows"
                );
                None
            }
        }
    }

    /// The entry `entry` of `menu` was chosen at screen point `at` in the fence window `fence`.
    /// Returns at once; false: the helper of that menu is gone and nothing runs
    /// ([`Event::NotRun`] follows when the helper refuses it or ends before it began).
    pub fn invoke(
        &mut self,
        menu: MenuId,
        entry: u32,
        at: (i32, i32),
        shift: bool,
        directory: Option<&Path>,
        fence: Option<HWND>,
    ) -> bool {
        let mut state = self.shared.lock();
        let id = state.id();
        let live = state.live == Some(menu);
        let Some(h) = state.helper(menu.helper).filter(|_| live) else {
            not_run("its helper is gone");
            return false;
        };
        // The window the command opens, or the helper's own hidden one, comes to the front.
        window::allow_foreground(h.pid);
        let directory = directory.map(|d| d.to_string_lossy().into_owned());
        let (x, y) = at;
        let invoke = Request::Invoke {
            id,
            menu: menu.build,
            entry,
            x,
            y,
            shift,
            directory,
        };
        let sent = h.send(&invoke);
        if sent {
            h.command = Some((menu.build, entry, id));
            (h.accepted, h.done_at) = (false, None);
            h.fence = fence.map_or(0, |f| f.0 as isize);
        }
        tracing::info!(
            pid = h.pid,
            id,
            entry,
            sent,
            "shell helper: the chosen entry is handed over, once"
        );
        sent
    }

    /// `menu` is no longer on screen: rows that change are dropped from here on.
    pub fn menu_closed(&mut self, menu: MenuId) {
        let mut state = self.shared.lock();
        if state.live == Some(menu) {
            (state.live, state.expanding) = (None, None);
            state.changes.clear();
        }
    }

    /// 属性 for `paths` (`pecofence_ipc::shell::VERB_PROPERTIES`) or 以管理员身份运行 for the one
    /// shortcut to a Store app (`VERB_RUNAS`), in a process of its own, whatever the state of
    /// the menu helper. `fence`: the fence window the keyboard returns to when the window that
    /// process opens is closed. Returns at once.
    pub fn run_verb(
        &mut self,
        verb: &'static str,
        paths: &[PathBuf],
        (x, y): (i32, i32),
        fence: Option<HWND>,
    ) {
        let shared = self.shared.clone();
        let selection = Selection {
            paths: strings(paths),
            x,
            y,
        };
        let fence = fence.map_or(0, |f| f.0 as isize);
        let spawned = std::thread::Builder::new()
            .name("pecofence-shell-verb".into())
            .spawn(move || {
                let notice = shared.run_verb(verb, &selection, fence);
                shared.update(|s| {
                    s.events
                        .extend(notice.then_some(Event::VerbFailed { verb }));
                    notice
                });
            });
        if let Err(e) = spawned {
            tracing::warn!(error = %e, verb, "shell verb process: no thread for it");
        }
    }

    /// For the single-shot processes of a dialog, a file operation or a drop
    /// (`crate::shell_shot`): they are in this module's list of processes while they run.
    pub fn shots(&self) -> crate::shell_shot::Shots {
        crate::shell_shot::Shots(self.shared.clone())
    }

    /// What happened since the last call. Called on the UI thread after `wake`.
    pub fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.shared.lock().events)
    }

    /// The rows of `menu` that changed since the last call: the submenu (0: the menu itself) and
    /// every row it has now. Called on the UI thread after `wake`, while the menu is open.
    pub fn changes(&mut self, menu: MenuId) -> Vec<(u32, Vec<Entry>)> {
        let mut state = self.shared.lock();
        if state.live != Some(menu) {
            return Vec::new();
        }
        std::mem::take(&mut state.changes)
    }

    /// For the foreground hook, which treats a window of one of this module's processes as
    /// PecoFence's own dialog: the fence a window of process `pid` belongs to (0: none), `None`
    /// for any other process. A single-shot process: the fence it was started from; the menu
    /// helper: the fence of its last invoke.
    pub fn fence_of(&self) -> impl Fn(u32) -> Option<isize> + 'static {
        let shared = self.shared.clone();
        move |pid| {
            let state = shared.lock();
            let verb = state.verbs.iter().find(|(p, _)| *p == pid).map(|(_, f)| *f);
            verb.or_else(|| {
                state
                    .helpers
                    .iter()
                    .find(|h| h.pid == pid && pid != 0)
                    .map(|h| h.fence)
            })
        }
    }

    /// The ids of the live processes of this module, for the updater: setup waits for them.
    pub fn process_ids(&self) -> Vec<u32> {
        let state = self.shared.lock();
        let helpers = state.helpers.iter().map(|h| h.pid).filter(|pid| *pid != 0);
        helpers
            .chain(state.verbs.iter().map(|(pid, _)| *pid))
            .collect()
    }

    /// Windows' entries are off.
    pub fn is_off(&self) -> bool {
        self.shared.lock().off
    }

    /// No helper gets a further request: each ends itself when it is idle (`Helper::retire`).
    pub fn retire_all(&mut self, reason: &'static str) {
        let mut state = self.shared.lock();
        for helper in state.helpers.iter_mut().filter(|h| !h.retired) {
            helper.retire(reason);
        }
    }

    /// The tray menu's 「恢复右键菜单里的 Windows 菜单项」: the deaths are forgotten and a helper
    /// starts, without a prewarm.
    pub fn turn_on(&mut self) {
        let mut state = self.shared.lock();
        state.off = false;
        state.deaths.clear();
        if !state.mismatch && state.free_helper().is_none() {
            self.shared.start_helper(&mut state, "turned back on");
        }
    }
}

fn strings(paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A state with helper 1, and what was written to that helper.
    fn with_helper() -> (State, mpsc::Receiver<String>) {
        let (lines, written) = mpsc::channel();
        let mut state = State {
            last_id: 1,
            ..State::default()
        };
        state.helpers.push(Helper {
            pid: 4242,
            fence: 77,
            ..Helper::new(1, lines)
        });
        (state, written)
    }

    #[test]
    fn a_line_with_bytes_in_front_of_it_is_read_at_the_second_try() {
        assert_eq!(parse(r#"{"line":"idle"}"#), Ok(Line::Idle));
        assert_eq!(
            parse(r#"an extension's printf{"line":"accepted","id":4}"#),
            Ok(Line::Accepted { id: 4 })
        );
        assert!(parse("an extension's printf").is_err());
        assert!(parse(r#"{"line":"later"}"#).is_err());
    }

    #[test]
    fn lines_for_a_menu_that_is_not_live_are_dropped_and_a_late_answer_stays_out() {
        let (mut state, _written) = with_helper();
        let built = |id: u32| {
            format!(
                r#"{{"line":"built","id":{id},"entries":[{{"id":4100,"text":"a"}}],"ms":3,"modules":[]}}"#
            )
        };
        let changed =
            |menu: u32| format!(r#"{{"line":"changed","menu":{menu},"sub":0,"entries":[]}}"#);
        // The prewarm's answer is nobody's: it ends the prewarm and no more.
        assert!(
            state.helpers[0].unasked(),
            "a helper nothing was asked of takes the prewarm"
        );
        state.helpers[0].asked("prewarm");
        assert!(!state.helpers[0].unasked());
        assert!(!state.on_line(1, r#"{"line":"prewarmed","id":1,"ms":12,"modules":[]}"#));
        assert_eq!(state.helpers[0].open(), "none");
        assert!(state.answer.is_none());
        // The build of request 6 missed its deadline; the UI thread now waits for request 7.
        state.helpers[0].pending = 2;
        state.helpers[0].late = true;
        state.waiting = Some((7, 1));
        assert!(!state.on_line(1, &built(6)));
        assert!(state.answer.is_none() && state.live.is_none());
        assert!(!state.on_line(1, &changed(6)), "menu 6 never was on screen");
        assert!(state.helpers[0].late, "one request is still out");
        assert!(!state.on_line(1, &built(7)));
        assert!(matches!(state.answer, Some(Ok(Line::Built { id: 7, .. }))));
        assert_eq!(
            state.live,
            Some(MenuId {
                helper: 1,
                build: 7
            })
        );
        assert!(!state.helpers[0].late);
        assert!(state.on_line(1, &changed(7)));
        assert_eq!(state.changes.len(), 1);
        // Done counts only for the entry that was handed over.
        let done = r#"{"line":"done","menu":7,"entry":4100,"in_front":true,"busy":true}"#;
        assert!(!state.on_line(1, done));
        state.helpers[0].command = Some((7, 4100, 9));
        assert!(state.on_line(1, done));
        assert_eq!(
            state.events,
            [Event::Done {
                in_front: true,
                fence: 77,
                denied: false
            }]
        );
        // Busy until idle, and all the same the helper of the next menu: it is asked a moment
        // after done and builds, or says that it is busy.
        let now = Instant::now();
        assert!(state.helpers[0].command.is_some());
        let from = state.helpers[0]
            .after_done()
            .expect("its command has returned");
        assert!(from > now && from <= now + AFTER_DONE);
        assert_eq!(state.free_helper(), Some(1));
        assert!(!state.helpers[0].retired);
        assert!(says_busy(
            &parse(r#"{"line":"failed","id":9,"error":"busy"}"#).unwrap()
        ));
        assert!(!says_busy(
            &parse(r#"{"line":"failed","id":9,"error":"0x80004005"}"#).unwrap()
        ));
        assert_eq!(state.helpers[0].open(), "invoke");
        assert!(!state.on_line(1, r#"{"line":"idle"}"#));
        assert!(state.helpers[0].after_done().is_none());
        assert_eq!(state.helpers[0].open(), "none");
        assert_eq!(state.free_helper(), Some(1));
        // Inside a command that has not returned it is not asked: the next menu retires it.
        state.helpers[0].command = Some((7, 4100, 10));
        assert_eq!(state.free_helper(), None);
        assert!(state.helpers[0].retired);
    }

    /// The menu asked for at the press of the right button (request 7 of helper 1).
    fn asked_early(state: &mut State) {
        state.helpers[0].asked("build");
        state.early = Some(Early {
            helper: 1,
            id: 7,
            paths: vec!["a.png".into()],
            extended: false,
            asked: Instant::now(),
            answer: None,
        });
    }

    #[test]
    fn a_menu_asked_for_at_the_press_is_there_at_the_release() {
        let built =
            r#"{"line":"built","id":7,"entries":[{"id":4100,"text":"a"}],"ms":300,"modules":[]}"#;
        let changed = r#"{"line":"changed","menu":7,"sub":0,"entries":[]}"#;
        let menu = MenuId {
            helper: 1,
            build: 7,
        };
        let png = ["a.png".to_string()];
        // Built while the button is held, and a row of it answered late: both are kept.
        let (mut state, _written) = with_helper();
        asked_early(&mut state);
        assert!(!state.on_line(1, built));
        assert!(state.on_line(1, changed));
        assert_eq!((state.live, state.changes.len()), (Some(menu), 1));
        assert!(state.answer.is_none(), "nobody waits for it yet");
        let early = state.take_early(&png, false).expect("the same menu");
        assert!(matches!(early.answer, Some(Ok(Line::Built { id: 7, .. }))));
        assert_eq!(state.live, Some(menu), "its rows may go on changing");
        // Released on something else, or with Shift: that menu is asked for as ever.
        asked_early(&mut state);
        state.on_line(1, built);
        assert!(state.take_early(&["b.txt".to_string()], false).is_none());
        assert!(state.early.is_none() && state.live.is_none());
        assert_eq!(state.free_helper(), Some(1), "it has answered: it is free");
        // Still at it: the next menu waits for it, and after a second it is as a helper that
        // missed its deadline.
        asked_early(&mut state);
        assert!(state.take_early(&png, true).is_none());
        assert_eq!(state.free_helper(), Some(1));
        asked_early(&mut state);
        let ago = |s| Instant::now().checked_sub(Duration::from_secs(s)).unwrap();
        state.early.as_mut().unwrap().asked = ago(2);
        assert!(state.take_early(&png, true).is_none());
        assert_eq!(state.free_helper(), None);
        // Dragged, or the button came up elsewhere: nothing of it is kept for long.
        let (mut state, _written) = with_helper();
        asked_early(&mut state);
        state.on_line(1, built);
        state.expire_early();
        assert!(state.early.is_some());
        state.early.as_mut().unwrap().asked = ago(4);
        state.expire_early();
        assert!(state.early.is_none() && state.live.is_none());
        assert_eq!(state.free_helper(), Some(1));
        // It dies while the button is held: the menu comes without Windows' part, and the
        // press and the release are one death.
        let (mut state, _written) = with_helper();
        assert!(state.helpers[0].free());
        asked_early(&mut state);
        assert!(!state.helpers[0].free(), "one request is out");
        assert!(!state.on_line(1, r#"{"line":"failed","id":7,"error":"crashing"}"#));
        assert!(!state.helpers[0].free(), "a press asks nothing more of it");
        assert!(state.on_end(1, Some(-1073741819), Instant::now()));
        let early = state.take_early(&png, false).expect("its answer");
        assert_eq!(early.answer, Some(Err(Without::Ended)));
        assert_eq!(state.deaths.len(), 1);
    }

    #[test]
    fn a_submenus_rows_that_miss_the_wait_go_into_the_open_submenu() {
        let (mut state, _written) = with_helper();
        let expanded = |id: u32| {
            format!(r#"{{"line":"expanded","id":{id},"entries":[{{"id":4301,"text":"a"}}]}}"#)
        };
        state.live = Some(MenuId {
            helper: 1,
            build: 7,
        });
        state.expanding = Some((9, 4300));
        // Another request's late answer is dropped as ever; the one waited for is a change.
        assert!(!state.on_line(1, &expanded(8)));
        assert!(state.changes.is_empty() && state.expanding.is_some());
        assert!(state.on_line(1, &expanded(9)));
        assert_eq!(state.changes.len(), 1);
        assert_eq!(state.changes[0].0, 4300);
        assert!(state.expanding.is_none());
        // No row yet: the grey row stays, nothing to take.
        state.expanding = Some((10, 4300));
        assert!(!state.on_line(1, r#"{"line":"expanded","id":10,"entries":[]}"#));
        assert_eq!(state.changes.len(), 1);
        // The menu has closed meanwhile: dropped.
        (state.expanding, state.live) = (Some((11, 4300)), None);
        assert!(!state.on_line(1, &expanded(11)));
        assert_eq!(state.changes.len(), 1);
    }

    #[test]
    fn deaths_are_counted_as_the_plan_says() {
        let now = Instant::now();
        let mut state = State::default();
        let helper = |state: &mut State, change: fn(&mut Helper)| {
            let (lines, _) = mpsc::channel();
            let (mut fresh, _) = with_helper();
            let mut h = fresh.helpers.remove(0);
            (h.key, h.lines) = (state.id(), lines);
            change(&mut h);
            state.helpers.push(h);
            state.last_id
        };
        // A late helper is busy, not dead: the next menu retires it, and its end is no death.
        let late = helper(&mut state, |h| h.late = true);
        assert_eq!(state.free_helper(), None);
        assert!(state.helpers[0].retired);
        assert!(!state.on_end(late, Some(0), now));
        assert!(state.deaths.is_empty() && state.events.is_empty());
        // One that ended by itself is; so is a retired one this module ended after 30 s.
        let first = helper(&mut state, |_| ());
        state.waiting = Some((50, first));
        state.live = Some(MenuId {
            helper: first,
            build: 40,
        });
        assert!(state.on_end(first, Some(-1073741819), now));
        assert_eq!(state.answer, Some(Err(Without::Ended)));
        assert_eq!(state.live, None);
        let killed = helper(&mut state, |h| (h.retired, h.killed) = (true, true));
        assert!(state.on_end(killed, Some(1), now + Duration::from_secs(60)));
        assert!(!state.off);
        // The third within ten minutes turns Windows' entries off; an entry it had not begun
        // did not run.
        let third = helper(&mut state, |h| h.command = Some((1, 2, 3)));
        assert!(state.on_end(third, None, now + Duration::from_secs(599)));
        assert!(state.off);
        let died = |off| Event::Died { crash: None, off };
        assert_eq!(
            state.events,
            [died(false), died(false), Event::NotRun, died(true)]
        );
        // Deaths older than ten minutes no longer count.
        state.off = false;
        let later = helper(&mut state, |_| ());
        assert!(state.on_end(later, Some(1), now + Duration::from_secs(661)));
        assert_eq!(state.deaths.len(), 2);
        assert!(!state.off);
    }

    #[test]
    fn a_crashing_helper_answers_the_build_before_its_process_has_ended() {
        let (mut state, _written) = with_helper();
        state.helpers[0].asked("build");
        state.waiting = Some((7, 1));
        assert!(!state.on_line(1, r#"{"line":"failed","id":7,"error":"crashing"}"#));
        assert_eq!(state.answer, Some(Err(Without::Ended)));
        assert_eq!(state.free_helper(), None, "nothing more is asked of it");
        let crash = r#"{"line":"log","level":"error","text":"pecofence_platform::crashlog: CRASH (unhandled exception) code=0xc0000005 at=pf_shellext_fault.dll+0x3350 command=\"ItemMenu\" module_owner=\"other\""}"#;
        assert!(!state.on_line(1, crash));
        // One that is still there ten seconds later is ended by this module.
        let said = state.helpers[0].crashing.expect("when it said so");
        assert!(!state.helpers[0].stuck(said + Duration::from_secs(9)));
        assert!(state.helpers[0].stuck(said + CRASH_LIMIT));
        // Its end, after the dump is written, is the death: one.
        assert!(state.on_end(1, Some(-1073741819), Instant::now()));
        assert_eq!(state.deaths.len(), 1);
        let named = |e: &Event| matches!(e, Event::Died { crash: Some(text), off: false } if text.contains("pf_shellext_fault.dll"));
        assert!(state.events.len() == 1 && named(&state.events[0]));
    }

    #[test]
    fn another_version_in_ready_means_no_helper_in_this_run_and_no_death() {
        let (mut state, written) = with_helper();
        state.waiting = Some((2, 1));
        let ready = |version: u32| {
            format!(
                r#"{{"line":"ready","version":{version},"pid":4242,"packaged":false,"elevated":false}}"#
            )
        };
        assert!(!state.on_line(1, &ready(shell::VERSION)));
        assert!(!state.mismatch && state.answer.is_none());
        assert!(!state.on_line(1, &ready(shell::VERSION + 1)));
        assert!(state.mismatch && state.helpers[0].retired);
        assert_eq!(state.answer, Some(Err(Without::Version)));
        assert_eq!(
            written.try_recv().as_deref(),
            Ok("{\"request\":\"retire\"}\n")
        );
        assert!(!state.on_end(1, Some(0), Instant::now()));
        assert!(state.deaths.is_empty());
    }

    #[test]
    fn the_exit_code_of_a_single_shot_process_says_whether_the_notice_is_due() {
        assert_eq!(verb_outcome(Some(shell::EXIT_OK)), ("done", false));
        assert_eq!(verb_outcome(Some(shell::EXIT_FAILED)), ("failed", true));
        assert!(!verb_outcome(Some(shell::EXIT_CANCELLED)).1);
        assert!(!verb_outcome(Some(shell::EXIT_NO_VERB)).1);
        assert_eq!(verb_outcome(Some(-1073741819)), ("crashed", false));
        assert_eq!(verb_outcome(None), ("not started", true));
    }
}
