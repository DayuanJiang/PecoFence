//! The light layer of plugins (插件的轻量层): each plugin fence runs its plugin's `main.js` in a
//! QuickJS runtime of its own (at most 8 MB, 50 ms per call and 200 ms a second, no `eval` or
//! `Function`), all of them on one plugin thread. A plugin talks to PecoFence through `pf` (see
//! `prelude.js`): it shows a view, sets timers that PecoFence aligns to the clock, gets events,
//! and asks for what only the app can do (`api.rs`), each call checked against its manifest and
//! done on a worker thread, its answer a Promise. Nothing here touches Windows.

use pecofence_core::FenceId;
use pecofence_core::plugins::Permissions;
use rquickjs::{CaughtError, Context, Ctx, Exception, Function, Object, Persistent, Runtime};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod api;
pub mod chart;
pub mod file_manager;
pub mod flex;
pub mod pick;
pub mod view;
pub use api::{Host, MAX_ANSWER, Note, link_address, perform, refusal, url_host};
pub use view::{Row, View};

pub const MEMORY_LIMIT: usize = 8 * 1024 * 1024;
/// The most memory an answer's JSON text may take in the plugin, which then parses it: the text
/// and the value must fit MEMORY_LIMIT together. A file read as text grows in JSON (a control
/// character is 6 characters, `\u0000`; a byte that is not UTF-8 a U+FFFD), and QuickJS keeps
/// a string in 2 bytes a character once one is past U+00FF.
pub const MAX_ANSWER_JSON: usize = 2 * 1024 * 1024;
/// JavaScript time one run may take. Like [`BUDGET`] it is the time the plugin thread itself
/// ran ([`Host::thread_time`]): on the clock, the time the thread waited for a processor on a
/// busy PC counted as the plugin's, and a plugin was stopped for it.
pub const CALL_LIMIT: Duration = Duration::from_millis(50);
/// JavaScript time a plugin may use in a second: starts, timers, events, answers and the
/// Promise jobs they queue, together. What the user does ([`user_event`]) is counted apart, to
/// the same amount: such a run starts only while a whole run's time is left of it, and waits
/// for the next second otherwise ([`Used`]). So the user's doing never stops a plugin, a timer
/// after a burst of clicks is not cut short, and busy timers leave the clicks their turn.
pub const BUDGET: Duration = Duration::from_millis(200);
/// The user's events that may wait for a plugin's time; one that comes when so many wait is
/// dropped.
const MAX_WAITING: usize = 64;
/// `pf.show` takes effect at most 10 times a second: a view that comes sooner waits, and a
/// later one takes its place.
const SHOW_GAP: Duration = Duration::from_millis(100);
const MAX_TIMERS: usize = 20;
/// Requests (`pf.http`) a plugin may have going at once, and calls of any kind (a web plugin's
/// page too).
pub const MAX_REQUESTS: usize = 8;
pub const MAX_CALLS: usize = 32;
/// What `call` names the run of main.js itself: an error there stops the plugin (in any other
/// run it is logged and the plugin goes on).
const MAIN: &str = "main.js";
/// The different error messages a plugin's log gets in full; the rest only in the debug log.
const LOGGED_ERRORS: usize = 100;
/// The errors of a start that escape a handler and the app hears of ([`Output::Errored`]): the
/// app takes an update back after this many in its first minute.
pub const ERRORS_TOLD: u32 = 3;
/// The last view goes into the fence's cache file at most this often (and when it stops).
const CACHE_GAP: Duration = Duration::from_secs(60);
/// The events PecoFence sends ([`Command::Event`] takes one of these names).
pub const EVENTS: [&str; 34] = [
    "start",
    "show",
    "hide",
    "resize",
    "click",
    "dblclick",
    "change",
    "text",
    "settings",
    "clipboard",
    "timechange",
    "stop",
    "message",
    "theme",
    // Interface 2: a command of the fence menu (`view.menu`) or a shortcut ({id, via}), what
    // was dropped on the fence ({files: [{name, size, folder}], text, url, row, drop}), the media
    // session changed, a program of `apps` started, ended or came to the front ({running, front}).
    "command",
    "drop",
    "media",
    "lang",
    "apps",
    // A multi-line box's Ctrl+Enter ({id}); the pointer onto and off a `hover: "event"` row
    // ({row}); the wheel over a `wheel: true` row or cell ({id, steps}). The last three are paced.
    "submit",
    "enter",
    "leave",
    "wheel",
    // A drag out of a row (`drag`) ended: {row: the row's id, dropped: whether a target took it}.
    "dragend",
    // Interface 3: the pointer moved ({x, y, monitor}, at most 30 a second); the keyboard focus
    // or the text caret moved ({focus, caret}: rects or null).
    "pointer",
    "focus",
    // The button was let go on a row or cell that a new view had taken away: the press ends
    // with this in place of a click.
    "pointercancel",
    // An open text box's text as the user types ({id, value, text}): the last one that the
    // plugin has time for.
    "input",
    // A `draggable` row was dragged to another place among its siblings ({id, before}: the id
    // of the row it stands before now, null at the end).
    "reorder",
    // The button went down on, and came up after a press on, a row, a cell, a piece of text or
    // a step of a drawing with an id ({id, offsetX, offsetY, button, ctrlKey, shiftKey,
    // altKey}, as the DOM's; `click` carries the same fields); the fence's menu was opened on a
    // row ({id}).
    "pointerdown",
    "pointerup",
    "contextmenu",
    // A key went down in a fence that has the keyboard, one PecoFence does not keep for itself
    // ({key, ctrlKey, shiftKey, altKey, repeat}, as the DOM's).
    "keydown",
    // A button of the plugin's settings (a setting of type `action`) was pressed ({key}).
    "settingsAction",
];

/// What the user does on the fence: such an event waits for its turn in the plugin's queue,
/// and starts no run when the plugin has no handler for it.
fn user_event(name: &str) -> bool {
    matches!(
        name,
        "click"
            | "dblclick"
            | "change"
            | "text"
            | "submit"
            | "command"
            | "drop"
            | "dragend"
            | "enter"
            | "leave"
            | "wheel"
            | "pointer"
            | "pointercancel"
            | "input"
            | "reorder"
            | "pointerdown"
            | "pointerup"
            | "contextmenu"
            | "keydown"
            | "settingsAction"
    )
}
/// `enter` and `leave` reach a plugin at most 10 times a second, `wheel` 20 times: what comes
/// sooner waits, the pointer's last row and the wheel's steps added up.
const HOVER_GAP: Duration = Duration::from_millis(100);
const WHEEL_GAP: Duration = Duration::from_millis(50);
/// The most bytes one `pf.post` may carry (as JSON; a web plugin page's message too), and the
/// most messages and bytes that may wait to go out from one run of the plugin.
pub const MAX_POST: usize = 1024 * 1024;
const MAX_POSTS: usize = 100;
const MAX_POSTED: usize = 4 * 1024 * 1024;
/// `pf.time.format(unix_ms, kind)`: the time in Windows' region format.
pub type Format = fn(i64, &str) -> String;

/// Fence `fence`'s plugin starts: its code and what `pf` says about the fence.
#[derive(Default)]
pub struct Start {
    pub fence: FenceId,
    /// The plugin's id and version, and what its installed manifest allows.
    pub id: String,
    pub version: String,
    pub permissions: Permissions,
    pub code: String,
    /// `pf.lang`, `pf.theme`, `pf.settings` and `pf.fence` ({id, width, height}: the content
    /// area in DIPs), as a web plugin's page gets them.
    pub init: serde_json::Value,
    pub shown: bool,
    /// Where the fence's last view is kept (`plugins-host\<fence>.view.json`): shown at start
    /// until the plugin's first `pf.show`.
    pub cache: Option<PathBuf>,
    /// The app's number of this start: every [`Output`] of the runtime carries it, so what an
    /// earlier runtime of the fence sent late (before an update) is told apart.
    pub number: u32,
}

pub const METHOD_REGISTRY: &str = include_str!("methods.js");

pub enum Command {
    Method {
        fence: FenceId,
        generation: u32,
        id: String,
        name: String,
        args: Value,
        deadline: Instant,
        live: std::sync::Weak<()>,
    },
    Start(Box<Start>),
    /// Shown or hidden: `show` / `hide`, and the timers wait while it is hidden (unless the
    /// plugin runs in the background).
    Shown(FenceId, bool),
    /// An event of [`EVENTS`]: `timechange`, `settings` (the new settings), `resize` ({width,
    /// height}), `click` ({id}), `clipboard`, ...
    Event(FenceId, &'static str, serde_json::Value),
    /// A web plugin page's `pf.post`: main.js gets `message`. The `Arc` goes once it has, so
    /// the app counts the posts still waiting (`Arc::strong_count`).
    Message(FenceId, serde_json::Value, std::sync::Arc<()>),
    Stop(FenceId),
    /// Every plugin gets `stop`, then the thread ends.
    Quit,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stopped {
    TooLong,
    /// More than [`BUDGET`] of JavaScript time in a second.
    TooBusy,
    TooMuchMemory,
    Error(String),
}

/// What a plugin's runtime sends, with its fence and its [`Start::number`].
#[derive(Debug, PartialEq)]
pub enum Output {
    MethodReply(FenceId, u32, String, Value),
    Show(FenceId, u32, View),
    Stopped(FenceId, u32, Stopped),
    /// `pf.post(data)`, as JSON: for the page of the web plugin whose main.js this is.
    Post(FenceId, u32, String),
    /// An error that escaped a handler of this start (it was logged, the plugin goes on): one
    /// for each of the first [`ERRORS_TOLD`].
    Errored(FenceId, u32),
    /// The events the plugin has a handler for (`pf.on`), whenever one was added.
    Listens(FenceId, u32, Vec<String>),
}

/// What reaches the plugin thread: the app's commands and the answers of the worker threads.
enum Msg {
    Cmd(Command),
    Done(FenceId, u32, Result<Value, String>),
}

/// Call numbers are unique across plugins: an answer for a plugin that was started again
/// finds no call of its number.
static NEXT_CALL: AtomicU32 = AtomicU32::new(1);

/// Starts the plugin thread; `out` gets what the plugins show (on that thread).
pub fn spawn(
    host: Arc<dyn Host>,
    format: Format,
    out: impl Fn(Output) + Send + 'static,
) -> std::io::Result<(Sender<Command>, std::thread::JoinHandle<()>)> {
    let (tx, rx) = std::sync::mpsc::channel();
    let thread = std::thread::Builder::new()
        .name("pecofence-plugins-js".into())
        .spawn(move || run(rx, host, format, out))?;
    Ok((tx, thread))
}

struct Timer {
    id: u32,
    step: u64,
    aligned: bool,
    /// `pf.after`: runs once.
    once: bool,
    next: Instant,
}

impl Timer {
    /// Just after the next boundary of its step on the clock (as the native clock arms its
    /// timer), or a step from now.
    fn arm(&mut self) {
        let wait = if self.aligned {
            let ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64;
            self.step - ms % self.step + 20
        } else {
            self.step
        };
        self.next = Instant::now() + Duration::from_millis(wait);
    }
}

/// The JavaScript time a plugin used in the second that began at `since`: by the runs of the
/// user's events, and by all its other runs. Each of the two may come to [`BUDGET`].
struct Used {
    since: Instant,
    events: Duration,
    others: Duration,
}

impl Used {
    fn from(since: Instant) -> Self {
        Self {
            since,
            events: Duration::ZERO,
            others: Duration::ZERO,
        }
    }

    /// A run begins at `now` (a new second, when the last one is over): the time it may take
    /// at most. A user's event was let in with a whole run's time left ([`Self::has_time`]).
    fn left(&mut self, now: Instant, user: bool) -> Duration {
        if now >= self.since + Duration::from_secs(1) {
            *self = Self::from(now);
        }
        match user {
            true => CALL_LIMIT,
            false => BUDGET.saturating_sub(self.others),
        }
    }

    fn add(&mut self, user: bool, took: Duration) {
        match user {
            true => self.events += took,
            false => self.others += took,
        }
    }

    /// Whether a user's event may start a run at `now`: a whole run's time is left of what the
    /// user's events may use in this second.
    fn has_time(&self, now: Instant) -> bool {
        now >= self.since + Duration::from_secs(1)
            || BUDGET.saturating_sub(self.events) >= CALL_LIMIT
    }
}

/// The pointer's row and the wheel's steps, until they may go to the plugin; and the user's
/// events that wait for the plugin's time.
#[derive(Default)]
struct Paced {
    /// The row the plugin was told the pointer is on, and the one it is on now (the row's id).
    told: Option<Value>,
    on: Option<Value>,
    hover_at: Option<Instant>,
    /// The steps not told yet, by the id of the row or cell.
    wheel: Vec<(Value, i64)>,
    wheel_at: Option<Instant>,
    /// The user's events in the order they came, until the plugin has time for them.
    waiting: VecDeque<(&'static str, Value)>,
}

impl Paced {
    /// Takes `enter` ({row}), `leave` and `wheel` ({id, steps}) from the app.
    fn take(&mut self, name: &str, data: &Value) {
        match name {
            "enter" => self.on = Some(data.get("row").cloned().unwrap_or_default()),
            "leave" => self.on = None,
            _ => {
                let id = data.get("id").cloned().unwrap_or_default();
                let steps = data.get("steps").and_then(Value::as_i64).unwrap_or(0);
                match self.wheel.iter_mut().find(|(i, _)| *i == id) {
                    Some((_, n)) => *n += steps,
                    None => self.wheel.push((id, steps)),
                }
            }
        }
    }

    /// Puts a user's event at the end of the queue; false when the queue is full. The pointer's
    /// place and an input's value take the place of the same event when that is the last one
    /// waiting (a slider that is dragged: the plugin gets where it is now), and the wheel's
    /// steps over one row are added to it.
    fn queue(&mut self, name: &'static str, data: Value) -> bool {
        let same = |last: &(&str, Value)| {
            last.0 == name
                && match name {
                    "pointer" => true,
                    "change" | "wheel" | "input" => {
                        data.get("id").is_some() && last.1.get("id") == data.get("id")
                    }
                    _ => false,
                }
        };
        if let Some(last) = self.waiting.back_mut().filter(|last| same(last)) {
            let steps = |v: &Value| v.get("steps").and_then(Value::as_i64).unwrap_or(0);
            let sum = steps(&last.1) + steps(&data);
            last.1 = data;
            if name == "wheel" {
                last.1["steps"] = json!(sum);
            }
        } else if self.waiting.len() >= MAX_WAITING {
            return false;
        } else {
            self.waiting.push_back((name, data));
        }
        true
    }

    /// The events that may go out now: `leave` of the row told before and `enter` of the new
    /// one, and the wheel's steps by id.
    fn due(&mut self, now: Instant) -> Vec<(&'static str, Value)> {
        let mut out = Vec::new();
        let free = |at: Option<Instant>, gap| at.is_none_or(|at| now >= at + gap);
        // The rates count events: after a `leave` and an `enter` the next change waits two gaps.
        let after = |sent: usize, gap: Duration| now + gap * (sent.max(1) as u32 - 1);
        if self.on != self.told && free(self.hover_at, HOVER_GAP) {
            if let Some(row) = self.told.take() {
                out.push(("leave", json!({ "row": row })));
            }
            if let Some(row) = self.on.clone() {
                out.push(("enter", json!({ "row": row })));
            }
            self.told = self.on.clone();
            self.hover_at = Some(after(out.len(), HOVER_GAP));
        }
        if !self.wheel.is_empty() && free(self.wheel_at, WHEEL_GAP) {
            let hover = out.len();
            for (id, steps) in std::mem::take(&mut self.wheel) {
                if steps != 0 {
                    out.push(("wheel", json!({ "id": id, "steps": steps })));
                }
            }
            self.wheel_at = Some(after(out.len() - hover, WHEEL_GAP));
        }
        out
    }

    fn next_due(&self) -> Option<Instant> {
        let hover = (self.on != self.told).then(|| self.hover_at.map(|at| at + HOVER_GAP));
        let wheel = (!self.wheel.is_empty()).then(|| self.wheel_at.map(|at| at + WHEEL_GAP));
        // Waiting with no time yet: due at once.
        [hover, wheel]
            .into_iter()
            .flatten()
            .map(|at| at.unwrap_or_else(Instant::now))
            .min()
    }
}

/// What the plugin's calls into `pf` leave for the host.
#[derive(Default)]
struct Shared {
    method_replies: Vec<(String, Option<String>)>,
    timers: Vec<Timer>,
    view: Option<View>,
    /// The JSON of the last view shown, for the cache file.
    json: Option<String>,
    /// The calls on worker threads, by number: their names.
    calls: HashMap<u32, String>,
    /// The view fields of the wrong type logged already (each once).
    dropped: HashSet<String>,
    /// What `pf.post` sent in this run, as JSON.
    posts: Vec<String>,
    /// The number of the last drop on the fence: `pf.drop.*` reads its files (the app keeps them).
    last_drop: Option<u64>,
    /// The events the plugin has a handler for, and how many of them the app was told.
    listens: Vec<String>,
    listens_told: usize,
}

impl Shared {
    fn queue_method_reply(&mut self, id: String, json: String) -> bool {
        if self.method_replies.len() >= MAX_POSTS {
            return false;
        }
        let queued: usize = self
            .method_replies
            .iter()
            .filter_map(|(_, body)| body.as_ref())
            .map(String::len)
            .sum();
        // Keep the ID even if the body exceeds the budget so the CLI receives a validation error.
        let fits = json.len() <= MAX_POST && queued + json.len() <= MAX_POSTED;
        self.method_replies.push((id, fits.then_some(json)));
        true
    }
}

/// A call of one of the plugin's methods, until the plugin has time for it.
struct MethodCall {
    id: String,
    name: String,
    args: Value,
    deadline: Instant,
    live: std::sync::Weak<()>,
}

struct Plugin {
    fence: FenceId,
    number: u32,
    id: String,
    /// The run going on or made last (`call`'s `what`): the log of a stop names it.
    last_run: String,
    /// The calls of its methods that wait for its time, in their order.
    methods: VecDeque<MethodCall>,
    // The context is dropped before its runtime, and what is kept of it before both.
    method_dispatch: Option<Persistent<Function<'static>>>,
    ctx: Context,
    rt: Runtime,
    deadline: Rc<Cell<Option<Deadline>>>,
    shared: Rc<RefCell<Shared>>,
    shown: bool,
    sent: Option<Instant>,
    host: Arc<dyn Host>,
    /// `permissions.background`: timers and the clipboard go on while the fence is hidden.
    background: bool,
    reads_clipboard: bool,
    /// A click, dblclick, command or submit handler runs (the user did something): `pf.open`,
    /// `pf.launch.open` and `pf.launch.pick` work only then.
    click: Rc<Cell<bool>>,
    /// A drop handler runs, of the drop with this number: `pf.launch.add` works only then, and
    /// goes to the app with the number (the app adds that drop's files, not a later one's).
    dropping: Rc<Cell<Option<u64>>>,
    used: Used,
    cache: Option<PathBuf>,
    /// When the cache file was last written, and whether a newer view is not in it yet.
    cached: Option<Instant>,
    unsaved: bool,
    /// The Promises rejected in this run with nobody to handle them yet (an async handler that
    /// threw), with their errors: one that an `await` or a `.catch` takes later in the run goes
    /// out again. Emptied at the end of every run, so none outlives the runtime. Then the
    /// messages of the errors logged so far.
    rejected: Rc<RefCell<Vec<Rejected>>>,
    logged: HashSet<String>,
    /// The errors that escaped a handler, and how many went out as [`Output::Errored`].
    errors: (u32, u32),
    paced: Paced,
}

type Rejected = (Persistent<rquickjs::Value<'static>>, String);

/// When the run under way has used up its time: on the plugin thread's own time where the
/// host tells it, else on the clock.
#[derive(Clone, Copy)]
enum Deadline {
    Ran(Duration),
    Clock(Instant),
}

fn stopped(text: String) -> Stopped {
    if text.contains("interrupted") {
        Stopped::TooLong
    } else if text.contains("out of memory") || text.contains("Allocation") {
        Stopped::TooMuchMemory
    } else {
        Stopped::Error(text.lines().next().unwrap_or_default().to_string())
    }
}

/// The view kept in `path`, if any.
fn cached_view(path: &std::path::Path) -> Option<View> {
    view::parse(&std::fs::read_to_string(path).ok()?).ok()
}

impl Plugin {
    fn start(
        s: Start,
        host: Arc<dyn Host>,
        tx: Sender<Msg>,
        format: Format,
    ) -> Result<Self, Stopped> {
        let fail = |e: rquickjs::Error| Stopped::Error(e.to_string());
        let rt = Runtime::new().map_err(fail)?;
        rt.set_memory_limit(MEMORY_LIMIT);
        let deadline: Rc<Cell<Option<Deadline>>> = Rc::default();
        let (late, clock) = (deadline.clone(), host.clone());
        rt.set_interrupt_handler(Some(Box::new(move || match late.get() {
            // A host that stops telling in the middle of a run: the run ends.
            Some(Deadline::Ran(end)) => clock.thread_time().is_none_or(|ran| ran > end),
            Some(Deadline::Clock(end)) => Instant::now() > end,
            None => false,
        })));
        let rejected: Rc<RefCell<Vec<Rejected>>> = Rc::default();
        let to = rejected.clone();
        rt.set_host_promise_rejection_tracker(Some(Box::new(
            move |ctx, promise, reason, handled| {
                let promise = Persistent::save(&ctx, promise);
                if handled {
                    return to.borrow_mut().retain(|(p, _)| *p != promise);
                }
                // The text first: an error's `message` or `stack` getter is the plugin's code and
                // may reject another Promise, which comes back here.
                let text = match reason.as_exception() {
                    Some(e) => format!(
                        "Error: {}\n{}",
                        e.message().unwrap_or_default(),
                        e.stack().unwrap_or_default()
                    ),
                    None => format!("Error: {reason:?}"),
                };
                to.borrow_mut().push((promise, text));
            },
        )));
        let ctx = Context::full(&rt).map_err(fail)?;
        let p = &s.permissions;
        // The view of a plugin that may read the clipboard can hold copied texts: it is never
        // kept on disk, and one an earlier version kept goes.
        let cache = match &s.cache {
            Some(path) if p.clipboard.reads() => {
                let gone = std::fs::remove_file(path).is_ok();
                tracing::info!(fence = %s.fence, gone, "plugin view not cached: it may read the clipboard");
                None
            }
            cache => cache.clone(),
        };
        let mut plugin = Plugin {
            fence: s.fence,
            number: s.number,
            id: s.id.clone(),
            last_run: MAIN.to_string(),
            methods: VecDeque::new(),
            method_dispatch: None,
            ctx,
            rt,
            deadline,
            shared: Rc::default(),
            shown: s.shown,
            sent: None,
            host: host.clone(),
            background: p.background,
            reads_clipboard: p.clipboard.reads(),
            click: Rc::default(),
            dropping: Rc::default(),
            used: Used::from(Instant::now()),
            cache,
            cached: None,
            unsaved: false,
            rejected,
            logged: HashSet::new(),
            errors: (0, 0),
            paced: Paced::default(),
        };
        let (shared, click, fence) = (plugin.shared.clone(), plugin.click.clone(), s.fence);
        let dropping = plugin.dropping.clone();
        let agent = pecofence_core::brand::plugin_agent(&s.id, &s.version);
        let (id, permissions) = (s.id, Arc::new(s.permissions));
        let noting = host.wants_notes();
        let note = {
            let host = host.clone();
            move |name: &str, args: Value| {
                let note = Note::Call {
                    name: name.into(),
                    args,
                    refused: None,
                };
                host.note(fence, note);
            }
        };
        let mut dispatch = None;
        let saved = &mut dispatch;
        plugin.call(MAIN, move |ctx| {
            let n = Object::new(ctx.clone())?;
            let registry: Function = ctx.eval(METHOD_REGISTRY)?;
            n.set("methodRegistry", registry)?;
            let answers = shared.clone();
            n.set("methodReply", Function::new(ctx.clone(), move |id: String, json: String| {
                answers.borrow_mut().queue_method_reply(id, json)
            })?)?;
            n.set("lang", s.init["lang"].as_str().unwrap_or_default())?;
            n.set("theme", s.init["theme"].as_str().unwrap_or_default())?;
            n.set("settings", s.init["settings"].to_string())?;
            n.set("fence", s.init["fence"].to_string())?;
            let (to, note_, plugin) = (shared.clone(), note.clone(), id.clone());
            let (by_user, says) = (click.clone(), host.clone());
            let show = move |json: String| {
                if noting {
                    note_("show", json!([serde_json::from_str::<Value>(&json).unwrap_or_default()]));
                }
                match view::read(&json) {
                    Ok((view, dropped)) => {
                        let mut s = to.borrow_mut();
                        for field in dropped {
                            if s.dropped.insert(field.clone()) {
                                tracing::info!(%fence, plugin, field, "plugin view: a field of the wrong type is left out, the rest shows");
                                let text = format!("pf.show: {field} has the wrong type and is left out, the rest shows");
                                says.log(fence, "warn", &text);
                            }
                        }
                        // The user's action marks the view, and the view that takes the
                        // place of a marked one that has not gone out yet.
                        let mut view = view;
                        view.user = by_user.get() || s.view.as_ref().is_some_and(|v| v.user);
                        (s.view, s.json) = (Some(view), Some(json));
                    }
                    Err(e) => tracing::debug!(error = %e, "plugin view not read"),
                }
            };
            n.set("show", Function::new(ctx.clone(), show)?)?;
            let says = host.clone();
            let log = move |level: String, text: String| says.log(fence, &level, &text);
            n.set("log", Function::new(ctx.clone(), log)?)?;
            let to = shared.clone();
            let listen = move |name: String| {
                let mut s = to.borrow_mut();
                if EVENTS.contains(&name.as_str()) && !s.listens.contains(&name) {
                    s.listens.push(name);
                }
            };
            n.set("listen", Function::new(ctx.clone(), listen)?)?;
            let to = shared.clone();
            let post = move |ctx: Ctx<'_>, json: String| {
                let mut s = to.borrow_mut();
                let waiting = s.posts.iter().map(String::len).sum::<usize>();
                if json.len() > MAX_POST || s.posts.len() >= MAX_POSTS || waiting + json.len() > MAX_POSTED {
                    tracing::info!(%fence, bytes = json.len(), waiting, posts = s.posts.len(), "plugin post refused: too big or too much at once");
                    let why = "pf.post: a message is at most 1 MB, and at most 100 messages or 4 MB go out at once";
                    return Err(Exception::throw_range(&ctx, why));
                }
                s.posts.push(json);
                Ok(())
            };
            n.set("post", Function::new(ctx.clone(), post)?)?;
            let (to, note_) = (shared.clone(), note.clone());
            let timer = move |ctx: Ctx<'_>, id: u32, seconds: f64, align: String, once: bool| {
                note_(if once { "after" } else { "every" }, json!([seconds, align]));
                let mut s = to.borrow_mut();
                if s.timers.len() >= MAX_TIMERS {
                    tracing::info!(%fence, max = MAX_TIMERS, "plugin timer refused: it has the most timers");
                    return Err(Exception::throw_range(&ctx, "a plugin has at most 20 timers"));
                }
                let unit = match align.as_str() {
                    "second" => 1000,
                    "minute" => 60_000,
                    _ => 0,
                };
                // At least a second; aligned, a whole number of its unit.
                let step = (seconds.max(1.0) * 1000.0) as u64;
                let step = if unit > 0 {
                    step.div_ceil(unit) * unit
                } else {
                    step
                };
                let mut timer = Timer {
                    id,
                    step,
                    aligned: unit > 0,
                    once,
                    next: Instant::now(),
                };
                timer.arm();
                s.timers.push(timer);
                Ok(())
            };
            n.set("timer", Function::new(ctx.clone(), timer)?)?;
            let (to, note_) = (shared.clone(), note.clone());
            let cancel = move |id: u32| {
                note_("cancel", json!([id]));
                to.borrow_mut().timers.retain(|t| t.id != id)
            };
            n.set("cancel", Function::new(ctx.clone(), cancel)?)?;
            let format = move |ms: f64, kind: String| {
                let kind = if kind.is_empty() { "short".into() } else { kind };
                format(ms as i64, &kind)
            };
            n.set("format", Function::new(ctx.clone(), format)?)?;
            // Everything that reaches the app: checked against the manifest, then done by the
            // host on a worker thread; the answer comes back as `Msg::Done`.
            let to = shared.clone();
            let call = move |ctx: Ctx<'_>, name: String, args: String| {
                let mut args: Value = serde_json::from_str(&args).unwrap_or(json!([]));
                let mut refused = refusal(&permissions, &name, &args);
                let reveal = matches!(name.as_str(), "data.reveal" | "folder.reveal");
                let by_user = reveal || ["open", "launch.open", "launch.pick", "media.control"].contains(&name.as_str());
                if refused.is_none() && by_user && !click.get() {
                    refused = Some(format!("pf.{name} works only in a click, dblclick, command or submit handler"));
                }
                // One window of File Explorer for a click.
                if reveal { click.set(false); }
                if name == "launch.add" {
                    match dropping.get() {
                        Some(drop) => args = json!([args.get(0).cloned().unwrap_or_default(), drop]),
                        None if refused.is_none() => {
                            refused = Some("pf.launch.add works only in a drop handler".into());
                        }
                        None => {}
                    }
                }
                // [file number, name or null, the last drop's number]: that drop's file.
                if name.starts_with("drop.") {
                    match to.borrow().last_drop {
                        Some(drop) => args = json!([args.get(0), args.get(1), drop]),
                        None if refused.is_none() => {
                            refused = Some(format!("pf.{name} needs a drop on the fence first"));
                        }
                        None => {}
                    }
                }
                let mut s = to.borrow_mut();
                let requests = s.calls.values().filter(|c| c.starts_with("http.")).count();
                let full = name.starts_with("http.") && requests >= MAX_REQUESTS;
                if refused.is_none() && (full || s.calls.len() >= MAX_CALLS) {
                    refused = Some(format!(
                        "{name}: too many calls at once (at most {MAX_REQUESTS} requests and {MAX_CALLS} calls)"
                    ));
                }
                let n = Note::Call { name: name.clone(), args: args.clone(), refused: refused.clone() };
                host.note(fence, n);
                if let Some(why) = refused {
                    tracing::info!(%fence, plugin = id, name, why, "plugin call refused");
                    host.log(fence, "warn", &format!("pf.{name} refused: {why}"));
                    return Err(Exception::throw_message(&ctx, &why));
                }
                let number = NEXT_CALL.fetch_add(1, Ordering::Relaxed);
                tracing::debug!(%fence, plugin = id, name, number, "plugin call");
                s.calls.insert(number, name.clone());
                let (host, permissions, tx, agent) =
                    (host.clone(), permissions.clone(), tx.clone(), agent.clone());
                let worker = std::thread::Builder::new()
                    .name("pecofence-plugin-call".into())
                    .spawn(move || {
                        let result = perform(&*host, fence, &permissions, &agent, &name, args);
                        let _ = tx.send(Msg::Done(fence, number, result));
                    });
                if worker.is_err() {
                    s.calls.remove(&number);
                    return Err(Exception::throw_message(&ctx, "no thread for the call"));
                }
                Ok(number)
            };
            n.set("call", Function::new(ctx.clone(), call)?)?;
            ctx.globals().set("__pf", n)?;
            *saved = Some(Persistent::save(ctx, ctx.eval::<Function, _>(include_str!("prelude.js"))?));
            ctx.eval::<(), _>(s.code)?;
            Ok(())
        })?;
        plugin.method_dispatch = dispatch;
        plugin.emit("start", None)?;
        if !plugin.shown {
            plugin.emit("hide", None)?;
        }
        Ok(plugin)
    }

    /// Runs `f` in the plugin, then the promise jobs it queued, within [`CALL_LIMIT`] and what
    /// is left of [`BUDGET`] in this second. A limit stops the plugin, and so does an error in
    /// main.js itself ([`MAIN`]); an error that escapes a handler, a timer or a Promise is
    /// logged ([`Self::escaped`]) and the plugin goes on.
    fn call(
        &mut self,
        what: &str,
        f: impl for<'js> FnOnce(&Ctx<'js>) -> rquickjs::Result<()>,
    ) -> Result<(), Stopped> {
        let begun = Instant::now();
        self.last_run = what.to_string();
        let user = user_event(what);
        let left = self.used.left(begun, user);
        let ran = self.host.thread_time();
        self.deadline.set(Some(match ran {
            Some(ran) => Deadline::Ran(ran + CALL_LIMIT.min(left)),
            None => Deadline::Clock(begun + CALL_LIMIT.min(left)),
        }));
        let mut result = self
            .ctx
            .with(|ctx| f(&ctx).map_err(|e| CaughtError::from_error(&ctx, e).to_string()));
        while result.is_ok() {
            match self.rt.execute_pending_job() {
                Ok(true) => {}
                Ok(false) => break,
                Err(job) => {
                    result = Err(job.0.with(|ctx| {
                        CaughtError::from_error(&ctx, rquickjs::Error::Exception).to_string()
                    }))
                }
            }
        }
        self.deadline.set(None);
        let rejected = std::mem::take(&mut *self.rejected.borrow_mut());
        for (_, text) in rejected {
            // Out of memory or time inside an async function: a limit all the same.
            if result.is_ok() && !matches!(stopped(text.clone()), Stopped::Error(_)) {
                result = Err(text);
            } else {
                self.escaped(what, &text);
            }
        }
        let took = match (ran, self.host.thread_time()) {
            (Some(before), Some(now)) => now.saturating_sub(before),
            _ => begun.elapsed(),
        };
        self.used.add(user, took);
        let noting = self.host.wants_notes();
        let memory = if noting || result.is_err() {
            self.rt.memory_usage().memory_used_size as usize
        } else {
            0
        };
        if noting {
            let (what, ms) = (what.into(), took.as_secs_f64() * 1000.0);
            self.host.note(self.fence, Note::Ran { what, ms, memory });
        }
        let Err(text) = result else {
            return Ok(());
        };
        match stopped(text.clone()) {
            // Out of memory, QuickJS may have no room left for its error and throws null.
            Stopped::Error(_) if memory > MEMORY_LIMIT / 10 * 9 => Err(Stopped::TooMuchMemory),
            Stopped::TooLong if left < CALL_LIMIT => Err(Stopped::TooBusy),
            Stopped::Error(_) if what != MAIN => {
                self.escaped(what, &text);
                Ok(())
            }
            why => Err(why),
        }
    }

    /// An error escaped run `what`: the log gets the plugin, the run, the message and the first
    /// line of its stack (each message once in full), the checker a note; the plugin goes on.
    fn escaped(&mut self, what: &str, text: &str) {
        let mut lines = text.lines();
        let message = lines.next().unwrap_or_default().to_string();
        let at = lines.map(str::trim).find(|l| !l.is_empty());
        let at = at.unwrap_or_default().to_string();
        let first = self.logged.len() < LOGGED_ERRORS && self.logged.insert(message.clone());
        self.errors.0 += 1;
        let (fence, plugin) = (self.fence, &self.id);
        if first {
            tracing::warn!(%fence, plugin, run = what, error = message, line = at, "plugin error: it escaped a handler, the plugin goes on");
        } else {
            tracing::debug!(%fence, plugin, run = what, error = message, "plugin error again");
        }
        let said = format!("an error escaped {what}, the plugin goes on: {message} {at}");
        self.host.log(fence, "error", &said);
        let what = what.to_string();
        self.host.note(fence, Note::Error { what, message, at });
    }

    fn emit(&mut self, name: &str, data: Option<String>) -> Result<(), Stopped> {
        let name = name.to_string();
        self.call(&name.clone(), move |ctx| {
            let emit: Function = ctx.globals().get("__pf_emit")?;
            emit.call((name, data))
        })
    }

    /// Event `name` goes to the plugin's handlers, when the plugin is to hear of it.
    fn deliver(&mut self, name: &'static str, data: Value) -> Result<(), Stopped> {
        // The clipboard only for a plugin that may read it and runs now; the media session
        // (the app tells only plugins that may see it) the same.
        let told = match name {
            "clipboard" => self.reads_clipboard && self.runs(),
            "media" | "apps" => self.runs(),
            // Where the pointer and the focus are: only while the fence shows, `background`
            // or not.
            "pointer" | "focus" => self.shown,
            _ => true,
        };
        let fence = self.fence;
        if !told {
            tracing::debug!(%fence, name, reads = self.reads_clipboard, runs = self.runs(), "plugin not told of the clipboard or the media session");
            return Ok(());
        }
        let drop = data.get("drop").and_then(Value::as_u64);
        // `pf.drop.*` reads the last drop with files (a text or a link has none).
        if name == "drop" && data["files"].as_array().is_some_and(|f| !f.is_empty()) {
            self.shared.borrow_mut().last_drop = drop;
        }
        if user_event(name) && !self.shared.borrow().listens.iter().any(|l| l == name) {
            tracing::debug!(%fence, name, "plugin has no handler for the event: no run");
            return Ok(());
        }
        let data = (!data.is_null()).then(|| data.to_string());
        self.click.set(matches!(
            name,
            "click" | "dblclick" | "command" | "submit" | "keydown" | "settingsAction"
        ));
        self.dropping.set(drop.filter(|_| name == "drop"));
        let result = self.emit(name, data);
        self.click.set(false);
        self.dropping.set(None);
        result
    }

    /// Runs the user's events that wait, in their order, as long as a whole run's time is left
    /// of theirs in this second; the others wait for the next second.
    fn drain(&mut self) -> Result<(), Stopped> {
        while self.used.has_time(Instant::now())
            && let Some((name, data)) = self.paced.waiting.pop_front()
        {
            self.deliver(name, data)?;
        }
        Ok(())
    }

    /// A worker's answer to call `number`: its Promise resolves (Ok) or rejects (Err).
    fn done(&mut self, number: u32, result: Result<Value, String>) -> Result<(), Stopped> {
        let Some(name) = self.shared.borrow_mut().calls.remove(&number) else {
            return Ok(());
        };
        if let Err(why) = &result {
            tracing::info!(fence = %self.fence, name, why, "plugin call failed");
            (self.host).log(self.fence, "warn", &format!("pf.{name} failed: {why}"));
        }
        let (ok, text) = match result.map(|v| v.to_string()) {
            Ok(text) if js_size(&text) > MAX_ANSWER_JSON => {
                let size = js_size(&text);
                tracing::info!(fence = %self.fence, name, size, "plugin call refused: its answer would not fit the plugin's memory");
                (
                    false,
                    format!(
                        "the answer would take {size} bytes in the plugin, more than {MAX_ANSWER_JSON}: read a smaller file or ask for less"
                    ),
                )
            }
            Ok(text) => (true, text),
            Err(why) => (false, why),
        };
        self.call(&format!("answer to {name}"), move |ctx| {
            let done: Function = ctx.globals().get("__pf_done")?;
            done.call((number, ok, text))
        })
    }

    fn set_shown(&mut self, shown: bool) -> Result<(), Stopped> {
        if std::mem::replace(&mut self.shown, shown) == shown {
            return Ok(());
        }
        if shown && !self.background {
            // Back after a while: every timer starts from now (aligned ones at the next boundary).
            self.shared
                .borrow_mut()
                .timers
                .iter_mut()
                .for_each(Timer::arm);
        }
        tracing::debug!(fence = %self.fence, shown, background = self.background, "plugin shown or hidden, its timers follow");
        self.emit(if shown { "show" } else { "hide" }, None)
    }

    fn runs(&self) -> bool {
        self.shown || self.background
    }

    /// Runs the timers that are due (none while the fence is hidden, unless in the background).
    fn tick(&mut self, now: Instant) -> Result<(), Stopped> {
        if !self.runs() {
            return Ok(());
        }
        let due: Vec<(u32, bool)> = {
            let mut s = self.shared.borrow_mut();
            let due: Vec<(u32, bool)> = (s.timers.iter_mut().filter(|t| t.next <= now))
                .map(|t| {
                    t.arm();
                    (t.id, t.once)
                })
                .collect();
            s.timers
                .retain(|t| !(t.once && due.contains(&(t.id, true))));
            due
        };
        for (id, once) in due {
            self.call("timer", move |ctx| {
                let tick: Function = ctx.globals().get("__pf_tick")?;
                tick.call((id, once))
            })?;
        }
        Ok(())
    }

    /// The last view shown, when the one before it went out long enough ago.
    fn view_to_send(&mut self, now: Instant) -> Option<View> {
        if self.sent.is_some_and(|at| now < at + SHOW_GAP) {
            return None;
        }
        let view = self.shared.borrow_mut().view.take()?;
        self.sent = Some(now);
        self.unsaved = true;
        if self.cached.is_none_or(|at| now >= at + CACHE_GAP) {
            self.save_view(false);
        }
        Some(view)
    }

    /// Writes the last view into the cache file (on a thread of its own, unless `now`: the
    /// plugin stops).
    fn save_view(&mut self, now: bool) {
        let json = self.shared.borrow().json.clone();
        let (Some(path), Some(json), true) = (self.cache.clone(), json, self.unsaved) else {
            return;
        };
        (self.cached, self.unsaved) = (Some(Instant::now()), false);
        let write = move || {
            let _ = path.parent().map(std::fs::create_dir_all);
            if let Err(e) = std::fs::write(&path, json) {
                tracing::debug!(error = %e, "plugin view not cached");
            }
        };
        if now {
            write();
        } else {
            let _ = std::thread::Builder::new()
                .name("pecofence-plugin-cache".into())
                .spawn(write);
        }
    }

    fn stop(mut self) {
        let _ = self.emit("stop", None);
        self.save_view(true);
    }

    fn next_due(&self) -> Option<Instant> {
        let s = self.shared.borrow();
        let timers = s.timers.iter().filter(|_| self.runs()).map(|t| t.next);
        let view = s.view.as_ref().and(self.sent).map(|at| at + SHOW_GAP);
        // What still waits found the second used up: its turn comes with the next one, and so
        // does a method call's.
        let waiting = !self.paced.waiting.is_empty() || !self.methods.is_empty();
        let refill = waiting.then(|| self.used.since + Duration::from_secs(1));
        (timers
            .chain(view)
            .chain(self.paced.next_due())
            .chain(refill))
        .min()
    }

    /// Whether a method call may start now: a whole run's time is left in this second, and
    /// another one for the plugin's own timers.
    fn has_time(&self, now: Instant) -> bool {
        now >= self.used.since + Duration::from_secs(1)
            || BUDGET.saturating_sub(self.used.others) >= CALL_LIMIT * 2
    }

    /// Hands the method calls that wait to the plugin, one run each, while it has time: many
    /// calls one after another do not stop it for being busy, as its user's own events do not.
    /// A hidden plugin gets them too.
    fn run_methods(&mut self) -> Result<(), Stopped> {
        while self.has_time(Instant::now())
            && let Some(call) = self.methods.pop_front()
        {
            let MethodCall {
                id,
                name,
                args,
                deadline,
                live,
            } = call;
            let waits = move || live.strong_count() > 0 && Instant::now() < deadline;
            if !waits() {
                let expired = Some(json!({ "status": "expired" }).to_string());
                self.shared.borrow_mut().method_replies.push((id, expired));
                continue;
            }
            let Some(dispatch) = self.method_dispatch.clone() else {
                continue;
            };
            self.call("plugin method", move |ctx| {
                let waits = Function::new(ctx.clone(), waits)?;
                (dispatch.restore(ctx)?).call((id, name, args.to_string(), waits))
            })?;
        }
        Ok(())
    }

    /// The pointer's row and the wheel's steps that may go to the plugin now: into its queue.
    fn pace(&mut self, now: Instant) -> Result<(), Stopped> {
        if !self.shown {
            // Hidden: what waits is not told, the pointer is over the fence no more.
            self.paced.on = self.paced.told.clone();
            self.paced.wheel.clear();
            return Ok(());
        }
        for (name, data) in self.paced.due(now) {
            tracing::debug!(fence = %self.fence, name, %data, "plugin told of the pointer or the wheel");
            self.paced.queue(name, data);
        }
        Ok(())
    }
}

/// The plugin thread: commands from the app, the plugins' timers and answers, their views out.
pub fn run(rx: Receiver<Command>, host: Arc<dyn Host>, format: Format, out: impl Fn(Output)) {
    // The commands and the workers' answers come in through one queue.
    let (tx, inbox) = std::sync::mpsc::channel::<Msg>();
    let forward = tx.clone();
    let forwarder = std::thread::Builder::new()
        .name("pecofence-plugins-in".into())
        .stack_size(64 * 1024)
        .spawn(move || {
            while let Ok(cmd) = rx.recv() {
                if forward.send(Msg::Cmd(cmd)).is_err() {
                    return;
                }
            }
            let _ = forward.send(Msg::Cmd(Command::Quit));
        });
    if let Err(e) = forwarder {
        return tracing::warn!(error = %e, "plugin thread: no thread for its commands");
    }
    let mut plugins: Vec<Plugin> = Vec::new();
    loop {
        let due = plugins.iter().filter_map(Plugin::next_due).min();
        let msg = match due {
            Some(at) => inbox.recv_timeout(at.saturating_duration_since(Instant::now())),
            None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        let at = |fence: FenceId, plugins: &[Plugin]| plugins.iter().position(|p| p.fence == fence);
        let mut failed: Vec<(FenceId, u32, Stopped)> = Vec::new();
        let (msg, _waiting) = match msg {
            Ok(Msg::Cmd(Command::Message(fence, data, waiting))) => (
                Ok(Msg::Cmd(Command::Event(fence, "message", data))),
                Some(waiting),
            ),
            msg => (msg, None),
        };
        match msg {
            Err(RecvTimeoutError::Timeout) => {}
            Ok(Msg::Cmd(Command::Quit)) | Err(RecvTimeoutError::Disconnected) => {
                tracing::info!(plugins = plugins.len(), "plugin thread: every plugin stops");
                plugins.into_iter().for_each(Plugin::stop);
                return;
            }
            Ok(Msg::Done(fence, number, result)) => {
                if let Some(i) = at(fence, &plugins)
                    && let Err(why) = plugins[i].done(number, result)
                {
                    failed.push((fence, plugins[i].number, why));
                }
            }
            Ok(Msg::Cmd(Command::Start(s))) => {
                let (fence, number, id) = (s.fence, s.number, s.id.clone());
                if let Some(i) = at(fence, &plugins) {
                    plugins.remove(i).stop();
                }
                let begun = Instant::now();
                match Plugin::start(*s, host.clone(), tx.clone(), format) {
                    Ok(p) => {
                        let used = p.rt.memory_usage().memory_used_size;
                        let cached = p.shared.borrow().view.is_none();
                        let cached = cached.then(|| p.cache.as_deref().and_then(cached_view));
                        tracing::info!(%fence, ms = begun.elapsed().as_millis(), used, cached = matches!(cached, Some(Some(_))), "plugin started");
                        host.log(fence, "info", "the plugin started: main.js ran to its end");
                        if let Some(Some(view)) = cached {
                            out(Output::Show(fence, number, view));
                        }
                        plugins.push(p);
                    }
                    Err(why) => {
                        tracing::warn!(%fence, plugin = id, run = MAIN, ?why, "plugin did not start");
                        failed.push((fence, number, why))
                    }
                }
            }
            Ok(Msg::Cmd(Command::Stop(fence))) => {
                if let Some(i) = at(fence, &plugins) {
                    plugins.remove(i).stop();
                    tracing::info!(%fence, "plugin stopped");
                }
            }
            Ok(Msg::Cmd(Command::Shown(fence, shown))) => {
                if let Some(i) = at(fence, &plugins)
                    && let Err(why) = plugins[i].set_shown(shown)
                {
                    failed.push((fence, plugins[i].number, why));
                }
            }
            Ok(Msg::Cmd(Command::Message(..))) => {}
            Ok(Msg::Cmd(Command::Method {
                fence,
                generation,
                id,
                name,
                args,
                deadline,
                live,
            })) => {
                let mut plugins = plugins.iter_mut();
                if let Some(p) = plugins.find(|p| p.fence == fence && p.number == generation) {
                    p.methods.push_back(MethodCall {
                        id,
                        name,
                        args,
                        deadline,
                        live,
                    });
                } else {
                    // Not there (any more): the caller does not wait for its time to run out.
                    let gone = json!({ "status": "gone" });
                    out(Output::MethodReply(fence, generation, id, gone));
                }
            }
            Ok(Msg::Cmd(Command::Event(fence, name, data)))
                if matches!(name, "enter" | "leave" | "wheel") =>
            {
                // Goes out below, when its pace allows.
                if let Some(p) = plugins.iter_mut().find(|p| p.fence == fence) {
                    p.paced.take(name, &data);
                }
            }
            Ok(Msg::Cmd(Command::Event(fence, name, data))) => {
                if let Some(p) = plugins.iter_mut().find(|p| p.fence == fence) {
                    if name == "timechange" {
                        let mut s = p.shared.borrow_mut();
                        s.timers
                            .iter_mut()
                            .filter(|t| t.aligned)
                            .for_each(Timer::arm);
                    }
                    // What the user did waits for its turn (below); the rest goes now.
                    if !user_event(name) {
                        if let Err(why) = p.deliver(name, data) {
                            failed.push((fence, p.number, why));
                        }
                    } else if !p.paced.queue(name, data) {
                        tracing::info!(%fence, name, waiting = MAX_WAITING, "plugin event dropped: too many of the user's events wait for the plugin's time");
                    }
                }
            }
        }
        let now = Instant::now();
        for p in &mut plugins {
            if let Err(why) = p
                .tick(now)
                .and_then(|_| p.pace(now))
                .and_then(|_| p.drain())
                .and_then(|_| p.run_methods())
            {
                failed.push((p.fence, p.number, why));
            }
        }
        for (fence, number, why) in failed {
            // The run that broke a limit or failed (a plugin that did not start was in main.js).
            let (plugin, run) = at(fence, &plugins).map_or((String::new(), MAIN.into()), |i| {
                (plugins[i].id.clone(), plugins[i].last_run.clone())
            });
            tracing::warn!(%fence, plugin, number, run, ?why, "plugin stopped by PecoFence");
            let said = match &why {
                Stopped::TooLong => "one run took more than 50 ms",
                Stopped::TooBusy => "its runs took more than 200 ms of a second",
                Stopped::TooMuchMemory => "it used more than 8 MB of memory",
                Stopped::Error(e) => e,
            };
            host.log(
                fence,
                "error",
                &format!("stopped by PecoFence in {run}: {said}"),
            );
            if let Some(i) = at(fence, &plugins) {
                plugins.remove(i).save_view(true);
            }
            out(Output::Stopped(fence, number, why));
        }
        for p in &mut plugins {
            if let Some(view) = p.view_to_send(now) {
                out(Output::Show(p.fence, p.number, view));
            }
            let posts = std::mem::take(&mut p.shared.borrow_mut().posts);
            for (id, body) in std::mem::take(&mut p.shared.borrow_mut().method_replies) {
                let answer = body
                    .and_then(|s| serde_json::from_str(&s).ok())
                    .unwrap_or_else(|| json!({"status":"invalid_result"}));
                out(Output::MethodReply(p.fence, p.number, id, answer));
            }
            for data in posts {
                out(Output::Post(p.fence, p.number, data));
            }
            let listens = {
                let mut s = p.shared.borrow_mut();
                let more = s.listens.len() > s.listens_told;
                s.listens_told = s.listens.len();
                more.then(|| s.listens.clone())
            };
            if let Some(names) = listens {
                out(Output::Listens(p.fence, p.number, names));
            }
            while p.errors.1 < p.errors.0.min(ERRORS_TOLD) {
                p.errors.1 += 1;
                out(Output::Errored(p.fence, p.number));
            }
        }
    }
}

/// The bytes QuickJS keeps `text` in: one a character, two for all once one is past U+00FF.
fn js_size(text: &str) -> usize {
    let (units, wide) = (text.chars()).fold((0, false), |(n, wide), c| {
        (n + c.len_utf16(), wide || c as u32 > 0xFF)
    });
    if wide { units * 2 } else { units }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pecofence_core::plugins::Clipboard;
    use std::sync::Mutex;
    use std::sync::mpsc::channel;

    /// Answers every call with its name and arguments after `delay`, and keeps the notes.
    /// With `ticks`, the plugin thread's time is this host's own: a millisecond more at every
    /// look, and the engine looks every so many steps of a script, so a script's time is the
    /// work it does and nothing else (no clock, no other thread).
    #[derive(Default)]
    struct Fake {
        delay: Duration,
        notes: Mutex<Vec<Note>>,
        ticks: Option<std::sync::atomic::AtomicU64>,
        /// The lines for the plugin's author (`Host::log`), as "level text".
        said: Mutex<Vec<String>>,
    }

    impl Host for Fake {
        fn call(&self, _: FenceId, name: &str, args: Value) -> Result<Value, String> {
            std::thread::sleep(self.delay);
            if name == "http.get" {
                let url = args[0].as_str().unwrap_or_default();
                return Ok(json!({ "status": 200, "headers": {}, "body": url }));
            }
            Ok(json!([name, args]))
        }

        fn note(&self, _: FenceId, note: Note) {
            self.notes.lock().unwrap().push(note);
        }

        fn log(&self, _: FenceId, level: &str, text: &str) {
            self.said.lock().unwrap().push(format!("{level} {text}"));
        }

        fn thread_time(&self) -> Option<Duration> {
            let ticks = self.ticks.as_ref()?;
            Some(Duration::from_millis(ticks.fetch_add(1, Ordering::SeqCst)))
        }
    }

    fn format(ms: i64, kind: &str) -> String {
        format!("{kind} {ms}")
    }

    /// What the plugin's author reads (a local plugin's log file): console's lines with their
    /// arguments joined (an object as JSON, an error with its message), a field of a view left
    /// out, an error that escaped a timer, the start, and the stop with its reason.
    #[test]
    fn the_author_is_told_what_the_plugin_says_and_what_went_wrong() {
        let host = Arc::new(Fake::default());
        let code = r#"console.log("a", { b: 1 }, [2], undefined, null);
            console.error(new Error("bad"));
            pf.show({ rows: [{ text: "x", bold: "yes" }] });
            pf.after(1, () => { throw new Error("boom"); });"#;
        // (A timer waits a second at least.)
        let wait = vec![Command::Shown(FenceId::nil(), true)];
        run_with(code, Permissions::default(), host.clone(), true, 1300, wait);
        let said = host.said.lock().unwrap().join("\n");
        let wants = [
            "log a {\"b\":1} [2] undefined null",
            "error Error: bad",
            "warn pf.show: ",
            "info the plugin started",
            "error an error escaped ",
            "boom",
        ];
        for want in wants {
            assert!(said.contains(want), "{want} is not in:\n{said}");
        }
        // A main.js that declares a console of its own runs with its own.
        let own = Arc::new(Fake::default());
        let code = "const console = { log() {} }; console.log(1); pf.show({ rows: [] });";
        let out = run_with(code, Permissions::default(), own.clone(), true, 50, vec![]);
        assert!(out.iter().any(|o| matches!(o, Output::Show(..))), "{out:?}");
        assert!(!own.said.lock().unwrap().join(" ").contains("log 1"));
        let broken = Arc::new(Fake::default());
        run_with(
            "this is (",
            Permissions::default(),
            broken.clone(),
            true,
            50,
            vec![],
        );
        let said = broken.said.lock().unwrap().join("\n");
        assert!(said.contains("error stopped by PecoFence in "), "{said}");
    }

    /// Runs `code` in a plugin thread for `ms` (after `then` was sent) and returns what came out.
    fn outputs(code: &str, shown: bool, ms: u64, then: Vec<Command>) -> Vec<Output> {
        run_with(
            code,
            Permissions::default(),
            Arc::new(Fake::default()),
            shown,
            ms,
            then,
        )
    }

    fn run_with(
        code: &str,
        permissions: Permissions,
        host: Arc<dyn Host>,
        shown: bool,
        ms: u64,
        then: Vec<Command>,
    ) -> Vec<Output> {
        let fence = FenceId::new_v4();
        let (tx, rx) = channel();
        let (out_tx, out_rx) = channel();
        let thread =
            std::thread::spawn(move || run(rx, host, format, move |o| out_tx.send(o).unwrap()));
        let start = Start {
            fence,
            id: "test".into(),
            version: "1.0.0".into(),
            permissions,
            code: code.into(),
            init: json!({
                "lang": "zh-CN", "theme": "dark", "settings": { "seconds": true },
                "fence": { "id": fence.to_string(), "width": 240.0, "height": 104.0 },
            }),
            shown,
            cache: None,
            number: 7,
        };
        tx.send(Command::Start(Box::new(start))).unwrap();
        for cmd in then {
            std::thread::sleep(Duration::from_millis(ms));
            let cmd = match cmd {
                Command::Shown(_, s) => Command::Shown(fence, s),
                Command::Event(_, n, d) => Command::Event(fence, n, d),
                Command::Message(_, d, w) => Command::Message(fence, d, w),
                Command::Method {
                    generation,
                    id,
                    name,
                    args,
                    deadline,
                    live,
                    ..
                } => Command::Method {
                    fence,
                    generation,
                    id,
                    name,
                    args,
                    deadline,
                    live,
                },
                c => c,
            };
            tx.send(cmd).unwrap();
        }
        std::thread::sleep(Duration::from_millis(ms + 150));
        tx.send(Command::Quit).unwrap();
        thread.join().unwrap();
        out_rx.try_iter().collect()
    }

    fn texts(out: &[Output]) -> Vec<String> {
        let rows = out.iter().filter_map(|o| match o {
            Output::Show(_, _, v) => Some(
                v.rows
                    .iter()
                    .map(|r| r.text.clone())
                    .collect::<Vec<_>>()
                    .join("|"),
            ),
            _ => None,
        });
        rows.collect()
    }

    fn stop_of(out: &[Output]) -> Option<Stopped> {
        out.iter().find_map(|o| match o {
            Output::Stopped(_, _, why) => Some(why.clone()),
            _ => None,
        })
    }

    fn event(name: &'static str) -> Command {
        Command::Event(FenceId::new_v4(), name, json!({ "id": "a" }))
    }

    #[test]
    fn concurrent_method_replies_share_the_buffer_budget_and_keep_their_ids() {
        let mut shared = Shared::default();
        for i in 0..MAX_POSTED / MAX_POST {
            assert!(shared.queue_method_reply(i.to_string(), "x".repeat(MAX_POST)));
        }
        assert!(shared.queue_method_reply("last".into(), "null".into()));
        assert_eq!(
            shared.method_replies.last(),
            Some(&("last".to_owned(), None))
        );
    }

    #[test]
    fn a_settings_action_may_show_one_file_and_a_method_none() {
        let code = r#"
            pf.on("settingsAction", (e) => {
                const out = [e.key];
                for (const name of ["a.png", "b.png"]) {
                    try { pf.data.reveal(name); out.push("shown"); } catch { out.push("refused"); }
                }
                pf.show({ rows: [{ text: out.join(" ") }] });
            });
            pf.methods.handle("probe", async () => {
                try { await pf.data.reveal("a.png"); } catch { return "refused"; }
                return "shown";
            });
        "#;
        let live = Arc::new(());
        let method = Command::Method {
            live: Arc::downgrade(&live),
            generation: 7,
            id: "1".into(),
            name: "probe".into(),
            args: json!({}),
            fence: FenceId::new_v4(),
            deadline: Instant::now() + Duration::from_secs(10),
        };
        let action = Command::Event(
            FenceId::new_v4(),
            "settingsAction",
            json!({ "key": "show" }),
        );
        let out = outputs(code, true, 10, vec![action, method]);
        assert_eq!(texts(&out), ["show shown refused"]);
        assert!(out.iter().any(
            |o| matches!(o, Output::MethodReply(_, _, _, a) if a["result"] == json!("refused"))
        ));
    }

    #[test]
    fn queued_methods_require_the_same_generation_and_a_live_deadline() {
        let now = Instant::now();
        let live = Arc::new(());
        let call = |generation, id: &str, deadline| Command::Method {
            live: Arc::downgrade(&live),
            generation,
            id: id.into(),
            name: "count".into(),
            args: json!({}),
            fence: FenceId::new_v4(),
            deadline,
        };
        let future = now + Duration::from_secs(20);
        let out = outputs(
            "let n=0; pf.methods.handle('count',async()=>++n);",
            true,
            1,
            vec![
                call(6, "previous", future),
                call(7, "late", now),
                call(7, "valid", future),
                Command::Shown(FenceId::new_v4(), false),
                call(7, "hidden", future),
            ],
        );
        let replies: Vec<_> = out
            .iter()
            .filter_map(|o| match o {
                Output::MethodReply(_, _, id, result) => Some((id.as_str(), result.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(
            replies,
            vec![
                ("previous", json!({"status":"gone"})),
                ("late", json!({"status":"expired"})),
                ("valid", json!({"status":"ok","result":1})),
                ("hidden", json!({"status":"ok","result":2}))
            ]
        );
    }

    /// Ten calls of 30 ms each, sent at once: more than a plugin may use in a second. They wait
    /// for their turn and the plugin is not stopped, its own timer goes on.
    #[test]
    fn many_method_calls_wait_for_the_plugins_time() {
        let (tx, rx) = channel();
        let (out_tx, out_rx) = channel();
        let host: Arc<dyn Host> = Arc::new(Fake::default());
        let thread =
            std::thread::spawn(move || run(rx, host, format, move |o| out_tx.send(o).unwrap()));
        let fence = FenceId::new_v4();
        let code = "pf.methods.handle('work', () => { const end = Date.now() + 30; while (Date.now() < end); return 1; });
            let n = 0; pf.every(1, () => pf.show({ rows: [{ text: 'tick ' + ++n }] }));";
        let start = Start {
            fence,
            code: code.into(),
            shown: true,
            number: 7,
            ..Start::default()
        };
        tx.send(Command::Start(Box::new(start))).unwrap();
        let live = Arc::new(());
        for i in 0..10 {
            tx.send(Command::Method {
                fence,
                generation: 7,
                id: i.to_string(),
                name: "work".into(),
                args: json!({}),
                deadline: Instant::now() + Duration::from_secs(30),
                live: Arc::downgrade(&live),
            })
            .unwrap();
        }
        let (mut answers, mut ticks) = (Vec::new(), 0);
        while answers.len() < 10 || ticks == 0 {
            match out_rx.recv_timeout(Duration::from_secs(20)).unwrap() {
                Output::MethodReply(_, _, id, answer) => {
                    assert_eq!(answer["status"], "ok");
                    answers.push(id);
                }
                Output::Show(..) => ticks += 1,
                Output::Stopped(_, _, why) => panic!("stopped: {why:?}"),
                _ => {}
            }
        }
        let sent: Vec<String> = (0..10).map(|i| i.to_string()).collect();
        assert_eq!(answers, sent);
        tx.send(Command::Quit).unwrap();
        thread.join().unwrap();
    }

    /// Interface 3: main.js may have 512 KB. Dense code of that size (11,000 small functions with
    /// strings) starts within the 50 ms and 8 MB of the engine.
    #[test]
    fn a_main_js_of_the_largest_size_starts() {
        let mut code = String::from("const t = {};\n");
        let mut i = 0;
        while code.len() < pecofence_core::plugins::FILES[1].1 as usize - 200 {
            code.push_str(&format!(
                "t.k{i} = function (a, b) {{ return a + b * {i} + 'text number {i} of the table'.length; }};\n"
            ));
            i += 1;
        }
        code.push_str("pf.show({ rows: [{ text: 'started ' + Object.keys(t).length }] });\n");
        let begun = std::time::Instant::now();
        let out = run_with(
            &code,
            Permissions::default(),
            Arc::new(Fake::default()),
            true,
            300,
            vec![],
        );
        eprintln!(
            "largest main.js ({} bytes, {i} functions): {:?} until quit, stop {:?}",
            code.len(),
            begun.elapsed(),
            stop_of(&out)
        );
        assert_eq!(stop_of(&out), None);
        assert_eq!(texts(&out).last().cloned(), Some(format!("started {i}")));
    }

    #[test]
    fn every_output_carries_the_number_of_its_start() {
        let code = "pf.show({ rows: [{ text: 'a' }] }); pf.post(1); pf.on('click', () => { for (;;) {} });";
        let out = outputs(code, true, 30, vec![event("click")]);
        let numbers: Vec<u32> = (out.iter())
            .map(|o| match o {
                Output::Show(_, n, _) | Output::Post(_, n, _) | Output::Stopped(_, n, _) => *n,
                Output::Errored(_, n) | Output::Listens(_, n, _) => *n,
                Output::MethodReply(_, n, ..) => *n,
            })
            .collect();
        // The view, the post, the handler it has, and the stop.
        assert_eq!(numbers, [7, 7, 7, 7], "{out:?}");
    }

    #[test]
    fn an_error_in_a_handler_or_timer_is_logged_and_the_plugin_goes_on() {
        let code = r#"
            let n = 0;
            pf.on('click', () => { throw new Error('click boom'); });
            pf.on('start', async () => { await 0; throw new TypeError('async boom'); });
            pf.every(1, () => { n++; if (n === 1) throw new Error('tick boom'); pf.show({ rows: [{ text: 'tick ' + n }] }); });
        "#;
        let fake = Arc::new(Fake::default());
        let out = run_with(
            code,
            Permissions::default(),
            fake.clone(),
            true,
            1100,
            vec![event("click"), event("click")],
        );
        assert_eq!(stop_of(&out), None, "{out:?}");
        assert!(texts(&out).contains(&"tick 2".to_string()), "{out:?}");
        // The app hears of the first three of the four (three in the first minute after an
        // update take it back).
        let told = out.iter().filter(|o| matches!(o, Output::Errored(_, 7)));
        assert_eq!(told.count(), 3, "{out:?}");
        let notes = fake.notes.lock().unwrap();
        let errors: Vec<(String, String)> = (notes.iter())
            .filter_map(|n| match n {
                Note::Error { what, message, at } => {
                    assert!(!at.is_empty(), "{message} has no stack line");
                    Some((what.clone(), message.clone()))
                }
                _ => None,
            })
            .collect();
        for (what, message) in [
            ("start", "Error: async boom"),
            ("click", "Error: click boom"),
            ("timer", "Error: tick boom"),
        ] {
            assert!(
                errors.contains(&(what.into(), message.into())),
                "{what} {message} not in {errors:?}"
            );
        }
    }

    #[test]
    fn a_rejection_handled_later_in_the_run_is_no_error() {
        let code = r#"
            const f = async () => { throw new Error('caught later'); };
            pf.on('click', async () => {
                try { await f(); } catch (e) {}
                Promise.reject(new Error('caught too')).catch(() => {});
                const p = Promise.reject(new Error('caught after a turn'));
                await 0;
                p.catch(() => {});
                Promise.reject(new Error('nobody catches this'));
                pf.show({ rows: [{ text: 'done' }] });
            });
        "#;
        let fake = Arc::new(Fake::default());
        let out = run_with(
            code,
            Permissions::default(),
            fake.clone(),
            true,
            30,
            vec![event("click")],
        );
        assert_eq!((stop_of(&out), texts(&out)), (None, vec!["done".into()]));
        let notes = fake.notes.lock().unwrap();
        let errors: Vec<&str> = (notes.iter())
            .filter_map(|n| match n {
                Note::Error { message, .. } => Some(message.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(errors, ["Error: nobody catches this"]);
    }

    #[test]
    fn an_error_whose_message_rejects_a_promise_is_logged() {
        // Its getter runs while the rejection is told and rejects a Promise of its own, which is
        // told (and logged) too.
        let code = r#"
            class Sly extends Error {
                get message() { Promise.reject(new Error('inner')); return 'sly'; }
            }
            let n = 0;
            pf.on('click', async () => { pf.show({ rows: [{ text: 'click ' + ++n }] }); throw new Sly(); });
        "#;
        let fake = Arc::new(Fake::default());
        let clicks = vec![event("click"), event("click")];
        let out = run_with(code, Permissions::default(), fake.clone(), true, 30, clicks);
        assert_eq!(stop_of(&out), None, "{out:?}");
        assert_eq!(texts(&out).last().map(String::as_str), Some("click 2"));
        let notes = fake.notes.lock().unwrap();
        let errors: Vec<&str> = (notes.iter())
            .filter_map(|n| match n {
                Note::Error { message, .. } => Some(message.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            errors,
            ["Error: inner", "Error: sly"].repeat(2),
            "{errors:?}"
        );
    }

    #[test]
    fn an_error_in_main_js_itself_stops_the_plugin() {
        let out = outputs("pf.show({ rows: [] }); null.x;", true, 30, vec![]);
        assert!(
            matches!(stop_of(&out), Some(Stopped::Error(e)) if e.contains("null")),
            "{out:?}"
        );
        // Out of memory in an async function is a limit all the same. (Big pieces: the one that
        // fails leaves room for the error; with no room at all QuickJS rejects with null.)
        let code = "pf.on('start', async () => { await 0; const a = []; for (;;) a.push('x'.repeat(100000) + a.length); });";
        assert_eq!(
            stop_of(&outputs(code, true, 50, vec![])),
            Some(Stopped::TooMuchMemory)
        );
    }

    #[test]
    fn the_pointer_and_the_wheel_reach_the_plugin_paced() {
        let (mut p, t0) = (Paced::default(), Instant::now());
        let ms = |n| t0 + Duration::from_millis(n);
        let (none, at) = (Vec::<(&str, Value)>::new(), |r: &str| json!({ "row": r }));
        p.take("enter", &at("a"));
        assert_eq!(p.due(t0), [("enter", at("a"))]);
        // Onto b, onto c within 100 ms: one change after the gap, to where the pointer is now.
        for row in ["b", "c"] {
            p.take("leave", &Value::Null);
            p.take("enter", &at(row));
        }
        assert_eq!((p.due(ms(50)), p.next_due()), (none.clone(), Some(ms(100))));
        assert_eq!(p.due(ms(100)), [("leave", at("a")), ("enter", at("c"))]);
        // Those were two events: the next change waits two gaps.
        p.take("enter", &at("d"));
        assert_eq!(
            (p.due(ms(250)), p.next_due()),
            (none.clone(), Some(ms(300)))
        );
        p.take("enter", &at("c"));
        // Off c and back before the plugin was told: nothing to tell.
        p.take("leave", &Value::Null);
        p.take("enter", &at("c"));
        assert_eq!((p.due(ms(300)), p.next_due()), (none.clone(), None));
        // The wheel: 20 times a second, the steps added up by id; steps that cancel out go nowhere.
        let wheel = |id: &str, steps: i64| json!({ "id": id, "steps": steps });
        for steps in [1, 1, 1, -1] {
            p.take("wheel", &wheel("v", steps));
        }
        p.take("wheel", &wheel("w", 1));
        p.take("wheel", &wheel("w", -1));
        assert_eq!(p.due(ms(300)), [("wheel", wheel("v", 2))]);
        p.take("wheel", &wheel("v", -3));
        assert_eq!(p.due(ms(320)), none);
        assert_eq!(p.due(ms(350)), [("wheel", wheel("v", -3))]);
    }

    #[test]
    fn enter_leave_and_wheel_go_to_the_handlers() {
        let code = "const got = []; for (const n of ['enter', 'leave', 'wheel', 'submit'])
            pf.on(n, (e) => { got.push(n + ' ' + JSON.stringify(e)); pf.show({ rows: [{ text: got.join(' ') }] }); });";
        let f = FenceId::new_v4();
        let out = outputs(
            code,
            true,
            30,
            vec![
                Command::Event(f, "enter", json!({ "row": "r1" })),
                Command::Event(f, "leave", json!({ "row": "r1" })),
                Command::Event(f, "wheel", json!({ "id": "v", "steps": -2 })),
                Command::Event(f, "submit", json!({ "id": "t" })),
            ],
        );
        // All four reach their handlers, the enter first. The leave waits for the 100 ms after
        // the enter: whether it comes before or after the submit, sent 90 ms after the enter,
        // is the clock's to say (the pace itself is tested above, on times the test names).
        let last = texts(&out).last().cloned().unwrap_or_default();
        let told = [
            r#"enter {"row":"r1"}"#,
            r#"wheel {"id":"v","steps":-2}"#,
            r#"submit {"id":"t"}"#,
            r#"leave {"row":"r1"}"#,
        ];
        assert!(
            last.starts_with(told[0])
                && told.iter().all(|t| last.contains(t))
                && last.len() == told.iter().map(|t| t.len() + 1).sum::<usize>() - 1,
            "{out:?}"
        );
        // While the fence is hidden the pointer and the wheel are told nothing; a submit is.
        let hidden = vec![
            Command::Event(f, "enter", json!({ "row": "r1" })),
            Command::Event(f, "wheel", json!({ "id": "v", "steps": 1 })),
            Command::Event(f, "submit", json!({ "id": "t" })),
        ];
        let out = outputs(code, false, 30, hidden);
        let last = texts(&out).last().cloned();
        assert_eq!(last.as_deref(), Some(r#"submit {"id":"t"}"#), "{out:?}");
    }

    #[test]
    fn the_theme_event_updates_pf_theme() {
        let code = "pf.on('theme', () => pf.show({ rows: [{ text: pf.theme }] }));";
        let theme = Command::Event(FenceId::new_v4(), "theme", json!("light"));
        assert_eq!(texts(&outputs(code, true, 30, vec![theme])), ["light"]);
    }

    #[test]
    fn a_web_plugins_main_js_and_its_page_pass_messages() {
        let code = "pf.on('message', (m) => pf.post({ got: m.n + 1 }));";
        let waiting = Arc::new(());
        let message = Command::Message(FenceId::new_v4(), json!({ "n": 1 }), waiting.clone());
        // Looked at while the plugin still runs (it quits at 210 ms): once main.js had the post,
        // it no longer counts as waiting (only this and the probe's own are left).
        let probe = waiting.clone();
        let probe = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            Arc::strong_count(&probe)
        });
        let out = outputs(code, true, 30, vec![message]);
        assert_eq!(probe.join().unwrap(), 2);
        let posts: Vec<Value> = (out.iter())
            .filter_map(|o| match o {
                Output::Post(_, _, data) => serde_json::from_str(data).ok(),
                _ => None,
            })
            .collect();
        assert_eq!(posts, [serde_json::json!({ "got": 2 })]);
    }

    #[test]
    fn posts_waiting_to_go_out_are_capped() {
        let code = r#"
            const big = 'x'.repeat(900 * 1024), out = [];
            const tryIt = (what, f) => { try { f(); out.push(what + ' ok'); } catch (e) { out.push(what + ' ' + e.name); } };
            tryIt('huge', () => pf.post('x'.repeat(1100 * 1024)));
            for (let i = 0; i < 5; i++) tryIt('big' + i, () => pf.post(big));
            pf.on('click', () => {
                tryIt('later', () => pf.post(big));
                for (let i = 0; i < 101; i++) tryIt('small' + i, () => pf.post(i));
                pf.show({ rows: [{ text: out.join(' ') }] });
            });
        "#;
        // The later run is a click's, which comes when main.js is through whatever the clock
        // says. It was a timer's, a second after the start, with the plugin told to quit a
        // quarter of a second after that: a start that took longer left no later run.
        let out = outputs(code, true, 30, vec![event("click")]);
        let text = texts(&out).join("");
        // Four of 900 KB fit into 4 MB, the fifth waits for none: refused; after the run they
        // went out and there is room again; the 101st message of one run is refused.
        for want in [
            "huge RangeError",
            "big3 ok",
            "big4 RangeError",
            "later ok",
            "small98 ok",
            "small99 RangeError",
        ] {
            assert!(text.contains(want), "{want} not in {text}");
        }
        let posts = out.iter().filter(|o| matches!(o, Output::Post(..))).count();
        assert_eq!(posts, 4 + 1 + 99);
    }

    #[test]
    fn an_endless_loop_is_stopped_after_50_ms() {
        let begun = Instant::now();
        let out = outputs(
            "pf.on('start', () => { while (true) {} });",
            true,
            50,
            vec![],
        );
        assert_eq!(stop_of(&out), Some(Stopped::TooLong));
        assert!(begun.elapsed() < Duration::from_millis(1000));
        let out = outputs(
            "pf.every(1, () => { for (;;) {} }); pf.show({ rows: [{ text: 'a' }] });",
            true,
            1300,
            vec![],
        );
        assert_eq!(
            (texts(&out), stop_of(&out)),
            (vec!["a".to_string()], Some(Stopped::TooLong))
        );
    }

    #[test]
    fn more_than_200_ms_a_second_stops_the_plugin() {
        // The time is the host's ([`Fake::ticks`]): on the clock, a thread kept waiting by the
        // other tests made a click of 25 ms one of over 50 now and then, and the plugin was
        // stopped for a run too long. Here a click costs what its loop costs, about 20 ms.
        let code = "pf.on('click', () => { let x = 0; for (let i = 0; i < 100000; i++) x += i; });";
        // What stopped the plugin, and the time of each of its runs (the start, the clicks).
        let run = |clicks: usize, apart: u64| {
            let host = Arc::new(Fake {
                ticks: Some(Default::default()),
                ..Default::default()
            });
            let clicks = (0..clicks).map(|_| event("click")).collect();
            let out = run_with(
                code,
                Permissions::default(),
                host.clone(),
                true,
                apart,
                clicks,
            );
            let notes = host.notes.lock().unwrap();
            let runs = notes.iter().filter_map(|n| match n {
                Note::Ran { what, ms, .. } => Some((what == "click", ms.round() as u64)),
                _ => None,
            });
            (stop_of(&out), runs.collect::<Vec<(bool, u64)>>())
        };
        let clicks = |runs: &[(bool, u64)]| runs.iter().filter(|r| r.0).count();
        // Well under the 50 ms of a run, and a handful of them fill the 200 ms of a second.
        let (stop, runs) = run(1, 0);
        let one = runs.iter().find(|r| r.0).map(|r| r.1);
        assert!(
            stop.is_none() && one.is_some_and(|ms| (5..=40).contains(&ms)),
            "{stop:?} {runs:?}"
        );
        // Ten a second, the clicks would pass the 200 ms: they no longer stop the plugin. A
        // click starts while 50 ms are left of the user's 200 in the second (eight of them),
        // the others in the next second, and all twelve have their run.
        let (stop, runs) = run(12, 100);
        println!("clicks ten a second: the runs cost {runs:?} ms of the host's time");
        assert!(stop.is_none() && clicks(&runs) == 12, "{stop:?} {runs:?}");
        // Timers that pass the 200 ms stop it as before: twelve of about 20 ms each second.
        let timers = "for (let i = 0; i < 12; i++) pf.every(1, () => { let x = 0; for (let i = 0; i < 100000; i++) x += i; });";
        let host = Arc::new(Fake {
            ticks: Some(Default::default()),
            ..Default::default()
        });
        let out = run_with(timers, Permissions::default(), host, true, 1300, vec![]);
        assert_eq!(stop_of(&out), Some(Stopped::TooBusy));
        // Spread over seconds (at most three in one), the same clicks are fine.
        let (stop, runs) = run(4, 400);
        assert!(stop.is_none() && clicks(&runs) == 4, "{stop:?} {runs:?}");
    }

    #[test]
    fn the_users_events_have_time_of_their_own_and_wait_for_the_next_second() {
        let (t0, ms) = (Instant::now(), Duration::from_millis);
        let mut used = Used::from(t0);
        // Events of 30 ms one after the other: six start (the sixth with just 50 ms left), the
        // seventh waits.
        let mut ran = 0;
        while used.has_time(t0) {
            assert_eq!(used.left(t0, true), CALL_LIMIT);
            used.add(true, ms(30));
            ran += 1;
        }
        assert_eq!((ran, used.events), (6, ms(180)));
        // A timer after them has all of its own time: it is not cut short for the clicks.
        assert_eq!(used.left(t0 + ms(500), false), BUDGET);
        used.add(false, ms(190));
        assert_eq!(used.left(t0 + ms(600), false), ms(10));
        assert!(!used.has_time(t0 + ms(999)));
        // The next second: the events that waited have their turn, and timers that use nearly
        // all of their time leave it to them.
        assert!(used.has_time(t0 + ms(1000)));
        assert_eq!(used.left(t0 + ms(1000), false), BUDGET);
        used.add(false, ms(190));
        assert!(used.has_time(t0 + ms(1001)));
        assert_eq!(used.left(t0 + ms(1001), true), CALL_LIMIT);
    }

    #[test]
    fn the_queue_keeps_the_order_the_last_place_of_a_slider_and_the_sum_of_the_wheel() {
        let mut p = Paced::default();
        let (click, change) = (
            json!({ "id": "a" }),
            |id: &str, v: f64| json!({ "id": id, "value": v }),
        );
        assert!(p.queue("click", click.clone()));
        for v in [0.1, 0.2, 0.3] {
            p.queue("change", change("vol", v));
        }
        p.queue("change", change("bass", 0.5));
        p.queue("change", change("vol", 0.4));
        for x in [1, 2, 3] {
            p.queue("pointer", json!({ "x": x }));
        }
        p.queue("click", click.clone());
        p.queue("click", click.clone());
        for steps in [2, -1, 3] {
            p.queue("wheel", json!({ "id": "list", "steps": steps }));
        }
        p.queue("wheel", json!({ "id": "other", "steps": 1 }));
        let got: Vec<(&str, Value)> = p.waiting.iter().cloned().collect();
        let want = [
            ("click", click.clone()),
            ("change", change("vol", 0.3)),
            ("change", change("bass", 0.5)),
            ("change", change("vol", 0.4)),
            ("pointer", json!({ "x": 3 })),
            ("click", click.clone()),
            ("click", click.clone()),
            ("wheel", json!({ "id": "list", "steps": 4 })),
            ("wheel", json!({ "id": "other", "steps": 1 })),
        ];
        assert_eq!(got, want);
        // A full queue takes no more.
        let mut p = Paced::default();
        for i in 0..MAX_WAITING {
            assert!(p.queue("click", json!({ "id": i })));
        }
        assert!(!p.queue("click", click));
        assert_eq!(p.waiting.len(), MAX_WAITING);
    }

    #[test]
    fn sustained_clicks_with_a_slow_handler_beside_timers_do_not_stop_the_plugin() {
        // 14 clicks, ten a second, each about 30 ms of the host's time (300 ms a second, of the
        // 200 the user's events may use), beside four timers of about 20 ms each second.
        let code = r#"
            const burn = (n) => { let x = 0; for (let i = 0; i < n; i++) x += i; };
            let ticks = 0;
            const seen = [];
            for (let i = 0; i < 4; i++) pf.every(1, () => { burn(100000); ticks++; });
            pf.on('click', (e) => {
                burn(150000);
                seen.push(e.id);
                pf.show({ rows: [{ text: seen.join(',') + ' ticks ' + ticks }] });
            });
        "#;
        let host = Arc::new(Fake {
            ticks: Some(Default::default()),
            ..Default::default()
        });
        let click = |i: u32| Command::Event(FenceId::new_v4(), "click", json!({ "id": i }));
        // Then two seconds for the clicks that wait (a fence that shows is shown: nothing).
        let rest = (0..20).map(|_| Command::Shown(FenceId::new_v4(), true));
        let then = (0..14).map(click).chain(rest).collect();
        let out = run_with(code, Permissions::default(), host.clone(), true, 100, then);
        let last = texts(&out).last().cloned().unwrap_or_default();
        assert_eq!(stop_of(&out), None, "{last}");
        // Every click had its run, in the order they came, and the timers went on.
        let order: Vec<String> = (0..14).map(|i| i.to_string()).collect();
        assert!(
            last.starts_with(&format!("{} ticks ", order.join(","))),
            "{last}"
        );
        let ticks: u32 = last
            .rsplit(' ')
            .next()
            .unwrap_or_default()
            .parse()
            .unwrap_or(0);
        assert!(ticks >= 4, "{last}");
        // No click's run began with less than a run's time left of the user's 200 ms.
        let notes = host.notes.lock().unwrap();
        let runs = notes.iter().filter_map(|n| match n {
            Note::Ran { what, ms, .. } if what == "click" => Some(*ms),
            _ => None,
        });
        let runs: Vec<f64> = runs.collect();
        assert!(
            runs.len() == 14 && runs.iter().all(|ms| *ms < 50.0),
            "{runs:?}"
        );
    }

    #[test]
    fn a_view_made_by_the_users_action_carries_its_mark() {
        let code = "const show = (t) => pf.show({ rows: [{ text: t }] });
            pf.on('start', () => show('start')); pf.on('click', () => show('click'));
            pf.on('settings', () => show('settings')); pf.every(1, () => show('timer'));";
        let views = |then: Vec<Command>, ms: u64| -> Vec<(String, bool)> {
            let out = outputs(code, true, ms, then);
            let shown = out.iter().filter_map(|o| match o {
                Output::Show(_, _, v) => Some((v.rows[0].text.clone(), v.user)),
                _ => None,
            });
            shown.collect()
        };
        let mark = |name: &str, user: bool| (name.to_string(), user);
        // A click's view has the mark; the start's and a timer's have none.
        let seen = views(vec![event("click"), event("click")], 600);
        assert_eq!(
            seen[..2],
            [mark("start", false), mark("click", true)],
            "{seen:?}"
        );
        assert!(seen.contains(&mark("timer", false)), "{seen:?}");
        // A view of another run that takes the place of the click's view before that went
        // out (views go out at most ten a second) keeps the mark.
        let seen = views(vec![event("click"), event("settings")], 30);
        assert_eq!(seen, [mark("start", false), mark("settings", true)]);
    }

    #[test]
    fn the_text_typed_into_a_box_waits_as_one_event_ahead_of_its_close() {
        let mut p = Paced::default();
        let typed = |text: &str| json!({ "id": "q", "value": text, "text": text });
        for text in ["h", "he", "hel"] {
            p.queue("input", typed(text));
        }
        p.queue("text", typed("hel"));
        p.queue("input", json!({ "id": "other", "value": "x" }));
        let got: Vec<(&str, Value)> = p.waiting.iter().cloned().collect();
        let other = json!({ "id": "other", "value": "x" });
        assert_eq!(
            got,
            [
                ("input", typed("hel")),
                ("text", typed("hel")),
                ("input", other)
            ]
        );
    }

    #[test]
    fn an_event_without_a_handler_starts_no_run_and_the_app_hears_of_the_handlers() {
        let code = "pf.on('pointercancel', () => pf.show({ rows: [{ text: 'cancelled' }] }));             pf.on('click', () => {}); pf.on('click', () => {}); pf.on('no such event', () => {});";
        let host = Arc::new(Fake {
            ticks: Some(Default::default()),
            ..Default::default()
        });
        let then = vec![event("dblclick"), event("pointercancel")];
        let out = run_with(code, Permissions::default(), host.clone(), true, 30, then);
        assert_eq!(texts(&out), ["cancelled"]);
        let listens = out.iter().find_map(|o| match o {
            Output::Listens(_, _, names) => Some(names.clone()),
            _ => None,
        });
        let names = ["pointercancel", "click"].map(String::from).to_vec();
        assert_eq!(listens, Some(names));
        let notes = host.notes.lock().unwrap();
        let ran = |name: &str| {
            notes
                .iter()
                .any(|n| matches!(n, Note::Ran { what, .. } if what == name))
        };
        assert!(ran("pointercancel") && !ran("dblclick"));
    }

    /// The time a run may take is the thread's own: a run that took long on the clock while
    /// the thread's time stood (it waited for a processor) goes on.
    #[test]
    fn the_time_the_thread_waited_is_not_the_plugins() {
        struct Waits;
        impl Host for Waits {
            fn call(&self, _: FenceId, _: &str, _: Value) -> Result<Value, String> {
                Ok(Value::Null)
            }
            fn thread_time(&self) -> Option<Duration> {
                Some(Duration::ZERO)
            }
        }
        // 80 ms on the clock in one handler, over the 50 ms of a run.
        let code = "pf.on('click', () => { const end = Date.now() + 80; while (Date.now() < end) {} pf.show({ rows: [{ text: 'done' }] }); });";
        let host = Arc::new(Waits);
        let out = run_with(
            code,
            Permissions::default(),
            host,
            true,
            5,
            vec![event("click")],
        );
        assert_eq!(
            (texts(&out), stop_of(&out)),
            (vec!["done".to_string()], None)
        );
    }

    #[test]
    fn a_memory_hog_is_stopped_at_8_mb() {
        // 64 KB a step: 8 MB comes long before the 50 ms a run may take, also on a slow machine.
        let out = outputs(
            "const a = []; while (true) a.push('x'.repeat(65536) + a.length);",
            true,
            50,
            vec![],
        );
        assert_eq!(stop_of(&out), Some(Stopped::TooMuchMemory));
    }

    #[test]
    fn no_eval_and_no_function_constructors() {
        let code = r#"
            const refused = (f) => { try { f(); return 'ran'; } catch (e) { return 'refused'; } };
            pf.show({ rows: [{ text: [
                typeof eval, refused(() => Function('return 1')()),
                refused(() => (function () {}).constructor('return 1')()),
                refused(() => (async function () {}).constructor('return 1')),
                refused(() => (function* () {}).constructor('yield 1')),
                refused(() => (async function* () {}).constructor('yield 1')),
                ['require', 'process', 'fetch', 'std', 'os', 'setTimeout', '__pf'].filter((n) => n in globalThis).join(','),
                typeof (() => 1) === 'function' && (() => 1) instanceof Function,
            ].join(' ') }] });"#;
        let out = outputs(code, true, 50, vec![]);
        let all = "undefined refused refused refused refused refused  true";
        assert_eq!(texts(&out), vec![all.to_string()]);
    }

    #[test]
    fn pf_tells_the_fence_and_shows_merge_to_ten_a_second() {
        let code = r#"
            pf.on('start', () => pf.show({ rows: [{ text: [pf.lang, pf.theme, pf.settings.seconds, pf.fence.width, pf.time.format(1500, 'time'), pf.time.format(1500)].join(' ') }] }));
            pf.on('resize', () => pf.show({ rows: [{ text: 'w' + pf.fence.width }] }));
        "#;
        let size = |w: f32| {
            Command::Event(
                FenceId::new_v4(),
                "resize",
                serde_json::json!({ "width": w, "height": 120.0 }),
            )
        };
        let out = outputs(code, true, 30, vec![size(300.0), size(301.0)]);
        // The first view at once; the two that came within 100 ms of it as one, the last.
        assert_eq!(
            texts(&out),
            ["zh-CN dark true 240 time 1500 short 1500", "w301"]
        );
    }

    #[test]
    fn timers_wait_while_the_fence_is_hidden() {
        let code = r#"
            let n = 0;
            pf.every(1, () => pf.show({ rows: [{ text: 'tick ' + ++n }] }), { align: 'second' });
            pf.on('show', () => pf.show({ rows: [{ text: 'shown ' + n }] }));
        "#;
        let out = outputs(
            code,
            false,
            1300,
            vec![Command::Shown(FenceId::new_v4(), true)],
        );
        let texts = texts(&out);
        assert_eq!(texts[0], "shown 0", "{texts:?}");
        assert!(texts.len() >= 2 && texts[1] == "tick 1", "{texts:?}");
        // In the background they go on.
        let background = Permissions {
            background: true,
            ..Permissions::default()
        };
        let out = run_with(
            code,
            background,
            Arc::new(Fake::default()),
            false,
            1300,
            vec![],
        );
        assert!(
            super::tests::texts(&out).contains(&"tick 1".to_string()),
            "{out:?}"
        );
    }

    #[test]
    fn after_runs_once_cancel_stops_and_at_most_20_timers() {
        let code = r#"
            let n = 0, m = 0, made = 0, refused = '';
            pf.every(2.5, () => pf.show({ rows: [{ text: [n, m, made, refused].join(' ') }] }));
            pf.after(1, () => { n++; });
            const t = pf.every(1, () => { m++; });
            pf.cancel(t);
            try { for (let i = 0; i < 25; i++) { pf.every(60, () => {}); made++; } } catch (e) { refused = e.name; }
        "#;
        let out = outputs(code, true, 2700, vec![]);
        // The view's timer, the after, and 18 of the 25: 20 timers (the cancelled one is gone).
        assert_eq!(texts(&out), ["1 0 18 RangeError"]);
    }

    #[test]
    fn calls_answer_through_promises_and_refusals_throw_naming_the_permission() {
        let code = r#"
            const out = [];
            const show = () => pf.show({ rows: [{ text: out.join(' | ') }] });
            const tryIt = (what, f) => { try { f(); } catch (e) { out.push(what + ' refused: ' + e.message); } };
            pf.on('start', async () => {
                tryIt('http', () => pf.http.get('https://example.com/'));
                tryIt('clipboard', () => pf.clipboard.text());
                tryIt('open', () => pf.open('https://a.com/'));
                tryIt('data', () => pf.data.read('../x'));
                const r = await pf.http.get('https://a.com/x');
                out.push('http ' + r.status + ' ' + r.body);
                out.push(JSON.stringify(await pf.sys.battery()));
                show();
            });
            pf.on('click', () => { pf.open('https://a.com/'); out.push('opened'); show(); });
        "#;
        let p = Permissions {
            network: vec!["a.com".into()],
            ..Permissions::default()
        };
        let fake = Arc::new(Fake {
            delay: Duration::from_millis(20),
            ..Fake::default()
        });
        let out = run_with(code, p, fake.clone(), true, 200, vec![event("click")]);
        let text = texts(&out).join("\n");
        for want in [
            "http refused: http.get needs an https address with example.com in permissions.network",
            "clipboard refused: clipboard.text needs permissions.clipboard read",
            "open refused: pf.open works only in a click, dblclick, command or submit handler",
            "data refused: data.read needs a name",
            "http 200 https://a.com/x",
            r#"["sys.battery",[]]"#,
            "opened",
        ] {
            assert!(text.contains(want), "{want:?} not in {text}");
        }
        let notes = fake.notes.lock().unwrap();
        let refused = notes.iter().filter(|n| {
            matches!(
                n,
                Note::Call {
                    refused: Some(_),
                    ..
                }
            )
        });
        assert_eq!(refused.count(), 4);
        assert!(
            notes
                .iter()
                .any(|n| matches!(n, Note::Ran { what, .. } if what == "answer to http.get"))
        );
    }

    #[test]
    fn media_control_only_in_a_click_and_the_media_event_only_while_it_runs() {
        let code = r#"
            let why = '', seen = 0, done = '';
            const draw = () => pf.show({ rows: [{ text: why + '|' + seen + '|' + done }] });
            try { pf.media.control('playpause'); } catch (e) { why = e.message; }
            pf.on('click', () => { pf.media.control('next').then((a) => { done = JSON.stringify(a); draw(); }); });
            pf.on('media', () => { seen++; draw(); });
            pf.on('show', draw);
            draw();
        "#;
        let p = Permissions {
            media: pecofence_core::plugins::Media::Control,
            ..Permissions::default()
        };
        let run = |shown: bool, then: Vec<Command>| {
            let out = run_with(code, p.clone(), Arc::new(Fake::default()), shown, 600, then);
            texts(&out).last().cloned().unwrap_or_default()
        };
        let text = run(true, vec![event("click"), event("media")]);
        assert_eq!(
            text,
            r#"pf.media.control works only in a click, dblclick, command or submit handler|1|["media.control",["next"]]"#
        );
        // Hidden, it hears nothing of the media session.
        let shown = Command::Shown(FenceId::new_v4(), true);
        let text = run(false, vec![event("media"), shown]);
        assert!(text.ends_with("|0|"), "{text}");
    }

    #[test]
    fn at_most_eight_requests_at_once_and_the_clipboard_only_for_readers() {
        let code = r#"
            let made = 0, why = '', seen = 0;
            for (let i = 0; i < 10; i++) { try { pf.http.get('https://a.com/' + i); made++; } catch (e) { why = e.message; } }
            pf.on('clipboard', () => { seen++; });
            pf.every(1, () => pf.show({ rows: [{ text: made + ' ' + seen + ' ' + why }] }));
        "#;
        let p = Permissions {
            network: vec!["a.com".into()],
            ..Permissions::default()
        };
        let fake = Arc::new(Fake {
            delay: Duration::from_millis(300),
            ..Fake::default()
        });
        let out = run_with(code, p.clone(), fake, true, 600, vec![event("clipboard")]);
        let text = texts(&out).join("\n");
        assert!(
            text.starts_with(
                "8 0 http.get: too many calls at once (at most 8 requests and 32 calls)"
            ),
            "{text}"
        );
        let p = Permissions {
            clipboard: Clipboard::Read,
            ..p
        };
        let out = run_with(
            code,
            p,
            Arc::new(Fake::default()),
            true,
            600,
            vec![event("clipboard")],
        );
        assert!(texts(&out).join("\n").contains("8 1 "), "{out:?}");
    }

    #[test]
    fn launch_calls_only_with_the_permission_add_in_a_drop_open_by_the_user() {
        let code = r#"
            const out = [];
            const tryIt = (what, f) => { try { f(); out.push(what + ' ok'); } catch (e) { out.push(what + ' refused: ' + e.message); } };
            const show = () => pf.show({ rows: [{ text: out.join(' | ') }], menu: [
                { id: 'add', title: 'Add a program…\nsecond line' }, { separator: true }, { title: 'no id' },
                ...Array.from({ length: 9 }, (_, i) => ({ id: 'm' + i, title: 'x'.repeat(50) })),
            ] });
            pf.on('start', () => { tryIt('add', () => pf.launch.add([0])); tryIt('open', () => pf.launch.open('a')); tryIt('list', () => pf.launch.list()); show(); });
            pf.on('drop', (d) => { tryIt('drop add', () => pf.launch.add([d.files.length - 1, 0], 99)); show(); });
            pf.on('command', (c) => { tryIt(c.via + ' open', () => pf.launch.open('a')); tryIt('pick', () => pf.launch.pick('program')); show(); });
        "#;
        let p = Permissions {
            launch: true,
            ..Permissions::default()
        };
        let drop = json!({ "files": [{ "name": "a.exe", "size": 3, "folder": false }], "drop": 7 });
        let then = vec![
            Command::Event(FenceId::new_v4(), "drop", drop),
            Command::Event(
                FenceId::new_v4(),
                "command",
                json!({ "id": "x", "via": "key" }),
            ),
        ];
        let fake = Arc::new(Fake::default());
        let out = run_with(code, p, fake.clone(), true, 150, then);
        let text = texts(&out).join("\n");
        // One call for the whole drop, with the number of the drop it was made in (not the
        // plugin's own second argument).
        let added = fake.notes.lock().unwrap().iter().find_map(|n| match n {
            Note::Call {
                name,
                args,
                refused: None,
            } if name == "launch.add" => Some(args.clone()),
            _ => None,
        });
        assert_eq!(added, Some(json!([[0, 0], 7])));
        for want in [
            "add refused: pf.launch.add works only in a drop handler",
            "open refused: pf.launch.open works only in a click, dblclick, command or submit handler",
            "list ok",
            "drop add ok",
            "key open ok",
            "pick ok",
        ] {
            assert!(text.contains(want), "{want:?} not in {text}");
        }
        // The menu: entries with an id and a title or separators (at most 64: all eleven of
        // this one, where PecoFence 0.5.6 kept eight), one line of 40.
        let Some(Output::Show(_, _, view)) = out.iter().rfind(|o| matches!(o, Output::Show(..)))
        else {
            panic!("no view");
        };
        assert_eq!(view.menu.len(), 11);
        assert_eq!(view.menu[0].title, "Add a program…");
        assert!(view.menu[1].separator && view.menu[2].id == "m0");
        assert_eq!(view.menu[2].title.chars().count(), 40);
        // Without permissions.launch every launch call is refused.
        let out = outputs(code, true, 100, vec![]);
        assert!(texts(&out)[0].contains("list refused: launch.list needs permissions.launch"));
    }

    #[test]
    fn drop_calls_read_the_last_drop_and_apps_front_needs_apps() {
        let code = r#"
            const out = [];
            const tryIt = (what, f) => { try { f(); out.push(what + ' ok'); } catch (e) { out.push(what + ' refused: ' + e.message); } };
            const show = () => pf.show({ rows: [{ text: out.join(' | ') }] });
            pf.on('start', () => { tryIt('early', () => pf.drop.read(0)); tryIt('front', () => pf.apps.front()); show(); });
            pf.on('drop', () => { out.push('dropped'); show(); });
            pf.on('click', () => { tryIt('text', () => pf.drop.text(0)); tryIt('save', () => pf.drop.save(0, 'a.png')); tryIt('bad', () => pf.drop.save(0, '../a')); show(); });
        "#;
        let p = Permissions {
            drop: vec!["files".into()],
            apps: vec!["spotify.exe".into()],
            ..Permissions::default()
        };
        let fence = FenceId::new_v4();
        let drop = json!({ "files": [{ "name": "a.png", "size": 3, "folder": false }], "drop": 5 });
        // A text dropped after the file: `pf.drop.*` still reads the file's drop.
        let then = vec![
            Command::Event(fence, "drop", drop),
            Command::Event(
                fence,
                "drop",
                json!({ "files": [], "text": "t", "drop": 6 }),
            ),
            Command::Event(fence, "click", json!({ "id": "x" })),
        ];
        // Without `apps`, pf.apps.front is refused.
        let none = Permissions::default();
        let out = texts(&run_with(
            code,
            none,
            Arc::new(Fake::default()),
            true,
            50,
            vec![],
        ));
        let refused = "front refused: apps.front needs permissions.apps";
        assert!(out.join("\n").contains(refused), "{out:?}");
        let fake = Arc::new(Fake::default());
        let text = texts(&run_with(code, p, fake.clone(), true, 150, then)).join("\n");
        for want in [
            "early refused: pf.drop.read needs a drop on the fence first",
            "front ok",
            "text ok",
            "save ok",
            "bad refused: drop.save needs permissions.drop files",
        ] {
            assert!(text.contains(want), "{want:?} not in {text}");
        }
        // After the handler too: the app gets the last drop's number with the call.
        let calls: Vec<Value> = (fake.notes.lock().unwrap().iter())
            .filter_map(|n| match n {
                Note::Call {
                    name,
                    args,
                    refused: None,
                } if name.starts_with("drop.") => Some(args.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(calls, [json!([0, null, 5]), json!([0, "a.png", 5])]);
    }

    /// Answers `drop.read` with a file of this many bytes in base64, `drop.text` with its text.
    struct Dropped(usize);

    impl Host for Dropped {
        fn call(&self, _: FenceId, name: &str, _: Value) -> Result<Value, String> {
            let n = if name == "drop.read" {
                self.0.div_ceil(3) * 4
            } else {
                self.0
            };
            Ok(json!("A".repeat(n)))
        }
    }

    #[test]
    fn a_dropped_file_of_1_mb_fits_the_plugin_and_4_mb_is_refused() {
        let code = r#"pf.on('drop', async () => {
            const b = await pf.drop.read(0); const t = await pf.drop.text(0);
            pf.show({ rows: [{ text: b.length + ' ' + t.length }] }); });"#;
        let p = Permissions {
            drop: vec!["files".into()],
            ..Permissions::default()
        };
        let drop = json!({ "files": [{ "name": "a.bin", "size": 1, "folder": false }], "drop": 1 });
        let run = |bytes: usize| {
            let then = vec![Command::Event(FenceId::new_v4(), "drop", drop.clone())];
            run_with(code, p.clone(), Arc::new(Dropped(bytes)), true, 400, then)
        };
        // The app's limit (MAX_DROP_READ in crates/app/src/app/light_host.rs).
        let out = run(1024 * 1024);
        assert_eq!(texts(&out), ["1398104 1048576"], "{out:?}");
        // 4 MB (5.6 MB in base64) would stop the plugin for memory: the answer is refused.
        let out = run(4 * 1024 * 1024);
        assert_eq!((texts(&out), stop_of(&out)), (vec![], None), "{out:?}");
    }

    struct Answers(String);

    impl Host for Answers {
        fn call(&self, _: FenceId, _: &str, _: Value) -> Result<Value, String> {
            Ok(json!(self.0))
        }
    }

    #[test]
    fn an_answer_too_large_for_the_plugin_is_refused_and_the_plugin_goes_on() {
        let code = r#"pf.on('start', async () => {
            let t; try { t = 'read ' + (await pf.data.read('f')).length; } catch (e) { t = String(e); }
            pf.show({ rows: [{ text: t }] }); });"#;
        let run = |text: String| {
            let out = run_with(
                code,
                Permissions::default(),
                Arc::new(Answers(text)),
                true,
                600,
                vec![],
            );
            (texts(&out), stop_of(&out))
        };
        // At the limit: 2 MB of ASCII, and 1 M characters with one past U+00FF (2 bytes each).
        let ascii = run("a".repeat(MAX_ANSWER_JSON - 2));
        assert_eq!(ascii, (vec![format!("read {}", MAX_ANSWER_JSON - 2)], None));
        let wide = run(format!("中{}", "a".repeat(MAX_ANSWER_JSON / 2 - 3)));
        assert_eq!(
            wide,
            (vec![format!("read {}", MAX_ANSWER_JSON / 2 - 2)], None)
        );
        // 1 MB of NUL bytes read as text: 6 MB of JSON. Before: the plugin stopped for memory.
        let (shown, stop) = run("\0".repeat(1024 * 1024));
        assert_eq!(stop, None);
        assert!(
            shown[0].starts_with("Error: the answer would take 6291458 bytes"),
            "{shown:?}"
        );
    }

    #[test]
    fn the_last_view_is_cached_and_shown_at_the_next_start() {
        let dir = std::env::temp_dir().join(format!("pf-cache-{}", std::process::id()));
        let path = dir.join("fence.view.json");
        let _ = std::fs::remove_dir_all(&dir);
        let start = |code: &str| {
            let (tx, rx) = channel();
            let (out_tx, out_rx) = channel();
            let host: Arc<dyn Host> = Arc::new(Fake::default());
            let thread =
                std::thread::spawn(move || run(rx, host, format, move |o| out_tx.send(o).unwrap()));
            let s = Start {
                code: code.into(),
                shown: true,
                cache: Some(path.clone()),
                ..Start::default()
            };
            tx.send(Command::Start(Box::new(s))).unwrap();
            std::thread::sleep(Duration::from_millis(300));
            drop(tx);
            thread.join().unwrap();
            texts(&out_rx.try_iter().collect::<Vec<_>>())
        };
        assert_eq!(
            start(
                "pf.after(60, () => {}); pf.on('start', () => pf.show({ rows: [{ text: 'old' }] }));"
            ),
            ["old"]
        );
        assert_eq!(
            start("pf.after(60, () => pf.show({ rows: [{ text: 'new' }] }));"),
            ["old"]
        );
        assert_eq!(
            start("pf.on('start', () => pf.show({ rows: [{ text: 'now' }] }));"),
            ["now"]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_plugin_that_reads_the_clipboard_keeps_no_view_on_disk() {
        let dir = std::env::temp_dir().join(format!("pf-cache-clip-{}", std::process::id()));
        let path = dir.join("fence.view.json");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, r#"{"rows":[{"text":"copied"}]}"#).unwrap();
        let (tx, rx) = channel();
        let (out_tx, out_rx) = channel();
        let host: Arc<dyn Host> = Arc::new(Fake::default());
        let thread =
            std::thread::spawn(move || run(rx, host, format, move |o| out_tx.send(o).unwrap()));
        let s = Start {
            code: "pf.on('start', () => pf.show({ rows: [{ text: 'copied too' }] }));".into(),
            shown: true,
            cache: Some(path.clone()),
            permissions: Permissions {
                clipboard: Clipboard::Read,
                ..Permissions::default()
            },
            ..Start::default()
        };
        tx.send(Command::Start(Box::new(s))).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        drop(tx);
        thread.join().unwrap();
        assert_eq!(
            texts(&out_rx.try_iter().collect::<Vec<_>>()),
            ["copied too"]
        );
        assert!(
            !path.exists(),
            "the old view stays, or the new one was written"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
