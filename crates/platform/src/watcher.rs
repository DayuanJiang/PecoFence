//! Directory change watcher: overlapped `ReadDirectoryChangesW` calls, waited for on shared
//! threads (up to [`PER_THREAD`] folders each). It used to be one blocked thread per folder:
//! thirty folders shown in fences meant thirty threads.

use crate::bindings::*;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use windows_core::{Error, PCWSTR, Result};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FsEvent {
    Added(PathBuf),
    Removed(PathBuf),
    Modified(PathBuf),
    RenamedOld(PathBuf),
    RenamedNew(PathBuf),
    /// The buffer overflowed; callers must re-enumerate.
    Overflow,
}

/// The watched folder's handle (a kernel object reference, usable from any thread); null
/// once it is closed. The watcher thread closes it itself when the folder is gone.
struct SendHandle(AtomicPtr<core::ffi::c_void>);

impl SendHandle {
    fn get(&self) -> HANDLE {
        HANDLE(self.0.load(Ordering::SeqCst))
    }

    /// Closes the handle, once.
    fn close(&self) {
        let handle = self.0.swap(core::ptr::null_mut(), Ordering::SeqCst);
        if !handle.is_null() {
            // SAFETY: the handle was open, and the swap above leaves it to this call alone.
            unsafe {
                let _ = CloseHandle(HANDLE(handle));
            }
        }
    }
}

/// Folders one thread waits for: `WaitForMultipleObjects` takes 64 handles, one is the thread's
/// own wake event.
const PER_THREAD: usize = 63;
/// `ERROR_IO_PENDING`: the read was started and ends later.
const IO_PENDING: u32 = 997;
/// How often a watcher thread looks whether the cancelled reads of dropped watchers have
/// ended (`hub_loop`), while there are any.
const RETIRED_POLL_MS: u32 = 1000;
/// `WAIT_TIMEOUT`.
const TIMED_OUT: u32 = 258;
/// `ERROR_IO_INCOMPLETE`: the read has not ended yet.
const IO_INCOMPLETE: u32 = 996;

/// One watched folder, owned by its hub thread from `Cmd::Add` on.
struct Watch {
    id: u64,
    handle: Arc<SendHandle>,
    /// Set by Windows when the read ends (manual reset; starting a read resets it).
    event: HANDLE,
    overlapped: Box<OVERLAPPED>,
    buf: Vec<u8>,
    /// A read is under way: the kernel writes to `buf` and `overlapped`.
    pending: bool,
    dir: PathBuf,
    subtree: bool,
    on_events: Box<dyn Fn(Vec<FsEvent>) + Send>,
    alive: Arc<AtomicBool>,
}

// SAFETY: the event handle and the OVERLAPPED are kernel object references and plain memory;
// the watch is built on the caller's thread, handed to its hub thread once and used only there.
unsafe impl Send for Watch {}

impl Watch {
    /// Starts the next read. False when the folder is gone (the watch has ended).
    fn read(&mut self) -> bool {
        loop {
            // SAFETY: the buffer is DWORD-aligned (Vec<u8> from the allocator is 8/16-aligned)
            // and sized; it and the OVERLAPPED stay where they are until the read has ended
            // (`completed`, `cancel`).
            let ok = unsafe {
                ReadDirectoryChangesW(
                    self.handle.get(),
                    self.buf.as_mut_ptr().cast(),
                    self.buf.len() as u32,
                    self.subtree,
                    FILTER,
                    None,
                    Some(&mut *self.overlapped),
                    None,
                )
            };
            // SAFETY: plain FFI call.
            let err = if ok.as_bool() {
                IO_PENDING
            } else {
                unsafe { GetLastError() }
            };
            if err == IO_PENDING {
                self.pending = true;
                return true;
            }
            if err == ERROR_NOTIFY_ENUM_DIR as u32 {
                (self.on_events)(vec![FsEvent::Overflow]);
                continue;
            }
            self.gone(err);
            return false;
        }
    }

    /// The read ended: its events go to the callback and the next read starts. False when
    /// the folder is gone.
    fn completed(&mut self) -> bool {
        let mut returned = 0u32;
        // SAFETY: the OVERLAPPED of this handle's read; no wait.
        let ok = unsafe {
            GetOverlappedResult(self.handle.get(), &*self.overlapped, &mut returned, false)
        };
        if !ok.as_bool() {
            // SAFETY: plain FFI call.
            let err = unsafe { GetLastError() };
            if err == IO_INCOMPLETE {
                return true;
            }
            self.pending = false;
            if err == ERROR_NOTIFY_ENUM_DIR as u32 {
                (self.on_events)(vec![FsEvent::Overflow]);
                return self.read();
            }
            self.gone(err);
            return false;
        }
        self.pending = false;
        if returned == 0 {
            (self.on_events)(vec![FsEvent::Overflow]);
        } else {
            let events = parse(&self.buf[..returned as usize], &self.dir);
            if !events.is_empty() {
                (self.on_events)(events);
            }
        }
        self.read()
    }

    /// The directory is gone (deleted / renamed / unmounted). Let go of it first: on Windows 10
    /// 1809 a deleted folder stays on disk for as long as a handle to it is open, its name
    /// cannot be used again, and it still reads as a folder. An ended watcher is kept for up
    /// to a minute, so a folder deleted and made again came back into its fence only then
    /// (#219). Then nudge the app to re-enumerate so it can fall back and re-point its watcher.
    fn gone(&mut self, err: u32) {
        let dir = self.dir.clone();
        tracing::warn!(error = err, dir = %dir.display(), place = crate::shell::path_place(&dir), "ReadDirectoryChangesW failed; watcher exiting");
        self.handle.close();
        self.alive.store(false, Ordering::SeqCst);
        (self.on_events)(vec![FsEvent::Overflow]);
    }

    /// The owner dropped the watcher: the read under way is cancelled. True when no read is
    /// under way any more, so the watch can be freed. False while the cancelled read has not
    /// ended (a share that no longer answers can take long): the kernel may still write to
    /// this watch's memory, so the hub keeps it aside and frees it when `read_ended` says so.
    /// Nothing waits here: the thread that drops the watcher (the one that owns the windows)
    /// waits for the hub's answer, and with N folders on a dead share it stood still for N
    /// times two seconds.
    fn cancel(&mut self) -> bool {
        let handle = self.handle.get();
        self.alive.store(false, Ordering::SeqCst);
        if !self.pending || handle.0.is_null() {
            self.pending = false;
            return true;
        }
        if !CANCEL_HELD.load(Ordering::SeqCst) {
            // SAFETY: cancels this handle's read; the event is set when the read has ended.
            unsafe {
                let _ = CancelIoEx(handle, Some(&*self.overlapped));
            }
        }
        self.read_ended()
    }

    /// The read of a cancelled watch has ended: the kernel is done with its memory.
    fn read_ended(&mut self) -> bool {
        // SAFETY: the event of this watch; no wait.
        let ended =
            unsafe { WaitForMultipleObjects(&[self.event], false, 0) } == WAIT_OBJECT_0 as u32;
        if ended {
            self.pending = false;
        }
        ended
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: the event was made for this watch and nothing waits for it any more.
        unsafe {
            let _ = CloseHandle(self.event);
        }
    }
}

enum Cmd {
    /// Answered once the first read is started (true) or has failed: from then on a change
    /// in the folder is reported, so the caller may list the folder and miss nothing.
    Add(Box<Watch>, Sender<bool>),
    /// Answered once the watch is gone from its thread: no callback runs after that.
    Remove(u64, Sender<()>),
}

/// A thread that waits for the reads of up to [`PER_THREAD`] folders.
struct Hub {
    tx: Sender<Cmd>,
    /// The thread's wake event (auto reset), as a number so the hub can be shared.
    wake: isize,
    /// Watches added and not ended yet.
    count: Arc<AtomicUsize>,
    /// This thread has the folders on shares: starting a read there, or closing such a folder,
    /// can wait for a server that does not answer, and the commands of the other folders
    /// (which the thread of the windows waits for) must not wait behind that.
    remote: bool,
}

static HUBS: Mutex<Vec<Hub>> = Mutex::new(Vec::new());
/// Watches of dropped watchers whose cancelled read has not ended yet (all threads).
static RETIRED: AtomicUsize = AtomicUsize::new(0);
/// Tests: a dropped watcher's read is not cancelled, as on a share that no longer answers
/// (it ends when the watcher closes the folder's handle).
static CANCEL_HELD: AtomicBool = AtomicBool::new(false);

/// How many dropped watchers still wait for their cancelled read to end (for the log and
/// the tests).
pub fn retired_watches() -> usize {
    RETIRED.load(Ordering::SeqCst)
}
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// How many threads wait for folder changes (for the log and the tests).
pub fn watcher_threads() -> usize {
    HUBS.lock().unwrap_or_else(|e| e.into_inner()).len()
}

fn wake(event: isize) {
    // SAFETY: the hub's wake event lives as long as the process.
    unsafe {
        let _ = SetEvent(HANDLE(event as *mut core::ffi::c_void));
    }
}

/// Hands `watch` to a hub thread of its kind (`remote`: a folder on a share) with room (a new
/// one when all are full).
fn add_to_hub(watch: Box<Watch>, remote: bool) -> Result<(Sender<Cmd>, isize, Receiver<bool>)> {
    let mut hubs = HUBS.lock().unwrap_or_else(|e| e.into_inner());
    let at = match hubs
        .iter()
        .position(|h| h.remote == remote && h.count.load(Ordering::SeqCst) < PER_THREAD)
    {
        Some(at) => at,
        None => {
            // SAFETY: an unnamed auto-reset event, not signalled.
            let event = unsafe { CreateEventW(None, false, false, PCWSTR::null()) };
            if event.0.is_null() {
                return Err(Error::from_thread());
            }
            let (tx, rx) = channel();
            let count = Arc::new(AtomicUsize::new(0));
            let event = event.0 as isize;
            let spawned = {
                let count = count.clone();
                std::thread::Builder::new()
                    .name(format!("pecofence-watch-{}", hubs.len() + 1))
                    .stack_size(256 * 1024)
                    .spawn(move || hub_loop(rx, event, count))
            };
            if let Err(e) = spawned {
                // SAFETY: the event made above; no thread has it.
                unsafe {
                    let _ = CloseHandle(HANDLE(event as *mut core::ffi::c_void));
                }
                return Err(Error::new(windows_core::HRESULT(E_FAIL.0), e.to_string()));
            }
            tracing::debug!(threads = hubs.len() + 1, "folder watcher thread started");
            hubs.push(Hub {
                tx,
                wake: event,
                count,
                remote,
            });
            hubs.len() - 1
        }
    };
    let hub = &hubs[at];
    hub.count.fetch_add(1, Ordering::SeqCst);
    let (ready, armed) = channel();
    if hub.tx.send(Cmd::Add(watch, ready)).is_err() {
        hub.count.fetch_sub(1, Ordering::SeqCst);
        return Err(Error::new(
            windows_core::HRESULT(E_FAIL.0),
            "the folder watcher thread has ended",
        ));
    }
    wake(hub.wake);
    Ok((hub.tx.clone(), hub.wake, armed))
}

fn hub_loop(rx: Receiver<Cmd>, wake_event: isize, count: Arc<AtomicUsize>) {
    let wake_event = HANDLE(wake_event as *mut core::ffi::c_void);
    let mut watches: Vec<Box<Watch>> = Vec::new();
    // Dropped watchers' watches whose cancelled read has not ended: freed when it has.
    let mut retired: Vec<Box<Watch>> = Vec::new();
    loop {
        let mut handles = Vec::with_capacity(watches.len() + 1);
        handles.push(wake_event);
        handles.extend(watches.iter().map(|w| w.event));
        let wait_ms = if retired.is_empty() {
            INFINITE
        } else {
            RETIRED_POLL_MS
        };
        // SAFETY: the wake event and the events of the watches this thread owns.
        let r = unsafe { WaitForMultipleObjects(&handles, false, wait_ms) };
        if r != TIMED_OUT && r.wrapping_sub(WAIT_OBJECT_0 as u32) as usize > watches.len() {
            // SAFETY: plain FFI call.
            let err = unsafe { GetLastError() };
            tracing::warn!(
                result = r,
                error = err,
                watches = watches.len(),
                "waiting for folder changes failed"
            );
            // A second's rest that a command ends at once: `DirWatcher::start` and its drop
            // wait for this thread's answer on the thread that owns the windows.
            // SAFETY: this thread's own wake event.
            unsafe {
                let _ = WaitForMultipleObjects(&[wake_event], false, 1000);
            }
        }
        let before = retired.len();
        retired.retain_mut(|w| !w.read_ended());
        if retired.len() < before {
            RETIRED.fetch_sub(before - retired.len(), Ordering::SeqCst);
            tracing::debug!(
                freed = before - retired.len(),
                left = retired.len(),
                "cancelled folder reads have ended: their watches are freed"
            );
        }
        // The commands at every turn, also after a wait that failed: a watcher that is being
        // dropped waits for its answer on the thread that owns the windows.
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                Cmd::Add(mut w, ready) => {
                    let reading = w.read();
                    let _ = ready.send(reading);
                    if reading {
                        watches.push(w);
                    } else {
                        count.fetch_sub(1, Ordering::SeqCst);
                    }
                }
                Cmd::Remove(id, done) => {
                    if let Some(p) = watches.iter().position(|w| w.id == id) {
                        let mut w = watches.swap_remove(p);
                        if !w.cancel() {
                            // Its read is still under way: the memory stays until it ends.
                            RETIRED.fetch_add(1, Ordering::SeqCst);
                            retired.push(w);
                        }
                        count.fetch_sub(1, Ordering::SeqCst);
                    }
                    let _ = done.send(());
                }
            }
        }
        // Every folder whose read has ended, not only the first in the list: the wait names
        // the lowest signalled handle, so a folder that changes all the time (the desktop
        // during a big copy) kept the ones after it waiting until their buffers overflowed.
        let mut i = 0;
        while i < watches.len() {
            // SAFETY: the event of a watch this thread owns; no wait.
            let ended = unsafe { WaitForMultipleObjects(&[watches[i].event], false, 0) }
                == WAIT_OBJECT_0 as u32;
            if ended && !watches[i].completed() {
                watches.swap_remove(i);
                count.fetch_sub(1, Ordering::SeqCst);
            } else {
                i += 1;
            }
        }
    }
}

/// Watches a single directory (non-recursive; [`DirWatcher::start_tree`] takes its subfolders
/// too). Dropping ends the watch: no callback runs after that.
pub struct DirWatcher {
    handle: Arc<SendHandle>,
    id: u64,
    /// The hub thread's channel and wake event.
    hub: (Sender<Cmd>, isize),
    alive: Arc<AtomicBool>,
    /// Creation time of the folder the handle was opened on (see [`Self::still_at`]).
    created: Option<u64>,
    /// The folder is on a share: its watch is ended on a thread of its own (see `drop`).
    remote: bool,
}

impl DirWatcher {
    /// Starts watching `dir`; `on_events` runs on a watcher thread for every batch.
    pub fn start(dir: &Path, on_events: impl Fn(Vec<FsEvent>) + Send + 'static) -> Result<Self> {
        Self::start_with(dir, false, on_events)
    }

    /// [`Self::start`] for `dir` and every folder under it (event paths name the subfolder).
    pub fn start_tree(
        dir: &Path,
        on_events: impl Fn(Vec<FsEvent>) + Send + 'static,
    ) -> Result<Self> {
        Self::start_with(dir, true, on_events)
    }

    fn start_with(
        dir: &Path,
        subtree: bool,
        on_events: impl Fn(Vec<FsEvent>) + Send + 'static,
    ) -> Result<Self> {
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = dir
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: opening a directory handle for change notification.
        let handle = unsafe {
            CreateFileW(
                PCWSTR(wide.as_ptr()),
                FILE_LIST_DIRECTORY as u32,
                (FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE) as u32,
                None,
                OPEN_EXISTING as u32,
                (FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED) as u32,
                None,
            )
        };
        if handle == INVALID_HANDLE_VALUE || handle.0.is_null() {
            return Err(Error::from_thread());
        }
        let handle = Arc::new(SendHandle(AtomicPtr::new(handle.0)));
        // SAFETY: an unnamed manual-reset event, not signalled.
        let event = unsafe { CreateEventW(None, true, false, PCWSTR::null()) };
        if event.0.is_null() {
            let err = Error::from_thread();
            handle.close();
            return Err(err);
        }
        let alive = Arc::new(AtomicBool::new(true));
        let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        // SAFETY: an all-zero OVERLAPPED is its documented initial state.
        let mut overlapped: Box<OVERLAPPED> = Box::new(unsafe { core::mem::zeroed() });
        overlapped.hEvent = event;
        let watch = Box::new(Watch {
            id,
            handle: handle.clone(),
            event,
            overlapped,
            buf: vec![0u8; 64 * 1024],
            pending: false,
            dir: dir.to_path_buf(),
            subtree,
            on_events: Box::new(on_events),
            alive: alive.clone(),
        });
        let remote = matches!(crate::shell::drive_kind(dir), "network" | "unc");
        let (tx, wake_event, armed) = match add_to_hub(watch, remote) {
            Ok(hub) => hub,
            Err(e) => {
                handle.close();
                return Err(e);
            }
        };
        // Until the thread has started the first read nothing in the folder is noted: a file
        // made in that moment was never reported (the caller lists the folder next, so it
        // would have been missed for good; the unit tests, which write at once, failed one
        // run in three). A folder whose first read fails has ended its watch already.
        if !armed.recv().unwrap_or(false) {
            alive.store(false, Ordering::SeqCst);
        }
        Ok(Self {
            handle,
            id,
            hub: (tx, wake_event),
            alive,
            created: folder_created(dir),
            remote,
        })
    }

    /// False when the folder this watcher follows is no longer the one at `dir`: the handle
    /// moves with a folder that is renamed or moved away, so the watcher keeps running on it,
    /// and a new folder made at `dir` has another creation time.
    pub fn still_at(&self, dir: &Path) -> bool {
        self.created.is_none() || folder_created(dir) == self.created
    }

    /// False once the watch has ended (its folder was deleted, renamed or unmounted).
    pub fn is_running(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }
}

impl Drop for DirWatcher {
    fn drop(&mut self) {
        let (hub, id, handle) = (self.hub.clone(), self.id, self.handle.clone());
        let end = move || {
            let (done, answer) = channel();
            if hub.0.send(Cmd::Remove(id, done)).is_ok() {
                wake(hub.1);
                // The thread cancels the read under way and lets go of the watch.
                let _ = answer.recv();
            }
            // No thread uses the handle any more.
            handle.close();
        };
        // The watch of a folder on a share is ended on a thread of its own: its hub thread and
        // the close of its handle wait for the server when that does not answer, and the
        // thread of the windows stood still with them for up to 53.7 s at the minute's new
        // watch in a test. A batch of that watch may still come for a moment.
        if self.remote {
            self.alive.store(false, Ordering::SeqCst);
            std::thread::spawn(end);
        } else {
            end();
        }
    }
}

fn folder_created(dir: &Path) -> Option<u64> {
    use std::os::windows::fs::MetadataExt;
    std::fs::metadata(dir).ok().map(|m| m.creation_time())
}

const FILTER: u32 = (FILE_NOTIFY_CHANGE_FILE_NAME
    | FILE_NOTIFY_CHANGE_DIR_NAME
    | FILE_NOTIFY_CHANGE_ATTRIBUTES
    | FILE_NOTIFY_CHANGE_LAST_WRITE) as u32;

fn parse(buf: &[u8], dir: &Path) -> Vec<FsEvent> {
    let mut out = Vec::new();
    let mut offset = 0usize;
    loop {
        if offset + 12 > buf.len() {
            break;
        }
        // SAFETY: bounds checked above; FILE_NOTIFY_INFORMATION header is three u32s followed by
        // a UTF-16 name of FileNameLength bytes.
        let next = u32::from_ne_bytes(buf[offset..offset + 4].try_into().unwrap()) as usize;
        let action = u32::from_ne_bytes(buf[offset + 4..offset + 8].try_into().unwrap());
        let name_len =
            u32::from_ne_bytes(buf[offset + 8..offset + 12].try_into().unwrap()) as usize;
        let name_start = offset + 12;
        let name_end = (name_start + name_len).min(buf.len());
        let name_u16: Vec<u16> = buf[name_start..name_end]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_ne_bytes([c[0], c[1]]))
            .collect();
        let name = String::from_utf16_lossy(&name_u16);
        let path = dir.join(name);
        let ev = match action {
            a if a == FILE_ACTION_ADDED as u32 => Some(FsEvent::Added(path)),
            a if a == FILE_ACTION_REMOVED as u32 => Some(FsEvent::Removed(path)),
            a if a == FILE_ACTION_MODIFIED as u32 => Some(FsEvent::Modified(path)),
            a if a == FILE_ACTION_RENAMED_OLD_NAME as u32 => Some(FsEvent::RenamedOld(path)),
            a if a == FILE_ACTION_RENAMED_NEW_NAME as u32 => Some(FsEvent::RenamedNew(path)),
            _ => None,
        };
        if let Some(ev) = ev {
            out.push(ev);
        }
        if next == 0 {
            break;
        }
        offset += next;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("pecofence-watch-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn wait_for(what: impl Fn() -> bool) -> bool {
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(5) {
            if what() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    #[test]
    fn a_new_file_a_rename_and_a_delete_are_reported_in_order() {
        let dir = temp_dir("one");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let watcher = {
            let seen = seen.clone();
            DirWatcher::start(&dir, move |e| seen.lock().unwrap().extend(e)).unwrap()
        };
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        std::fs::rename(dir.join("a.txt"), dir.join("b.txt")).unwrap();
        std::fs::remove_file(dir.join("b.txt")).unwrap();
        assert!(wait_for(|| seen
            .lock()
            .unwrap()
            .contains(&FsEvent::Removed(dir.join("b.txt")))));
        let seen = seen.lock().unwrap().clone();
        let at = |e: &FsEvent| seen.iter().position(|x| x == e).unwrap();
        assert!(
            at(&FsEvent::Added(dir.join("a.txt"))) < at(&FsEvent::RenamedOld(dir.join("a.txt")))
        );
        assert!(
            at(&FsEvent::RenamedOld(dir.join("a.txt")))
                < at(&FsEvent::RenamedNew(dir.join("b.txt")))
        );
        assert!(
            at(&FsEvent::RenamedNew(dir.join("b.txt"))) < at(&FsEvent::Removed(dir.join("b.txt")))
        );
        assert!(watcher.is_running());
        drop(watcher);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The watch is on when `start` returns: a file made right then is reported, every time.
    #[test]
    fn a_file_made_right_after_the_start_is_reported() {
        for round in 0..200 {
            let dir = temp_dir(&format!("atonce{round}"));
            let seen = Arc::new(Mutex::new(Vec::new()));
            let watcher = {
                let seen = seen.clone();
                DirWatcher::start(&dir, move |e| seen.lock().unwrap().extend(e)).unwrap()
            };
            std::fs::write(dir.join("a.txt"), "x").unwrap();
            assert!(
                wait_for(|| seen
                    .lock()
                    .unwrap()
                    .contains(&FsEvent::Added(dir.join("a.txt")))),
                "round {round}: {:?}",
                seen.lock().unwrap()
            );
            drop(watcher);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// A watcher is dropped while its cancelled read does not end (a share that no longer
    /// answers): the drop returns at once, where it waited two seconds on the thread that
    /// owns the windows, and the watch is freed when the read has ended, where it was left
    /// behind for good.
    #[test]
    fn a_drop_does_not_wait_for_a_read_that_does_not_end() {
        let dir = temp_dir("held");
        let w = DirWatcher::start(&dir, |_| {}).unwrap();
        CANCEL_HELD.store(true, Ordering::SeqCst);
        let started = Instant::now();
        drop(w);
        let took = started.elapsed();
        CANCEL_HELD.store(false, Ordering::SeqCst);
        assert!(took < Duration::from_millis(500), "the drop took {took:?}");
        // The read ended when the watcher closed the folder's handle.
        assert!(
            wait_for(|| retired_watches() == 0),
            "watches not freed: {}",
            retired_watches()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A folder that changes all the time does not keep another folder's change waiting.
    #[test]
    fn a_busy_folder_does_not_hold_up_a_quiet_one() {
        let busy = temp_dir("busy");
        let quiet = temp_dir("quiet");
        let seen = Arc::new(Mutex::new(Vec::new()));
        // The busy folder first: its handle comes before the quiet one's in the thread's wait.
        let w1 = DirWatcher::start(&busy, |_| {}).unwrap();
        let w2 = {
            let seen = seen.clone();
            DirWatcher::start(&quiet, move |e| seen.lock().unwrap().extend(e)).unwrap()
        };
        let stop = Arc::new(AtomicBool::new(false));
        let writer = {
            let (busy, stop) = (busy.clone(), stop.clone());
            std::thread::spawn(move || {
                let mut i = 0u32;
                while !stop.load(Ordering::SeqCst) {
                    let f = busy.join(format!("f{}.txt", i % 50));
                    let _ = std::fs::write(&f, "x");
                    let _ = std::fs::remove_file(&f);
                    i += 1;
                }
            })
        };
        std::thread::sleep(Duration::from_millis(300));
        std::fs::write(quiet.join("q.txt"), "x").unwrap();
        let started = Instant::now();
        let got = wait_for(|| {
            seen.lock()
                .unwrap()
                .contains(&FsEvent::Added(quiet.join("q.txt")))
        });
        let took = started.elapsed();
        stop.store(true, Ordering::SeqCst);
        writer.join().unwrap();
        assert!(
            got && took < Duration::from_secs(1),
            "reported: {got}, after {took:?}"
        );
        drop((w1, w2));
        let _ = std::fs::remove_dir_all(&busy);
        let _ = std::fs::remove_dir_all(&quiet);
    }

    #[test]
    fn seventy_folders_are_watched_by_a_few_threads_and_each_reports_its_own_file() {
        let root = temp_dir("many");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let watchers: Vec<DirWatcher> = (0..70)
            .map(|i| {
                let dir = root.join(format!("d{i}"));
                std::fs::create_dir_all(&dir).unwrap();
                let seen = seen.clone();
                DirWatcher::start(&dir, move |e| seen.lock().unwrap().extend(e)).unwrap()
            })
            .collect();
        // One thread per folder would be 70 here; the other tests' folders share these too.
        assert!(watcher_threads() <= 3, "threads: {}", watcher_threads());
        for i in 0..70 {
            std::fs::write(root.join(format!("d{i}")).join("f.txt"), "x").unwrap();
        }
        assert!(wait_for(|| {
            let seen = seen.lock().unwrap();
            (0..70)
                .all(|i| seen.contains(&FsEvent::Added(root.join(format!("d{i}")).join("f.txt"))))
        }));
        drop(watchers);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_dropped_watcher_reports_nothing_more_and_lets_go_of_its_folder() {
        let dir = temp_dir("dropped");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let watcher = {
            let seen = seen.clone();
            DirWatcher::start(&dir, move |e| seen.lock().unwrap().extend(e)).unwrap()
        };
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        assert!(wait_for(|| !seen.lock().unwrap().is_empty()));
        drop(watcher);
        let before = seen.lock().unwrap().len();
        std::fs::write(dir.join("b.txt"), "x").unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(seen.lock().unwrap().len(), before);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(!dir.exists());
    }

    #[test]
    fn a_deleted_folder_ends_its_watch_and_asks_for_a_new_listing() {
        let dir = temp_dir("gone");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let watcher = {
            let seen = seen.clone();
            DirWatcher::start(&dir, move |e| seen.lock().unwrap().extend(e)).unwrap()
        };
        std::fs::remove_dir_all(&dir).unwrap();
        // The watch ends first and the request for a new listing follows (`Watch::gone`: whoever
        // takes the request finds the watch ended and can start another). A look right after
        // the end came between the two, now and then: the request is waited for as well.
        assert!(wait_for(|| {
            !watcher.is_running() && seen.lock().unwrap().contains(&FsEvent::Overflow)
        }));
        // The name is free again at once.
        std::fs::create_dir_all(&dir).unwrap();
        drop(watcher);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
