//! Named-pipe server for `pecofence-cli`: a listener thread accepts connections, a small pool
//! of connection threads reads one request each, hands it to the UI thread through
//! [`PendingQueue`] + `WM_APP_COMMAND` (the same worker→UI pattern as `fileops.rs`) and writes
//! the reply back. Nothing here touches app state; see `app/ipc.rs` for the UI-thread half.
//!
//! Every blocking pipe operation runs under an [`IoDeadline`]: a client that connects and
//! never sends, or never reads its reply, is cut off after a few seconds instead of holding a
//! thread (and one of the [`MAX_CONNECTIONS`] slots) for ever.
//!
//! The release profile aborts on panic, so no I/O result is ever unwrapped on these threads.

use crate::commands::WM_APP_COMMAND;
use pecofence_ipc::{ErrorCode, IpcError, MAX_REQUEST_BYTES, PROTOCOL_VERSION, Request, Response};
use pecofence_platform::HWND;
use pecofence_platform::pipe::{self, PipeListener, ThreadHandle};
use pecofence_platform::window;
use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::io::AsRawHandle;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Connections served at the same time; anything beyond is told `busy` at once.
const MAX_CONNECTIONS: usize = 8;
/// Plugin calls that may wait for their handlers at the same time: the other connections stay
/// free for every other command.
const MAX_PLUGIN_CALLS: usize = 4;
/// The longest a plugin call waits, whatever `--timeout` says.
const MAX_PLUGIN_WAIT_MS: u32 = 5 * 60 * 1000;
static PLUGIN_CALLS: AtomicUsize = AtomicUsize::new(0);
/// `busy` replies in flight at the same time; further connections are dropped unanswered so a
/// flood cannot grow the thread count without bound.
const MAX_BUSY_REPLIES: usize = 8;
/// Grace on top of the client's own timeout before a connection thread gives up waiting for
/// the UI thread (the client has left by then).
const REPLY_GRACE: Duration = Duration::from_secs(5);
/// A client must deliver its request line within this long after connecting.
const READ_DEADLINE: Duration = Duration::from_secs(10);
/// A client must have read its reply within this long after it was written.
const WRITE_DEADLINE: Duration = Duration::from_secs(5);
/// Once a deadline has passed, how often it repeats the cancel until the operation gives up: a
/// cancel that lands between two reads of one `read_line` finds nothing to abort.
const CANCEL_RETRY: Duration = Duration::from_millis(10);
/// Pause after a failed pipe-instance creation before the listener tries again.
const CREATE_BACKOFF: Duration = Duration::from_millis(100);

/// What the UI thread sends back for a request, and each event of a stream: the reply as it
/// is, or the reply together with what it still needs from the disk (an item's creation time,
/// a shortcut's target). The connection's own thread reads that ([`Reply::ready`]): a busy
/// disk, a share that does not answer or a drive that is asleep then keeps this one client
/// waiting, and the fences go on (the UI thread read it until 0.5.5: one `item list` every two
/// seconds while 6 GB were copied to the desktop stopped it for 0.6 to 1.0 s each time).
pub enum Reply {
    Now(Response),
    Later(Box<dyn FnOnce() -> Response + Send>),
}

impl Reply {
    /// The reply to write. Never called on the UI thread.
    pub fn ready(self) -> Response {
        match self {
            Reply::Now(response) => response,
            Reply::Later(read) => read(),
        }
    }
}

/// A parsed request waiting for the UI thread.
pub struct Pending {
    pub request: Request,
    pub reply: mpsc::Sender<Reply>,
    pub arrived: Instant,
    pub plugin: Option<MethodConnection>,
}

/// Schema checks run on the bounded connection thread. The UI keeps the runtime identity.
pub type MethodWork = Box<dyn FnOnce() -> Option<Response> + Send>;

#[derive(Clone)]
pub struct MethodConnection {
    pub deadline: Instant,
    work: mpsc::Sender<MethodWork>,
    state: Arc<MethodState>,
}

struct MethodState {
    phase: AtomicU8,
    plugin: String,
    method: String,
    selector: String,
    fence: OnceLock<uuid::Uuid>,
}

// Preserve the logging target used by the desktop tests and log filters.
const METHOD_LOG: &str = "pecofence::app::plugin_methods";

impl MethodState {
    fn log_result(&self, response: &Response) {
        let (plugin, method) = (self.plugin.as_str(), self.method.as_str());
        let fence: &dyn std::fmt::Display = match self.fence.get() {
            Some(id) => id,
            None => &self.selector,
        };
        match &response.error {
            None => {
                tracing::debug!(target: METHOD_LOG, plugin, method, %fence, "plugin method: answered")
            }
            Some(e) => {
                tracing::info!(target: METHOD_LOG, plugin, method, %fence, outcome = ?e.code, error = %e.message, "plugin method: failed")
            }
        }
    }
}

/// One of the [`MAX_PLUGIN_CALLS`], given back when the call's connection has its answer.
struct PluginSlot;

impl PluginSlot {
    fn take() -> Option<Self> {
        let more = |n| (n < MAX_PLUGIN_CALLS).then_some(n + 1);
        (PLUGIN_CALLS
            .try_update(Ordering::SeqCst, Ordering::SeqCst, more)
            .ok())
        .map(|_| Self)
    }
}

impl Drop for PluginSlot {
    fn drop(&mut self) {
        PLUGIN_CALLS.fetch_sub(1, Ordering::SeqCst);
    }
}

const QUEUED: u8 = 0;
const DISPATCHED: u8 = 1;
const CLOSED: u8 = 2;

impl MethodConnection {
    fn for_request(request: &Request) -> Option<(Self, mpsc::Receiver<MethodWork>)> {
        let pecofence_ipc::Method::PluginsCall {
            plugin_id,
            method,
            fence,
            ..
        } = &request.method
        else {
            return None;
        };
        let timeout = u64::from(request.timeout_ms.clamp(100, MAX_PLUGIN_WAIT_MS));
        let remaining = request.deadline_uptime_ms.map_or(timeout, |end| {
            timeout.min(end.saturating_sub(window::uptime_ms()))
        });
        let (work, rx) = mpsc::channel();
        Some((
            Self {
                deadline: Instant::now() + Duration::from_millis(remaining),
                work,
                state: Arc::new(MethodState {
                    phase: AtomicU8::new(QUEUED),
                    plugin: plugin_id.clone(),
                    method: method.clone(),
                    selector: fence.clone(),
                    fence: OnceLock::new(),
                }),
            },
            rx,
        ))
    }

    /// Use the canonical ID in the log once the desktop has resolved a title or prefix.
    pub fn resolved_fence(&self, id: uuid::Uuid) {
        let _ = self.state.fence.set(id);
    }

    pub fn active(&self) -> bool {
        Instant::now() < self.deadline && self.state.phase.load(Ordering::Acquire) != CLOSED
    }

    pub fn begin_dispatch(&self) -> bool {
        self.active()
            && self
                .state
                .phase
                .compare_exchange(QUEUED, DISPATCHED, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
    }

    pub fn check(&self, work: MethodWork) {
        let _ = self.work.send(work);
    }

    pub fn respond(&self, result: Result<serde_json::Value, IpcError>) {
        self.check(Box::new(move || Some(result.into())));
    }

    fn wait(self, connection: &File, rx: mpsc::Receiver<MethodWork>) -> Response {
        // The pipe thread alone commits an outcome. A queued reply can still miss
        // the deadline while its schema is being checked.
        enum End {
            Reply(Response),
            Deadline,
            Disconnected,
        }
        let end = loop {
            let left = self.deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break End::Deadline;
            }
            if !pipe::peer_connected(connection) {
                break End::Disconnected;
            }
            match rx.recv_timeout(left.min(Duration::from_millis(100))) {
                Ok(work) => {
                    if let Some(response) = work() {
                        break End::Reply(response);
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break End::Disconnected,
            }
        };
        let old = self.state.phase.swap(CLOSED, Ordering::AcqRel);
        let timeout = || Response::err(IpcError::plugin_timeout(old == DISPATCHED));
        let response = match end {
            End::Reply(response) if Instant::now() < self.deadline => response,
            End::Reply(_) | End::Deadline => timeout(),
            // A broken pipe still gets the wire fallback, without a plugin failure.
            End::Disconnected => return timeout(),
        };
        // The caller can leave during the last receive or a schema check. A renderer
        // can also report expiration just before our own deadline.
        let timed_out = response
            .error
            .as_ref()
            .is_some_and(|e| e.code == ErrorCode::Timeout);
        if !timed_out || pipe::peer_connected(connection) {
            self.state.log_result(&response);
        }
        response
    }
}

pub type PendingQueue = Arc<Mutex<VecDeque<Pending>>>;

pub struct IpcServer {
    name: String,
    stop: Arc<AtomicBool>,
    listener: Option<JoinHandle<()>>,
}

impl IpcServer {
    /// Binds the pipe and starts the listener thread. `None` when the name is taken by another
    /// process (logged; the app runs without IPC until a later try gets the name, see
    /// `App::retry_held`) or the thread could not be started. `again`: this is such a later
    /// try, and a name still taken is no news.
    pub fn start(
        pipe_name: &str,
        control: HWND,
        pending: PendingQueue,
        again: bool,
    ) -> Option<Self> {
        let listener = match PipeListener::bind(pipe_name) {
            Ok(l) => l,
            Err(error) if again => {
                tracing::debug!(target: "pecofence::ipc", %error, "pipe name still taken");
                return None;
            }
            Err(error) => {
                tracing::warn!(target: "pecofence::ipc", pipe = pipe_name, %error, "pipe name unavailable; CLI disabled");
                return None;
            }
        };
        let stop = Arc::new(AtomicBool::new(false));
        let control = control.0 as isize;
        let thread = {
            let stop = stop.clone();
            std::thread::Builder::new()
                .name("pecofence-ipc".into())
                .spawn(move || listen_loop(listener, stop, control, pending))
        };
        match thread {
            Ok(handle) => {
                tracing::info!(target: "pecofence::ipc", pipe = pipe_name, "listening");
                Some(Self {
                    name: pipe_name.to_string(),
                    stop,
                    listener: Some(handle),
                })
            }
            Err(error) => {
                tracing::warn!(target: "pecofence::ipc", %error, "listener thread failed to start");
                None
            }
        }
    }
}

impl Drop for IpcServer {
    /// Stops the listener and waits for it. The thread may be blocked in `ConnectNamedPipe`:
    /// a self-connection releases it when an instance is waiting, cancelling its I/O releases
    /// it when none is (creation failed). Connection threads are detached and bounded by their
    /// deadlines; they are not waited for.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.listener.take() {
            pipe::connect_self(&self.name);
            ThreadHandle::cancel_io_on_raw(t.as_raw_handle());
            let _ = t.join();
        }
    }
}

fn listen_loop(
    mut listener: PipeListener,
    stop: Arc<AtomicBool>,
    control: isize,
    pending: PendingQueue,
) {
    let active = Arc::new(AtomicUsize::new(0));
    let busy = Arc::new(AtomicUsize::new(0));
    while !stop.load(Ordering::SeqCst) {
        let connection = match listener.accept() {
            Ok(c) => c,
            Err(error) => {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                tracing::warn!(target: "pecofence::ipc", %error, "accept failed");
                if !listener.is_listening() {
                    // No instance could be created: wait before trying again, but stay
                    // responsive to the stop flag.
                    std::thread::sleep(CREATE_BACKOFF);
                }
                continue;
            }
        };
        if stop.load(Ordering::SeqCst) {
            break;
        }
        if active.load(Ordering::SeqCst) >= MAX_CONNECTIONS {
            if busy.load(Ordering::SeqCst) >= MAX_BUSY_REPLIES {
                tracing::warn!(target: "pecofence::ipc", "connection flood; dropped unanswered");
                continue;
            }
            busy.fetch_add(1, Ordering::SeqCst);
            let counter = busy.clone();
            let spawned = std::thread::Builder::new()
                .name("pecofence-ipc-busy".into())
                .spawn(move || {
                    serve_busy(connection);
                    counter.fetch_sub(1, Ordering::SeqCst);
                });
            if let Err(error) = spawned {
                busy.fetch_sub(1, Ordering::SeqCst);
                tracing::warn!(target: "pecofence::ipc", %error, "busy-reply thread failed to start");
            }
            continue;
        }
        active.fetch_add(1, Ordering::SeqCst);
        let counter = active.clone();
        let pending = pending.clone();
        let spawned = std::thread::Builder::new()
            .name("pecofence-ipc-conn".into())
            .spawn(move || serve(connection, control, &pending, &counter));
        if let Err(error) = spawned {
            active.fetch_sub(1, Ordering::SeqCst);
            tracing::warn!(target: "pecofence::ipc", %error, "connection thread failed to start");
        }
    }
    tracing::debug!(target: "pecofence::ipc", "listener stopped");
}

/// Cancels the calling thread's blocking pipe I/O when it is still running after `after`, and
/// keeps cancelling every [`CANCEL_RETRY`] until disarmed. Disarmed on drop, which also waits
/// for the worker to stop.
struct IoDeadline {
    armed: Arc<(Mutex<bool>, Condvar)>,
    worker: Option<JoinHandle<()>>,
}

impl IoDeadline {
    fn arm(thread: &Option<Arc<ThreadHandle>>, after: Duration) -> Self {
        let armed = Arc::new((Mutex::new(true), Condvar::new()));
        let worker = if let Some(thread) = thread {
            let flag = armed.clone();
            let thread = thread.clone();
            let spawned = std::thread::Builder::new()
                .name("pecofence-ipc-deadline".into())
                .spawn(move || {
                    let (lock, disarmed) = &*flag;
                    let Ok(mut armed) = lock.lock() else {
                        return;
                    };
                    let mut wait = after;
                    let mut cancels = 0u32;
                    loop {
                        let Ok((guard, result)) =
                            disarmed.wait_timeout_while(armed, wait, |armed| *armed)
                        else {
                            return;
                        };
                        armed = guard;
                        if !result.timed_out() {
                            break;
                        }
                        // The wait only times out while still armed. Holding the lock across the
                        // cancel means a disarm cannot slip in between the check and the call,
                        // so the cancel never hits a later operation.
                        thread.cancel_io();
                        cancels += 1;
                        wait = CANCEL_RETRY;
                    }
                    drop(armed);
                    if cancels > 0 {
                        tracing::debug!(target: "pecofence::ipc", after_ms = after.as_millis() as u64, cancels, "connection I/O deadline hit");
                    }
                });
            match spawned {
                Ok(worker) => Some(worker),
                Err(error) => {
                    tracing::warn!(target: "pecofence::ipc", %error, "deadline thread failed to start; connection runs unbounded");
                    None
                }
            }
        } else {
            None
        };
        Self { armed, worker }
    }
}

impl Drop for IoDeadline {
    fn drop(&mut self) {
        {
            let (lock, wake) = &*self.armed;
            if let Ok(mut armed) = lock.lock() {
                *armed = false;
                wake.notify_one();
            }
        }
        // The connection cannot enter its next operation until its previous deadline
        // has stopped and released the thread handle. Never join while holding `armed`.
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// One connection: read a line, validate, wait for the UI thread, reply. A stream method
/// (`events.subscribe`) then keeps the connection: every further `Response` the UI thread
/// sends down the same channel is written as one line until the client closes the pipe (the
/// write fails) or the UI thread drops its sender. `active` (the connection-slot counter) is
/// released as soon as the request is answered, so an open stream does not occupy one of the
/// [`MAX_CONNECTIONS`] slots (the UI thread caps streams separately).
fn serve(connection: File, control: isize, pending: &PendingQueue, active: &AtomicUsize) {
    let started = Instant::now();
    let thread = ThreadHandle::current().map(Arc::new);
    if thread.is_none() {
        tracing::warn!(target: "pecofence::ipc", "no thread handle; connection deadlines disabled");
    }
    let read = {
        let _deadline = IoDeadline::arm(&thread, READ_DEADLINE);
        read_request(&connection)
    };
    let (method, response, flush, stream) = match read {
        Err(ReadError::PeerGone) => {
            tracing::debug!(target: "pecofence::ipc", ms = started.elapsed().as_secs_f32() * 1000.0, "client left before sending a request");
            active.fetch_sub(1, Ordering::SeqCst);
            return;
        }
        Err(ReadError::TimedOut) => {
            tracing::info!(target: "pecofence::ipc", "no request within the deadline; connection dropped");
            active.fetch_sub(1, Ordering::SeqCst);
            return;
        }
        // A malformed request came from a live client: answer, but do not wait for it to read.
        Err(ReadError::Rejected(error)) => (String::from("-"), Response::err(error), false, None),
        Ok(request) => {
            let method = request.method.name();
            let is_stream = request.method.is_stream();
            let plugin = MethodConnection::for_request(&request);
            let slot = plugin.is_some().then(PluginSlot::take);
            let timeout = Duration::from_millis(u64::from(request.timeout_ms)) + REPLY_GRACE;
            let (tx, rx) = mpsc::channel();
            if !matches!(slot, Some(None)) {
                if let Ok(mut q) = pending.lock() {
                    q.push_back(Pending {
                        request,
                        reply: tx,
                        arrived: Instant::now(),
                        plugin: plugin.as_ref().map(|(call, _)| call.clone()),
                    });
                }
                window::post_message(
                    HWND(control as *mut core::ffi::c_void),
                    WM_APP_COMMAND,
                    0,
                    0,
                );
            }
            let response = if let Some(None) = slot {
                let many =
                    format!("{MAX_PLUGIN_CALLS} plugin calls wait for their answers already");
                Response::err(IpcError::new(ErrorCode::Busy, many).hint("Retry in a moment"))
            } else if let Some((call, work)) = plugin {
                call.wait(&connection, work)
            } else {
                match rx.recv_timeout(timeout) {
                    Ok(reply) => reply.ready(),
                    Err(_) => Response::err(
                        IpcError::new(ErrorCode::Timeout, "PecoFence did not answer in time")
                            .hint("Close any open PecoFence menu or dialog and retry"),
                    ),
                }
            };
            let stream = (is_stream && response.ok).then_some(rx);
            (method, response, stream.is_none(), stream)
        }
    };
    let written = {
        let _deadline = IoDeadline::arm(&thread, WRITE_DEADLINE);
        write_reply(&connection, &response, flush)
    };
    // A script may poll for weeks: the log, which has no size limit within a run, keeps only
    // the failed requests unless RUST_LOG asks for debug.
    if response.ok {
        tracing::debug!(
            target: "pecofence::ipc",
            method,
            ms = started.elapsed().as_secs_f32() * 1000.0,
            "request"
        );
    } else {
        tracing::info!(
            target: "pecofence::ipc",
            method,
            ok = false,
            ms = crate::share_log::millis(started.elapsed()),
            "request"
        );
    }
    active.fetch_sub(1, Ordering::SeqCst);
    let Some(rx) = stream else {
        return;
    };
    if !written {
        return;
    }
    let mut lines = 0u64;
    while let Ok(event) = rx.recv() {
        let event = event.ready();
        let _deadline = IoDeadline::arm(&thread, WRITE_DEADLINE);
        if !write_reply(&connection, &event, false) {
            break;
        }
        lines += 1;
    }
    // Either the client left (write failed; the UI thread notices at its next send) or the app
    // is shutting down (sender dropped). Flush what the client may still be reading, but no
    // longer than it may take to read a reply: a stalled reader would hold the flush for ever.
    {
        let _deadline = IoDeadline::arm(&thread, WRITE_DEADLINE);
        pipe::finish(&connection);
    }
    tracing::info!(
        target: "pecofence::ipc",
        lines,
        secs = started.elapsed().as_secs_f32(),
        "event stream ended"
    );
}

/// Over the connection limit: take the request line (so the client's own write has completed
/// and it is reading), answer `busy`, close. Both steps are bounded; nothing is flushed.
fn serve_busy(connection: File) {
    let thread = ThreadHandle::current().map(Arc::new);
    {
        let _deadline = IoDeadline::arm(&thread, READ_DEADLINE);
        let mut sink = Vec::new();
        let mut reader = BufReader::new((&connection).take(MAX_REQUEST_BYTES));
        if reader.read_until(b'\n', &mut sink).is_err() {
            return;
        }
    }
    let error = IpcError::new(
        ErrorCode::Busy,
        format!("{MAX_CONNECTIONS} CLI connections are already being served"),
    )
    .hint("Retry in a moment");
    let _deadline = IoDeadline::arm(&thread, WRITE_DEADLINE);
    write_reply(&connection, &Response::err(error), false);
}

/// Why no request could be read from a connection.
#[derive(Debug)]
enum ReadError {
    /// The client closed (or never wrote and vanished): nothing to answer.
    PeerGone,
    /// The read deadline cancelled the wait.
    TimedOut,
    /// Bytes arrived but were not a valid request: this is the reply.
    Rejected(IpcError),
}

impl From<IpcError> for ReadError {
    fn from(e: IpcError) -> Self {
        ReadError::Rejected(e)
    }
}

/// Reads and validates one request line from `connection` (at most [`MAX_REQUEST_BYTES`]).
fn read_request(connection: impl Read) -> Result<Request, ReadError> {
    let mut line = String::new();
    let mut reader = BufReader::new(connection.take(MAX_REQUEST_BYTES));
    match reader.read_line(&mut line) {
        Ok(0) => return Err(ReadError::PeerGone),
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::InvalidData => {
            return Err(usage("request is not valid UTF-8").into());
        }
        Err(error) if pipe::is_cancelled(&error) => return Err(ReadError::TimedOut),
        Err(error) if pipe::is_peer_gone(&error) => return Err(ReadError::PeerGone),
        Err(error) => return Err(usage(format!("could not read the request: {error}")).into()),
    }
    if !line.ends_with('\n') && line.len() as u64 >= MAX_REQUEST_BYTES {
        return Err(usage(format!("request exceeds {MAX_REQUEST_BYTES} bytes")).into());
    }
    let text = line.trim();
    if text.is_empty() {
        return Err(usage("empty request").into());
    }
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| usage(format!("request is not valid JSON: {e}")))?;
    if !value.is_object() {
        return Err(usage("request must be a JSON object").into());
    }
    match value.get("protocol").and_then(serde_json::Value::as_u64) {
        Some(v) if v == u64::from(PROTOCOL_VERSION) => {}
        Some(v) => {
            return Err(IpcError::new(
                ErrorCode::VersionMismatch,
                format!(
                    "the CLI speaks protocol {v}, this PecoFence {} speaks protocol {PROTOCOL_VERSION}",
                    env!("CARGO_PKG_VERSION")
                ),
            )
            .hint(format!(
                "Update pecofence-cli to match PecoFence {}, or restart PecoFence",
                env!("CARGO_PKG_VERSION")
            ))
            .into());
        }
        None => return Err(usage("missing \"protocol\" field").into()),
    }
    // Struct-variant methods whose parameters are all optional (`items.list`, `settings.get`)
    // still need a `params` object for serde; accept its absence as `{}`.
    let retry = match value.get("params") {
        None => {
            let mut with_params = value.clone();
            if let Some(map) = with_params.as_object_mut() {
                map.insert(
                    "params".into(),
                    serde_json::Value::Object(Default::default()),
                );
            }
            Some(with_params)
        }
        Some(_) => None,
    };
    match serde_json::from_value::<Request>(value) {
        Ok(request) => Ok(request),
        Err(first) => match retry.map(serde_json::from_value::<Request>) {
            Some(Ok(request)) => Ok(request),
            _ => Err(usage(format!("invalid request: {first}")).into()),
        },
    }
}

fn usage(message: impl Into<String>) -> IpcError {
    IpcError::usage(message).hint(
        "Send one JSON object per line, e.g. {\"protocol\":1,\"method\":\"status.get\"}; run `pecofence-cli describe` for the method list",
    )
}

/// Writes the reply line; `true` when the bytes went out. With `flush`, waits until the client
/// has read it before the instance is disconnected (bounded by the caller's [`IoDeadline`]);
/// without, the bytes stay readable until the client closes or the connection is dropped. Write
/// errors are not reported to anyone (`ERROR_NO_DATA`: the client already left;
/// `ERROR_OPERATION_ABORTED`: the deadline).
fn write_reply(connection: &File, response: &Response, flush: bool) -> bool {
    let mut bytes = match serde_json::to_vec(response) {
        Ok(b) => b,
        Err(error) => {
            tracing::warn!(target: "pecofence::ipc", %error, "reply could not be serialized");
            return false;
        }
    };
    bytes.push(b'\n');
    let mut writer = connection;
    if let Err(error) = writer.write_all(&bytes) {
        if !pipe::is_peer_gone(&error) && !pipe::is_cancelled(&error) {
            tracing::debug!(target: "pecofence::ipc", %error, "reply write failed");
        }
        return false;
    }
    if flush {
        pipe::finish(connection);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use pecofence_ipc::Method;

    fn read(text: &str) -> Result<Request, ReadError> {
        read_request(text.as_bytes())
    }

    fn rejected(text: &str) -> IpcError {
        match read(text) {
            Err(ReadError::Rejected(e)) => e,
            other => panic!("expected a rejection for {text:?}, got {other:?}"),
        }
    }

    #[test]
    fn valid_requests_parse() {
        let req = read("{\"protocol\":1,\"method\":\"status.get\"}\n").unwrap();
        assert_eq!(req.method, Method::StatusGet);
        assert_eq!(req.timeout_ms, pecofence_ipc::DEFAULT_TIMEOUT_MS);
        // A missing trailing newline is fine when the client closes the pipe.
        let req = read("{\"protocol\":1,\"timeoutMs\":7,\"method\":\"peek.end\"}").unwrap();
        assert_eq!(req.method, Method::PeekEnd);
        assert_eq!(req.timeout_ms, 7);
    }

    #[test]
    fn missing_params_is_retried_as_an_empty_object() {
        let req = read("{\"protocol\":1,\"method\":\"items.list\"}\n").unwrap();
        assert_eq!(req.method, Method::ItemsList { fence: None });
        let req = read("{\"protocol\":1,\"method\":\"settings.get\"}\n").unwrap();
        assert_eq!(req.method, Method::SettingsGet { path: None });
        // A method that does need a parameter is still refused.
        let err = rejected("{\"protocol\":1,\"method\":\"fences.get\"}\n");
        assert_eq!(err.code, ErrorCode::Usage);
        assert!(
            err.message.starts_with("invalid request"),
            "{}",
            err.message
        );
    }

    #[test]
    fn protocol_mismatch_is_reported_as_such() {
        let err = rejected("{\"protocol\":2,\"method\":\"status.get\"}\n");
        assert_eq!(err.code, ErrorCode::VersionMismatch);
        assert!(err.message.contains("protocol 2"), "{}", err.message);
        assert!(err.hint.is_some());
        let err = rejected("{\"method\":\"status.get\"}\n");
        assert_eq!(err.code, ErrorCode::Usage);
        assert!(err.message.contains("protocol"), "{}", err.message);
    }

    #[test]
    fn garbage_is_usage() {
        for text in ["nonsense\n", "[1,2]\n", "   \n", "{\"protocol\":1}\n"] {
            let err = rejected(text);
            assert_eq!(err.code, ErrorCode::Usage, "{text:?}");
            assert!(err.hint.as_deref().unwrap_or("").contains("status.get"));
        }
        assert!(matches!(read(""), Err(ReadError::PeerGone)));
    }

    #[test]
    fn non_utf8_is_usage() {
        let bytes: &[u8] = b"{\"protocol\":1,\"method\":\"\xff\xfe\"}\n";
        match read_request(bytes) {
            Err(ReadError::Rejected(e)) => {
                assert_eq!(e.code, ErrorCode::Usage);
                assert!(e.message.contains("UTF-8"), "{}", e.message);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn oversized_line_is_usage() {
        let mut text = String::from("{\"protocol\":1,\"method\":\"status.get\",\"pad\":\"");
        text.push_str(&"x".repeat(MAX_REQUEST_BYTES as usize + 16));
        text.push_str("\"}\n");
        let err = rejected(&text);
        assert_eq!(err.code, ErrorCode::Usage);
        assert!(err.message.contains("exceeds"), "{}", err.message);
    }

    #[test]
    fn cancelled_and_broken_reads_are_not_answered() {
        struct Failing(i32);
        impl Read for Failing {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::from_raw_os_error(self.0))
            }
        }
        assert!(matches!(
            read_request(Failing(995)),
            Err(ReadError::TimedOut)
        ));
        assert!(matches!(
            read_request(Failing(109)),
            Err(ReadError::PeerGone)
        ));
    }

    /// A connected pipe: the server end (as `accept` returns it) and the client end.
    fn pipe_pair() -> (File, File) {
        let name = format!(r"\\.\pipe\PecoFence.deadline-test-{}", uuid::Uuid::new_v4());
        let mut listener = PipeListener::bind(&name).unwrap();
        let client = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&name)
            .unwrap();
        (listener.accept().unwrap(), client)
    }

    /// Reads a request from a client that connected and then went silent, through `wrap`, under
    /// a deadline of `after`. `Err` when the read was still blocked after 3 s.
    fn read_from_silent_client(
        after: Duration,
        wrap: fn(&File) -> Box<dyn Read + '_>,
    ) -> Result<Result<Request, ReadError>, mpsc::RecvTimeoutError> {
        let (server, client) = pipe_pair();
        let (done, result) = mpsc::channel();
        let reader = std::thread::spawn(move || {
            let thread = Some(Arc::new(ThreadHandle::current().expect("thread handle")));
            let _deadline = IoDeadline::arm(&thread, after);
            let _ = done.send(read_request(wrap(&server)));
        });
        let read = result.recv_timeout(Duration::from_secs(3));
        // Closing the client also ends a read the deadline failed to cancel.
        drop(client);
        reader.join().unwrap();
        read
    }

    fn plugin_request() -> Request {
        Request::new(Method::PluginsCall {
            plugin_id: "me-light".into(),
            method: "echo".into(),
            fence: "one".into(),
            args: serde_json::json!({}),
        })
        .with_timeout(30_000)
    }

    fn capture_method_log(run: impl FnOnce()) -> String {
        let path = std::env::temp_dir().join(format!("pf-method-{}.log", uuid::Uuid::new_v4()));
        let log = tracing_subscriber::fmt()
            .without_time()
            .with_ansi(false)
            .with_writer(Mutex::new(File::create_new(&path).unwrap()))
            .finish();
        tracing::subscriber::with_default(log, run);
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        text
    }

    #[test]
    fn a_plugin_call_logs_only_the_outcome_chosen_by_the_pipe() {
        let fence = uuid::Uuid::new_v4();
        let (server, client) = pipe_pair();
        let request = plugin_request();
        let rejected = || IpcError::new(ErrorCode::ValidationFailed, "invalid input");
        let text = capture_method_log(|| {
            // A runtime change can race the validation reply. Only the first result wins.
            let (call, work) = MethodConnection::for_request(&request).unwrap();
            call.resolved_fence(fence);
            call.respond(Err(rejected()));
            call.respond(Err(IpcError::new(ErrorCode::PluginRuntimeGone, "stopped")));
            let response = call.clone().wait(&server, work);
            assert_eq!(response.error.unwrap().code, ErrorCode::ValidationFailed);
            assert!(!call.active() && !call.begin_dispatch());

            // A check that runs past the deadline cannot log its discarded result.
            let (late, work) =
                MethodConnection::for_request(&plugin_request().with_timeout(100)).unwrap();
            let end = late.deadline;
            late.check(Box::new(move || {
                std::thread::sleep(
                    end.saturating_duration_since(Instant::now()) + Duration::from_millis(5),
                );
                Some(Response::err(rejected()))
            }));
            let error = late.wait(&server, work).error.unwrap();
            assert_eq!(error.code, ErrorCode::Timeout);
            assert_eq!(error.details.unwrap()["outcome"], "not_dispatched");

            // Disconnect after dispatch. Keep the wire fallback, without logging a timeout.
            let (abandoned, work) = MethodConnection::for_request(&request).unwrap();
            assert!(abandoned.begin_dispatch());
            drop(client);
            let _ = abandoned.wait(&server, work);
        });
        let lines: Vec<_> = text
            .lines()
            .filter(|l| l.contains("plugin method: failed"))
            .collect();
        assert_eq!(lines.len(), 2, "{text}");
        assert!(
            lines[0].contains(&format!("fence={fence} outcome=ValidationFailed")),
            "{text}"
        );
        assert!(lines[1].contains("outcome=Timeout"), "{text}");
    }

    #[test]
    fn a_disconnect_during_the_last_wait_is_not_a_plugin_timeout() {
        let request = plugin_request().with_timeout(100);
        let connected = uuid::Uuid::new_v4();
        let text = capture_method_log(|| {
            // Close after the first pipe probe and cross the deadline before the next
            // one. Exercise both a return to the wait loop and a late reply.
            for reply in [None, Some(Response::ok(serde_json::Value::Null))] {
                let (server, client) = pipe_pair();
                let (call, work) = MethodConnection::for_request(&request).unwrap();
                assert!(call.begin_dispatch());
                let end = call.deadline;
                call.check(Box::new(move || {
                    drop(client);
                    std::thread::sleep(end.saturating_duration_since(Instant::now()));
                    reply
                }));
                let error = call.clone().wait(&server, work).error.unwrap();
                assert_eq!(error.code, ErrorCode::Timeout);
                assert_eq!(error.details.unwrap()["outcome"], "unknown");
                assert!(!call.active() && !call.begin_dispatch());
            }

            // A renderer can report expiration while the pipe still has time left.
            let (server, client) = pipe_pair();
            let (call, work) = MethodConnection::for_request(&plugin_request()).unwrap();
            assert!(call.begin_dispatch());
            call.check(Box::new(move || {
                drop(client);
                Some(Response::err(IpcError::plugin_timeout(true)))
            }));
            let error = call.wait(&server, work).error.unwrap();
            assert_eq!(error.code, ErrorCode::Timeout);
            assert_eq!(error.details.unwrap()["outcome"], "unknown");

            // A silent plugin with a caller still waiting must log exactly one timeout.
            let (server, _client) = pipe_pair();
            let (call, work) = MethodConnection::for_request(&request).unwrap();
            call.resolved_fence(connected);
            assert!(call.begin_dispatch());
            let error = call.wait(&server, work).error.unwrap();
            assert_eq!(error.code, ErrorCode::Timeout);
            assert_eq!(error.details.unwrap()["outcome"], "unknown");
        });
        assert_eq!(text.matches("plugin method: failed").count(), 1, "{text}");
        assert!(
            text.contains(&format!("fence={connected} outcome=Timeout")),
            "{text}"
        );
    }

    #[test]
    fn plugin_deadline_includes_connection_time_and_an_abandoned_caller_releases_its_slot() {
        let (server, client) = pipe_pair();
        let mut request = plugin_request();
        request.deadline_uptime_ms = Some(0);
        let (expired, work) = MethodConnection::for_request(&request).unwrap();
        assert!(!expired.begin_dispatch());
        assert_eq!(
            expired.wait(&server, work).error.unwrap().details.unwrap()["outcome"],
            "not_dispatched"
        );

        request.deadline_uptime_ms = None;
        let (call, work) = MethodConnection::for_request(&request).unwrap();
        assert!(call.begin_dispatch());
        assert!(!call.begin_dispatch());
        let waiting = call.clone();
        let worker = std::thread::spawn(move || waiting.wait(&server, work));
        drop(client);
        let start = Instant::now();
        assert_eq!(
            worker.join().unwrap().error.unwrap().details.unwrap()["outcome"],
            "unknown"
        );
        assert!(start.elapsed() < Duration::from_secs(5));
        assert!(!call.active());
    }

    #[test]
    fn a_disarmed_deadline_never_cancels_a_later_read() {
        let (server, client) = pipe_pair();
        let thread = ThreadHandle::current().map(Arc::new);
        drop(IoDeadline::arm(&thread, Duration::from_millis(20)));
        let writer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            (&client)
                .write_all(b"{\"protocol\":1,\"method\":\"status.get\"}\n")
                .unwrap();
            client
        });
        // Still blocked when the old deadline would have expired: must wait for the line.
        let read = read_request(&server);
        drop(writer.join().unwrap());
        assert!(
            matches!(&read, Ok(r) if r.method == Method::StatusGet),
            "{read:?}"
        );
    }

    #[test]
    fn completed_io_wakes_and_joins_its_deadline_instead_of_waiting_for_timeout() {
        let thread = Arc::new(ThreadHandle::current().expect("current thread handle"));
        let deadline = IoDeadline::arm(&Some(thread.clone()), Duration::from_secs(10));
        assert!(deadline.worker.is_some(), "deadline worker must start");
        let started = Instant::now();
        drop(deadline);
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "completed I/O kept its deadline sleeping"
        );
        assert_eq!(
            Arc::strong_count(&thread),
            1,
            "worker retained the I/O thread"
        );
    }

    #[test]
    fn deadline_cancels_a_stalled_pipe_read() {
        let read = read_from_silent_client(Duration::from_millis(50), |pipe| Box::new(pipe));
        assert!(matches!(read, Ok(Err(ReadError::TimedOut))), "{read:?}");
    }

    #[test]
    fn deadline_also_cancels_a_read_that_starts_after_it_expired() {
        // `read_line` may issue several reads; a deadline that expires between two of them must
        // still cut off the next one.
        struct LateStart<'a>(&'a File, bool);
        impl Read for LateStart<'_> {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                if !self.1 {
                    self.1 = true;
                    std::thread::sleep(Duration::from_millis(150));
                }
                let mut pipe = self.0;
                pipe.read(buf)
            }
        }
        let read = read_from_silent_client(Duration::from_millis(30), |pipe| {
            Box::new(LateStart(pipe, false))
        });
        assert!(matches!(read, Ok(Err(ReadError::TimedOut))), "{read:?}");
    }
}
