//! Shell file operations off the UI thread. `IFileOperation::PerformOperations` blocks for
//! hundreds of milliseconds on a OneDrive folder; run on the UI thread it froze every fence's
//! animation and the shell drag image at the very moment of a drop. Explorer performs file
//! operations on its own worker threads and lets the folder-change notifications update the
//! views; this does the same: a worker STA thread runs the operation, the result is queued and
//! the control window is poked, and the folder watchers (plus a targeted portal refresh on
//! completion) bring the items in.

use super::*;
use pecofence_platform::com::OleGuard;
use pecofence_platform::winevent::WinEventHook;

/// The hidden progress window of a file operation Windows runs in this process (an operation
/// on files; one on a folder runs in the helper, which has the same watch) gives the foreground
/// back to the window that had it: `progress_front::watch`.
pub(super) fn watch_progress_windows() -> Option<WinEventHook> {
    fn own_front(front: HWND) {
        crate::anchor::note_front(front);
        super::helper_files::fence_in_front(front);
    }
    let hook = pecofence_platform::progress_front::watch(own_front, crate::anchor::front_before);
    // The window in front now, until the first change is heard.
    crate::anchor::note_front(desktop::foreground_window());
    hook
}

/// The items a transfer wrote at its destination, as the shell reported them item by item
/// (`shell::transfer_to_folder`): each path with the creation time read at that moment.
pub(super) type MadePaths = Arc<Mutex<Vec<shell::MadeItem>>>;

/// The paths reported so far.
pub(super) fn made_paths(made: &MadePaths) -> Vec<PathBuf> {
    (made.lock()).map_or_else(
        |_| Vec::new(),
        |m| m.iter().map(|(p, _)| p.clone()).collect(),
    )
}

/// Two paths of one file, whatever their case.
fn same_file(a: &Path, b: &Path) -> bool {
    ItemKey::from_path(&a.to_string_lossy()) == ItemKey::from_path(&b.to_string_lossy())
}

/// What to do on the UI thread once the operation has finished.
pub(super) enum FileOpThen {
    /// Files placed into a portal's folder or a folder item (drop / 移动到栅栏): re-read the
    /// destination and the source folders' portals right away.
    IntoFolder {
        dest: PathBuf,
        copy: bool,
        sources: Vec<PathBuf>,
        /// What the operation wrote into `dest`: a file of a name that was taken there counts
        /// as dropped only when it is in here (`settle_held`).
        made: MadePaths,
    },
    /// Files moved / copied onto the desktop with `PendingRoute`s for where they should land:
    /// a cancelled or failed operation withdraws those routes.
    ToDesktop {
        routed: Vec<PathBuf>,
        copy: bool,
        what: &'static str,
        /// The fence the files were dropped on, and the desktop files that already had the
        /// name of one of them. No route leads those into the fence: until the user answers
        /// Windows' question each is another file. One that Windows replaced (it is in
        /// `made`, what the operation wrote) is the dropped file from then on and goes into
        /// the fence; one that was skipped stays where it is.
        to: FenceId,
        same_name: Vec<PathBuf>,
        made: MadePaths,
    },
    /// Paste into the folder the files already live in ("xxx - 副本"). `made`: the copies, as
    /// the shell reported each one it made: what Ctrl+Z takes back.
    Duplicate { made: MadePaths },
    /// A rename the filesystem refused, retried through the shell for its permission prompt.
    /// The folder watcher pairs the rename, so the item keeps its fence. `recorded`: it is in
    /// Windows' undo list (not one of several files, whose step PecoFence has itself).
    Rename { recorded: bool },
    /// The shell's own delete of `paths`; the folder watchers take the items away.
    /// `recycled`: set by the worker when an item went into the Recycle Bin, so the delete can
    /// be undone (a USB stick, a network folder and 「不将文件移到回收站」 delete for good).
    Delete {
        paths: Vec<PathBuf>,
        permanent: bool,
        started: Instant,
        recycled: Arc<std::sync::atomic::AtomicBool>,
    },
    /// 清空回收站: the bin is asked again for its icon.
    EmptyBin,
    /// Ctrl+Z of items made from a fence (`UndoStep::Created`): they went to the Recycle Bin.
    UndoCreated,
}

pub(super) struct FileOp {
    pub(super) paths: Vec<PathBuf>,
    pub(super) dest: PathBuf,
    pub(super) copy: bool,
    pub(super) rename_on_collision: bool,
    pub(super) owner: Option<HWND>,
    pub(super) then: FileOpThen,
}

/// Finished operations waiting for the UI thread, each with its serial (`Err` carries the error
/// text: COM errors are not `Send`).
pub(super) type FileOpResults =
    Arc<Mutex<Vec<(u64, FileOpThen, std::result::Result<bool, String>)>>>;

impl App {
    /// Starts `op` on a worker thread; `drain_fileops` handles the outcome.
    pub(super) fn start_fileop(&mut self, op: FileOp) {
        let FileOp {
            paths,
            dest,
            copy,
            rename_on_collision,
            owner,
            then,
        } = op;
        // The copies of a paste within their folder are taken back here (`UndoStep::Created`),
        // so Windows' undo list gets no record of them: its own undo of one copy keeps Explorer
        // busy for 22 to 136 s on a desktop of 2,000 files (1 s with 300), and the copy stays
        // that long.
        let recorded = !matches!(then, FileOpThen::Duplicate { .. });
        let made = match &then {
            FileOpThen::IntoFolder { made, .. }
            | FileOpThen::ToDesktop { made, .. }
            | FileOpThen::Duplicate { made } => Some(made.clone()),
            _ => None,
        };
        // Windows' question for an operation on a folder no longer keeps the fence from input
        // (the operation runs in the helper), so the same items can be asked for again while
        // it stands: an operation on an item that a running one was given is not started.
        if let Some(busy) = paths.iter().find(|p| self.in_fileop(p)) {
            tracing::info!(
                count = paths.len(),
                busy = %busy.display(),
                "file operation not started: a running operation was given one of its items"
            );
            return;
        }
        let given = paths.clone();
        let started = self.run_fileop(owner, then, move |owner| {
            shell::transfer_to_folder(
                &paths,
                &dest,
                owner,
                copy,
                rename_on_collision,
                recorded,
                made.as_ref(),
            )
        });
        if started {
            self.transferring.push((self.fileop_serial, given));
        }
    }

    /// A file operation that still runs was given `path`.
    fn in_fileop(&self, path: &PathBuf) -> bool {
        let moved = |(_, paths): &(u64, Vec<PathBuf>)| paths.contains(path);
        self.deleting.contains(path) || self.transferring.iter().any(moved)
    }

    /// Renames each file to its new path (same folder) through the shell on a worker thread
    /// (see [`FileOpThen::Rename`]).
    pub(super) fn start_shell_rename(
        &mut self,
        files: Vec<(PathBuf, PathBuf)>,
        owner: HWND,
        recorded: bool,
    ) {
        self.run_fileop(Some(owner), FileOpThen::Rename { recorded }, move |owner| {
            shell::rename_with_prompt(&files, recorded, owner)
        });
    }

    /// The shell's delete of `paths` (Recycle Bin, or permanent with Shift, with Explorer's
    /// own dialogs; `shell::delete_items`) on a worker thread. It can return many seconds
    /// after the files are gone (a full Recycle Bin, an antivirus checking each file), and on
    /// the UI thread every fence stopped responding until then (#92). Files a delete still
    /// running was given are left out: a second press of Delete before the first one finished
    /// started another delete of the same files (feedback #108).
    pub(super) fn start_shell_delete(
        &mut self,
        mut paths: Vec<PathBuf>,
        owner: HWND,
        permanent: bool,
    ) {
        let asked = paths.len();
        paths.retain(|p| !self.in_fileop(p));
        let count = paths.len();
        if count < asked {
            tracing::info!(
                asked,
                left = count,
                "shell delete: files already being deleted are left out"
            );
        }
        if count == 0 {
            return;
        }
        self.deleting.extend(paths.iter().cloned());
        tracing::info!(count, permanent, "shell delete started");
        let recycled = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let then = FileOpThen::Delete {
            paths: paths.clone(),
            permanent,
            started: Instant::now(),
            recycled: recycled.clone(),
        };
        let job_paths = paths.clone();
        let spawned = self.run_fileop(Some(owner), then, move |owner| {
            let _loads = pecofence_platform::shell_menu::LoadWatch::new("Delete");
            // The shell says which items went into the Recycle Bin (`recycled`): only such a
            // delete is in Windows' undo list.
            let done = shell::delete_items(&job_paths, owner, permanent, &recycled);
            // True when a file is gone: the delete was not declined in Windows' own dialog.
            done.map(|_| job_paths.iter().any(|p| !p.exists()))
        });
        if !spawned {
            self.settle_delete(&paths);
        }
    }

    /// Ctrl+Z of items made from a fence: each goes to the Recycle Bin on a worker thread,
    /// without a record in Windows' undo list and without a dialog. One that is gone already
    /// is left out, and so is a path that holds another item now (`born`: the creation time
    /// of the item that was made). One the bin cannot take (a network folder, a USB stick, too
    /// large) stays where it is, never deleted for good, and the user is told.
    pub(super) fn start_undo_created(
        &mut self,
        items: Vec<(PathBuf, Option<std::time::SystemTime>)>,
    ) {
        self.run_fileop(None, FileOpThen::UndoCreated, move |_| {
            let mut any = false;
            let mut left = None;
            for (path, born) in &items {
                let now = std::fs::metadata(path).and_then(|m| m.created()).ok();
                if born.is_none() || now != *born {
                    tracing::info!(
                        path = %path.display(),
                        ?born,
                        ?now,
                        "new item not recycled: the item that was made is not at this path"
                    );
                    continue;
                }
                match shell::recycle_unrecorded(path) {
                    Ok(done) => any |= done,
                    Err(error) => {
                        tracing::info!(%error, path = %path.display(), "new item not recycled: it stays where it is");
                        left = Some(error);
                    }
                }
            }
            match left {
                Some(error) => Err(error),
                None => Ok(any),
            }
        });
    }

    /// 清空回收站 from the bin's menu, with Windows' confirmation and progress, on a worker
    /// thread: a big bin takes a while to empty.
    pub(super) fn start_empty_recycle_bin(&mut self, owner: HWND) {
        tracing::info!("emptying the Recycle Bin");
        self.run_fileop(Some(owner), FileOpThen::EmptyBin, shell::empty_recycle_bin);
    }

    fn run_fileop(
        &mut self,
        owner: Option<HWND>,
        then: FileOpThen,
        job: impl FnOnce(Option<HWND>) -> pecofence_platform::Result<bool> + Send + 'static,
    ) -> bool {
        let owner = owner.map(|h| h.0 as isize);
        let results = self.fileops_done.clone();
        let control = self.control.hwnd().0 as isize;
        let serial = self.fileop_serial + 1;
        let spawned = std::thread::Builder::new()
            .name("pecofence-fileop".into())
            .spawn(move || {
                // The shell's copy engine wants an STA; its progress / conflict dialogs run on
                // this thread, parented to the fence window.
                let _sta = OleGuard::init();
                let owner = owner.map(|h| HWND(h as *mut core::ffi::c_void));
                // No text: the operation ran in a helper process that ended without its
                // answer, and what it did is not known (`drain_fileops`).
                let lost = |e: &pecofence_platform::Error| e.code() == shell::E_HELPER_LOST;
                let text = |e: pecofence_platform::Error| match lost(&e) {
                    true => String::new(),
                    false => e.to_string(),
                };
                let result = job(owner).map_err(text);
                if let Ok(mut r) = results.lock() {
                    r.push((serial, then, result));
                }
                window::post_message(
                    HWND(control as *mut core::ffi::c_void),
                    WM_APP_COMMAND,
                    0,
                    0,
                );
            });
        match spawned {
            Ok(_) => {
                self.fileops_running += 1;
                crate::fence_window::own_file_op_started();
                self.fileop_serial = serial;
                true
            }
            Err(e) => {
                tracing::warn!(error = %e, "file operation thread failed to start");
                false
            }
        }
    }

    /// The record of a paste or drop into `to` belongs to the file operation that was just
    /// started for it (`running`: how many ran before): only that operation's end settles the
    /// names that wait in it (`settle_held`).
    pub(super) fn pasted_carried_by_last_op(&mut self, to: FenceId, running: usize) {
        if self.fileops_running > running
            && let Some(p) = self.pasted.as_mut().filter(|p| p.fence == to)
        {
            p.op = Some(self.fileop_serial);
        }
    }

    /// The transfer `serial` has ended. The files of the paste or drop it carried whose name
    /// was taken at the destination when it started (`Pasted::held`, those of them `mine`
    /// names): the ones in `written` were replaced by the dropped files and count as dropped
    /// from now on, so they are selected with the others; the ones the user skipped in
    /// Windows' question are the files that stood there before, and stay unselected. The
    /// record of another paste or drop (a later one into the same folder) is left alone.
    fn settle_held(&mut self, serial: u64, mine: impl Fn(&Path) -> bool, written: &[PathBuf]) {
        let Some(p) = self.pasted.as_mut().filter(|p| p.op == Some(serial)) else {
            return;
        };
        let (settled, rest): (Vec<PathBuf>, Vec<PathBuf>) = std::mem::take(&mut p.held)
            .into_iter()
            .partition(|h| mine(h));
        p.held = rest;
        if settled.is_empty() {
            return;
        }
        let came: Vec<PathBuf> = settled
            .iter()
            .filter(|h| written.iter().any(|w| same_file(w, h)))
            .cloned()
            .collect();
        tracing::info!(
            fence = %p.fence,
            taken = settled.len(),
            replaced = came.len(),
            "files whose name was taken at the destination: the replaced ones count as dropped, the skipped ones do not"
        );
        p.paths.extend(came);
    }

    /// The delete of `paths` is over (or never started): another Delete may ask for them again.
    fn settle_delete(&mut self, paths: &[PathBuf]) {
        for p in paths {
            self.deleting.remove(p);
        }
    }

    /// Applies the outcome of every finished file operation (called from the command pump).
    pub(super) fn drain_fileops(&mut self) {
        let done: Vec<(u64, FileOpThen, std::result::Result<bool, String>)> = self
            .fileops_done
            .lock()
            .map(|mut d| d.drain(..).collect())
            .unwrap_or_default();
        let (any, mut unknown) = (!done.is_empty(), false);
        for (serial, then, mut result) in done {
            self.fileops_running = self.fileops_running.saturating_sub(1);
            crate::fence_window::own_file_op_ended();
            self.transferring.retain(|(op, _)| *op != serial);
            // The helper process of an operation on a folder ended without its answer (a
            // copy hook of another program crashed or hung in it): what it did is not known.
            // One notice; from here it is handled as an operation that was stopped, so
            // nothing is run again, the folders are read again and it is no step of Ctrl+Z.
            if matches!(&result, Err(e) if e.is_empty()) {
                tracing::warn!(
                    serial,
                    "file operation: its helper process ended without the answer: one notice, handled as stopped, no step of Ctrl+Z"
                );
                self.toast(
                    pecofence_core::i18n::text("文件操作没有完成，请检查文件。").to_string(),
                );
                // The process died inside Windows' file operation, which had held Windows'
                // file change notices back: they flow again, or Windows' desktop and File
                // Explorer would not follow their folders until Explorer starts again.
                let resumed = pecofence_platform::shell_notify::resume_after_lost_operation();
                tracing::info!(
                    serial,
                    resumed,
                    "file operation: Windows' file change notices, which the ended process had held back, flow again"
                );
                (result, unknown) = (Ok(false), true);
            }
            self.on_fileop_done(serial, then, result);
        }
        // A Ctrl+Z pressed while an operation was running (`undo_last`): its step is noted now.
        // After an operation with no known outcome it undoes nothing: the newest step would
        // be an older one, which the user did not mean.
        if self.undo_waiting && self.fileops_running == 0 {
            self.undo_waiting = false;
            if unknown {
                tracing::info!(
                    "the Ctrl+Z that waited for a file operation undoes nothing: what the operation did is not known"
                );
            } else {
                self.undo_last("Ctrl+Z, after the file operation");
            }
        }
        if any {
            // A paste's files may be in their fence now; those the folder watcher still has
            // to report count as just pasted from here, however long the copy took.
            if let Some(p) = self.pasted.as_mut() {
                p.since = Instant::now();
            }
            self.select_pasted();
        }
    }

    pub(super) fn toast(&self, text: String) {
        if let Some(t) = &self.tray {
            t.show_info("PecoFence", &text, true);
        }
    }

    /// Operation `serial` finished; if it was the move of a paste of cut files (`paste_into`),
    /// the clipboard is emptied once the files moved; after a cancel or failure they stay on
    /// it. Something copied or cut meanwhile (the move can take minutes) is left alone.
    fn settle_cut_paste(&mut self, serial: u64, moved: bool) {
        if let Some((op, seq)) = self.cut_paste
            && op == serial
        {
            self.cut_paste = None;
            if moved && clipboard::sequence() == seq {
                self.finish_cut_paste();
            }
        }
    }

    fn on_fileop_done(
        &mut self,
        serial: u64,
        then: FileOpThen,
        result: std::result::Result<bool, String>,
    ) {
        // An operation that went through and that the shell recorded in Windows' undo list is a
        // step of Ctrl+Z (`undo.rs`), whoever started it (the command line's file moves too:
        // their records sit in the same list), so the stack here and that list stay in step.
        let went_through = matches!(result, Ok(true));
        if !went_through {
            tracing::debug!(
                serial,
                "file operation is no step of Ctrl+Z: it did not go through"
            );
        }
        if went_through {
            match &then {
                FileOpThen::IntoFolder { .. } => {
                    self.note_fileop_for_undo("files into a folder", true)
                }
                FileOpThen::ToDesktop { .. } => {
                    self.note_fileop_for_undo("files onto the desktop", true)
                }
                // Not in Windows' list (`start_fileop`): the copies are noted below, once the
                // last of them is claimed.
                FileOpThen::Duplicate { .. } => {}
                FileOpThen::Rename { recorded: true } => {
                    self.note_fileop_for_undo("rename through the shell", true)
                }
                FileOpThen::Rename { recorded: false } => {}
                // Shift+Delete, and a delete that put nothing into the Recycle Bin (a drive
                // without one, the bin switched off, a delete inside the bin), leave nothing
                // to undo.
                FileOpThen::Delete {
                    paths,
                    permanent,
                    recycled,
                    ..
                } => {
                    let lost = *permanent || !recycled.load(std::sync::atomic::Ordering::Relaxed);
                    if lost {
                        self.note_fileop_for_undo("permanent delete", false);
                    } else {
                        self.note_delete_for_undo(paths);
                    }
                }
                FileOpThen::EmptyBin | FileOpThen::UndoCreated => {}
            }
        }
        match then {
            FileOpThen::IntoFolder {
                dest,
                copy,
                sources,
                made,
            } => {
                self.settle_cut_paste(serial, matches!(result, Ok(true)));
                // However it ended: what it wrote over a file of the same name is part of the
                // drop or paste, what the user skipped is not.
                let written = made_paths(&made);
                self.settle_held(serial, |p| p.parent() == Some(dest.as_path()), &written);
                match &result {
                    Ok(true) => {
                        // `written`: the files the shell reported as made in the folder; fewer
                        // than `count` when the user skipped some in Windows' question.
                        tracing::info!(count = sources.len(), written = written.len(), copy, place = shell::path_place(&dest), dest = %dest.display(), "placed into folder")
                    }
                    Ok(false) => tracing::info!("move into folder cancelled by user"),
                    Err(e) => {
                        tracing::warn!(error = %e, "move into folder failed");
                        self.toast(pecofence_core::i18n::format(
                            "移动到文件夹失败：{0}",
                            std::slice::from_ref(e),
                        ));
                    }
                }
                // The watchers fire too; re-reading the folders involved now makes the drop
                // land without waiting for the batch.
                let mut dirs = vec![dest];
                for p in &sources {
                    if let Some(d) = p.parent()
                        && !dirs.iter().any(|x| x == d)
                    {
                        dirs.push(d.to_path_buf());
                    }
                }
                self.refresh_portals_in(&dirs);
            }
            FileOpThen::ToDesktop {
                routed,
                copy,
                what,
                to,
                same_name,
                made,
            } => {
                self.settle_cut_paste(serial, matches!(result, Ok(true)));
                let written = made_paths(&made);
                self.settle_held(serial, |p| same_name.iter().any(|s| s == p), &written);
                // However the operation ended: a desktop file of the same name that Windows
                // replaced is the dropped file from then on and goes into the fence, also
                // when a later question was cancelled.
                let replaced: Vec<ItemId> = same_name
                    .iter()
                    .filter(|p| written.iter().any(|w| same_file(w, p)))
                    .filter_map(|p| self.state.item_by_path(p))
                    .collect();
                if !same_name.is_empty() {
                    tracing::info!(
                        fence = %to,
                        same_name = same_name.len(),
                        replaced = replaced.len(),
                        went_through = matches!(result, Ok(true)),
                        "desktop files with the name of a dropped file: the replaced ones go into the fence dropped on"
                    );
                }
                if !replaced.is_empty() {
                    self.move_items_placed(&replaced, to, None);
                }
                // A cancelled or failed operation withdraws the routes of the files that never
                // came. The ones Windows did write before it stopped keep theirs: they are
                // on the desktop now, and the user dropped them on this fence.
                let never_came =
                    |p: &PathBuf| routed.contains(p) && !written.iter().any(|w| same_file(w, p));
                match result {
                    Ok(true) => {
                        tracing::info!(count = routed.len(), copy, what, "files transferred");
                    }
                    Ok(false) => {
                        tracing::info!(
                            arrived = written.len(),
                            "move to desktop cancelled by user"
                        );
                        self.pending_routes.retain(|r| !never_came(&r.path));
                        self.route_places.retain(|p, _| !never_came(p));
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, arrived = written.len(), "move to desktop failed");
                        self.pending_routes.retain(|r| !never_came(&r.path));
                        self.route_places.retain(|p, _| !never_came(p));
                        self.toast(pecofence_core::i18n::format(
                            "移动到桌面失败：{0}",
                            std::slice::from_ref(&e),
                        ));
                    }
                }
                // The expiry counts from the end of the operation for files still to appear.
                for r in self.pending_routes.iter_mut() {
                    if routed.contains(&r.path) {
                        r.since = Instant::now();
                    }
                }
            }
            FileOpThen::Duplicate { made } => {
                match &result {
                    Ok(true) => tracing::info!("pasted duplicates"),
                    Ok(false) => tracing::info!("paste cancelled by user"),
                    Err(e) => {
                        tracing::warn!(error = %e, "paste failed");
                        self.toast(pecofence_core::i18n::format(
                            "粘贴失败：{0}",
                            std::slice::from_ref(e),
                        ));
                    }
                }
                // The copies made (also by a paste cancelled halfway) go into the fence pasted
                // into: routes for the desktop ones, taken at once so they never show where
                // the rules would put them.
                let routes = self.pending_routes.len();
                self.claim_pasted_duplicates(Some(serial));
                // Ctrl+Z takes the copies away again, to the Recycle Bin, as it does with a
                // file 新建 made (also the copies of a paste that was cancelled halfway): the
                // ones the shell reported for this operation, each known by the creation time
                // read when it was reported, never files found by their names (another
                // program's 「报告 final.txt」 beside a copied 「报告.txt」).
                let reported = made
                    .lock()
                    .map(|mut m| std::mem::take(&mut *m))
                    .unwrap_or_default();
                let count = reported.len();
                let made = shell::top_made(reported);
                tracing::info!(
                    reported = count,
                    copies = made.len(),
                    first = ?made.first().map(|(p, _)| p),
                    "paste: the copies the shell made are the step Ctrl+Z takes back (not in Windows' undo list)"
                );
                self.note_made_for_undo(made);
                if self.pending_routes.len() > routes {
                    let report = self.sync_desktop_if_available("paste");
                    self.route_pending_creation();
                    if report.changed() {
                        self.refresh_all();
                        self.schedule_save();
                    }
                }
                self.refresh_portals();
            }
            FileOpThen::Delete {
                paths,
                permanent,
                started,
                recycled,
            } => {
                self.settle_delete(&paths);
                // The fences hear how it went: a delete that removed nothing (declined in
                // Windows' question, failed) must not leave one waiting for its icons to go.
                let gone = matches!(result, Ok(true));
                for w in self.fences.values() {
                    w.settle_user_delete(gone);
                }
                if gone {
                    // An empty bin's icon turns full at once, also while its worker rests.
                    shell::recycle_bin_took_items();
                    // The icons leave now, not with the folder watcher's next batch: from the
                    // third change in a row that batch waits 0.4 s, and a Delete pressed
                    // meanwhile found the deleted icon still selected (Delete, Delete, Delete
                    // down a fence stopped after two or three).
                    tracing::debug!(
                        count = paths.len(),
                        "our delete is done: the fences are read now"
                    );
                    self.on_fs_changed(true);
                }
                let count = paths.len();
                let ms = crate::share_log::millis(started.elapsed());
                // Where the files were (the first one's place): a delete on the Public Desktop
                // needs an administrator's yes (feedback #345). `gone`: the files went; false
                // when the person declined in Windows' question or nothing was removed.
                let place = paths.first().map(|path| shell::path_place(path));
                let place = place.as_deref().unwrap_or("none");
                match &result {
                    Ok(_) => {
                        let recycled = recycled.load(std::sync::atomic::Ordering::Relaxed);
                        tracing::info!(
                            count,
                            gone,
                            permanent,
                            recycled,
                            place,
                            ms,
                            "shell delete finished"
                        )
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, count, place, ms, "shell delete failed");
                        // Said as a failed rename is: until 0.5.6 the icons just stayed.
                        self.toast(pecofence_core::i18n::format(
                            "删除失败：{0}",
                            std::slice::from_ref(e),
                        ));
                    }
                }
                // Folder changes held back while the delete ran (`holds_for_own_delete`) are
                // shown by the call above when files went; a delete that failed part way may
                // have taken some too.
                if !gone {
                    self.on_fs_changed(true);
                }
            }
            FileOpThen::UndoCreated => {
                match &result {
                    Ok(done) => tracing::info!(done, "new items moved to the Recycle Bin"),
                    Err(e) => {
                        tracing::warn!(error = %e, "undo of new items: one could not go to the Recycle Bin and was left");
                        self.toast(
                            pecofence_core::i18n::text(
                                "撤销时有文件进不了回收站，没有删除，可以手动删除。",
                            )
                            .to_string(),
                        );
                    }
                }
                shell::recycle_bin_took_items();
            }
            FileOpThen::EmptyBin => {
                match &result {
                    Ok(_) => tracing::info!("Recycle Bin emptied"),
                    Err(e) => tracing::warn!(error = %e, "emptying the Recycle Bin failed"),
                }
                shell::recycle_bin_changed_by_us();
                window::post_message(self.control.hwnd(), WM_APP_FS_CHANGED, 1, 0);
            }
            FileOpThen::Rename { .. } => match &result {
                Ok(true) => tracing::info!("item renamed through the shell"),
                Ok(false) => tracing::info!("rename cancelled by user"),
                Err(e) => {
                    tracing::warn!(error = %e, "rename through the shell failed");
                    self.toast(pecofence_core::i18n::format(
                        "重命名失败：{0}",
                        std::slice::from_ref(e),
                    ));
                }
            },
        }
    }
}
