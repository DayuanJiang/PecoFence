//! Shortcut targets for 类型：程序 (a shortcut is a program when it points to one), read off the
//! UI thread: IShellLink reads the .lnk file, slow on a cold or sleeping drive. One thread per
//! drive (its own STA), one cache by path, modified time and size shared by them. The UI asks with
//! [`known`], which never reads; [`ask`] queues an unknown one (or, without a time, a check of a
//! known one against its file), and the control window gets [`WM_APP_LNK_TARGETS`] once a batch
//! is done: the Peek list and the fence filters then show the rows they held back, and the
//! desktop sync files the new shortcuts it kept out meanwhile (`App::hold_unread_shortcuts`).

use pecofence_platform::com::{StaGuard, StaSender, sta_channel};
use pecofence_platform::{HWND, shell, window};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

/// Reads finished (worker thread → the control window).
pub(super) const WM_APP_LNK_TARGETS: u32 = pecofence_platform::msg::WM_APP + 35;
/// `WM_APP_LNK_TARGETS` handled; retried while the App is borrowed.
pub(super) const TIMER_LNK_TARGETS: usize = 96;
/// The longest wait of new desktop shortcuts for their targets is over (`hold_unread_shortcuts`).
/// A timer of its own: armed on `TIMER_LNK_TARGETS` it put off a notice that was on its way,
/// and the readers post no second one before the first is taken.
pub(super) const TIMER_LNK_HELD: usize = 102;
/// The cache starts over here (a folder of shortcuts is a few hundred).
const CACHE_MAX: usize = 4096;

/// What a target was read at: the file's modified time (unix seconds) and its size in bytes.
/// The time alone does not tell a file from the one written over it within the same second: a
/// shortcut that another program writes in two steps (a file of no bytes, its content a moment
/// later: the shell's Send to, installers, sync tools) kept the "no target" read from the empty
/// file whenever both writes fell into one second, and the rules filed the written shortcut
/// as a program.
pub(crate) type Stamp = (i64, u64);

/// Lower-case path → the stamp it was read at and its target.
static CACHE: LazyLock<Mutex<HashMap<String, (Stamp, Option<String>)>>> =
    LazyLock::new(Mutex::default);
/// A request ended since the UI last took them: one post for a batch.
static POSTED: AtomicBool = AtomicBool::new(false);
/// A target was read (the cache changed) since the UI last took them.
static CHANGED: AtomicBool = AtomicBool::new(false);
/// The requests that ended (lower-case paths): only then do they leave `ASKED`.
static DONE: LazyLock<Mutex<Vec<String>>> = LazyLock::new(Mutex::default);

thread_local! {
    static THREADS: RefCell<HashMap<String, StaSender<(String, Option<Stamp>)>>> =
        RefCell::new(HashMap::new());
    /// Asked and not ended yet: not asked again meanwhile.
    static ASKED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    static NOTIFY: Cell<isize> = const { Cell::new(0) };
}

/// The window the workers tell (the control window).
pub(super) fn init(control: HWND) {
    NOTIFY.with(|n| n.set(control.0 as isize));
}

/// The target of the shortcut at `path` when it was read (at `stamp`; None, for Everything's
/// hits which come without one: the last one read, checked against the file by an [`ask`] on
/// each answer); the outer None when it is not known yet. Never reads the file.
pub(crate) fn known(path: &str, stamp: Option<Stamp>) -> Option<Option<String>> {
    let c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let (s, t) = c.get(&path.to_lowercase())?;
    stamp.is_none_or(|x| x == *s).then(|| t.clone())
}

/// Queues a read of `path`'s target on its drive's thread: at `stamp`, or without one the file's
/// own stamp, read there (a target already known for that stamp is not read again).
pub(super) fn ask(path: &str, stamp: Option<Stamp>) {
    if !ASKED.with(|a| a.borrow_mut().insert(path.to_lowercase())) {
        return;
    }
    let drive = crate::peek_search::drive_of(Path::new(path));
    THREADS.with(|t| {
        let mut t = t.borrow_mut();
        if !t.contains_key(&drive) {
            let Some(tx) = spawn(&drive) else { return };
            t.insert(drive.clone(), tx);
        }
        if let Some(tx) = t.get(&drive) {
            tx.send((path.to_string(), stamp));
        }
    });
}

/// The UI takes the batch: the ended requests may be asked again; true when a target was read.
pub(super) fn taken() -> bool {
    POSTED.store(false, Ordering::Release);
    let done = std::mem::take(&mut *DONE.lock().unwrap_or_else(|e| e.into_inner()));
    ASKED.with(|a| {
        let mut a = a.borrow_mut();
        for k in done {
            a.remove(&k);
        }
    });
    CHANGED.swap(false, Ordering::AcqRel)
}

fn spawn(drive: &str) -> Option<StaSender<(String, Option<Stamp>)>> {
    let (tx, rx) = sta_channel::<(String, Option<Stamp>)>();
    let notify = NOTIFY.with(|n| n.get());
    let spawned = std::thread::Builder::new()
        .name(format!("pecofence-lnk-{drive}"))
        .spawn(move || {
            let _sta = StaGuard::init();
            loop {
                let (path, stamp) = rx.recv();
                let key = path.to_lowercase();
                // The cache first; the file's stamp only when the asker had none.
                let cached = CACHE
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(&key)
                    .map(|(s, _)| *s);
                let stamp = match (stamp, cached) {
                    (Some(s), Some(c)) if s == c => None,
                    (Some(s), _) => Some(s),
                    (None, c) => Some(file_stamp(&path)).filter(|s| Some(*s) != c),
                };
                let Some(stamp) = stamp else {
                    ended(key, notify);
                    continue;
                };
                let started = Instant::now();
                crate::peek_search::test_slow_read();
                test_slow_target();
                let target = target_of(&path);
                let took = started.elapsed();
                let limit = crate::peek_search::slow_limit();
                if took.as_millis() > limit || limit == 0 {
                    tracing::info!(stage = "lnk_target", ms = took.as_millis() as u64, us = took.as_micros() as u64, drive = %crate::peek_search::drive_of(Path::new(&path)), "search: a stage was slow");
                }
                {
                    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
                    if c.len() >= CACHE_MAX {
                        c.clear();
                    }
                    tracing::debug!(
                        cached = c.len() + 1,
                        found = target.is_some(),
                        mtime = stamp.0,
                        size = stamp.1,
                        "type filter: shortcut target read"
                    );
                    c.insert(key.clone(), (stamp, target));
                }
                CHANGED.store(true, Ordering::Release);
                ended(key, notify);
            }
        });
    match spawned {
        Ok(_) => Some(tx),
        Err(e) => {
            tracing::warn!(error = %e, "type filter: no thread for shortcut targets");
            None
        }
    }
}

/// What the shortcut file at `path` leads to: a `.lnk`'s target, a `.url`'s address.
fn target_of(path: &str) -> Option<String> {
    if path.to_lowercase().ends_with(".url") {
        shell::url_shortcut_target(Path::new(path))
    } else {
        shell::shortcut_target(Path::new(path))
    }
}

/// Reads the target of the shortcut at `path` (as of `stamp`) on the calling thread and keeps
/// it for [`known`]: the start's read of the desktop (`sync::StartRead`), on its own thread
/// with COM set up.
pub(super) fn read_here(path: &str, stamp: Stamp) {
    test_slow_target();
    keep(path, stamp, target_of(path));
}

/// Keeps the target read for the shortcut at `path` (as of `stamp`) for [`known`]: a sync
/// asks for the same file's target more than once, and read the file each time.
pub(crate) fn keep(path: &str, stamp: Stamp, target: Option<String>) {
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if c.len() >= CACHE_MAX {
        c.clear();
    }
    c.insert(path.to_lowercase(), (stamp, target));
}

/// Debug builds: `PECOFENCE_TEST_SLOW_LNK_MS` makes every read of a shortcut's target take that
/// long, on the reader threads here and in the desktop sync on the UI thread, standing in for
/// programs Windows has not looked at since it started (the kit's stress-perf B).
pub(crate) fn test_slow_target() {
    #[cfg(debug_assertions)]
    if let Some(ms) = std::env::var("PECOFENCE_TEST_SLOW_LNK_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
    {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}

/// A request ended: its path may be asked again once the UI takes the batch (one post for it).
fn ended(key: String, notify: isize) {
    DONE.lock().unwrap_or_else(|e| e.into_inner()).push(key);
    if !POSTED.swap(true, Ordering::AcqRel) {
        window::post_message(
            HWND(notify as *mut core::ffi::c_void),
            WM_APP_LNK_TARGETS,
            0,
            0,
        );
    }
}

/// `path`'s modified time (unix seconds) and size, 0 for what cannot be read.
fn file_stamp(path: &str) -> Stamp {
    let Ok(meta) = std::fs::metadata(path) else {
        return (0, 0);
    };
    let mtime = (meta.modified().ok())
        .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64);
    (mtime, meta.len())
}
