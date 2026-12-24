//! pecofence-shell: PecoFence's helper for other programs' shell extensions.
//!
//! Windows loads the right-click menu extensions and property sheet pages of other programs
//! into whatever program asks for an item's menu or its 属性. Here that program is this helper:
//! an extension that crashes or hangs takes the helper down, and PecoFence, which only gets
//! the menu's rows as data, stays. The lines the two exchange, the two ways this program is
//! started and the rules both keep are in `pecofence_ipc::shell`.
//!
//! Usage (started by PecoFence only, with pipes as standard input and output):
//!   pecofence-shell --menu [--dumps <folder>]
//!   pecofence-shell --verb properties|runas [--dumps <folder>]
//!   pecofence-shell --verb dialog [--dumps <folder>]   (dialog.rs)
//!
//! One thread, the main thread, builds every menu and runs every command: two threads never
//! ask Windows for a menu extension at once (TortoiseSVN's cannot take that). A reader thread
//! hands it the requests, a ticker thread wakes it while there is something to watch.

#![windows_subsystem = "windows"]

mod dialog;

use pecofence_ipc::shell::{self, Entry, Line, Request, Selection, Sub};
use pecofence_platform::menu_programs::MenuPrograms;
use pecofence_platform::shell as winshell;
use pecofence_platform::shell_helper::{self, HiddenOwner};
use pecofence_platform::shell_menu::{self, LoadWatch, MenuData};
use pecofence_platform::{
    POINT, com, crashlog, desktop, hangwatch, memstats, monitors, process, tray, window,
};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The rows of a menu are compared with what was sent this often for this long after a build
/// or an expand (a packaged command answers late, 发送到 fills late), then every [`SLOW_MS`].
const FAST_MS: u32 = 50;
const FAST_FOR: Duration = Duration::from_secs(5);
const SLOW_MS: u32 = 500;
/// The menu object is let go this long after the last request that named it: Windows' own
/// helper processes of packaged commands stay warm for the next menu meanwhile.
const KEEP_MENU: Duration = Duration::from_secs(300);
/// A built menu's line that takes this long to write and send is said in the log.
const SLOW_SEND_MS: f32 = 5.0;
/// The menu before is let go this long after the next menu's rows went out. Letting go of it
/// runs the extensions' own code (10 ms with twelve programs' extensions on a test box), and
/// the helper did it before it built the next menu: that time stood between the right-click
/// and every menu but the first (0.5.5, which built its menus itself, let go of the menu
/// before when the next one had closed). Right after the answer it ran while PecoFence was
/// showing the menu, and on a PC with two processors the menu was on screen as late as
/// before; by now the menu is on screen and its late rows have come.
const LET_GO_AFTER: Duration = Duration::from_millis(300);
/// A helper at rest hands its working set back to Windows this long after its last request,
/// as PecoFence does after its last drawing (`TIMER_IDLE_TRIM`). Windows leaves the pages of
/// a process in its working set while memory is plentiful: Task Manager went on counting
/// what a menu, a dialog or an operation had touched (11 MB for the menus' helper at rest on
/// a PC with six programs' extensions). The pages stay on Windows' standby list and come back
/// at their next touch.
const TRIM_AFTER: Duration = Duration::from_secs(30);

/// Hands the working set back; `what` says which helper for the log.
fn hand_back_memory(what: &'static str) {
    let before = memstats::MemoryStats::current().ok();
    let started = Instant::now();
    let (handed_back, available_mb) = memstats::trim_working_set();
    if !handed_back {
        tracing::debug!(
            what,
            available_mb,
            needs_mb = memstats::TRIM_NEEDS_AVAILABLE_MB,
            "working set kept: memory is short, its pages would not stay in memory"
        );
        return;
    }
    if let Some(m) = before {
        tracing::debug!(
            what,
            private_ws_kb = m.private_working_set / 1024,
            ms = started.elapsed().as_secs_f32() * 1000.0,
            available_mb,
            "working set handed back"
        );
    }
}
/// A command's work is over when nothing of it has been left ([`still_working`]) for this
/// long after `InvokeCommand` returned (measured: a copy takes its count on the process
/// reference 23 ms after the return).
const IDLE_AFTER: Duration = Duration::from_secs(1);
/// After the input closed, the main thread has this long to let go of the menu it keeps;
/// then the process ends whatever that thread is inside (an extension that hangs).
const CLOSE_WAIT: Duration = Duration::from_millis(500);
/// A single-shot process ends when nothing of its verb has been left for this long.
const VERB_ENDS_AFTER: Duration = Duration::from_secs(2);

/// The pipe to PecoFence. Every line goes out whole, under the lock: requests are answered on
/// the main thread, and log lines come from any thread.
#[derive(Clone)]
struct Out(Arc<Mutex<std::fs::File>>);

impl Out {
    fn send(&self, line: &Line) {
        self.write(&shell::to_line(line));
    }

    /// One line as it goes out (`shell::to_line` made it).
    fn write(&self, text: &str) {
        let mut pipe = self.0.lock().unwrap_or_else(|e| e.into_inner());
        // A failure means PecoFence is gone: the read of the next request ends this process.
        let _ = pipe.write_all(text.as_bytes());
    }
}

/// One log event on its way out as a [`Line::Log`]: PecoFence writes it to its own log file,
/// so a report has the helper's lines (its `CRASH` line with the module's name among them)
/// in the one log it carries.
struct LogLine {
    out: Out,
    level: &'static str,
    text: Vec<u8>,
}

impl Write for LogLine {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.text.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for LogLine {
    fn drop(&mut self) {
        self.out.send(&Line::Log {
            level: self.level.to_string(),
            text: String::from_utf8_lossy(&self.text).trim_end().to_string(),
        });
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Out {
    type Writer = LogLine;

    fn make_writer(&'a self) -> LogLine {
        LogLine {
            out: self.clone(),
            level: "info",
            text: Vec::new(),
        }
    }

    fn make_writer_for(&'a self, meta: &tracing::Metadata<'_>) -> LogLine {
        let level = match *meta.level() {
            tracing::Level::ERROR => "error",
            tracing::Level::WARN => "warn",
            tracing::Level::INFO => "info",
            _ => "debug",
        };
        LogLine {
            out: self.clone(),
            level,
            text: Vec::new(),
        }
    }
}

/// Log lines carry no time and no level of their own: PecoFence adds both. Debug lines go out
/// when PecoFence itself was started with them (`RUST_LOG`, which this process inherits).
fn init_logging(out: &Out) {
    let debug = std::env::var("RUST_LOG").is_ok_and(|v| v.contains("debug"));
    tracing_subscriber::fmt()
        .with_writer(out.clone())
        .with_ansi(false)
        .without_time()
        .with_level(false)
        .with_max_level(if debug {
            tracing::Level::DEBUG
        } else {
            tracing::Level::INFO
        })
        .init();
}

/// The argument after `name`.
fn arg_after<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    let at = args.iter().position(|a| a == name)?;
    args.get(at + 1).map(String::as_str)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // First thing, before any other program's code is in this process: the pipes are this
    // program's alone.
    let Some((input, output)) = process::private_std_pipes() else {
        std::process::exit(shell::EXIT_FAILED);
    };
    let out = Out(Arc::new(Mutex::new(output)));
    init_logging(&out);
    // A crash inside a prewarm, build or expand is told to PecoFence before the dump is
    // written, so that its menu comes at once. Not inside an invoke: the command may have run.
    let pipe = out.clone();
    let _ = crashlog::FIRST.set(Box::new(move || {
        let id = OPEN.swap(u32::MAX, Ordering::Relaxed);
        let error = shell::ERROR_CRASHING.into();
        (id != u32::MAX).then(|| pipe.send(&Line::Failed { id, error }));
    }));
    // PecoFence's log folder.
    let dumps = arg_after(&args, shell::ARG_DUMPS).map(Path::new);
    if let Some(dumps) = dumps {
        crashlog::install(dumps.into(), "shell");
    }
    // As pecofence.exe: screen points and icon sizes are in real pixels on every monitor.
    let dpi_aware = window::set_process_dpi_awareness_v2();
    let ole = com::OleGuard::init();
    if !dpi_aware || ole.is_err() {
        tracing::warn!(dpi_aware, ole = ole.is_ok(), "start: not all set up");
    }
    // Before any window. The menus take PecoFence's mode later (`take_mode`).
    tray::follow_apps_mode();
    let input = BufReader::new(input);
    if args.iter().any(|a| a == shell::ARG_MENU) {
        menu_mode(input, &out, dumps)
    } else if let Some(verb) = arg_after(&args, shell::ARG_VERB) {
        verb_mode(verb, input, &out)
    } else {
        tracing::warn!(?args, "started without a mode");
        process::end_now(shell::EXIT_FAILED as u32)
    }
}

/// The id of the prewarm, build or expand that runs (`u32::MAX`: none), for a crash handler.
static OPEN: AtomicU32 = AtomicU32::new(u32::MAX);

/// What the main thread is woken for.
enum Work {
    Request(Request),
    /// The ticker: time to look at the menu's rows, its age and the process reference.
    Tick,
    /// The input closed: PecoFence is gone or wants this process gone.
    Closed,
}

/// How often the ticker wakes the main thread, in milliseconds; 0: not at all.
static PACE: AtomicU32 = AtomicU32::new(0);
/// A tick is in the main thread's queue: no second one is queued behind a long command.
static TICK_QUEUED: AtomicBool = AtomicBool::new(false);

/// Starts the thread that sends [`Work::Tick`] every [`PACE`] milliseconds; [`set_pace`] wakes
/// it. A helper with nothing to watch is not woken at all.
fn start_ticker(work: Arc<com::StaSender<Work>>) -> std::thread::Thread {
    let ticker = std::thread::spawn(move || {
        loop {
            match PACE.load(Ordering::Relaxed) {
                0 => std::thread::park(),
                ms => {
                    std::thread::park_timeout(Duration::from_millis(ms.into()));
                    if !TICK_QUEUED.swap(true, Ordering::AcqRel) {
                        work.send(Work::Tick);
                    }
                }
            }
        }
    });
    ticker.thread().clone()
}

fn set_pace(ticker: &std::thread::Thread, ms: u32) {
    if PACE.swap(ms, Ordering::Relaxed) != ms {
        ticker.unpark();
    }
}

fn paths_of(paths: &[String]) -> Vec<&Path> {
    paths.iter().map(Path::new).collect()
}

fn millis(since: Instant) -> u32 {
    since.elapsed().as_millis().min(u32::MAX.into()) as u32
}

/// Whether work a command started is still in this process: Windows holds a count on the
/// process reference (a copy, the sheet of one item), or a window of this process is on
/// screen (the sheet for several items takes no count, measured; the hidden owner is never
/// on screen). A process that ended now would take that work or that window with it.
fn still_working() -> bool {
    shell_helper::process_references() > 0 || !windows_on_screen().is_empty()
}

/// The windows of this process that are on screen.
fn windows_on_screen() -> Vec<isize> {
    let me = process::current_pid();
    let on_screen =
        |w: &pecofence_platform::HWND| desktop::window_pid(*w) == me && desktop::is_visible(*w);
    let windows = desktop::top_level_windows().into_iter().filter(on_screen);
    windows.map(|w| w.0 as isize).collect()
}

/// The other programs' modules `watch` saw come into this process, into PecoFence's log.
fn log_loaded(watch: LoadWatch, by: &str) {
    for file in watch.names() {
        tracing::info!(module = %file, by, "in" = "helper", "shell extension loaded");
    }
}

/// Whether two reads of one level of a menu are the same rows. The rows inside a submenu are
/// that submenu's level.
fn same_rows(a: &[Entry], b: &[Entry]) -> bool {
    let own = |e: &Entry| Entry {
        sub: e.sub.as_ref().map(|s| Sub {
            id: s.id,
            entries: Vec::new(),
        }),
        ..e.clone()
    };
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| own(x) == own(y))
}

/// The menu built last.
struct Kept {
    /// The id of its `build`: the menu's name in `expand`, `invoke`, `changed` and `done`.
    id: u32,
    data: MenuData,
    /// The rows as PecoFence has them, per level (0: the menu itself, else a submenu that
    /// was expanded).
    sent: Vec<(u32, Vec<Entry>)>,
    /// When a request named this menu last.
    used: Instant,
}

struct Helper {
    out: Out,
    owner: HiddenOwner,
    ticker: std::thread::Thread,
    menu: Option<Kept>,
    /// The menu built before `menu`, and when the answer of `menu` went out: let go
    /// [`LET_GO_AFTER`] later.
    before: Option<(Kept, Instant)>,
    /// A command runs or what it started may still run: no `idle` was sent since.
    busy: bool,
    /// What a command started was still there at the last look ([`still_working`]).
    working: bool,
    /// When a command last returned or its work was last seen.
    quiet_since: Instant,
    /// `retire` came: no request follows, the process ends when it is idle.
    retired: bool,
    /// When the last request came, and whether the working set was handed back since.
    asked: Instant,
    trimmed: bool,
    /// The mode this process took for the last menu it built: dark as PecoFence's menus, or
    /// light; none before the first.
    dark: Option<bool>,
    /// What the menu's site was asked for at the last build whose asks were logged.
    site_asks: Vec<String>,
    /// The programs behind the packaged entries of each kind of file.
    programs: MenuPrograms,
}

impl Helper {
    fn serve(&mut self, request: Request) {
        (self.asked, self.trimmed) = (Instant::now(), false);
        // For the `CRASH` line, should an extension end the process inside this request:
        // the names PecoFence's reports and the test steps know.
        let (command, open) = match &request {
            Request::Prewarm { id, .. } => ("Prewarm", *id),
            Request::Build { id, .. } | Request::Expand { id, .. } => ("ItemMenu", *id),
            _ => ("ItemMenu", u32::MAX),
        };
        hangwatch::running(Some(command));
        OPEN.store(open, Ordering::Relaxed);
        match request {
            Request::Prewarm { id, paths, dark } => {
                self.take_mode(id, dark);
                let (watch, started) = (LoadWatch::new("Prewarm"), Instant::now());
                let result = shell_menu::prewarm_now(&paths_of(&paths), Some(self.owner.hwnd()));
                let (ms, modules) = (millis(started), watch.names());
                let loaded = modules.len();
                match result {
                    // Kept like the menu of a right-click, until the next one or [`KEEP_MENU`].
                    Ok(data) => {
                        let kept = data.is_some();
                        self.menu = data.map(|data| Kept {
                            id,
                            data,
                            sent: Vec::new(),
                            used: Instant::now(),
                        });
                        tracing::info!(id, ms, kept, loaded, "prewarm: menu built unseen");
                    }
                    Err(e) => tracing::warn!(id, ms, loaded, error = %e, "prewarm: no menu"),
                }
                self.out.send(&Line::Prewarmed { id, ms, modules });
                if let Some(first) = paths.first() {
                    self.programs.learn(Path::new(first));
                }
            }
            Request::Build {
                id,
                paths,
                extended,
                first,
                last,
                at,
                dark,
            } => {
                self.take_mode(id, dark);
                self.build(id, &paths, extended, (first, last), at)
            }
            Request::Expand { id, menu, sub } => {
                let rows = self.menu.as_mut().filter(|k| k.id == menu).and_then(|k| {
                    k.used = Instant::now();
                    let rows = k.data.expand(sub)?;
                    k.sent.retain(|(level, _)| *level != sub);
                    k.sent.push((sub, rows.clone()));
                    Some(rows)
                });
                match rows {
                    Some(entries) => {
                        tracing::info!(id, menu, sub, rows = entries.len(), "expand: answered");
                        self.out.send(&Line::Expanded { id, entries });
                    }
                    None => self.fail(id, format!("expand: no submenu {sub} of menu {menu}")),
                }
            }
            Request::Invoke {
                id,
                menu,
                entry,
                x,
                y,
                shift,
                directory,
            } => self.invoke(id, menu, entry, POINT { x, y }, shift, directory.as_deref()),
            Request::Retire => {
                self.retired = true;
                let references = shell_helper::process_references();
                tracing::info!(busy = self.busy, references, "retire: ends when idle");
                if !self.busy {
                    self.end()
                }
            }
        }
        hangwatch::running(None);
        OPEN.store(u32::MAX, Ordering::Relaxed);
        self.pace();
    }

    /// Before any extension is asked: this process takes the mode of PecoFence's menus, dark
    /// or light. Windows and the extensions make a row's picture for the mode of the process
    /// they are in (「共享」: black in a light program, white in a dark one).
    fn take_mode(&mut self, id: u32, dark: bool) {
        if self.dark != Some(dark) {
            tray::set_dark_menus(dark);
            tracing::info!(id, dark, was = ?self.dark, "this process takes the mode of PecoFence's menus");
            self.dark = Some(dark);
        }
    }

    /// Answers `failed`, with the menu this helper has, which says why.
    fn fail(&self, id: u32, error: String) {
        let last = self.menu.as_ref().map(|k| k.id);
        let error = format!("{error}; the last menu built: {last:?}");
        tracing::warn!(id, %error, "request failed");
        self.out.send(&Line::Failed { id, error });
    }

    fn build(
        &mut self,
        id: u32,
        paths: &[String],
        extended: bool,
        (first, last): (u32, u32),
        at: Option<(i32, i32)>,
    ) {
        // The moment the request is taken up: PecoFence's log has when it asked.
        tracing::info!(id, "build: begun");
        // What a command started still runs here (a copy, a window): nothing is bound or
        // loaded beside it, and the menu before stays. PecoFence asks another helper. In
        // the second of grace after a command that left nothing, the build goes on.
        if still_working() {
            (self.busy, self.working) = (true, true);
            let references = shell_helper::process_references();
            tracing::info!(
                id,
                references,
                "build: not built, a command's work still runs"
            );
            let error = shell::ERROR_BUSY.to_string();
            return self.out.send(&Line::Failed { id, error });
        }
        // A menu before the last one that is still kept (two right-clicks within
        // [`LET_GO_AFTER`]) goes first; the last one stays until this one's rows are out.
        self.let_go_before("the next menu is asked for");
        let before = self.menu.take();
        let (watch, started) = (LoadWatch::new("ItemMenu"), Instant::now());
        // The window the menu names to its extensions is the hidden owner, put where the menu
        // opens: an extension that asks for the window's scale gets the scale of that monitor.
        if let Some((x, y)) = at {
            self.owner.place_at(x, y);
        }
        let window = self.owner.hwnd();
        // What an earlier request left (the menu built unseen, a submenu) is not this build's.
        let _ = shell_menu::take_site_asks();
        let files = paths_of(paths);
        let programs = files.first().map_or(0, |f| self.programs.start(f));
        let built = MenuData::build(&files, first, last, extended, Some(window));
        let menu_ms = started.elapsed().as_secs_f32() * 1000.0;
        let built = built.map(|mut data| {
            let rows = data.rows(0).unwrap_or_default();
            (data, rows)
        });
        let rows_ms = started.elapsed().as_secs_f32() * 1000.0 - menu_ms;
        let (ms, modules, items) = (millis(started), watch.names(), paths.len());
        let loaded = modules.len();
        match built {
            Ok((data, entries)) => {
                let rows = entries.len();
                // `site_asked`: how often an extension asked for the menu's window; `dpi`: the
                // scale that window had, at the point `placed` (false: where it stood before).
                let asks = shell_menu::take_site_asks();
                let windows = asks.iter().filter(|(ask, _)| ask.starts_with("window "));
                let site_asked: u32 = windows.map(|(_, count)| count).sum();
                let (dpi, placed) = (monitors::dpi_for_window(window), at.is_some());
                tracing::info!(
                    id,
                    items,
                    extended,
                    rows,
                    ms,
                    loaded,
                    site_asked,
                    dpi,
                    placed,
                    menu_ms,
                    rows_ms,
                    programs,
                    "build: answered"
                );
                // What Windows' menu code and the extensions asked the site for (its window,
                // services of File Explorer's view that it has none of), with the module
                // that asked: written when it is not what the build before was asked.
                let mut names: Vec<String> = asks.iter().map(|(ask, _)| ask.clone()).collect();
                names.sort();
                if names != self.site_asks {
                    let counted = |(ask, count): &(String, u32)| format!("{count} x {ask}");
                    let asked = asks.iter().map(counted).collect::<Vec<_>>().join("; ");
                    tracing::info!(id, asked, "build: what the menu's site was asked for");
                    self.site_asks = names;
                }
                self.menu = Some(Kept {
                    id,
                    data,
                    sent: vec![(0, entries.clone())],
                    used: Instant::now(),
                });
                let encoding = Instant::now();
                let text = shell::to_line(&Line::Built {
                    id,
                    entries,
                    ms,
                    modules,
                });
                let encode_ms = encoding.elapsed().as_secs_f32() * 1000.0;
                self.out.write(&text);
                let write_ms = encoding.elapsed().as_secs_f32() * 1000.0 - encode_ms;
                // Measured with a menu of 40 rows at 200 % (a line of 175 KB): 0.3 ms to
                // write the line, 0.2 ms to send it. Said when it takes far longer.
                if encode_ms + write_ms >= SLOW_SEND_MS {
                    let bytes = text.len();
                    tracing::info!(
                        id,
                        bytes,
                        encode_ms,
                        write_ms,
                        "build: the rows took long to send"
                    );
                }
                if let Some(first) = files.first() {
                    self.programs.learn(first);
                }
            }
            Err(e) => self.fail(
                id,
                format!("build: {e} ({items} items, {ms} ms, {loaded} modules loaded)"),
            ),
        }
        self.before = before.map(|kept| (kept, Instant::now()));
    }

    fn invoke(
        &mut self,
        id: u32,
        menu: u32,
        entry: u32,
        at: POINT,
        shift: bool,
        directory: Option<&str>,
    ) {
        let kept = self.menu.as_mut().filter(|k| k.id == menu);
        let Some(kept) = kept.filter(|k| k.data.shell().contains(entry)) else {
            return self.fail(id, format!("invoke: no entry {entry} of menu {menu}"));
        };
        kept.used = Instant::now();
        self.out.send(&Line::Accepted { id });
        let took_front = self.owner.to_front_at(at.x, at.y);
        self.busy = true;
        let references = shell_helper::process_references();
        tracing::info!(id, entry, took_front, references, "invoke: accepted");
        let (owner, directory) = (self.owner.hwnd(), directory.map(Path::new));
        let result = kept.data.shell().invoke(entry, owner, at, shift, directory);
        let in_front = self.owner.in_front();
        // PecoFence takes the keyboard back when the command opened no window.
        process::allow_foreground_handoff();
        let references = shell_helper::process_references();
        (self.working, self.quiet_since) = (still_working(), Instant::now());
        // A command that failed started nothing; any other may have (a copy takes its count
        // on the process reference a moment after the return).
        self.busy = result.is_ok() || self.working;
        let done = Line::Done {
            menu,
            entry,
            error: result.err().map(|e| e.to_string()),
            in_front,
            busy: self.busy,
        };
        tracing::info!(id, references, ?done, "invoke: returned");
        self.out.send(&done);
    }

    /// Lets go of the menu built before the kept one, if it is still there.
    fn let_go_before(&mut self, why: &'static str) {
        if let Some((kept, since)) = self.before.take() {
            let (menu, kept_ms, letting) = (kept.id, millis(since), Instant::now());
            drop(kept);
            let ms = letting.elapsed().as_secs_f32() * 1000.0;
            tracing::info!(menu, kept_ms, ms, why, "the menu before let go");
        }
    }

    /// The rows that changed since they were sent, the menu's age, the end of busy.
    fn tick(&mut self) {
        if self
            .before
            .as_ref()
            .is_some_and(|(_, since)| since.elapsed() >= LET_GO_AFTER)
        {
            self.let_go_before("the next menu's rows went out a moment ago");
        }
        if self.menu_unused().is_some_and(|t| t >= KEEP_MENU) {
            tracing::info!("menu let go: no request named it for five minutes");
            self.menu = None;
            self.programs.let_go();
        }
        if let Some(kept) = &mut self.menu {
            for (sub, sent) in &mut kept.sent {
                let Some(now) = kept.data.rows(*sub).filter(|now| !same_rows(now, sent)) else {
                    continue;
                };
                let (menu, sub, rows, before) = (kept.id, *sub, now.len(), sent.len());
                tracing::info!(menu, sub, rows, before, "changed: other rows than sent");
                self.out.send(&Line::Changed {
                    menu,
                    sub,
                    entries: now.clone(),
                });
                *sent = now;
            }
        }
        if self.busy {
            self.working = still_working();
            if self.working {
                self.quiet_since = Instant::now();
            } else if self.quiet_since.elapsed() >= IDLE_AFTER {
                let retired = self.retired;
                self.busy = false;
                tracing::info!(retired, "idle: no reference and no window for a second");
                self.out.send(&Line::Idle);
                if self.retired {
                    self.end()
                }
            }
        }
        if !self.trimmed && !self.busy && self.asked.elapsed() >= TRIM_AFTER {
            hand_back_memory("menus");
            self.trimmed = true;
        }
        self.pace();
    }

    /// Lets go of the kept menu and ends the process. Released, the processes Windows
    /// started for the menu's packaged commands (dllhost.exe) end within seconds; ended
    /// with the object alive, they stayed until COM gave them up minutes later.
    fn end(&mut self) -> ! {
        self.before = None;
        self.menu = None;
        process::end_now(shell::EXIT_OK as u32)
    }

    /// How long ago a request named the menu.
    fn menu_unused(&self) -> Option<Duration> {
        self.menu.as_ref().map(|k| k.used.elapsed())
    }

    /// Sets how often [`tick`](Self::tick) runs from here on.
    fn pace(&self) {
        let watched = self.menu_unused().is_some_and(|t| t < FAST_FOR);
        let ending = self.busy && !self.working;
        let ms = match (
            watched || ending || self.before.is_some(),
            self.menu.is_some() || self.busy,
        ) {
            (true, _) => FAST_MS,
            (false, true) => SLOW_MS,
            // Until the working set is handed back, [`TRIM_AFTER`] after the last request.
            (false, false) if !self.trimmed => SLOW_MS,
            (false, false) => 0,
        };
        set_pace(&self.ticker, ms);
    }
}

/// Serves requests until PecoFence closes the pipe, which ends this process at once: the
/// helper never outlives PecoFence, however PecoFence ended.
fn menu_mode(input: BufReader<std::fs::File>, out: &Out, folder: Option<&Path>) -> ! {
    // The first line, before any extension is loaded.
    out.send(&Line::Ready {
        version: shell::VERSION,
        pid: process::current_pid(),
        packaged: process::is_packaged(),
        elevated: process::is_elevated(process::current_pid()).unwrap_or(false),
    });
    shell_menu::prepare_handler_cache();
    shell_helper::set_process_reference();
    let (work, queue) = com::sta_channel();
    let work = Arc::new(work);
    let mut helper = Helper {
        out: out.clone(),
        owner: HiddenOwner::new(),
        ticker: start_ticker(work.clone()),
        menu: None,
        before: None,
        busy: false,
        working: false,
        quiet_since: Instant::now(),
        retired: false,
        asked: Instant::now(),
        trimmed: false,
        dark: None,
        site_asks: Vec::new(),
        programs: MenuPrograms::new(folder.map(|f| f.join("menu-programs.txt"))),
    };
    std::thread::spawn(move || {
        for line in input.lines() {
            match line.as_deref().map(shell::from_line::<Request>) {
                Ok(Ok(request)) => work.send(Work::Request(request)),
                Ok(Err(error)) => tracing::warn!(%error, "a line that is no request"),
                // Bytes that are no text: skipped as a line that is no request.
                Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {
                    tracing::warn!(error = %e, "a line that is no request")
                }
                Err(_) => break,
            }
        }
        // An idle main thread lets go of its menu and ends the process within milliseconds.
        work.send(Work::Closed);
        std::thread::sleep(CLOSE_WAIT);
        process::end_now(shell::EXIT_OK as u32)
    });
    // The wait pumps this thread's messages: the windows of commands and COM live on it.
    loop {
        match queue.recv() {
            Work::Request(request) => helper.serve(request),
            Work::Tick => {
                TICK_QUEUED.store(false, Ordering::Release);
                helper.tick();
            }
            Work::Closed => helper.end(),
        }
    }
}

/// The single-shot mode: one line that says what the verb is for, the verb, and the end when
/// nothing it opened is left.
fn verb_mode(verb: &str, mut input: BufReader<std::fs::File>, out: &Out) -> ! {
    let mut line = String::new();
    let _ = input.read_line(&mut line);
    // The verbs `dialog`, `files` and `drop` read more than their first line: they take the
    // input with them.
    if verb == shell::VERB_DIALOG || verb == shell::VERB_FILES {
        kept_mode(verb, line, input, out)
    }
    if verb == shell::VERB_DROP {
        drop::run(&line, input, out)
    }
    // From here the input only says that PecoFence is there: this process ends with it.
    std::thread::spawn(move || {
        let _ = input.read_to_end(&mut Vec::new());
        process::end_now(shell::EXIT_OK as u32)
    });
    match verb {
        shell::VERB_PROPERTIES | shell::VERB_RUNAS => selection_verb(verb, &line),
        _ => refuse(verb, "no such verb", out),
    }
}

/// The verbs `dialog` and `files`: one request after the other, of either verb (a later line
/// names its verb, `shell::again`). The process is kept after a request because the next one
/// finds loaded what the first had to load (Windows' dialog code, the copy hooks of other
/// programs): a second dialog comes as fast as it did inside PecoFence, a Delete on a folder
/// takes a third of the time. It stays until PecoFence quits: a person deletes a folder or
/// opens a dialog now and then, and each time would be a first one again. The request lines
/// come through this thread's message loop; the end of the input (PecoFence is gone, or let
/// this process go) ends the process, also in the middle of a request.
fn kept_mode(verb: &str, first: String, input: BufReader<std::fs::File>, out: &Out) -> ! {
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
    let (mut verb, mut line, mut served) = (verb.to_string(), Some(first), 0u32);
    while let Some(text) = line {
        match verb.as_str() {
            shell::VERB_DIALOG => dialog::one(&text, &owner, out),
            shell::VERB_FILES => files::one(&text, &owner, out),
            _ => refuse(&verb, "no such verb", out),
        }
        served += 1;
        line = match queue.recv_within(Some(TRIM_AFTER)) {
            Ok(line) => Some(line),
            // No request for that long: at rest.
            Err(com::NoItem::Late) => {
                hand_back_memory("dialogs and files");
                queue.recv_within(None).ok()
            }
            Err(com::NoItem::Quit) => None,
        };
        verb = (line.as_deref().and_then(shell::again_verb)).unwrap_or(verb);
    }
    tracing::info!(
        served,
        "single-shot: this thread's message loop is over: this process ends"
    );
    process::end_now(shell::EXIT_OK as u32)
}

/// A single-shot verb's request was taken: the line PecoFence gets before this process asks
/// anything of Windows.
fn ready(out: &Out) {
    out.send(&Line::Ready {
        version: shell::VERSION,
        pid: process::current_pid(),
        packaged: process::is_packaged(),
        elevated: process::is_elevated(process::current_pid()).unwrap_or(false),
    });
}

/// Ends a single-shot process whose request line is of another version or no request of its
/// verb (`shell::single_request`), before anything is asked of Windows.
fn refuse(verb: &str, error: &str, out: &Out) -> ! {
    tracing::warn!(verb, error, "single-shot ends: the request is not taken");
    out.send(&Line::VerbFailed {
        error: error.to_string(),
    });
    process::end_now(shell::EXIT_VERSION as u32)
}

/// 属性 and 以管理员身份运行 for the selection of `line`.
fn selection_verb(verb: &str, line: &str) -> ! {
    let selection = shell::from_line::<Selection>(line).ok();
    let Some(at) = selection.filter(|s| !s.paths.is_empty()) else {
        tracing::warn!(verb, "single-shot ends: no selection line");
        process::end_now(shell::EXIT_FAILED as u32)
    };
    shell_helper::set_process_reference();
    // The names PecoFence's log has for the two since phase 1, for a `CRASH` line too.
    let by = match verb {
        shell::VERB_RUNAS => "RunAsAdmin",
        _ => "Properties",
    };
    hangwatch::running(Some(by));
    let (owner, watch) = (HiddenOwner::new(), LoadWatch::new(by));
    let took_front = owner.to_front_at(at.x, at.y);
    let (paths, pt) = (paths_of(&at.paths), POINT { x: at.x, y: at.y });
    let result = match verb {
        shell::VERB_PROPERTIES => Ok(winshell::show_properties(&paths, owner.hwnd(), pt)),
        shell::VERB_RUNAS => winshell::run_app_shortcut_as_admin(paths[0], owner.hwnd(), pt),
        _ => Ok(false),
    };
    let (code, why) = match &result {
        Ok(true) => (shell::EXIT_OK, "what it opened is closed"),
        Ok(false) if verb == shell::VERB_RUNAS => (shell::EXIT_NO_VERB, "no such verb"),
        Ok(false) => (shell::EXIT_FAILED, "Windows opened nothing"),
        Err(e) if winshell::is_user_cancelled(e) => (shell::EXIT_CANCELLED, "UAC refused"),
        Err(_) => (shell::EXIT_FAILED, "the verb failed"),
    };
    let (items, references) = (paths.len(), shell_helper::process_references());
    tracing::info!(verb, items, took_front, references, "single-shot: called");
    if code == shell::EXIT_OK {
        // This PC's 属性 opens Settings, another program: nothing is left here. Waiting pumps
        // this thread's messages.
        let (work, queue) = com::sta_channel();
        set_pace(&start_ticker(Arc::new(work)), 100);
        let mut quiet_since = Instant::now();
        while quiet_since.elapsed() < VERB_ENDS_AFTER {
            let Work::Tick = queue.recv() else { continue };
            TICK_QUEUED.store(false, Ordering::Release);
            if still_working() {
                quiet_since = Instant::now();
            }
        }
    }
    for file in watch.names() {
        tracing::info!(module = %file, by, "in" = "helper", "shell extension loaded");
    }
    let error = result.err().map(|e| e.to_string());
    tracing::info!(verb, code, why, ?error, "single-shot ends");
    process::end_now(code as u32)
}

// The single-shot verbs that have a file of their own.
mod drop;
mod files;
