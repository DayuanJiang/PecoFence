//! Desktop-folder synchronisation: fs-watcher batches, availability-guarded sync, manual refresh.

use super::*;

/// How long a new shortcut stays out of the desktop syncs for its target to be read off the UI
/// thread (`hold_unread_shortcuts`).
const LNK_HOLD_MAX: Duration = Duration::from_secs(5);

/// How long the fences wait for a delete of our own before they show its progress
/// (`holds_for_own_delete`): 200 files take 1.2 s on the test boxes.
const DELETE_HOLD: Duration = Duration::from_millis(1500);

/// What a thread read of the desktop for a batch of folder changes (`App::on_fs_batch`). The UI
/// thread listed the desktop folders itself and asked the shell for the new files' names, which
/// lists each folder once more: both stand in the disk's directory read
/// (`NtQueryDirectoryFile`), and while Explorer brought 2,000 deleted files back that read took
/// 0.35 to 0.5 s a batch, with every fence standing still. A batch from the folder watchers now
/// waits for this listing, and the UI thread files what it brings.
pub(super) struct DesktopListing {
    /// The user's desktop folder could be read.
    available: bool,
    entries: Vec<shell::DesktopEntry>,
    unread: Vec<shell::EntryOrigin>,
    /// The names Explorer shows for what each desktop folder holds; None when they were not
    /// asked for (a batch that brings no new file, a sync on the UI thread).
    names: Option<HashMap<PathBuf, HashMap<String, String>>>,
    /// How many of the pending changes it is for: the ones that were there when it began.
    events: usize,
    /// The batch asks for a sync of the desktop whatever folders its events name.
    desktop: bool,
    /// `App::desktop_syncs` when it began: a sync since then read a newer desktop, or
    /// PecoFence renamed a file since (`App::renamed`).
    syncs: u64,
    took: Duration,
}

impl DesktopListing {
    /// Lists the desktop folders: on a thread of its own for a batch of changes (with the
    /// `names`), on the UI thread for every other sync.
    fn read(names: bool) -> Self {
        let started = Instant::now();
        let available = shell::desktop_available();
        let (entries, unread) = if available {
            shell::enumerate_desktop_reporting()
        } else {
            Default::default()
        };
        let names = (names && available).then(desktop_names);
        Self {
            available,
            entries,
            unread,
            names,
            events: 0,
            desktop: false,
            syncs: 0,
            took: started.elapsed(),
        }
    }
}

/// The names Explorer shows for what the desktop folders hold, per folder. Not on the UI thread:
/// it lists each folder.
fn desktop_names() -> HashMap<PathBuf, HashMap<String, String>> {
    let _com = pecofence_platform::com::MtaGuard::init();
    let listed = |dir: PathBuf| {
        let names = shell::display_names_in(&dir);
        (dir, names)
    };
    desktop_folders().into_iter().map(listed).collect()
}

/// The desktop as a thread reads it while the start does its other work: the listing, and for
/// the files PecoFence has no record of (all of them at a first start) the names Explorer shows
/// and the targets of the shortcuts among them, which the rules ask for to file a new file.
/// The startup sync read all of that on the UI thread, before any fence showed: right after a
/// sign-in the open of one shortcut took 0.8 s there, and the .url files of a desktop 1.3 s.
/// The sync takes the listing when the start gets to it (`App::start_goes_on`), and finds the
/// targets known (`lnk_targets::known`).
/// The control window that the start's two reader threads tell when they are done, once the
/// start waits for them with the message loop running (`App::start_goes_on`). They post the
/// tick of `TIMER_START_READS`, so the start goes on at once; the timer itself only covers a
/// thread that was done before the window was named here.
#[derive(Clone, Default)]
pub(super) struct StartWake(Arc<std::sync::atomic::AtomicIsize>);

impl StartWake {
    pub(super) fn set(&self, control: HWND) {
        self.0
            .store(control.0 as isize, std::sync::atomic::Ordering::SeqCst);
    }

    pub(super) fn ping(&self) {
        let control = self.0.load(std::sync::atomic::Ordering::SeqCst);
        if control != 0 {
            window::post_message(
                HWND(control as *mut core::ffi::c_void),
                msg::WM_TIMER,
                super::TIMER_START_READS,
                0,
            );
        }
    }
}

pub(super) struct StartRead {
    /// The listing; `Some(None)` when no thread could be started for it.
    slot: Arc<Mutex<Option<Option<DesktopListing>>>>,
}

impl StartRead {
    pub(super) fn begin(state: &crate::state::AppState, wake: StartWake) -> Self {
        let known = state.known_keys();
        let slot: Arc<Mutex<Option<Option<DesktopListing>>>> = Arc::default();
        let filled = slot.clone();
        let spawned = std::thread::Builder::new()
            .name("pecofence-start-read".into())
            .spawn(move || {
                let started = Instant::now();
                let mut listing = DesktopListing::read(false);
                let listed_ms = crate::share_log::millis(started.elapsed());
                let new: Vec<(String, lnk_targets::Stamp)> = (listing.entries.iter())
                    .filter(|e| e.origin != shell::EntryOrigin::Namespace)
                    .map(|e| (e.path.to_string_lossy().into_owned(), (e.mtime, e.size)))
                    .filter(|(path, _)| !known.contains(&ItemKey::from_path(path)))
                    .collect();
                let mut shortcuts = 0;
                if !new.is_empty() {
                    {
                        let _sta = pecofence_platform::com::StaGuard::init();
                        for (path, stamp) in &new {
                            let lower = path.to_lowercase();
                            if lower.ends_with(".lnk") || lower.ends_with(".url") {
                                lnk_targets::read_here(path, *stamp);
                                shortcuts += 1;
                            }
                        }
                    }
                    listing.names = Some(desktop_names());
                }
                listing.took = started.elapsed();
                tracing::info!(
                    entries = listing.entries.len(),
                    available = listing.available,
                    new_files = new.len(),
                    shortcuts,
                    listed_ms,
                    ms = crate::share_log::millis(listing.took),
                    "start: the desktop read off the UI thread, with the targets of its new shortcuts"
                );
                if let Ok(mut slot) = filled.lock() {
                    *slot = Some(Some(listing));
                }
                wake.ping();
            });
        if let Err(error) = spawned {
            tracing::warn!(%error, "no thread to read the desktop at the start: the sync reads it on the UI thread");
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(None);
            }
        }
        Self { slot }
    }

    /// The read is over (or was never started).
    pub(super) fn done(&self) -> bool {
        self.slot.lock().is_ok_and(|slot| slot.is_some())
    }

    fn take(self) -> Option<DesktopListing> {
        self.slot.lock().ok().and_then(|mut slot| slot.take())?
    }
}

/// How often a gone folder shown in a fence is looked for (`check_missing_portals`).
const PORTAL_BACK_MS: u32 = 1500;

/// How long Windows answers the listing of a folder on a share from the copy it has (the SMB
/// client's directory cache): the pointer coming onto a fence again sooner asks for nothing.
const SHARE_LISTING_KEPT: Duration = Duration::from_secs(10);

/// How long a fence on a share waits for its first listing since the start before it says
/// 正在读取….
pub(super) const SHARE_WAIT_SAID: Duration = Duration::from_secs(1);

pub(super) use crate::state::on_share;

/// What a thread found in a folder on a share: its entries, the names Explorer shows for them,
/// whether the folder is missing, and whether it was deleted (a subfolder that is gone while
/// the folder its fence navigates from, `home`, answers; with the server gone both are missing).
type ShareListing = (
    Vec<shell::DesktopEntry>,
    HashMap<String, String>,
    bool,
    bool,
);

/// Lists `folder`, a folder on a share. Never on the UI thread: every call here asks the server.
fn list_share(folder: &Path, home: Option<PathBuf>) -> ShareListing {
    // Debug builds: `PECOFENCE_TEST_SLOW_SHARE_MS` makes every listing of a share take that
    // much longer, standing in for a server that is slow to answer (the kit's share-fence S).
    #[cfg(debug_assertions)]
    if let Some(ms) = std::env::var("PECOFENCE_TEST_SLOW_SHARE_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
    {
        std::thread::sleep(Duration::from_millis(ms));
    }
    let entries = shell::enumerate_folder(folder);
    // The names come with the listing: asked for on the UI thread, they had the share's
    // server asked once more from there.
    let names = (!entries.is_empty()).then(|| {
        let _com = pecofence_platform::com::MtaGuard::init();
        shell::display_names_in(folder)
    });
    // As `AppState::refresh_portal` tells a folder that is gone from an empty one.
    let missing = entries.is_empty() && !folder.is_dir();
    let deleted = missing && home.is_some_and(|home| home.is_dir());
    (entries, names.unwrap_or_default(), missing, deleted)
}

/// The listing of a folder on a share that `read_share_portal` last asked for.
pub(super) struct ShareRead {
    /// When it began.
    began: Instant,
    /// It is not back yet.
    pub(super) under_way: bool,
    /// Something changed in the folder, or the user asked, while it was under way: the folder
    /// is listed once more when it is back, for this reason (`f5` before the others: its
    /// listing comes behind a new watch).
    again: Option<&'static str>,
}

/// Starts a watcher on `dir` whose batches land in `pending` and poke the control window.
pub(super) fn start_watcher(
    dir: &Path,
    control: HWND,
    pending: Arc<Mutex<Vec<FsEvent>>>,
) -> Result<DirWatcher> {
    let control_hwnd = control.0 as isize;
    DirWatcher::start(dir, move |events| {
        if let Ok(mut p) = pending.lock() {
            p.extend(events);
        }
        window::post_message(
            HWND(control_hwnd as *mut core::ffi::c_void),
            WM_APP_FS_CHANGED,
            0,
            0,
        );
    })
}

/// The user's and the public desktop folder.
pub(super) fn desktop_folders() -> Vec<PathBuf> {
    [shell::user_desktop(), shell::public_desktop()]
        .into_iter()
        .flatten()
        .collect()
}

/// Watchers on the desktop folders `dirs`, each with its folder.
pub(super) fn start_desktop_watchers(
    dirs: Vec<PathBuf>,
    control: HWND,
    pending: &Arc<Mutex<Vec<FsEvent>>>,
) -> Vec<(PathBuf, DirWatcher)> {
    let mut watchers = Vec::new();
    for dir in dirs {
        match start_watcher(&dir, control, pending.clone()) {
            Ok(w) => watchers.push((dir, w)),
            Err(e) => {
                tracing::warn!(dir = %dir.display(), place = shell::path_place(&dir), error = %e, "watcher failed")
            }
        }
    }
    watchers
}

impl App {
    /// The desktop folder was moved while PecoFence runs (its Properties › Location › Move):
    /// the item records follow it before the sync, as at startup, or every icon would read as
    /// new and the rules would place them all again, the hand-placed ones too. Then the new
    /// folder is watched instead of the old one.
    fn follow_moved_desktop(&mut self, reason: &'static str) {
        let Some(desk) = shell::user_desktop() else {
            return;
        };
        let moved = self
            .state
            .config
            .settings
            .desktop_path
            .as_deref()
            .is_some_and(|known| {
                pecofence_core::ItemKey::from_path(known)
                    != pecofence_core::ItemKey::from_path(&desk.to_string_lossy())
            });
        if !moved {
            return;
        }
        let n = self.state.migrate_desktop_path(&desk);
        let folders = desktop_folders();
        self.watchers.retain(|(dir, _)| folders.contains(dir));
        let missing: Vec<PathBuf> = folders
            .into_iter()
            .filter(|d| !self.watchers.iter().any(|(p, _)| p == d))
            .collect();
        let started = start_desktop_watchers(missing, self.control.hwnd(), &self.fs_pending);
        tracing::info!(
            count = n,
            reason,
            to = %desk.display(),
            watchers_started = started.len(),
            "desktop folder moved while running; records migrated"
        );
        self.watchers.extend(started);
        self.schedule_save();
        if n > 0
            && let Some(t) = &self.tray
        {
            t.show_info(
                "PecoFence",
                &pecofence_core::i18n::format(
                    "检测到桌面文件夹已移动，已迁移 {0} 个项目的记录。",
                    &[n.to_string()],
                ),
                false,
            );
        }
    }

    /// A watcher exits when its folder is deleted, renamed or unmounted. Once a minute, watch
    /// the folders that are back again and show what they hold now.
    pub(super) fn revive_watchers(&mut self) {
        // A desktop folder without a running watcher: unreachable at startup (a network
        // location) or its watcher exited. Per folder, since the public desktop's watcher may
        // well run while the user's never started; only a folder readable now is tried.
        self.watchers.retain(|(_, w)| w.is_running());
        let back: Vec<PathBuf> = desktop_folders()
            .into_iter()
            .filter(|d| !self.watchers.iter().any(|(p, _)| p == d))
            .filter(|d| std::fs::read_dir(d).is_ok())
            .collect();
        if !back.is_empty() {
            let started = start_desktop_watchers(back, self.control.hwnd(), &self.fs_pending);
            self.activity.watchers_restarted += started.len() as u32;
            if !started.is_empty() {
                self.watchers.extend(started);
                window::post_message(self.control.hwnd(), WM_APP_FS_CHANGED, 0, 0);
            }
        }
        self.portal_watchers.retain(|_, (_, w)| w.is_running());
        // A folder on a share is read again, whatever its watcher says.
        let ids: Vec<FenceId> = self.state.fences().iter().map(|f| f.id).collect();
        for id in ids {
            self.read_share_portal(id, "minute");
        }
        // A watcher follows its folder when the folder is renamed or moved away, and keeps
        // running there: a local portal whose folder is no longer the one at its path drops
        // it and reads the path again (missing, or the new folder made there).
        let moved: Vec<FenceId> = self
            .portal_watchers
            .iter()
            .filter(|(_, (dir, w))| shell::is_on_fixed_drive(dir) && !w.still_at(dir))
            .map(|(id, _)| *id)
            .collect();
        for id in &moved {
            tracing::info!(%id, "portal folder is no longer the one at its path; watcher dropped");
            self.portal_watchers.remove(id);
        }
        // Portals without a watcher, plus those last read as missing: a folder renamed away
        // and back keeps its watcher alive, and any batch meanwhile may have started one on a
        // folder that came back without re-reading it.
        let stale: Vec<FenceId> = self
            .state
            .fences()
            .iter()
            .filter(|f| {
                self.state.portal_path(f.id).is_some()
                    && (!self.portal_watchers.contains_key(&f.id)
                        || self.state.portal_missing(f.id))
            })
            .map(|f| f.id)
            .collect();
        if stale.is_empty() {
            return;
        }
        self.ensure_portal_watchers();
        let changed: Vec<FenceId> = stale
            .into_iter()
            .filter(|id| {
                // A folder on a share was asked above, on a thread of its own.
                (self.portal_watchers.contains_key(id) || moved.contains(id))
                    && !self.state.portal_path(*id).is_some_and(|d| on_share(&d))
                    && self.state.refresh_portal(*id)
            })
            .collect();
        // A portal whose subfolder went away is back at its root now: watch that at once.
        if !moved.is_empty() {
            self.ensure_portal_watchers();
        }
        self.refresh_portal_fences(&changed);
        self.arm_portal_back_check();
    }

    /// The pointer came onto `fence`, which shows a folder. A local folder that was renamed,
    /// moved or deleted keeps its watcher running (the handle follows the folder), and the
    /// pass that notices it runs once a minute: looked at now, the fence says 找不到此文件夹
    /// before the user acts on icons whose files are no longer there. One file-system call
    /// per entry of the pointer, for folders on fixed drives only.
    pub(super) fn portal_pointer_in(&mut self, fence: FenceId) {
        self.read_share_portal(fence, "pointer");
        let moved = self
            .portal_watchers
            .get(&fence)
            .is_some_and(|(dir, w)| shell::is_on_fixed_drive(dir) && !w.still_at(dir));
        if moved {
            tracing::info!(%fence, "folder shown in a fence is no longer at its path; noticed as the pointer came onto it");
            self.revive_watchers();
        }
    }

    /// Lists the folder `id` shows again when it is on a share, on a thread of its own; false
    /// when the folder is not on a share. `by`: what asked.
    ///
    /// Windows answers every listing of a folder on a share from the copy it has, in every
    /// program, for as long as a watch that was started after that copy is under way; a server
    /// that sends no change notices (a scanner's or a NAS's share) never ends that watch. A
    /// fence on such a folder showed what was there when PecoFence started, and F5 changed
    /// nothing (feedback #267). So once a `minute` (`revive_watchers`), as the `pointer` comes
    /// onto the fence and on `f5` the watch of ours is ended, a new one started and the folder
    /// listed after it, which Windows asks the server for.
    ///
    /// A share that no longer answers keeps whoever asks it waiting until the network gives
    /// up, so nothing of this happens on the thread of the windows: not the watch a fence still
    /// lacks (`watch`, from `ensure_portal_watchers`), not the listing after a `change` its
    /// watch reported, and not the one after a watch ended or anything else that reads `all`
    /// folders again (`refresh_portals`): Windows ends the watches of a server that is gone,
    /// and the listing that followed here kept every fence waiting (62 s in a test). One
    /// listing per folder at a time; a change or F5 that comes meanwhile has it listed once
    /// more.
    pub(super) fn read_share_portal(&mut self, id: FenceId, by: &'static str) -> bool {
        let Some(dir) = self.state.portal_path(id).filter(|d| on_share(d)) else {
            return false;
        };
        if let Some(read) = self.share_reads.get_mut(&dir) {
            let waited = read.began.elapsed();
            if read.under_way {
                if by == "f5" || (read.again.is_none() && matches!(by, "change" | "all")) {
                    read.again = Some(by);
                }
                // A listing asked for a moment ago serves (another fence on the same folder);
                // one that takes seconds gets a line.
                if waited >= Duration::from_secs(5) {
                    tracing::info!(%id, by, waited_s = waited.as_secs(), again = read.again, "folder on a share is still being read; not asked again");
                }
                return true;
            }
            if by == "pointer" && waited < SHARE_LISTING_KEPT {
                return true;
            }
        }
        let rewatch = match by {
            // A watch that has ended is not started again here (`ensure_portal_watchers`
            // does, later and later): no watch is under way then, and the listing is the
            // server's.
            "minute" | "pointer" | "f5" => {
                let watches = self.portal_watchers.len();
                self.portal_watchers
                    .retain(|_, (d, w)| *d != dir || !w.is_running());
                self.portal_watchers.len() < watches
            }
            "watch" => true,
            // The watch just reported, or has ended: it is left as it is.
            _ => false,
        };
        tracing::debug!(%id, by, rewatch, "folder on a share is read again");
        // The folder the fence navigates from, when it shows a subfolder of it.
        let home = self.state.folder_root(id).filter(|root| *root != dir);
        let started = Instant::now();
        let (jobs, control) = (self.light.jobs.clone(), self.control.hwnd().0 as isize);
        let pending = self.fs_pending.clone();
        let folder = dir.clone();
        let spawned = std::thread::Builder::new()
            .name("pecofence-share-read".into())
            .spawn(move || {
                let control_hwnd = HWND(control as *mut core::ffi::c_void);
                let watcher = rewatch.then(|| {
                    start_watcher(&folder, control_hwnd, pending).map_err(|e| e.to_string())
                });
                let listing = list_share(&folder, home);
                let job: super::light_host::UiJob = Box::new(move |app: &mut App| {
                    app.share_portal_read(folder, watcher, listing, started)
                });
                Self::post_job(&jobs, control, job);
            });
        match spawned {
            Ok(_) => {
                let read = ShareRead {
                    began: started,
                    under_way: true,
                    again: None,
                };
                self.share_reads.insert(dir, read);
                self.activity.share_reads += 1;
            }
            Err(e) => tracing::warn!(error = %e, "folder on a share: no thread to read it"),
        }
        true
    }

    /// A file operation in `dir`, a folder on a share (a new file, a rename): `work` runs on a
    /// thread of its own, since each of its calls waits for the server (73 s without an answer
    /// in a test), the folder is listed behind it, and `done` gets both on the UI thread:
    /// what `work` returned, and `shown`, which puts the new listing into the fences.
    pub(super) fn on_share_thread<T: Send + 'static>(
        &mut self,
        dir: PathBuf,
        work: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce(&mut App, T, Box<dyn FnOnce(&mut App)>) + Send + 'static,
    ) {
        let (jobs, control) = (self.light.jobs.clone(), self.control.hwnd().0 as isize);
        std::thread::spawn(move || {
            let out = work();
            let started = Instant::now();
            let listing = list_share(&dir, None);
            let job: super::light_host::UiJob = Box::new(move |app: &mut App| {
                let shown: Box<dyn FnOnce(&mut App)> =
                    Box::new(move |app| app.share_portal_read(dir, None, listing, started));
                done(app, out, shown)
            });
            Self::post_job(&jobs, control, job);
        });
    }

    /// `work` asks a local disk (a rename): it runs on a thread of its own, since Windows keeps
    /// such a call waiting as long as it likes (an antivirus, another program's hold on the
    /// file, a busy disk), and `done` gets what it returned on the UI thread. For a folder on a
    /// share, whose listing follows the work: `on_share_thread`.
    pub(super) fn on_disk_thread<T: Send + 'static>(
        &mut self,
        work: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce(&mut App, T) + Send + 'static,
    ) {
        let (jobs, control) = (self.light.jobs.clone(), self.control.hwnd().0 as isize);
        std::thread::spawn(move || {
            let out = work();
            let job: super::light_host::UiJob = Box::new(move |app: &mut App| done(app, out));
            Self::post_job(&jobs, control, job);
        });
    }

    /// `id` shows a folder on a share that is not listed yet (a subfolder was entered, the fence
    /// was just made: `AppState::show_folder`): the listing is asked for, and a fence that
    /// still waits after `SHARE_WAIT_SAID` says 正在读取….
    pub(super) fn list_awaited_share(&mut self, id: FenceId) {
        if self.state.portal_waiting_since(id).is_none() {
            return;
        }
        self.read_share_portal(id, "all");
        let (jobs, control) = (self.light.jobs.clone(), self.control.hwnd().0 as isize);
        std::thread::spawn(move || {
            std::thread::sleep(SHARE_WAIT_SAID);
            let job: super::light_host::UiJob = Box::new(move |app: &mut App| {
                if app.state.portal_waiting_since(id).is_some() {
                    app.apply_portal_deco(app.state.host_of(id));
                }
            });
            Self::post_job(&jobs, control, job);
        });
    }

    /// `SHARE_WAIT_SAID` after the start: the fences on a share that are still not listed say
    /// 正在读取… where they said nothing.
    pub(super) fn say_share_waits(&mut self) {
        self.share_waits_long = true;
        let waiting: Vec<FenceId> = self.share_unread.iter().copied().collect();
        if !waiting.is_empty() {
            tracing::info!(
                fences = waiting.len(),
                "folders on a share are not listed yet: their fences say that they are read"
            );
        }
        for id in waiting {
            self.apply_portal_deco(self.state.host_of(id));
        }
    }

    /// The watch and the listing `read_share_portal` asked for have come: every fence that
    /// shows `dir` now takes the listing (two fences on one folder share its items).
    fn share_portal_read(
        &mut self,
        dir: PathBuf,
        watcher: Option<std::result::Result<DirWatcher, String>>,
        (entries, names, missing, deleted): ShareListing,
        started: Instant,
    ) {
        let again = self.share_reads.get_mut(&dir).and_then(|read| {
            read.under_way = false;
            read.again.take()
        });
        let mut ids: Vec<FenceId> = self
            .state
            .fences()
            .iter()
            .filter(|f| self.state.portal_path(f.id).as_deref() == Some(dir.as_path()))
            .map(|f| f.id)
            .collect();
        // The first listing since the start: from now on the fence says what an empty or a
        // missing folder's fence says.
        let first: Vec<FenceId> = (ids.iter().copied())
            .filter(|id| {
                self.share_unread.remove(id) | self.state.portal_waiting_since(*id).is_some()
            })
            .collect();
        // A subfolder that was deleted: its fence shows the folder it navigates from again,
        // as `AppState::refresh_portal` does for a folder that is read here.
        if deleted {
            let back: Vec<FenceId> = (ids.iter().copied())
                .filter(|id| self.state.portal_back_to_root(*id))
                .collect();
            ids.retain(|id| !back.contains(id));
            for id in back {
                self.read_share_portal(id, "all");
            }
        }
        match watcher {
            Some(Ok(w)) if w.is_running() => {
                // To a fence that has none (two fences may show the folder).
                let lacks = ids
                    .iter()
                    .find(|id| !self.portal_watchers.contains_key(*id));
                if let Some(id) = lacks {
                    self.watcher_retry.remove(&dir);
                    self.portal_watchers.insert(*id, (dir.clone(), w));
                }
            }
            // The server takes no watch (its first read failed; the watcher said why), or the
            // folder could not be opened. Tried again later and later, never at once: every
            // try of a watch that ends at its start brings a re-read of all folder fences, and
            // on a share that refuses watches that came once a minute. The folder is listed
            // every minute meanwhile.
            Some(failed) => {
                let error = failed.err();
                self.back_off_watcher(dir.clone());
                let (failures, wait_s) = self.watcher_retry.get(&dir).map_or((0, 0), |(n, at)| {
                    (*n, at.saturating_duration_since(Instant::now()).as_secs())
                });
                tracing::warn!(
                    place = shell::path_place(&dir),
                    error = error.as_deref(),
                    failures,
                    wait_s,
                    "folder on a share has no watch: listed every minute, the watch is tried again later"
                );
            }
            None => {}
        }
        // The folder is there again (its server is back): its watch is tried now, however
        // long the tries had come to wait.
        if !missing && ids.iter().any(|id| self.state.portal_missing(*id)) {
            let waited = self.watcher_retry.remove(&dir).is_some();
            tracing::info!(
                place = shell::path_place(&dir),
                waited,
                "folder on a share is back"
            );
        }
        let mut changed = Vec::new();
        for id in &ids {
            if self.state.set_portal_listing(
                *id,
                &dir,
                entries.clone(),
                missing,
                Some(names.clone()),
                started,
            ) {
                changed.push(*id);
            }
        }
        if let (Some(by), Some(id)) = (again, ids.first()) {
            self.read_share_portal(*id, by);
        }
        // Another fence on the same folder, or one whose watch had ended, gets its watch here.
        self.ensure_portal_watchers();
        self.refresh_portal_fences(&changed);
        for id in first.into_iter().filter(|id| !changed.contains(id)) {
            self.refresh_fence(id);
        }
    }

    /// While a fence shows a folder that is gone (deleted, renamed away, an undo yet to come),
    /// look for it every `PORTAL_BACK_MS` instead of only at the minute's `revive_watchers`: a
    /// folder made again is back in its fence within a second or two. Only folders on a local
    /// drive are looked for this often (asking a share can block until the network gives up).
    pub(super) fn arm_portal_back_check(&mut self) {
        if self.portal_back_armed {
            return;
        }
        let missing = self.missing_local_portals();
        if missing.is_empty() {
            return;
        }
        tracing::info!(
            missing = missing.len(),
            every_ms = PORTAL_BACK_MS,
            "folder shown in a fence is gone; looking for it"
        );
        self.portal_back_armed = true;
        window::set_timer(self.control.hwnd(), TIMER_PORTAL_BACK, PORTAL_BACK_MS);
    }

    /// The fences showing a folder on a local drive that was last read as missing.
    fn missing_local_portals(&self) -> Vec<PathBuf> {
        self.state
            .fences()
            .iter()
            .filter(|f| self.state.portal_missing(f.id))
            .filter_map(|f| self.state.portal_path(f.id))
            .filter(|p| matches!(shell::drive_kind(p), "fixed" | "removable"))
            .collect()
    }

    /// TIMER_PORTAL_BACK: a missing folder that exists again is watched and read now; the
    /// check goes on while any is still missing.
    pub(super) fn check_missing_portals(&mut self) {
        self.portal_back_armed = false;
        let missing = self.missing_local_portals();
        let back = missing.iter().filter(|p| p.is_dir()).count();
        if back > 0 {
            tracing::info!(
                back,
                missing = missing.len(),
                "folder shown in a fence is back"
            );
            self.revive_watchers();
        }
        // Quietly: the line above already said it is being looked for.
        if !self.missing_local_portals().is_empty() {
            self.portal_back_armed = true;
            window::set_timer(self.control.hwnd(), TIMER_PORTAL_BACK, PORTAL_BACK_MS);
        }
    }

    /// Whether a batch of folder changes waits for the delete of our own that is running:
    /// every event in it is one of that delete's files going (or the batch is a bare notice,
    /// the Recycle Bin's), and the delete has not been held for `DELETE_HOLD` yet.
    fn holds_for_own_delete(&mut self, events: &[FsEvent]) -> bool {
        if self.deleting.is_empty() {
            self.delete_hold = None;
            return false;
        }
        let own = events.iter().all(|e| {
            matches!(e, FsEvent::Removed(p) | FsEvent::Modified(p) if self.deleting.contains(p))
        });
        own && self.delete_hold.get_or_insert_with(Instant::now).elapsed() < DELETE_HOLD
    }

    /// The start's read of the desktop goes to the sync that follows (`sync_desktop_if_available`
    /// with "startup"). Without one (it had no thread) that sync lists the desktop itself.
    pub(super) fn take_start_read(&mut self, read: Option<StartRead>) {
        self.desktop_listing = read.and_then(StartRead::take);
        if self.desktop_listing.is_none() {
            tracing::info!(
                "start: the desktop's read had no thread; the sync reads the desktop on the UI thread"
            );
        }
    }

    /// `TIMER_FS`: a batch of folder changes from the watchers is due (`desktop` as for
    /// `on_fs_changed`). One that touches the desktop folders has them listed off this thread
    /// first (`DesktopListing`) and is taken up when the listing is back (`desktop_listed`);
    /// the changes that come meanwhile make the next batch.
    pub(super) fn on_fs_batch(&mut self, desktop: bool) {
        if self.start_holds_fs(desktop) {
            return;
        }
        if let Some((since, again)) = self.desktop_read.as_mut() {
            *again |= desktop;
            tracing::debug!(
                desktop,
                waited_ms = since.elapsed().as_millis() as u64,
                "desktop change batch waits: the desktop folders are being listed off the UI thread"
            );
            return;
        }
        // A sync since the listing began read a newer desktop, and may have taken up the
        // changes it was for: the batch is listed again.
        let syncs = self.desktop_syncs;
        let listing = self.desktop_listing.take().filter(|l| l.syncs == syncs);
        if listing.is_none() {
            let pending: Vec<FsEvent> = self
                .fs_pending
                .lock()
                .map(|p| p.clone())
                .unwrap_or_default();
            let desktops = desktop_folders();
            let touches = desktop
                || self.delete_held_desktop
                || pending.is_empty()
                || pending.iter().any(|ev| match ev {
                    FsEvent::Overflow => true,
                    FsEvent::Added(p)
                    | FsEvent::Removed(p)
                    | FsEvent::Modified(p)
                    | FsEvent::RenamedOld(p)
                    | FsEvent::RenamedNew(p) => {
                        p.parent().is_some_and(|d| desktops.iter().any(|x| x == d))
                    }
                });
            // A batch held back for a delete of our own is listed when it is taken up.
            if touches
                && !self.holds_for_own_delete(&pending)
                && self.read_desktop(&pending, desktop)
            {
                return;
            }
        }
        self.fs_changed(desktop, listing);
    }

    /// Starts the listing of the desktop for the batch of `pending` changes. False when no
    /// thread could be started: the batch is then listed on this thread, as every batch was.
    fn read_desktop(&mut self, pending: &[FsEvent], desktop: bool) -> bool {
        // The names are for new files: a batch of files that went or changed needs none.
        let gone = |ev: &FsEvent| matches!(ev, FsEvent::Removed(_) | FsEvent::Modified(_));
        let names = pending.is_empty() || !pending.iter().all(gone);
        let (events, syncs) = (pending.len(), self.desktop_syncs);
        let (jobs, control) = (self.light.jobs.clone(), self.control.hwnd().0 as isize);
        let spawned = std::thread::Builder::new()
            .name("pecofence-desktop-list".into())
            .spawn(move || {
                // Tests: a disk that answers this slowly (tests/stress-fileops.ps1, part T).
                #[cfg(debug_assertions)]
                if let Some(ms) = pecofence_core::brand::var("PECOFENCE_TEST_SLOW_DESKTOP_LIST_MS")
                    .ok()
                    .and_then(|ms| ms.parse().ok())
                {
                    std::thread::sleep(Duration::from_millis(ms));
                }
                let listing = DesktopListing {
                    events,
                    desktop,
                    syncs,
                    ..DesktopListing::read(names)
                };
                // Tests: a listing that is back this long after it was read, so that what
                // PecoFence does meanwhile is newer than it (tests/rename-during-listing.ps1).
                #[cfg(debug_assertions)]
                if let Some(ms) = pecofence_core::brand::var("PECOFENCE_TEST_HELD_DESKTOP_LIST_MS")
                    .ok()
                    .and_then(|ms| ms.parse().ok())
                {
                    std::thread::sleep(Duration::from_millis(ms));
                }
                let job: light_host::UiJob =
                    Box::new(move |app: &mut App| app.desktop_listed(listing));
                App::post_job(&jobs, control, job);
            });
        match spawned {
            Ok(_) => {
                self.desktop_read = Some((Instant::now(), false));
                tracing::debug!(
                    events,
                    names,
                    desktop,
                    "desktop change batch: the desktop folders are listed off the UI thread first"
                );
                true
            }
            Err(error) => {
                tracing::warn!(%error, "no thread to list the desktop folders: the batch is listed on the UI thread");
                false
            }
        }
    }

    /// The listing a batch of changes waits for is back. `TIMER_FS` takes the batch up at once,
    /// so that the time it takes sets the wait before the next batch, as before.
    fn desktop_listed(&mut self, mut listing: DesktopListing) {
        let Some((since, again)) = self.desktop_read.take() else {
            return;
        };
        listing.desktop |= again;
        let old = listing.syncs != self.desktop_syncs;
        let pending = self.fs_pending.lock().map_or(0, |p| p.len());
        tracing::debug!(
            ms = crate::share_log::millis(listing.took),
            waited_ms = since.elapsed().as_millis() as u64,
            entries = listing.entries.len(),
            names = listing.names.is_some(),
            available = listing.available,
            old,
            pending,
            "desktop folders listed off the UI thread for a batch of changes"
        );
        // Another sync took the batch up meanwhile and nothing came since: nothing is left to do.
        if old && pending == 0 && !listing.desktop {
            return;
        }
        self.desktop_listing = Some(listing);
        window::set_timer(self.control.hwnd(), TIMER_FS, 1);
    }

    /// `desktop`: the batch carries a shell notice or a menu's request, so the desktop is
    /// synced whatever folders its events name. The desktop folders are listed here, on the UI
    /// thread, at once: for a caller that shows what an operation of our own just did.
    pub(super) fn on_fs_changed(&mut self, desktop: bool) {
        self.fs_changed(desktop, None);
    }

    /// Takes up the pending folder changes: all of them, or with a `listing` of the desktop
    /// (`on_fs_batch`) the ones it was made for, which the sync then files from it.
    fn fs_changed(&mut self, desktop: bool, listing: Option<DesktopListing>) {
        let desktop = desktop | listing.as_ref().is_some_and(|l| l.desktop);
        let events: Vec<FsEvent> = self
            .fs_pending
            .lock()
            .map(|mut p| {
                let n = listing.as_ref().map_or(p.len(), |l| {
                    let n = l.events.min(p.len());
                    // A rename's two halves stay in one batch.
                    let halved = n > 0 && n < p.len() && matches!(p[n - 1], FsEvent::RenamedOld(_));
                    n + usize::from(halved)
                });
                p.drain(..n).collect()
            })
            .unwrap_or_default();
        // A delete of our own is running and this batch is nothing but its files going: the
        // fences show it when the delete is done (`drain_fileops` comes here again), all its
        // icons leaving together as in an Explorer window. They used to leave in lumps, one
        // per batch (200 files: at 0.35 s, 0.85 s and 1.25 s). A delete that takes longer than
        // `DELETE_HOLD` shows its progress batch by batch as before.
        if self.holds_for_own_delete(&events) {
            let held = events.len();
            if let Ok(mut pending) = self.fs_pending.lock() {
                pending.splice(0..0, events);
            }
            let left =
                DELETE_HOLD.saturating_sub(self.delete_hold.map_or(DELETE_HOLD, |t| t.elapsed()));
            window::set_timer(self.control.hwnd(), TIMER_FS, left.as_millis() as u32 + 10);
            // The batch's request to sync the desktop (a shell notice, a menu) waits with it.
            self.delete_held_desktop |= desktop;
            tracing::debug!(
                held,
                desktop,
                deleting = self.deleting.len(),
                left_ms = left.as_millis() as u64,
                "desktop change batch held: a delete of our own is still running"
            );
            return;
        }
        let desktop = desktop | std::mem::take(&mut self.delete_held_desktop);
        tracing::debug!(
            count = events.len(),
            listed = listing.is_some(),
            "desktop change batch"
        );
        // For the sync below; a listing that came for another batch is older than this one.
        let listed = listing.is_some();
        self.desktop_listing = listing;
        // What a shell drop onto a virtual fence writes after the fact (a shortcut per item)
        // goes into that fence: the new shortcuts of the first batch that has any. Other files
        // that land meanwhile, and paths already routed elsewhere, are left alone.
        if let Some((fence, since)) = self.shell_drop_claim {
            if since.elapsed() > Duration::from_secs(SHELL_DROP_CLAIM_SECS) {
                self.shell_drop_claim = None;
            } else if let Some(desktop) = shell::user_desktop() {
                for ev in &events {
                    if let FsEvent::Added(p) = ev
                        && p.parent() == Some(desktop.as_path())
                        && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
                        && !self.pending_routes.iter().any(|r| r.path == *p)
                    {
                        self.pending_routes.push(PendingRoute {
                            fence,
                            path: p.clone(),
                            since: Instant::now(),
                            rename: false,
                        });
                        self.shell_drop_claim = None;
                    }
                }
            }
        }
        // Files let go on the bare desktop a few pixels beside a fence were meant for that fence
        // (`Command::NewDesktopIconsAt`): Explorer's desktop took the drop, so the files that
        // are new on the desktop go into the fence, as files dropped on the fence itself. A
        // copy of several files writes them one after another: each batch that brings some
        // makes the claim stand for the next (`BesideDrop::until`). The first batch is
        // selected and the fence takes the keyboard; the later ones join that selection only
        // while its record is still there, that is, while the user has not selected anything
        // else (`select_pasted`): they never take the selection or the keyboard back.
        if let Some(mut claim) = self.beside_drop.take()
            && Instant::now() < claim.until
            && let Some(desktop) = shell::user_desktop()
        {
            let fence = claim.fence;
            let new: Vec<PathBuf> = events
                .iter()
                .filter_map(|ev| match ev {
                    FsEvent::Added(p)
                        if p.parent() == Some(desktop.as_path())
                            && !self.pending_routes.iter().any(|r| r.path == *p) =>
                    {
                        Some(p.clone())
                    }
                    _ => None,
                })
                .collect();
            if !new.is_empty() {
                let first = claim.claimed.is_empty() && !claim.downloads;
                let joined = !first
                    && self
                        .pasted
                        .as_ref()
                        .is_some_and(|p| p.beside && p.fence == fence);
                tracing::info!(
                    %fence,
                    files = new.len(),
                    before = claim.claimed.len(),
                    selected = first || joined,
                    downloads = claim.downloads,
                    "new desktop files after a drop beside a fence: they go into it"
                );
                for path in &new {
                    self.pending_routes.push(PendingRoute {
                        fence,
                        path: path.clone(),
                        since: Instant::now(),
                        rename: false,
                    });
                }
                claim.claimed.extend(new.iter().cloned());
                if first {
                    self.dropped_files_expected(fence, new, Vec::new(), &[], None);
                    if let Some(p) = self.pasted.as_mut() {
                        p.beside = true;
                    }
                } else if let Some(p) = self
                    .pasted
                    .as_mut()
                    .filter(|p| p.beside && p.fence == fence)
                {
                    // Its own record, not the one of a paste into the fence meanwhile.
                    p.paths.extend(new);
                }
                if !claim.downloads {
                    claim.until = (Instant::now() + super::dnd::DROP_PLACE_FOR).min(claim.end);
                }
            }
            self.beside_drop = Some(claim);
        }
        // Copies a paste is still making go into the fence pasted into, before the sync below
        // would file them by the rules.
        self.claim_pasted_duplicates(None);
        // Pair rename events to keep desktop membership and hand-placed folder positions.
        let mut pending_old: Option<PathBuf> = None;
        let mut renamed = 0usize;
        let mut folder_order_changed = false;
        let mut dirs: Vec<PathBuf> = Vec::new();
        for ev in &events {
            match ev {
                FsEvent::RenamedOld(p) => pending_old = Some(p.clone()),
                FsEvent::RenamedNew(new) => {
                    if let Some(old) = pending_old.take() {
                        folder_order_changed |=
                            self.track_folder_rename(&old, new, true, &mut dirs);
                        // A folder fence's item has another id now: it stays selected (a
                        // rename that went through the shell comes back here).
                        let id = |p: &Path| crate::state::portal_item_id(&p.to_string_lossy());
                        for w in self.fences.values() {
                            w.rekey_item(id(&old), id(new));
                        }
                        if self.state.rename_item(&old, new) {
                            renamed += 1;
                            tracing::info!(from = %old.display(), to = %new.display(), "item renamed in place");
                            self.state.refile_after_rename(&old, new);
                        }
                    }
                }
                _ => pending_old = None,
            }
        }
        // Only the portals showing a folder this batch touched are re-read (each re-read asks
        // the shell for the names of new entries; a buffer overflow re-reads everything).
        let mut all = false;
        for ev in &events {
            match ev {
                FsEvent::Overflow => all = true,
                FsEvent::Added(p)
                | FsEvent::Removed(p)
                | FsEvent::Modified(p)
                | FsEvent::RenamedOld(p)
                | FsEvent::RenamedNew(p) => {
                    if let Some(d) = p.parent()
                        && !dirs.iter().any(|x| x == d)
                    {
                        dirs.push(d.to_path_buf());
                    }
                }
            }
        }
        self.smart_folders_changed(&dirs, all);
        // A batch that touched only portal folders (a download landing in one) leaves the
        // desktop alone, unless a shell notice (the Recycle Bin after a delete in that portal)
        // or a menu landed in the same batch; an empty batch is one of those on its own.
        let desktops = [shell::user_desktop(), shell::public_desktop()];
        let touches_desktop = desktop
            || all
            || dirs.is_empty()
            || dirs
                .iter()
                .any(|d| desktops.iter().flatten().any(|x| x == d));
        let t0 = Instant::now();
        let with_keyboard = self.icon_with_keyboard();
        let report = if touches_desktop {
            self.sync_desktop_if_available("fs change")
        } else {
            crate::state::SyncReport::default()
        };
        let t_sync = t0.elapsed();
        // Taken at each sync of this batch, so nothing an earlier sync left is shown later.
        let arrived = self.state.take_arrived();
        self.route_pending_creation();
        let added: Vec<PathBuf> = events
            .iter()
            .filter_map(|e| match e {
                FsEvent::Added(p) => Some(p.clone()),
                _ => None,
            })
            .collect();
        self.route_to_menu_monitor(&added);
        self.name_what_the_desktop_menu_made(&added);
        if all {
            self.refresh_portals();
        } else {
            // A folder on a share that the batch names is listed on a thread of its own.
            let shares: Vec<FenceId> = (self.state.fences().iter())
                .filter(|f| {
                    self.state.portal_path(f.id).is_some_and(|p| {
                        let shown = crate::state::folder_key(&p);
                        on_share(&p) && (dirs.iter()).any(|d| crate::state::folder_key(d) == shown)
                    })
                })
                .map(|f| f.id)
                .collect();
            for id in &shares {
                self.read_share_portal(*id, "change");
            }
            let here: Vec<PathBuf> = dirs.iter().filter(|d| !on_share(d)).cloned().collect();
            self.refresh_portals_in(&here);
        }
        let t_portals = t0.elapsed() - t_sync;
        tracing::debug!(
            sync_ms = t_sync.as_secs_f32() * 1000.0,
            portals_ms = t_portals.as_secs_f32() * 1000.0,
            "fs change batch timing"
        );
        if report.changed() || renamed > 0 {
            tracing::info!(?report, "desktop resynced");
            // Renamed / modified files may have new icons; a file that just arrived (moved in
            // by the shell) may have been extracted while it was still landing. Once per icon
            // key: a file being written reports several events, documents of one type share
            // a key, and each invalidation scans the whole icon and bitmap caches.
            let mut invalidated: HashSet<pecofence_core::IconKey> = HashSet::new();
            for ev in &events {
                if let FsEvent::Modified(p) | FsEvent::RenamedNew(p) | FsEvent::Added(p) = ev
                    && let Some(id) = self.state.item_by_path(p)
                    && let Some(item) = self.state.item(id)
                    && invalidated.insert(item.icon_key.clone())
                {
                    self.ctx.icons.borrow_mut().invalidate(&item.icon_key);
                    // Draw keys are `<cache_key><variant>@<px>`: drop every size / variant.
                    self.ctx
                        .bitmaps
                        .borrow_mut()
                        .remove_prefix(&IconCache::cache_key(&item.icon_key));
                }
            }
            let t1 = Instant::now();
            self.refresh_all();
            // A fence drawn before the invalidation above (the one a new file was made in,
            // `route_pending_creation`) lost the icon request it had just made, and
            // `refresh_all` leaves a fence with the same items alone: such a fence asks again.
            // (With animations on the layout glide's next frame did; with them off the new
            // folder kept its loading tile for as long as its name box was open.)
            for w in self.fences.values() {
                w.redraw_if_pending_icons();
            }
            // A new file that came after the others in a fence too short for all its icons
            // stood below its edge and looked as if it never came (feedback #230): the fence
            // scrolls to the last one that came.
            if touches_desktop {
                let mut seen = HashSet::new();
                for (fence, item) in arrived.iter().rev() {
                    if seen.insert(*fence)
                        && let Some(w) = self.window_for(*fence)
                    {
                        w.reveal_arrived(*item);
                    }
                }
                // The new folder that was just named, which a rule for that name took: Enter
                // opens it there, as on a Windows desktop.
                if let Some((item, was)) = with_keyboard
                    && let Some(fence) = self.fence_of_item(item).filter(|f| *f != was)
                {
                    self.show_dropped(&[item], fence);
                }
            }
            tracing::debug!(
                refresh_all_ms = t1.elapsed().as_secs_f32() * 1000.0,
                "fs change refresh timing"
            );
        }
        if report.changed() || renamed > 0 || folder_order_changed {
            self.schedule_save();
        }
        // Files of a paste that this batch brought in are selected in their fence.
        self.select_pasted();
        self.push_workspace_summary();
        // A folder shown in a fence that this batch took away is looked for from now on.
        self.arm_portal_back_check();
        self.desktop_listing = None;
        // The changes that came while the desktop was listed: the next batch, armed as theirs
        // was before this one was taken up.
        if listed && self.fs_pending.lock().is_ok_and(|p| !p.is_empty()) {
            window::post_message(self.control.hwnd(), WM_APP_FS_CHANGED, 0, 0);
        }
    }

    /// TIMER_TMP_SETTLE: the `.tmp` the rules held back are old enough now.
    pub(super) fn sync_settled_tmp(&mut self) {
        let report = self.sync_desktop_if_available("tmp settled");
        if report.changed() {
            self.refresh_all();
            self.schedule_save();
            self.push_workspace_summary();
        }
    }

    /// Reconciles the item table with the desktop — unless the desktop folder is unreachable
    /// (removable / network drive), in which case nothing is orphaned and we retry later.
    pub(super) fn sync_desktop_if_available(
        &mut self,
        reason: &'static str,
    ) -> crate::state::SyncReport {
        // A start that waits for its reads files the desktop itself when they are in.
        if reason != "startup" && self.start_waits_for_reads() {
            tracing::debug!(
                reason,
                "desktop sync left to the start, which waits for its reads"
            );
            return crate::state::SyncReport::default();
        }
        // Listed off this thread for a batch of changes (`on_fs_batch`) and at the start
        // (`StartRead`); every other sync reads the folders here, and a listing that waits for
        // its batch is older than this sync.
        let listing =
            (self.desktop_listing.take()).filter(|_| matches!(reason, "fs change" | "startup"));
        let listing = listing.unwrap_or_else(|| DesktopListing::read(false));
        self.desktop_syncs += 1;
        if !listing.available {
            if !self.desktop_unavailable {
                tracing::warn!(reason, "desktop folder unavailable; keeping item records");
                if let Some(t) = &self.tray {
                    t.show_info(
                        "PecoFence",
                        pecofence_core::i18n::text(
                            "桌面文件夹暂时无法访问（位于移动磁盘或网络位置），各项目所在的栅栏和位置都会保留。",
                        ),
                        true,
                    );
                }
            }
            self.desktop_unavailable = true;
            return crate::state::SyncReport::default();
        }
        if self.desktop_unavailable {
            tracing::info!(reason, "desktop folder is back");
            self.desktop_unavailable = false;
        }
        self.follow_moved_desktop(reason);
        let started = Instant::now();
        let DesktopListing {
            mut entries,
            unread,
            names,
            took,
            ..
        } = listing;
        // With the real icons hidden, the Recycle Bin and the other special desktop items would
        // be unreachable: surface the ones Windows shows inside the inbox fence. When the
        // setting is off they drop out of the listing and are orphaned (hidden) at once.
        if self.state.config.settings.hide_real_icons && !self.no_hide_icons {
            if self._shell_watch.is_none() {
                // No change notices for the Recycle Bin: ask it every time.
                shell::recycle_bin_changed();
            }
            entries.extend(shell::enumerate_special_desktop_items());
        }
        self.hold_unread_shortcuts(reason, &mut entries);
        let listed = took + started.elapsed();
        self.state.set_names_read(names);
        // The files a paste or a drop is bringing go into their fence with this pass
        // (`route_pending_creation` then only gives them their place between its icons).
        if !self.pending_routes.is_empty() {
            let routes = (self.pending_routes.iter())
                .map(|r| (ItemKey::from_path(&r.path.to_string_lossy()), r.fence))
                .collect();
            self.state.set_routes_for_new(routes);
        }
        let report = self.state.sync_desktop_partly_read(&entries, &unread);
        if !self.pending_routes.is_empty() {
            self.state.set_routes_for_new(HashMap::new());
        }
        let synced = (took + started.elapsed()).saturating_sub(listed);
        if let Some(at) = self.state.take_tmp_settle_at() {
            let wait_s = (at - pecofence_core::now_unix()).max(0) as u32;
            window::set_timer(self.control.hwnd(), TIMER_TMP_SETTLE, wait_s * 1000 + 500);
        }
        tracing::debug!(
            reason,
            items = entries.len(),
            ?unread,
            ?report,
            list_ms = listed.as_secs_f32() * 1000.0,
            sync_ms = synced.as_secs_f32() * 1000.0,
            "desktop synced"
        );
        report
    }

    /// New shortcuts whose target is not read yet stay out of this pass: the rules ask for the
    /// target (类型：程序), and reading it here made every fence stand still while Windows
    /// looked at the new files (40 new shortcuts at once: 1.4 to 3.5 s). Their targets are read
    /// off the UI thread (`lnk_targets`), and the pass after that files them
    /// (`lnk_targets_read`). Only passes that follow a change on the desktop wait like this:
    /// at the start and after an operation of our own everything is filed at once. A shortcut
    /// whose target has not come within [`LNK_HOLD_MAX`] is read by the pass itself.
    fn hold_unread_shortcuts(
        &mut self,
        reason: &'static str,
        entries: &mut Vec<shell::DesktopEntry>,
    ) {
        let before = std::mem::take(&mut self.lnk_held);
        let mut held: HashMap<PathBuf, Instant> = HashMap::new();
        let mut waited_too_long = 0usize;
        if self.state.config.rules.keep_updated
            && matches!(reason, "fs change" | "housekeeping" | "tmp settled")
        {
            entries.retain(|e| {
                // A shortcut of no bytes is still being written: the rules leave it out.
                let name = e.file_name.to_lowercase();
                if e.is_folder
                    || e.size == 0
                    || e.origin == shell::EntryOrigin::Namespace
                    || !(name.ends_with(".lnk") || name.ends_with(".url"))
                    || self.state.live_item_by_path(&e.path).is_some()
                {
                    return true;
                }
                let path = e.path.to_string_lossy();
                if lnk_targets::known(&path, Some((e.mtime, e.size))).is_some() {
                    return true;
                }
                let since = before.get(&e.path).copied().unwrap_or_else(Instant::now);
                if since.elapsed() > LNK_HOLD_MAX {
                    waited_too_long += 1;
                    return true;
                }
                lnk_targets::ask(&path, Some((e.mtime, e.size)));
                held.insert(e.path.clone(), since);
                false
            });
        }
        if !held.is_empty() || !before.is_empty() || waited_too_long > 0 {
            tracing::debug!(
                reason,
                waiting = held.len(),
                waited_before = before.len(),
                waited_too_long,
                "new shortcuts stay out of the sync until their targets are read off the UI thread"
            );
        }
        if !held.is_empty() {
            // Should no answer come (no thread for the drive), the pass after this wait reads
            // them itself.
            window::set_timer(
                self.control.hwnd(),
                lnk_targets::TIMER_LNK_HELD,
                LNK_HOLD_MAX.as_millis() as u32 + 200,
            );
        }
        self.lnk_held = held;
    }

    /// F5: re-read what this fence shows (portal folder or desktop) and its icons, like
    /// Explorer's refresh.
    pub(super) fn manual_refresh(&mut self, fence: FenceId) {
        let host = self.state.host_of(fence);
        let active = self.state.active_tab_of(host);
        let portal = self.state.portal_path(active).is_some();
        if portal {
            // A folder on a share is listed away from this thread, behind a new watch.
            if !self.read_share_portal(active, "f5") {
                self.state.refresh_portal(active);
            }
            // A watcher that exited with its folder is started again now that the user asks,
            // an unreachable folder's too.
            self.portal_watchers.retain(|_, (_, w)| w.is_running());
            if let Some(dir) = self.state.portal_path(active) {
                self.watcher_retry.remove(&dir);
            }
            self.ensure_portal_watchers();
        } else {
            // The user asks: the bin is asked at once, also while its worker rests.
            shell::recycle_bin_changed_by_us();
            let report = self.sync_desktop_if_available("manual refresh");
            self.route_pending_creation();
            if report.changed() {
                self.schedule_save();
            }
        }
        if let Some(f) = self.state.fence(active) {
            let keys: Vec<_> = self
                .state
                .items_of(f)
                .iter()
                .map(|it| it.icon_key.clone())
                .collect();
            let mut icons = self.ctx.icons.borrow_mut();
            let mut bitmaps = self.ctx.bitmaps.borrow_mut();
            for k in keys {
                icons.invalidate(&k);
                bitmaps.remove_prefix(&IconCache::cache_key(&k));
            }
        }
        if portal {
            // Another portal on the same folder shares the items just re-read.
            self.refresh_portal_fences(&[active]);
        } else {
            self.refresh_fence(active);
        }
        if let Some(w) = self.fences.get(&host) {
            w.drop_icons();
        }
        self.push_workspace_summary();
    }
}
