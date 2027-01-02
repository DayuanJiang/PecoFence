//! Item commands: launch, inline rename, shell verbs, clipboard, moving items between fences,
//! routing of newly created desktop items, item view builder.

use super::*;
use pecofence_platform::dragdrop;

const VK_V: u32 = 0x56;
const VK_CONTROL: u32 = 0x11;

thread_local! {
    /// Ctrl+V is registered on the control window for the desktop (`App::follow_desktop_paste`).
    static DESKTOP_PASTE_KEY: Cell<bool> = const { Cell::new(false) };
}

/// The desktop's Ctrl+V was pressed with something else in front, or while the App was busy:
/// the shortcut is dropped and the key goes on to the window in front. A person who still
/// holds Ctrl gets the Ctrl+V from a V alone. After a quick Ctrl+V the Ctrl is up again by
/// the time this runs (0.08 s after the key on a PC just started): a V alone would be typed
/// as a letter and nothing pasted, so the whole combination goes on.
pub(super) fn pass_on_desktop_paste(control: HWND, why: &'static str) {
    if DESKTOP_PASTE_KEY.replace(false) {
        hotkey::unregister(control, HOTKEY_DESKTOP_PASTE);
    }
    let ctrl_held = window::key_down_async(VK_CONTROL);
    tracing::info!(why, ctrl_held, "Ctrl+V passed on to the window in front");
    if ctrl_held {
        window::send_key(VK_V);
    } else {
        window::send_key_held(VK_CONTROL, VK_V);
    }
}

/// A paste through the shell, ready to run (`App::paste_shell_items`).
pub(super) struct ShellPaste {
    fence: FenceId,
    dest: PathBuf,
    /// The folder's entries before the paste.
    before: HashSet<PathBuf>,
    /// The names the source describes (`FileGroupDescriptorW`).
    names: Vec<String>,
    /// The routes made for them before the paste.
    routed: Vec<PathBuf>,
    on_desktop: bool,
}

/// A paste whose files or whose folder are on a share, or a drop into a folder there, that waits
/// for what the share says (`App::ask_share_for_paste`, `App::ask_share_for_drop`).
pub(super) struct PasteWait {
    /// When it was asked for; also what tells it from the others.
    since: Instant,
    fence: FenceId,
    /// The folder the fence showed then, None for a fence of desktop icons.
    portal: Option<PathBuf>,
    /// The clipboard's sequence number then (0 for a drop).
    seq: u32,
    cut: bool,
    /// The files of a drop and what it does with them, None for a paste.
    dropped: Option<(Vec<PathBuf>, TransferMode)>,
}

/// How long a paste waits for a share: after that its files are not pasted any more.
const PASTE_WAIT: Duration = Duration::from_secs(60);
/// How long a paste asks a share for one name after the other: what is left is taken for there
/// (Windows says what is wrong once the files are copied). A share that is silent costs 21 s
/// for the first name already.
const PASTE_LOOK: Duration = Duration::from_secs(5);

/// What `paste_files` has to know from the disk, asked beforehand on a thread.
pub(super) struct PasteLook {
    seq: u32,
    /// How many of the files are not there.
    missing: usize,
    /// The share of the files did not answer in time (`PASTE_LOOK`).
    silent: bool,
    /// The entries of the folder, for copies within it.
    entries: HashSet<PathBuf>,
    /// The places in the folder whose names are taken.
    taken: HashSet<PathBuf>,
}

impl PasteLook {
    /// On a worker thread. `dest`: where the files go, a folder fence's folder with `portal`.
    /// A `drop` has to know the names taken there and nothing else.
    fn ask(
        paths: &[PathBuf],
        dest: Option<&Path>,
        (portal, cut, drop): (bool, bool, bool),
        seq: u32,
    ) -> Self {
        let late = |since: Instant| since.elapsed() > PASTE_LOOK;
        let started = Instant::now();
        let missing = (paths.iter())
            .filter(|p| !drop && !late(started) && !p.exists())
            .count();
        // (A disk that only had to wake up is slow as well, and its files are there.)
        let silent = missing > 0 && late(started);
        let within = |d: &&Path| !drop && !cut && !silent && all_in(paths, d);
        let entries = dest.filter(within).map(dir_entries).unwrap_or_default();
        let started = Instant::now();
        let place = |p: &PathBuf| Some(dest?.join(shell::transferred_name(p)?));
        let taken = (paths.iter().filter(|_| portal && !silent))
            .filter_map(place)
            .filter(|p| !late(started) && p.exists())
            .collect();
        Self {
            seq,
            missing,
            silent,
            entries,
            taken,
        }
    }
}

/// Are all of `paths` directly in `dir`?
fn all_in(paths: &[PathBuf], dir: &Path) -> bool {
    let key = ItemKey::from_path(&dir.to_string_lossy());
    let in_dir = |d: &Path| ItemKey::from_path(&d.to_string_lossy()) == key;
    paths.iter().all(|p| p.parent().is_some_and(in_dir))
}

/// Runs `job`'s paste: the shell's modal progress and name-conflict dialogs run here, so the
/// caller holds no App borrow.
pub(super) fn run_shell_paste(job: &ShellPaste) -> dragdrop::DropEffect {
    clipboard::paste_shell_items(&job.dest).unwrap_or_else(|error| {
        tracing::warn!(%error, folder = %job.dest.display(), "paste through the shell failed");
        dragdrop::DropEffect::None
    })
}

/// Hands `target` (a file, a folder, a web address, a `ms-settings:` page) to Windows on a
/// thread of its own, as an icon's double-click is (`App::start_launch`). `ShellExecuteEx`
/// comes back only once the program has started, or once a box of Windows is answered (the
/// target is gone, the program asks for administrator rights), and inside a command on the
/// UI thread no fence did anything until then (418 ms for the manual on a test box; a box
/// left open: for as long as it stood). `what` names the caller in the log; `done` gets the
/// outcome on that thread (the caller's own log line).
///
/// `owner`: the window of the caller (a fence). What Windows shows for the open is owned by a
/// hidden window at its place, as for an icon (`open_owner`, GitHub #284): with the fence
/// itself as the owner, the UAC prompt of a program that asks for administrator rights
/// waited in the taskbar whenever another program's window was in front (5 of 5 for a
/// script row).
pub(super) fn open_detached(
    target: impl Into<PathBuf>,
    owner: Option<HWND>,
    what: &'static str,
    done: impl FnOnce(&windows_core::Result<()>) + Send + 'static,
) {
    let (target, owner) = (target.into(), owner.map(|at| open_owner(at, None)));
    let under_way = OpenUnderWay::new();
    let spawned = std::thread::Builder::new()
        .name("pecofence-open".into())
        .spawn(move || {
            let _under_way = under_way;
            // The shell's verbs and the programs' own handlers want an STA.
            let _sta = pecofence_platform::com::OleGuard::init();
            let began = Instant::now();
            let owner = owner.as_ref().map(|o| o.hwnd());
            let opened = shell::shell_execute(&target, None, owner);
            tracing::info!(
                what,
                ok = opened.is_ok(),
                error = opened.as_ref().err().map(|e| e.to_string()),
                owned = owner.is_some(),
                ms = crate::share_log::millis(began.elapsed()),
                "open: Windows was asked on a thread of its own and has answered (ms: until the program had started or a box of Windows was closed)"
            );
            done(&opened);
        });
    if let Err(e) = spawned {
        tracing::warn!(what, error = %e, "open: no thread for it; nothing was opened");
    }
}

/// The owner of what Windows shows for an open or a start as administrator: a box of its
/// own (the target is gone) and the UAC prompt of a program that asks for administrator
/// rights, which is in front only with an owner that belongs to the foreground window or is
/// it (`OpenOwner`). Made on the UI thread; it goes with the open's thread.
pub(super) fn open_owner(fallback: HWND, from: Option<HWND>) -> window::OpenOwner {
    let owner = window::OpenOwner::new(fallback, from);
    tracing::info!(
        of_front = owner.of_front(),
        took_front = owner.took_front(),
        "open: the owner of what Windows shows for it (a box of its own, the UAC prompt) is a hidden window that belongs to the foreground window (of_front) or took the foreground itself (took_front); with neither the UAC prompt may wait in the taskbar"
    );
    owner
}

/// How many opens are with Windows on a thread of their own (`OpenUnderWay`).
static OPENS_UNDER_WAY: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The opens, and the drops onto a program, that are with Windows on a thread of their own.
fn with_windows() -> usize {
    OPENS_UNDER_WAY.load(std::sync::atomic::Ordering::SeqCst)
        + pecofence_platform::dragdrop::program_drops_with_windows()
}

/// The Windows session ends (a sign-out, a shutdown or a restart; not a request to close this
/// program alone, as a package update makes): the exit waits for no open then. Windows ends
/// every program of the session, the opened one as well, and a process that stayed would be
/// one more for it to end.
static SESSION_ENDS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `WM_ENDSESSION` came for the end of the session itself.
pub(super) fn session_ends_now() {
    SESSION_ENDS.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// An open that is with Windows on a thread of its own, from the click until the call is
/// back: the exit waits for these (`wait_for_opens`).
pub(super) struct OpenUnderWay(());

impl OpenUnderWay {
    pub(super) fn new() -> Self {
        OPENS_UNDER_WAY.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Self(())
    }
}

impl Drop for OpenUnderWay {
    fn drop(&mut self) {
        OPENS_UNDER_WAY.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// How many opens the exit stays for: the ones with Windows on their threads right now; none
/// when the session ends (the line says how many are left to Windows then).
pub(super) fn opens_under_way() -> usize {
    let opens = with_windows();
    if opens > 0 && SESSION_ENDS.load(std::sync::atomic::Ordering::SeqCst) {
        tracing::info!(
            opens,
            "exit: the session ends; the opens that are still with Windows are not waited for (Windows ends the session's programs, and a process that stayed would hold nothing back)"
        );
        return 0;
    }
    opens
}

impl App {
    /// The end of `shutdown` when the process outlives its fences: it stays for an open
    /// that is still with Windows (`wait_for_opens`) or for scripts that tidy up
    /// (`EndingScripts::wait`), or it starts the new version of the ZIP edition before it ends.
    /// Nothing else of this PecoFence stays. The command line's pipe
    /// closes, the hooks on other programs' windows and on the mouse go, and every window of
    /// this thread goes (a settings window or a notice that was open, the Control window with
    /// the hotkeys, timers and raw input Windows keeps for it). So no key, command or dialog
    /// of another program reaches this process any more, and the PecoFence that starts
    /// meanwhile finds the pipe and the hotkeys free: one that found the pipe taken ran
    /// without the command line. The hidden owners of the opens stay: Windows calls into
    /// them until the programs have started.
    pub(super) fn leave_the_process(&mut self, new_version: bool, scripts: usize) {
        let began = Instant::now();
        let control = self.control.hwnd();
        pecofence_platform::hangwatch::ending();
        self._ipc = None;
        self._progress_watch = None;
        self._desktop_drop_watch = None;
        crate::dialog_jump::set_enabled(false, control);
        crate::dialog_jump::set_offering(false, control);
        crate::double_ctrl::set_enabled(false, control);
        if let Some(a) = self.anchor.borrow_mut().as_mut() {
            a.end_hooks();
        }
        let editor = self.smart_editor.take().map(|e| e.host);
        let hosts = self.settings.take().into_iter().chain(editor);
        let hosts: Vec<_> = hosts.chain(self.hosts_going.drain(..)).collect();
        let long = (new_version || with_windows() > 0)
            && (hosts.iter()).all(|h| pecofence_platform::hangwatch::browser_answers(h.hwnd(), 20));
        if long {
            // Their browsers close with them, as when the user closes these windows.
            drop(hosts);
        } else {
            // For the second that scripts take to tidy up, or with a browser that gives no
            // answer, they are only taken off the screen and left to end with the process, as
            // the fences with a web page (`shutdown`): closing one waits for its browser.
            for host in hosts {
                let _ = pecofence_platform::desktop::set_cloak(host.hwnd(), true);
                std::mem::forget(host);
            }
        }
        // The helper gets no further request and ends itself: at once when it is idle, one
        // with a copy running or a prompt up when that is through.
        self.shell_host.borrow_mut().retire_all("PecoFence ends");
        // So does the process kept for the next dialog or file operation.
        crate::shell_shot::let_kept_go();
        let windows = window::destroy_thread_windows("PecoFence.", long);
        tracing::info!(
            opens = with_windows(),
            scripts,
            new_version,
            windows,
            ms = began.elapsed().as_millis() as u64,
            "exit: the pipe, the hooks and the windows of this PecoFence are gone; the process alone stays (for an open that is still with Windows, for scripts that tidy up, or to start the new version)"
        );
    }
}

/// The last thing of the exit, with the fences and the tray icon gone, the end's line in the
/// log and the instance's name given up (a PecoFence started meanwhile starts as any other; a
/// line logged from here on goes to the log that start put aside): waits for the opens that
/// are still with Windows, `limit` at most. The end of the process ends their threads, and what was clicked a moment
/// before the quit would not start; when the call was made inside a command on the UI
/// thread, the quit came after it. The limit is for a box of Windows nobody answers.
pub(crate) fn wait_for_opens(limit: Duration) -> bool {
    let began = Instant::now();
    let at_first = with_windows();
    if SESSION_ENDS.load(std::sync::atomic::Ordering::SeqCst) {
        return false;
    }
    // With this thread's messages taken: Windows calls into the owner's thread while it
    // starts the program, and an exit that only slept kept the open waiting to the limit.
    window::pump_while(|| with_windows() > 0, limit);
    if at_first > 0 {
        tracing::info!(
            at_first,
            left = with_windows(),
            waited_ms = began.elapsed().as_millis() as u64,
            "exit: waited for the opens that were still with Windows on their threads (left: given up at the limit, their programs may not start)"
        );
    }
    at_first > 0
}

/// A launch that ended on its worker thread (`App::start_launch`).
pub(super) struct Launched {
    /// The fence item and the fence it was opened from; None for a path that is no item (a row
    /// of the Peek search from the whole computer).
    item: Option<(ItemId, FenceId)>,
    path: PathBuf,
    is_folder: bool,
    error: Option<String>,
    /// The thread downloaded an online-only shortcut and opened nothing: `launch_decided`
    /// opens it, with this as its `inside`.
    decide_again: Option<bool>,
    /// 以管理员身份运行 that could not start the program (not a refused prompt): its notice is
    /// due (`App::run_as_admin`).
    admin_failed: bool,
}

/// Why [`App::rename_item_to`] declined.
/// What 新建 in a fence makes.
pub(super) enum NewItem<'a> {
    Folder,
    Text,
    /// One of the kinds of Explorer's own 新建.
    Kind(&'a pecofence_platform::shell_new::NewKind),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum RenameError {
    /// Namespace item, or no path / parent folder to rename within.
    Unsupported,
    /// Empty, `.`/`..`, or contains a character Windows forbids in file names.
    InvalidName,
    /// Another entry of that name is already in the folder.
    Exists,
    /// Access denied (message): the folder needs administrator rights (the Public Desktop),
    /// a file inside the folder being renamed is open, or another program has the file open
    /// (feedback #207). The shell's rename takes it over with Explorer's own dialogs.
    Denied(String),
    /// The filesystem refused (message).
    Io(String),
}

/// A rename that waited this long for the disk or a share's server gets a log line.
const RENAME_SLOW_MS: u64 = 500;

/// Renames the file `old` to `new` (`same`: the same name in another case) unless a file of
/// that name is there. On any thread: every call asks the disk, or a share's server.
pub(super) fn rename_on_disk(
    old: &Path,
    new: &Path,
    same: bool,
) -> std::result::Result<(), RenameError> {
    if !same && new.exists() {
        return Err(RenameError::Exists);
    }
    // Not `std::fs::rename`: that would replace a file created at `new` since the check.
    shell::rename_no_replace(old, new).map_err(rename_error)
}

fn rename_error(e: std::io::Error) -> RenameError {
    tracing::warn!(error = %e, "rename failed");
    // ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION: another program has the file open. A notice
    // said "(os error 32)"; Explorer names the program and offers to try again.
    if matches!(e.raw_os_error(), Some(32 | 33)) {
        tracing::info!("rename: the file is in use; the shell's rename shows Explorer's dialog");
        return RenameError::Denied(e.to_string());
    }
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => RenameError::Denied(e.to_string()),
        std::io::ErrorKind::AlreadyExists => RenameError::Exists,
        _ => RenameError::Io(e.to_string()),
    }
}

impl App {
    pub(super) fn item_views(&self, fence: &pecofence_core::Fence) -> Vec<ItemView> {
        // 筛选: only what matches the fence's filter.
        let filter = self.fence_filter(fence.id);
        let started = Instant::now();
        let items = self.state.items_of(fence);
        let (listed, total) = (started.elapsed(), items.len());
        let kept: Vec<_> = items
            .into_iter()
            .filter(|it| {
                filter
                    .as_deref()
                    .is_none_or(|q| filter::filter_keeps(it, q))
            })
            .collect();
        let matched = started.elapsed();
        let arrows = self.state.config.settings.icons.shortcut_arrows;
        let views: Vec<ItemView> = kept
            .into_iter()
            .map(|it| {
                let path = PathBuf::from(it.path().unwrap_or(""));
                let (_, icon_only) = crate::icons::icon_key_for(&path, it.is_folder, it.mtime);
                let mut view = ItemView::new(
                    it.id,
                    path,
                    it.display_name.clone(),
                    it.is_folder,
                    it.icon_key.clone(),
                    icon_only,
                    it.mtime,
                    it.size,
                );
                view.cloud = shell::cloud_mark(it.attrs, it.is_folder).map(|mark| {
                    let link = (view.path.extension()).is_some_and(|e| {
                        e.eq_ignore_ascii_case("lnk") || e.eq_ignore_ascii_case("url")
                    });
                    (mark, arrows && link)
                });
                view
            })
            .collect();
        // What a list of thousands costs before the window gets it, part by part.
        if total >= 500 {
            let ms = crate::share_log::millis;
            tracing::debug!(
                fence = %fence.id,
                items = total,
                shown = views.len(),
                sort_ms = ms(listed),
                filter_ms = ms(matched - listed),
                views_ms = ms(started.elapsed() - matched),
                "item list built for the window"
            );
        }
        views
    }

    /// Fence menu "新建 ▸": create the file/folder on the real desktop and remember which fence
    /// asked for it; the watcher's next Added event routes it there and opens rename.
    pub(super) fn create_desktop_item(&mut self, fence: FenceId, folder: bool) {
        self.create_desktop_item_of(
            fence,
            if folder {
                NewItem::Folder
            } else {
                NewItem::Text
            },
        );
    }

    /// The same for any kind 新建 offers: a folder, a text document, or one of the kinds of
    /// Explorer's own 新建 (an empty file, a copy of its template, or its starting bytes).
    pub(super) fn create_desktop_item_of(&mut self, fence: FenceId, what: NewItem) {
        let folder = matches!(what, NewItem::Folder);
        let portal_dir = self.state.portal_path(fence);
        // Ctrl+Shift+N in a smart or tool fence: it has no folder to make it in and would not
        // show a desktop item routed to it.
        if portal_dir.is_none()
            && let Some(f) = self.state.fence(fence).filter(|f| !f.holds_items())
        {
            let kind = if f.smart.is_some() { "smart" } else { "tool" };
            tracing::info!(%fence, kind, folder, "new item refused: the fence holds no items");
            return;
        }
        let Some(dir) = portal_dir.clone().or_else(shell::user_desktop) else {
            return;
        };
        let (base, ext) = match what {
            NewItem::Folder => (pecofence_core::i18n::text("新建文件夹").to_string(), ""),
            NewItem::Text => (
                pecofence_core::i18n::text("新建 文本文档").to_string(),
                ".txt",
            ),
            // A name Windows gives may hold what a file name cannot.
            NewItem::Kind(kind) => (
                pecofence_core::i18n::format("新建 {0}", std::slice::from_ref(&kind.name))
                    .replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], " "),
                kind.ext.as_str(),
            ),
        };
        use pecofence_platform::shell_new::NewContent;
        // None: a folder.
        let content = match what {
            NewItem::Folder => None,
            NewItem::Text => Some(NewContent::Empty),
            NewItem::Kind(kind) => Some(kind.content.clone()),
        };
        let (folder_dir, kind) = (dir.clone(), ext.to_string());
        let make = move || -> std::io::Result<PathBuf> {
            let mut path = dir.join(format!("{base}{kind}"));
            let mut n = 2;
            while path.exists() {
                path = dir.join(format!("{base} ({n}){kind}"));
                n += 1;
            }
            let Some(content) = content else {
                return std::fs::create_dir(&path).map(|()| path);
            };
            // `create_new`: a file another program put there since the check is not truncated.
            let mut file = std::fs::File::create_new(&path)?;
            use std::io::Write;
            match content {
                NewContent::Data(bytes) => file.write_all(&bytes)?,
                NewContent::Template(from) => file.write_all(&std::fs::read(from)?)?,
                NewContent::Empty => {}
            }
            Ok(path)
        };
        let kind = ext.to_string();
        // In a fence on a share the name is found and the file made on a thread of its own:
        // each of these calls waits for the server (73 s without an answer in a test).
        if portal_dir.as_deref().is_some_and(crate::state::on_share) {
            self.on_share_thread(folder_dir, make, move |app, created, shown| {
                shown(app);
                app.desktop_item_created(fence, portal_dir, &kind, created)
            });
            return;
        }
        let created = make();
        self.desktop_item_created(fence, portal_dir, &kind, created);
    }

    /// The new item of `create_desktop_item_of` was made (its path), or not.
    fn desktop_item_created(
        &mut self,
        fence: FenceId,
        portal_dir: Option<PathBuf>,
        ext: &str,
        created: std::io::Result<PathBuf>,
    ) {
        match created {
            Ok(path) => {
                tracing::info!(path = %path.display(), %fence, kind = ext, "created item from fence menu");
                self.note_created_for_undo(vec![path.clone()]);
                if let Some(dir) = portal_dir {
                    // A portal has no desktop PendingRoute. Refresh it now and start the
                    // same inline editor used for a new desktop item, after this command.
                    self.refresh_portals_in(&[dir]);
                    let key = ItemKey::from_path(&path.to_string_lossy());
                    let item = self.state.fence(fence).and_then(|f| {
                        self.state
                            .items_of(f)
                            .into_iter()
                            .find(|it| it.key == key)
                            .map(|it| it.id)
                    });
                    if let Some(item) = item {
                        self.queue.push(Command::RenameItem {
                            fence,
                            item,
                            selection: false,
                        });
                    }
                    return;
                }
                self.pending_routes.push(PendingRoute {
                    fence,
                    path,
                    since: Instant::now(),
                    rename: true,
                });
            }
            Err(e) => {
                tracing::warn!(error = %e, "creating desktop item failed");
                if let Some(t) = &self.tray {
                    t.show_info(
                        "PecoFence",
                        &pecofence_core::i18n::format("无法在桌面创建项目：{0}", &[e.to_string()]),
                        true,
                    );
                }
            }
        }
    }

    /// After a desktop sync: honour an unexpired PendingCreation (plan §5.8 / task 12).
    pub(super) fn route_pending_creation(&mut self) {
        let running = self.fileops_running > 0;
        self.pending_routes
            .retain(|p| running || p.since.elapsed().as_secs() <= PENDING_CREATION_SECS);
        let mut landed = Vec::new();
        self.pending_routes
            .retain(|p| match self.state.item_id_for_path(&p.path) {
                Some(id) => {
                    landed.push((id, p.fence, p.rename));
                    false
                }
                None => true,
            });
        // The places kept for routes that just landed (`RoutePlace`), and none for a route
        // that is gone (expired; a failed or cancelled move takes its own away).
        let mut places: HashMap<ItemId, RoutePlace> = HashMap::new();
        let arrived: Vec<PathBuf> = self
            .route_places
            .keys()
            .filter(|p| self.state.item_id_for_path(p).is_some())
            .cloned()
            .collect();
        for path in arrived {
            if let (Some(id), Some(place)) = (
                self.state.item_id_for_path(&path),
                self.route_places.remove(&path),
            ) {
                places.insert(id, place);
            }
        }
        self.route_places
            .retain(|p, _| self.pending_routes.iter().any(|r| r.path == *p));
        // The files of one drop or paste that landed together go to their fence in one move
        // (the same fence and the same place between its icons), so the fence they leave and
        // the one they come to are laid out and drawn once. One move per file did that for
        // every file: 200 pasted files kept the fences busy for 2 s, 500 for over 20 s.
        let mut runs: Vec<(FenceId, Option<ItemId>, bool, Vec<ItemId>)> = Vec::new();
        for (id, fence, rename) in landed {
            // Let go between the icons of the fence: in front of the icon the line stood
            // before, wherever that icon is by now (after the others when it is gone), and
            // gliding in from where it was let go.
            let place = places.remove(&id);
            let anchor = place.as_ref().and_then(|p| p.before);
            if let Some(place) = &place {
                tracing::debug!(
                    %fence,
                    anchor = anchor.is_some(),
                    glide = place.from.is_some(),
                    "routed icon lands where it was let go"
                );
                if let (Some(from), Some(w)) = (place.from, self.window_for(fence)) {
                    w.set_drop_landing(id, from);
                }
            }
            match runs.last_mut() {
                Some((f, a, r, ids)) if *f == fence && *a == anchor && !*r && !rename => {
                    ids.push(id)
                }
                _ => runs.push((fence, anchor, rename, vec![id])),
            }
        }
        for (fence, anchor, rename, ids) in runs {
            let at = anchor.and_then(|anchor| {
                self.state
                    .fence(fence)
                    .and_then(|f| self.state.items_of(f).iter().position(|it| it.id == anchor))
            });
            let moved = self.move_items_placed(&ids, fence, at);
            tracing::debug!(%fence, files = ids.len(), moved, at = ?at, "landed files routed to their fence in one move");
            // Already in this fence when it came back (the rules filed it here, or the fence
            // still knew it from before): nothing moved, only its place changes.
            if moved == 0
                && let Some(index) = at
                && self.state.reorder_items(fence, &ids, index)
            {
                self.refresh_fence(fence);
                self.schedule_save();
            }
            if rename {
                // The rules may have filed the item here already: then nothing moved, the
                // window does not list it yet, and the label the edit box needs has no rect.
                self.refresh_fence(fence);
                self.begin_item_rename(fence, ids[0]);
            }
        }
    }

    /// Feedback #207: what the desktop's menu (新建, 粘贴) makes after a right-click on the empty
    /// desktop of a monitor that 「桌面」 does not stand on stays on that monitor, as on a
    /// Windows desktop: it goes into the plain fence nearest the click there, after its other
    /// icons. Only files no rule took (the rules come first), within [`super::fences::MENU_PLACE_FOR`]
    /// of the click; with no fence there that can take them they stay in 「桌面」. One new empty
    /// file or folder (what 新建 makes) gets its name box, as Windows starts renaming it.
    pub(super) fn route_to_menu_monitor(&mut self, added: &[PathBuf]) {
        let Some((until, pt)) = self.desktop_menu_at else {
            return;
        };
        let Some(inbox) = self.state.inbox_id() else {
            return;
        };
        let new: Vec<ItemId> = added
            .iter()
            .filter_map(|p| self.state.item_id_for_path(p))
            .filter(|id| {
                self.state.fence(inbox).is_some_and(|f| {
                    f.items.iter().any(|r| {
                        r.item_id == *id && r.assigned_by == pecofence_core::AssignedBy::Migration
                    })
                })
            })
            .collect();
        let Some(wa) = self.work_area_at(pt.x, pt.y) else {
            return;
        };
        let on_wa = |r: RECT| {
            let (x, y) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
            x >= wa.left && x < wa.right && y >= wa.top && y < wa.bottom
        };
        // Where 「桌面」 stands: its window, or the place it is saved at while it has none (hidden
        // while empty), so the files of a one-monitor desktop still go to it.
        let inbox_host = self.state.host_of(inbox);
        let inbox_rect = match self.fences.get(&inbox_host) {
            Some(w) => Some(w.rect()),
            None => self.state.fence(inbox_host).map(|f| {
                let px = self.state.fence_px_rect(f);
                RECT {
                    left: px.left,
                    top: px.top,
                    right: px.right,
                    bottom: px.bottom,
                }
            }),
        };
        if new.is_empty() || inbox_rect.is_some_and(on_wa) || Instant::now() >= until {
            return;
        }
        // Plain fences that show their items on that monitor now: not a folder, smart or tool
        // fence, not one with a folder opened inside, not 「桌面」; not locked (a lock is its
        // window's, the host's), hidden or on another virtual desktop. A tab host takes them
        // into the tab on screen.
        let gap = |r: RECT| {
            let dx = (r.left - pt.x).max(pt.x - r.right).max(0) as f64;
            let dy = (r.top - pt.y).max(pt.y - r.bottom).max(0) as f64;
            dx.hypot(dy)
        };
        // 像桌面一样排列 (feedback #283): they stay on that monitor as loose icons, under the
        // click (`desktop_menu_at` is for its loose area then).
        let area = self.loose_area_at((pt.x, pt.y)).filter(|a| *a != inbox);
        let pick = self
            .fences
            .iter()
            .filter(|(host, w)| {
                area.is_none()
                    && self.on_current_desktop(**host)
                    && pecofence_platform::desktop::is_visible(w.hwnd())
                    && on_wa(w.rect())
                    && self.state.fence(**host).is_some_and(|f| !f.locked)
            })
            .map(|(host, w)| (*host, self.state.active_tab_of(*host), w.rect()))
            .filter(|(_, id, _)| {
                self.state.portal_path(*id).is_none()
                    && self
                        .state
                        .fence(*id)
                        .is_some_and(|f| f.kind == FenceKind::Virtual && f.holds_items())
            })
            .map(|(host, id, r)| (gap(r), host, id))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .or(area.map(|a| (0.0, a, a)));
        // The click is used up by these icons, as 「桌面」's own (#238).
        if area.is_none() {
            self.desktop_menu_at = None;
        }
        let Some((distance, host, fence)) = pick else {
            tracing::info!(click = ?pt, monitor = ?wa, items = new.len(), "desktop menu on a monitor without 「桌面」: no fence there takes new items, 「桌面」 keeps them");
            return;
        };
        let rolled = self.fences.get(&host).is_some_and(|w| w.is_rolled());
        tracing::info!(click = ?pt, monitor = ?wa, %fence, distance = distance.round(), rolled, loose = area.is_some(), items = new.len(), "desktop menu on a monitor without 「桌面」: new items go to the fence nearest the click, or stay loose there (loose)");
        // A rolled fence opens, as a click on it would, so the new icon and its name box show.
        if rolled {
            self.set_roll(host, false);
        }
        let moved = self.move_items_placed(&new, fence, None);
        // The first new items after the menu end the wait for what its 新建 makes.
        let waited = self.name_wait_live("new items on a monitor without 「桌面」");
        self.name_after_menu = None;
        if moved > 0 && new.len() == 1 && waited && self.made_by_new(new[0]) {
            self.name_new_item(fence, new[0]);
        }
        self.schedule_save();
    }

    /// Whether the wait for what the desktop menu's 新建 makes still stands
    /// (`name_after_menu`): its time is not over, and the keyboard is still with Windows'
    /// desktop or its menu. With a fence or another program's window in front it is over.
    fn name_wait_live(&mut self, why: &str) -> bool {
        let Some(until) = self.name_after_menu else {
            return false;
        };
        let front = desktop::foreground_window();
        let explorer = desktop::window_pid(desktop::shell_window());
        let live = Instant::now() < until && desktop::window_pid(front) == explorer;
        if !live {
            tracing::info!(
                why,
                front = %desktop::class_name(desktop::root_ancestor(front)),
                "the wait for what the desktop menu's 新建 makes is over: its time passed, or another window than Windows' desktop is in front"
            );
            self.name_after_menu = None;
        }
        live
    }

    /// Another program's window came to the front while the wait stands: what comes to the
    /// desktop from now on is not what the desktop menu's 新建 made.
    pub(super) fn name_wait_front(&mut self, front: HWND) {
        if self.name_after_menu.is_some()
            && desktop::window_pid(front) != desktop::window_pid(desktop::shell_window())
        {
            self.name_after_menu = None;
            tracing::debug!(
                "the wait for what the desktop menu's 新建 makes is over: another program's window in front"
            );
        }
    }

    /// Whether the item is as 新建 makes one: an empty folder, or a file that holds what
    /// Windows starts its kind with (nothing for a text document, the kind's starting bytes,
    /// a copy of its template). A file pasted with the menu that holds just that gets the
    /// name box too (accepted for feedback #207).
    fn made_by_new(&self, id: ItemId) -> bool {
        use pecofence_platform::shell_new::{NewContent, new_kinds};
        let Some(path) = (self.state.item(id)).and_then(|it| it.path().map(PathBuf::from)) else {
            return false;
        };
        if let Ok(mut entries) = std::fs::read_dir(&path) {
            return entries.next().is_none();
        }
        let Ok(len) = std::fs::metadata(&path).map(|m| m.len()) else {
            return false;
        };
        if len == 0 {
            return true;
        }
        // A template is a few kilobytes; nothing larger is read for the comparison.
        let ext = (path.extension()).map(|e| format!(".{}", e.to_string_lossy()));
        let kind = (new_kinds().into_iter()).find(|k| {
            ext.as_deref()
                .is_some_and(|e| k.ext.eq_ignore_ascii_case(e))
        });
        let starts_as = match kind.map(|k| k.content) {
            Some(NewContent::Data(bytes)) => Some(bytes),
            Some(NewContent::Template(from)) => std::fs::read(from).ok(),
            Some(NewContent::Empty) | None => None,
        };
        starts_as.is_some_and(|bytes| {
            bytes.len() as u64 == len && std::fs::read(&path).is_ok_and(|have| have == bytes)
        })
    }

    /// GitHub #314: what the desktop's own menu makes with 新建 has its name in edit at once,
    /// as on a Windows desktop, wherever it lands: in 「桌面」, in the fence a rule files it in.
    /// (On a monitor without 「桌面」 `route_to_menu_monitor` has done it.) Windows' own name
    /// box does not open while its icons are hidden, and the fences opened one only for what
    /// their own menu made. The wait begins with a right-click on the bare desktop
    /// (`name_after_menu`, `MENU_PLACE_FOR` long) and is for one thing: the first new desktop
    /// items end it, whatever they are, and so does another program's window in front, or a
    /// fence in front when the items come. One new item that is as 新建 makes it gets the box.
    pub(super) fn name_what_the_desktop_menu_made(&mut self, added: &[PathBuf]) {
        if self.name_after_menu.is_none() {
            return;
        }
        let desktops = [shell::user_desktop(), shell::public_desktop()];
        let new: Vec<ItemId> = added
            .iter()
            .filter(|p| desktops.iter().flatten().any(|d| p.parent() == Some(d)))
            .filter_map(|p| self.state.item_id_for_path(p))
            .collect();
        if new.is_empty() || !self.name_wait_live("new desktop items") {
            return;
        }
        self.name_after_menu = None;
        let [item] = new[..] else {
            tracing::info!(
                items = new.len(),
                "new desktop items after the desktop menu: several, no name box"
            );
            return;
        };
        let fence = (self.state.fences().iter())
            .find(|f| f.items.iter().any(|r| r.item_id == item))
            .map(|f| f.id);
        let as_new = self.made_by_new(item);
        let Some(fence) = fence.filter(|_| as_new) else {
            tracing::info!(
                as_new,
                in_a_fence = fence.is_some(),
                "a new desktop item after the desktop menu: no name box (not as 新建 makes one, or in no fence)"
            );
            return;
        };
        self.name_new_item(fence, item);
    }

    /// The name box of the item the desktop menu's 新建 made, where it landed.
    fn name_new_item(&mut self, fence: FenceId, item: ItemId) {
        // A loose area with free places gives the icon its cell under the click first
        // (`Command::DesktopCellsPlaced`): the box opens on the icon's place then. Not when
        // it has its cell already: the minute's own look at the desktop found the file
        // before the folder's change notice came, and no cells are placed after that.
        let waits_for_cell = (self.state.fence(fence)).is_some_and(|f| {
            f.free_placement && f.desktop_layout && !f.desktop_cells.contains_key(&item)
        }) && self.state.portal_path(fence).is_none();
        tracing::info!(
            %fence,
            waits_for_cell,
            "the desktop menu's 新建 made an item: its name box opens where it landed"
        );
        if waits_for_cell {
            self.name_box_due = Some((fence, item, Instant::now()));
            return;
        }
        // A rolled fence opens, as a click on it would, so the new icon and its name box show.
        let host = self.state.host_of(fence);
        if self.fences.get(&host).is_some_and(|w| w.is_rolled()) {
            self.set_roll(host, false);
        }
        self.refresh_fence(fence);
        self.name_box_after_menu(fence, item);
    }

    /// Opens the name box of what the desktop menu's 新建 made. Windows' desktop has the
    /// foreground then, and the fence takes it first: when the box closes, the keyboard goes
    /// back to the window that had it before the box. With the desktop before it, that was a
    /// window of Windows' shell on a PC where Search or the Start menu had been open (seen on
    /// one of three test PCs), which the fence may not take the foreground from: the renamed
    /// item was left without the keyboard, Ctrl+C or Delete went nowhere.
    pub(super) fn name_box_after_menu(&mut self, fence: FenceId, item: ItemId) {
        if let Some(w) = self.window_for(fence) {
            let got = window::claim_foreground(w.hwnd());
            tracing::debug!(%fence, got, "the fence takes the foreground before the name box of a new desktop item");
        }
        self.begin_item_rename(fence, item);
    }

    /// Moves portal items out to the real desktop and routes them into `to` once they appear.
    pub(super) fn move_portal_items_to_desktop(
        &mut self,
        items: &[ItemId],
        to: FenceId,
        at: Option<usize>,
    ) {
        let Some(desktop) = shell::user_desktop() else {
            return;
        };
        let paths: Vec<PathBuf> = items
            .iter()
            .filter(|id| self.state.is_portal_item(**id))
            .filter_map(|id| self.state.item(*id))
            .filter_map(|it| it.path().map(PathBuf::from))
            .collect();
        if paths.is_empty() {
            return;
        }
        // A desktop file of the same name is not the one being moved: no route for it (see the
        // external drop in `handle`).
        let routed: Vec<PathBuf> = paths
            .iter()
            .filter_map(|p| p.file_name().map(|n| desktop.join(n)))
            .filter(|p| self.state.live_item_by_path(p).is_none())
            .collect();
        for path in &routed {
            self.pending_routes.push(PendingRoute {
                fence: to,
                path: path.clone(),
                since: Instant::now(),
                rename: false,
            });
        }
        // Dragged onto the fence: once its file is on the desktop each icon lands in front of
        // the icon the insertion line stood before (`at`, a display index of `to` now) and
        // glides in from where it was let go, as an icon of a virtual fence does at once.
        let before = at.and_then(|i| {
            self.state
                .fence(to)
                .and_then(|f| self.state.items_of(f).get(i).map(|it| it.id))
        });
        let mut let_go = self
            .window_for(to)
            .map(|w| w.take_drop_landing())
            .unwrap_or_default();
        for id in items {
            let from = let_go.remove(id);
            let path = self
                .state
                .item(*id)
                .and_then(|it| it.path().map(PathBuf::from))
                .and_then(|p| p.file_name().map(|n| desktop.join(n)));
            if let Some(path) = path
                && routed.contains(&path)
                && (before.is_some() || from.is_some())
            {
                self.route_places.insert(path, RoutePlace { before, from });
            }
        }
        tracing::debug!(
            fence = %to,
            routed = routed.len(),
            at = ?at,
            anchor = before.is_some(),
            places = self.route_places.len(),
            "files leave a folder fence for the desktop: where their icons will land is kept with the routes"
        );
        let owner = self.window_for(to).map(|w| w.hwnd());
        // Worker thread; a cancelled / failed move withdraws only our own routes (other
        // fences' 新建 claims / drop routes stay queued) — see `on_fileop_done`.
        self.start_fileop(FileOp {
            paths,
            dest: desktop,
            copy: false,
            rename_on_collision: false,
            owner,
            then: FileOpThen::ToDesktop {
                routed,
                copy: false,
                what: "moved out of portal to the desktop",
                to,
                same_name: Vec::new(),
                made: Default::default(),
            },
        });
        self.refresh_portals();
    }

    pub(super) fn begin_item_rename(&mut self, fence: FenceId, item: ItemId) {
        let Some(w) = self.window_for(fence) else {
            return;
        };
        if w.active_fence() != fence {
            // The item's tab is not the one on screen: switch first so the label has a rect.
            let host = self.state.host_of(fence);
            self.switch_tab(host, fence);
        }
        self.show_past_filter(fence, &[item], "a name box opens on it");
        let Some(w) = self.window_for(fence) else {
            return;
        };
        // LVM_EDITLABEL: the item is scrolled fully into view (at its final position) before
        // the edit opens, so the box sits on its label instead of the fence edge.
        w.ensure_item_visible_now(item);
        let Some(rect) = w.item_label_rect(item) else {
            return;
        };
        let Some(it) = self.state.item(item) else {
            return;
        };
        if it.is_namespace() {
            // The Recycle Bin and friends have no file to rename.
            return;
        }
        let current = it.display_name.clone();
        // The longest name the box takes, as Explorer's does: what a file name may hold and
        // what the folder's path leaves of 259 characters, less the extension that is not shown.
        let max_len = it.path().map(|p| {
            let (folder, file) = p.rsplit_once('\\').unwrap_or(("", p));
            let hidden = crate::rename::rename_hidden_suffix(&current, file, it.is_folder);
            crate::rename::name_limit(
                folder.encode_utf16().count(),
                hidden.encode_utf16().count(),
                current.encode_utf16().count(),
            )
        });
        let select_end = crate::rename::rename_select_len(
            &current,
            it.key.as_path().unwrap_or(""),
            it.is_folder,
        );
        let dpi = monitors::dpi_for_window(w.hwnd());
        // In the icon view the name is centred under the icon and wraps: so does the box.
        let centered = self
            .state
            .fence(fence)
            .is_some_and(|f| f.view.layout == ViewLayout::Icons);
        // As wide as the name is drawn: a name fitted to the wider box keeps it in the box.
        let inset = w.item_label_inset(item);
        tracing::info!(?rect, centered, inset, "item rename box opened");
        let look = w.box_look(self.theme_mode);
        let label_size = self.ctx.chrome.label_size();
        crate::rename::begin_item_rename(
            rect,
            dpi,
            &self.ctx.chrome.label_family(),
            label_size,
            crate::layout::row_text_scale(label_size),
            fence,
            item,
            current,
            select_end,
            centered.then_some(inset),
            self.queue.clone(),
            look,
        );
        if let Some(units) = max_len {
            crate::rename::limit_active(units);
        }
        // After the box is up and on screen the fence draws the icon without its name
        // (`item_name_box_shown`). The other way round the name was gone for a frame before
        // the box showed.
        crate::rename::notify_when_shown(self.control.hwnd());
    }

    /// The name box of an icon is on screen (`rename::notify_when_shown`): its fence draws the
    /// icon without its name from now on. Nothing when the box has closed meanwhile.
    pub(super) fn item_name_box_shown(&mut self) {
        let Some(crate::rename::RenameTarget::Item(item)) = crate::rename::active_target() else {
            tracing::debug!("name box: it closed before it was on screen");
            return;
        };
        if let Some(w) = crate::rename::active_fence().and_then(|fence| self.window_for(fence)) {
            w.set_renaming(Some(item));
        }
    }

    /// The inline rename edit closed (commit or cancel): labels may unfold again and a hover
    /// peek held open by the popup may start its close countdown. A newer session may already
    /// be open by the time the old one's queued command lands here (`begin_rename_at` ends the
    /// previous popup after the new flags were set): that window keeps its flag.
    pub(super) fn end_item_rename_visuals(&self) {
        let (keep_item, keep_title) = match crate::rename::active_target() {
            Some(crate::rename::RenameTarget::Item(item)) => (Some(item), None),
            Some(crate::rename::RenameTarget::Fence(fence)) => {
                (self.name_awaited, self.window_for(fence).map(|w| w.hwnd()))
            }
            Some(crate::rename::RenameTarget::PluginLine(..)) | None => (self.name_awaited, None),
        };
        for w in self.fences.values() {
            if keep_item.is_none() || w.renaming_item() != keep_item {
                w.set_renaming(None);
            }
            if keep_title != Some(w.hwnd()) {
                w.set_title_renaming(false);
            }
        }
    }

    /// The file of the icon whose name box closed has its new name, or does not get it (yet):
    /// the icon shows the name it has now.
    pub(super) fn show_awaited_name(&mut self) {
        if self.name_awaited.take().is_some() {
            self.end_item_rename_visuals();
        }
    }

    /// Reconciles every fence's cached `win_active` flag with the real foreground window once
    /// a rename popup closes without handing focus back to the fence. While `PecoFence.Rename`
    /// was open, `on_activate` kept `win_active` true so the selection stayed accented; when
    /// focus then leaves for another program or the desktop, the fence receives no second
    /// `WM_ACTIVATE(WA_INACTIVE)` and would otherwise stay stuck active. While a file operation
    /// of our own runs the fences keep their state (`on_timer_active_sync` reads it afterwards).
    pub(super) fn reconcile_fence_activation(&self) {
        if self.fileops_running > 0 {
            return;
        }
        let front = desktop::root_ancestor(desktop::foreground_window());
        let cls = desktop::class_name(front);
        if cls == "#32768" {
            return;
        }
        // A name box or the filter box in front is its fence's.
        let owner = match cls.as_str() {
            "PecoFence.Rename" => crate::rename::active_fence(),
            "PecoFence.Filter" => crate::filter_box::active_fence(),
            _ => None,
        }
        .and_then(|f| self.window_for(f).map(|w| w.hwnd()));
        for w in self.fences.values() {
            let active = front == w.hwnd() || owner == Some(w.hwnd());
            w.sync_active(active);
        }
    }

    /// Renames the file behind an item to `name` (+ the hidden extension Explorer would keep).
    /// The inline-edit path: problems are toasted. False: there is nothing to rename; else
    /// `show_awaited_name` runs when the file has its name or did not get it.
    pub(super) fn rename_item_file(&mut self, item: ItemId, name: &str) -> bool {
        let Some(it) = self.state.item(item) else {
            return false;
        };
        if it.is_namespace() {
            return false;
        }
        let name = name.trim();
        // `old` is the file name (hidden extension included), not the displayed spelling. An
        // emptied box keeps the name, as in Explorer (else the hidden suffix alone, ".txt" or
        // ".lnk", would become the whole name).
        if name.is_empty() || name == it.display_name {
            return false;
        }
        let file_name = it
            .path()
            .and_then(|p| p.rsplit('\\').next())
            .unwrap_or_default();
        // Explorer's editing name drops `.lnk` / hidden extensions: keep whatever it dropped.
        let suffix = crate::rename::rename_hidden_suffix(&it.display_name, file_name, it.is_folder);
        let old = it.path().map(PathBuf::from);
        let new_name = format!("{name}{suffix}");
        let portal = self.state.is_portal_item(item);
        let typed = name.to_string();
        let share = portal && old.as_deref().is_some_and(crate::state::on_share);
        self.rename_item_on_thread(item, &new_name.clone(), move |app, result| {
            // Another file has the name. On a share only this thread's check finds that (the
            // server is asked nowhere else): the box comes back with the reason, as
            // `reopen_refused_name` does for a local folder. A local file was asked for when
            // its box closed, and `reopen_refused_name` brought the box back then or let the
            // name go at the second click elsewhere ("once per name"). Coming back here as
            // well undid that: the box stayed at every click until Esc.
            let taken = matches!(result, Err(RenameError::Exists));
            if !(taken && share && app.reopen_name_box(item, &typed, &Self::name_taken(), false)) {
                app.rename_outcome(item, old, &new_name, portal, result);
            }
            app.show_awaited_name();
        });
        true
    }

    /// What the name box's rename came to: the fence follows the icon and Ctrl+Z gets its
    /// step, or the reason is said.
    fn rename_outcome(
        &mut self,
        item: ItemId,
        old: Option<PathBuf>,
        new_name: &str,
        portal: bool,
        result: std::result::Result<PathBuf, RenameError>,
    ) {
        let toast = match result {
            Ok(new) => {
                // In a sorted fence the new name may send the icon out of view: the fence
                // follows it (a folder fence's item has a new id, made from its path).
                let id = if portal {
                    crate::state::portal_item_id(&new.to_string_lossy())
                } else {
                    item
                };
                for w in self.fences.values() {
                    w.reveal_item(id);
                }
                // One step of Ctrl+Z in the fences, unless the name on disk stayed the same
                // ("note" to "note.").
                if let Some(old) = old.filter(|old| *old != new) {
                    self.note_rename_for_undo(vec![(old, new)]);
                }
                None
            }
            Err(RenameError::Unsupported) => None,
            Err(RenameError::Denied(e)) => match old {
                // Explorer asks for administrator permission here, or says which program has
                // the file open with 重试; the shell's own rename does the same.
                Some(old) => {
                    let owner = self.owner_of_item(item);
                    // The watcher reports the prompt's rename; it must not be refused for a
                    // deleted file's record at the new name (as in `rename_item_to`).
                    let new = old.with_file_name(new_name);
                    self.state.forget_orphan_at(&new);
                    self.start_shell_rename(vec![(old, new)], owner, true);
                    None
                }
                None => Some(pecofence_core::i18n::format("重命名失败：{0}", &[e])),
            },
            Err(RenameError::InvalidName) => {
                self.invalid_name_toast();
                None
            }
            Err(RenameError::Exists) => {
                Some(pecofence_core::i18n::text("此文件夹中已有同名项目。").to_string())
            }
            Err(RenameError::Io(e)) => Some(pecofence_core::i18n::format("重命名失败：{0}", &[e])),
        };
        if let (Some(text), Some(t)) = (toast, &self.tray) {
            t.show_info("PecoFence", &text, true);
        }
    }

    /// The fence window `item` is in, which owns Windows' boxes about it.
    pub(super) fn owner_of_item(&self, item: ItemId) -> HWND {
        self.fence_of_item(item)
            .and_then(|f| self.window_for(f))
            .map_or_else(|| self.control.hwnd(), |w| w.hwnd())
    }

    /// The fence `item` is in.
    pub(super) fn fence_of_item(&self, item: ItemId) -> Option<FenceId> {
        let holds = || self.state.fences().iter().find(|f| f.contains_item(item));
        (self.state.portal_of_item(item)).or_else(|| holds().map(|f| f.id))
    }

    /// Why `name` can never be the name of `item`, in the user's words: it holds a character
    /// Windows refuses, or, with `ask_disk`, another file in the folder has it. None for a
    /// name that can be taken or changes nothing. `ask_disk` is for the box that a click
    /// elsewhere closed, which answers at once; Enter asks on a thread (`name_box_enter`).
    /// That one question to the disk stays on the UI thread by choice (2026-12-18, with
    /// feedback #351): asked on a thread, the box would come back a moment after the click
    /// landed elsewhere, which changes what that click does.
    pub(super) fn name_refused(&self, item: ItemId, name: &str, ask_disk: bool) -> Option<String> {
        let it = self.state.item(item)?;
        let name = name.trim();
        if it.is_namespace() || name.is_empty() || name == it.display_name {
            return None;
        }
        if crate::rename::has_reserved_char(name) {
            return Some(
                pecofence_core::i18n::text("名称不能为空，也不能包含 \\ / : * ? \" < > |")
                    .to_string(),
            );
        }
        let (new, same) = self.typed_path(item, name)?;
        // A file on a share is never asked for here: its server may not answer.
        (ask_disk && !same && !crate::state::on_share(&new) && new.exists()).then(Self::name_taken)
    }

    pub(super) fn name_taken() -> String {
        pecofence_core::i18n::text("此文件夹中已有同名项目。").to_string()
    }

    /// The path the typed `name` gives `item`, and whether it is the item's own file in
    /// another spelling (case, trailing dots), which is no other file.
    fn typed_path(&self, item: ItemId, name: &str) -> Option<(PathBuf, bool)> {
        let it = self.state.item(item)?;
        let old = PathBuf::from(it.path()?);
        let file_name = old.file_name()?.to_string_lossy().into_owned();
        let suffix =
            crate::rename::rename_hidden_suffix(&it.display_name, &file_name, it.is_folder);
        let new_name = format!("{}{suffix}", name.trim());
        let new = old
            .parent()?
            .join(new_name.trim().trim_end_matches(['.', ' ']));
        let same = ItemKey::from_path(&new.to_string_lossy())
            == ItemKey::from_path(&old.to_string_lossy());
        Some((new, same))
    }

    /// Enter in the name box of `item`, which holds `name`. A name that cannot be taken keeps
    /// the box open with the reason under it, where the user is looking; any other closes
    /// the box and is taken. Whether another file has the name is asked on a thread (a share's
    /// server may not answer, and Windows may keep a question to a local disk waiting too,
    /// feedback #351): the box stays open with the name until then.
    pub(super) fn name_box_enter(&mut self, item: ItemId, name: &str) {
        // Several icons get numbers where a name is taken, and keep their extensions.
        let group = crate::rename::active_is_group();
        let other = (self.typed_path(item, name))
            .filter(|(_, same)| !group && !same && !name.trim().is_empty());
        let problem = match group {
            true => self.name_refused(item, name, false),
            false => self.name_box_problem(item, name),
        };
        if let Some(why) = problem {
            tracing::info!(%item, "name box stays open after Enter: the name cannot be taken");
            if !crate::rename::show_hint(&why) {
                self.toast(why);
            }
        } else if let Some((new, _)) = other {
            // Another Enter meanwhile asks again; an answer for a box that has closed or holds
            // another name by then is dropped (`name_checked`).
            let asked = (item, name.to_string());
            let on_share = crate::state::on_share(&new);
            tracing::debug!(%item, on_share, "name box stays open after Enter: a thread asks whether the name is taken");
            let (jobs, control) = (self.light.jobs.clone(), self.control.hwnd().0 as isize);
            std::thread::spawn(move || {
                let taken = match std::fs::symlink_metadata(&new) {
                    Ok(_) => Ok(true),
                    // ERROR_FILE_NOT_FOUND only: `ErrorKind::NotFound` is also a server that
                    // was not found (os error 53), after a minute of waiting.
                    Err(e) if e.raw_os_error() == Some(2) => Ok(false),
                    Err(e) if on_share => Err(e.to_string()),
                    // A local disk: the rename itself says what is wrong, as before.
                    Err(_) => Ok(false),
                };
                let job: super::light_host::UiJob =
                    Box::new(move |app: &mut App| app.name_checked(asked, on_share, taken));
                Self::post_job(&jobs, control, job);
            });
        } else {
            crate::rename::end_active(true);
        }
    }

    /// The thread's answer to `name_box_enter`. Taken: the reason under the box. Free: the
    /// box closes and the name is taken. No answer from a share's server: the box closes and
    /// a notice says that the rename failed.
    fn name_checked(
        &mut self,
        asked: (ItemId, String),
        on_share: bool,
        taken: std::result::Result<bool, String>,
    ) {
        // Esc closed the box, or it holds another name by now: this answer is for nothing.
        if crate::rename::active_item_text(asked.0).as_deref() != Some(asked.1.as_str()) {
            return;
        }
        if on_share || taken != Ok(false) {
            tracing::info!(item = %asked.0, on_share, ?taken, "name box: the answer whether the name is taken");
        }
        match taken {
            Ok(true) if crate::rename::show_hint(&Self::name_taken()) => {}
            Ok(true) => self.toast(Self::name_taken()),
            Ok(false) => crate::rename::end_active(true),
            Err(e) => {
                crate::rename::end_active(false);
                self.toast(pecofence_core::i18n::format("重命名失败：{0}", &[e]));
            }
        }
    }

    /// A click on another icon or fence closed the name box of `item` over `name`, which
    /// cannot be taken (`name_refused`) or changes the extension without the Enter that
    /// confirms it (`extension_change`): the box opens again with the typed name and the reason
    /// under it, as after Enter. The name was dropped and a notification in the corner said
    /// why. Once for the same name (a second click elsewhere lets it go), and only while one
    /// of PecoFence's own windows is in front: the box needs the keyboard. True when it opened.
    /// `rest`: the other icons the box names.
    pub(super) fn reopen_refused_name(
        &mut self,
        item: ItemId,
        rest: &[ItemId],
        name: &str,
    ) -> bool {
        let single = rest.is_empty();
        let refused = self.name_refused(item, name, single);
        let extension = single && refused.is_none() && self.extension_change(item, name).is_some();
        let Some(why) = refused.or_else(|| extension.then(Self::extension_hint)) else {
            return false;
        };
        let opened = self.reopen_name_box(item, name, &why, extension);
        if opened {
            crate::rename::set_active_rest(rest.to_vec());
        }
        opened
    }

    /// The name box of `item` opens again over `name` with `why` under it
    /// (`reopen_refused_name`, and a share's answer that another file has the name).
    fn reopen_name_box(&mut self, item: ItemId, name: &str, why: &str, extension: bool) -> bool {
        let asked = (item, name.to_string());
        let again = self.refused_reopened.take().is_some_and(|a| a == asked);
        let ours = desktop::window_pid(desktop::foreground_window()) == std::process::id();
        let fence = self.fence_of_item(item);
        let free = crate::rename::active_target().is_none();
        tracing::info!(
            again,
            ours,
            free,
            extension,
            fence = fence.is_some(),
            "a click elsewhere closed the name box over a name that cannot be taken as it is"
        );
        let Some(fence) = fence.filter(|_| !again && ours && free) else {
            return false;
        };
        self.begin_item_rename(fence, item);
        if !matches!(crate::rename::active_target(), Some(crate::rename::RenameTarget::Item(i)) if i == item)
        {
            return false;
        }
        crate::rename::set_active_text(name);
        crate::rename::show_hint(why);
        if extension {
            // The hint asks for one more Enter: that one takes the name.
            self.ext_change_asked = Some((item, name.trim().to_string()));
        }
        self.refused_reopened = Some(asked);
        true
    }

    /// The extensions before and after when `name`, typed into the name box of `item`, changes or
    /// drops the extension the name shows; None when it does not (a folder, a name shown
    /// without its extension, the same name).
    pub(super) fn extension_change(
        &self,
        item: ItemId,
        name: &str,
    ) -> Option<(Option<String>, Option<String>)> {
        let it = self.state.item(item)?;
        let name = name.trim();
        if it.is_namespace() || name.is_empty() || name == it.display_name {
            return None;
        }
        let old = PathBuf::from(it.path()?);
        let file_name = old.file_name()?.to_string_lossy().into_owned();
        let suffix =
            crate::rename::rename_hidden_suffix(&it.display_name, &file_name, it.is_folder);
        let new_name = format!("{name}{suffix}");
        let new = old
            .parent()?
            .join(new_name.trim().trim_end_matches(['.', ' ']));
        // The same file in another spelling (case, trailing dots) is no other file.
        let same = ItemKey::from_path(&new.to_string_lossy())
            == ItemKey::from_path(&old.to_string_lossy());
        // A name that ends in a dot ("notes...") has no extension: `Path::extension` says "".
        let ext = |p: &Path| {
            (p.extension().map(|e| e.to_string_lossy().to_lowercase())).filter(|e| !e.is_empty())
        };
        let (from, to) = (ext(&old), ext(&new));
        if same || it.is_folder || !suffix.is_empty() || from.is_none() || from == to {
            return None;
        }
        Some((from, to))
    }

    /// Why Enter in the name box of `item` cannot take `name` as typed, in the user's words;
    /// None when the rename can go ahead (or changes nothing). Checked before the box closes,
    /// so the typed name is not lost: it used to close, keep the old name and say so in a
    /// Windows notification at the other end of the screen.
    pub(super) fn name_box_problem(&mut self, item: ItemId, name: &str) -> Option<String> {
        if let Some(why) = self.name_refused(item, name, false) {
            return Some(why);
        }
        // A changed or dropped extension (only where the name shows it): the file may not
        // open any more. Explorer asks in a dialog; here the first Enter says so under the
        // box and the second one, with the same name, goes ahead.
        let (from, to) = self.extension_change(item, name)?;
        let asked = (item, name.trim().to_string());
        if self.ext_change_asked.as_ref() == Some(&asked) {
            tracing::info!(
                ?from,
                ?to,
                "name box: the changed extension was confirmed by a second Enter"
            );
            self.ext_change_confirmed = Some(asked);
            return None;
        }
        tracing::info!(
            ?from,
            ?to,
            "name box: Enter changes the extension, asked once under the box"
        );
        self.ext_change_asked = Some(asked);
        Some(Self::extension_hint())
    }

    fn extension_hint() -> String {
        pecofence_core::i18n::text("改变扩展名可能让文件打不开。再按一次 Enter 就照这样改。")
            .to_string()
    }

    /// The toast for a name no file can have (the inline editor's Enter and commit paths).
    pub(super) fn invalid_name_toast(&self) {
        if let Some(t) = &self.tray {
            t.show_info(
                "PecoFence",
                pecofence_core::i18n::text("名称不能为空，也不能包含 \\ / : * ? \" < > |"),
                true,
            );
        }
    }

    /// Renames the file behind `item` to `file_name` (the complete new file name, extension
    /// included) inside its folder and updates the item table, views and portal ids. Shared by
    /// inline editing and the CLI; returns the new path.
    pub(super) fn rename_item_to(
        &mut self,
        item: ItemId,
        file_name: &str,
    ) -> std::result::Result<PathBuf, RenameError> {
        let (old, new, same) = self.rename_plan(item, file_name)?;
        // Else only trailing dots or spaces differed ("note" to "note."): nothing to rename.
        if new != old {
            rename_on_disk(&old, &new, same)?;
            self.renamed(&[(item, old, new.clone())]);
        }
        Ok(new)
    }

    /// `rename_item_to` with the disk asked on a thread of its own, for the name box: the check for the name and the rename wait for the disk, or for a share's
    /// server, as long as Windows keeps them waiting (a share 72 s without an answer in a test;
    /// a file on a local disk over 40 s inside MoveFileExW in feedback #351, and every fence
    /// stood still behind it). `done` gets the outcome on the UI thread, after the item table
    /// and the views followed; at once when no disk is asked (the name is refused, or only
    /// trailing dots or spaces differ).
    pub(super) fn rename_item_on_thread(
        &mut self,
        item: ItemId,
        file_name: &str,
        done: impl FnOnce(&mut App, std::result::Result<PathBuf, RenameError>) + Send + 'static,
    ) {
        let (from, to, same) = match self.rename_plan(item, file_name) {
            Ok((from, to, same)) if to != from => (from, to, same),
            plan => return done(self, plan.map(|(_, to, _)| to)),
        };
        // A folder fence on a share: its listing is read behind the rename, on the same thread.
        let share = (self.state.is_portal_item(item) && crate::state::on_share(&from))
            .then(|| from.parent().map(Path::to_path_buf))
            .flatten();
        let (f, t, on_share) = (from.clone(), to.clone(), share.is_some());
        let work = move || {
            let began = Instant::now();
            let out = rename_on_disk(&f, &t, same);
            let ms = began.elapsed().as_millis() as u64;
            if ms >= RENAME_SLOW_MS {
                tracing::info!(
                    ms,
                    on_share,
                    ok = out.is_ok(),
                    "rename: it waited for the disk or the server; the fences went on meanwhile"
                );
            }
            out
        };
        type Shown = Option<Box<dyn FnOnce(&mut App)>>;
        let then = move |app: &mut App, out: std::result::Result<(), RenameError>, shown: Shown| {
            if out.is_ok() {
                app.renamed(&[(item, from, to.clone())]);
            }
            if let Some(shown) = shown {
                shown(app);
            }
            done(app, out.map(|()| to));
        };
        match share {
            Some(dir) => self.on_share_thread(dir, work, move |app, out, shown| {
                then(app, out, Some(shown))
            }),
            None => self.on_disk_thread(work, move |app, out| then(app, out, None)),
        }
    }

    /// What renaming `item` to `file_name` means: the old path, the new one, and whether the
    /// two are the same name in another case. Nothing on a disk is asked.
    fn rename_plan(
        &self,
        item: ItemId,
        file_name: &str,
    ) -> std::result::Result<(PathBuf, PathBuf, bool), RenameError> {
        let Some(it) = self.state.item(item) else {
            return Err(RenameError::Unsupported);
        };
        if it.is_namespace() {
            return Err(RenameError::Unsupported);
        }
        // Win32 drops trailing dots and spaces from a name: strip them here too, or the
        // record would be keyed "note." for a file that is "note" on disk.
        let file_name = file_name.trim().trim_end_matches(['.', ' ']);
        if crate::rename::invalid_file_name(file_name) {
            return Err(RenameError::InvalidName);
        }
        let Some(old) = it.path().map(PathBuf::from) else {
            return Err(RenameError::Unsupported);
        };
        let Some(parent) = old.parent().map(Path::to_path_buf) else {
            return Err(RenameError::Unsupported);
        };
        let new = parent.join(file_name);
        let same = ItemKey::from_path(&new.to_string_lossy())
            == ItemKey::from_path(&old.to_string_lossy());
        Ok((old, new, same))
    }

    /// The files are renamed (`rename_on_disk`), each from and to: the item table, the views
    /// and a folder fence's ids follow.
    pub(super) fn renamed(&mut self, files: &[super::group_rename::Renaming]) {
        // The item table is ahead of every listing of the desktop that was read before this
        // rename: one that is on its way (`DesktopListing::syncs`) is thrown away and the
        // folders are listed again. Taken up, it had the file under its old name: the renamed
        // icon left its fence and the old name came into 「桌面」 as a new file, until the next
        // batch of changes put it right.
        self.desktop_syncs += 1;
        for (item, _, new) in files {
            self.rename_past_typed_filter(*item, new);
        }
        let (mut dirs, mut shown, mut save) = (Vec::new(), Vec::new(), false);
        for (item, old, new) in files {
            if super::group_rename::same_name(old, new) {
                // Same name, another case: the item keeps its key, its path and name take the
                // new spelling. (Callers already skipped unchanged names.)
                save |= self.state.rename_item(old, new);
                shown.push(*item);
                continue;
            }
            tracing::info!(from = %old.display(), to = %new.display(), "item renamed");
            let mut touched: Vec<_> = old.parent().map(Path::to_path_buf).into_iter().collect();
            let folder_changed = self.track_folder_rename(old, new, false, &mut touched);
            save |= folder_changed;
            let portal = self.state.is_portal_item(*item);
            if portal {
                // Portal ids are path hashes. Update the old view's identity before the folder
                // refresh so rename does not clear selection and focus.
                let new_id = crate::state::portal_item_id(&new.to_string_lossy());
                for w in self.fences.values() {
                    w.rekey_item(*item, new_id);
                }
            } else {
                self.state.forget_orphan_at(new);
                if self.state.rename_item(old, new) {
                    shown.push(*item);
                    save = true;
                }
            }
            if portal || folder_changed {
                touched.retain(|d| !dirs.contains(d));
                dirs.extend(touched);
            }
        }
        if save {
            self.schedule_save();
        }
        self.refresh_fences_with(&shown);
        if !dirs.is_empty() {
            self.refresh_portals_in(&dirs);
        }
    }

    /// Re-renders every fence that lists one of `items`.
    fn refresh_fences_with(&mut self, items: &[ItemId]) {
        let fences: Vec<FenceId> = self
            .state
            .fences()
            .iter()
            .filter(|f| f.items.iter().any(|r| items.contains(&r.item_id)))
            .map(|f| f.id)
            .collect();
        for f in fences {
            self.refresh_fence(f);
        }
    }

    /// The selection's paths for the shell; see [`shell::paths_for_shell`].
    pub(super) fn shell_paths_of(&self, items: &[ItemId]) -> Vec<PathBuf> {
        shell::paths_for_shell(
            items
                .iter()
                .filter_map(|id| self.state.item(*id))
                .filter_map(|it| it.path().map(PathBuf::from))
                .collect(),
        )
    }

    /// Deletes the selection: the shell's file operation on a worker thread, see
    /// [`App::start_shell_delete`]. `shift` = Shift held (permanent delete).
    fn shell_delete_items(&mut self, fence: FenceId, items: &[ItemId], shift: bool) -> bool {
        let mut paths = self.shell_paths_of(items);
        // The Recycle Bin cannot be deleted, and the other special items only pretend to
        // (their "delete" hides the desktop icon): leave them to Windows.
        paths.retain(|p| !shell::is_namespace_path(p));
        if paths.is_empty() {
            return false;
        }
        let owner = self
            .window_for(fence)
            .map(|w| w.hwnd())
            .unwrap_or(self.control.hwnd());
        if let Some(a) = self.anchor.borrow_mut().as_mut() {
            // The delete confirmation: closing it gives the fence the keyboard back with its
            // selection.
            a.dialog_opened_from(owner);
        }
        self.start_shell_delete(paths, owner, shift);
        true
    }

    /// Delete key: the shell's own delete (Recycle Bin + its confirmation dialog);
    /// `permanent` = Shift+Delete (the shell's own 永久删除 confirmation).
    pub(super) fn delete_items(&mut self, fence: FenceId, items: &[ItemId], permanent: bool) {
        // The fence waits only for what the shell is asked to delete (the Recycle Bin and the
        // other special icons stay), and not at all when nothing is.
        let real: Vec<ItemId> = items
            .iter()
            .copied()
            .filter(|id| self.state.item(*id).is_none_or(|it| !it.is_namespace()))
            .collect();
        if let Some(w) = self.window_for(fence) {
            w.expect_user_delete(&real);
        }
        if !self.shell_delete_items(fence, items, permanent)
            && let Some(w) = self.window_for(fence)
        {
            w.settle_user_delete(false);
        }
    }

    /// Alt+Enter / 属性: the property sheet of the selection (several items give one combined
    /// sheet) opens in a process of its own (`ShellHost::run_verb`), whatever the state of
    /// the menus: the pages other programs add to it load there and never here. The fence has
    /// the keyboard again when the sheet closes. The sheet comes up at `at`, the point of the
    /// icon menu it was chosen from (where the right-click was, as Windows' own entry had it);
    /// `None`, for the keys and Alt+double-click: where the pointer is.
    pub(super) fn show_properties(
        &mut self,
        fence: FenceId,
        items: &[ItemId],
        at: Option<(i32, i32)>,
    ) {
        let paths = self.shell_paths_of(items);
        if paths.is_empty() {
            return;
        }
        let owner = self.window_for(fence).map(|w| w.hwnd());
        let pointer = window::cursor_pos();
        let (x, y) = at.unwrap_or((pointer.x, pointer.y));
        let (count, menu) = (paths.len(), at.is_some());
        // The helper is in the package too: its sheet of such a shortcut never showed.
        if let [path] = paths.as_slice()
            && self.run_hidden_in_explorer(path, "properties")
        {
            return;
        }
        tracing::info!(
            count,
            x,
            y,
            menu,
            "properties: a process of its own opens the sheet"
        );
        let verb = pecofence_ipc::shell::VERB_PROPERTIES;
        self.shell_host
            .borrow_mut()
            .run_verb(verb, &paths, (x, y), owner);
    }

    /// GitHub #244: for the shortcut at `path` whose program the Store edition, installed on
    /// another drive, cannot see (`hidden_from_package`), Explorer's own process runs `verb`
    /// (`shell::run_verb_in_explorer`), on a thread that may wait for Explorer. True when it
    /// was asked; false for every other item, before anything is started.
    pub(super) fn run_hidden_in_explorer(&self, path: &Path, verb: &str) -> bool {
        if hidden_from_package(path).is_none() {
            return false;
        }
        let (path, verb) = (path.to_path_buf(), verb.to_string());
        std::thread::Builder::new()
            .name("pecofence-explorer-verb".into())
            .spawn(move || {
                let _com = pecofence_platform::com::StaGuard::init();
                let ran = shell::run_verb_in_explorer(&path, &verb);
                tracing::info!(
                    verb,
                    ran = ran.is_ok(),
                    error = ran.as_ref().err().map(|e| e.to_string()),
                    "the shortcut's program is hidden from the Store edition here; Explorer's own process was asked to run the entry"
                );
            })
            .is_ok()
    }

    /// 以管理员身份运行 / Ctrl+Shift+Enter: one program, batch file or management console, or
    /// one shortcut to it, starts with Windows' own UAC prompt (the files Explorer's menu has
    /// the entry for, `shell::can_run_as_admin_file`). A shortcut to a Store app is started by
    /// an entry of its own menu, which a process of its own builds (`ShellHost::run_verb`): it
    /// does nothing for an app that cannot be elevated. Only that program is elevated: PecoFence stays
    /// as it is, and nothing is recorded to run the program elevated later. A refused prompt is
    /// a cancel, not a fault.
    ///
    /// The start runs on a thread of its own, as an open does (`start_launch`): Windows' call
    /// comes back only once the UAC prompt is answered (it may wait unseen in the taskbar),
    /// and for a file that is only online once it is downloaded. On the UI thread no command
    /// ran until then: with the prompt up, `pecofence-cli fence list` gave up after 16 s.
    pub(super) fn run_as_admin(&mut self, fence: FenceId, items: &[ItemId]) {
        let [item] = items else {
            tracing::info!(
                selected = items.len(),
                "run as administrator: one item only"
            );
            return;
        };
        let Some(path) = self
            .state
            .item(*item)
            .and_then(|it| it.path().map(PathBuf::from))
        else {
            return;
        };
        // Windows' own call would look the program up here and end in its box.
        if self.run_hidden_in_explorer(&path, "runas") {
            return;
        }
        let ext = shell::log_ext(&path);
        let file = !shell::is_namespace_path(&path) && shell::can_run_as_admin_file(&path);
        if !file && shell::is_app_shortcut(&path) {
            let (owner, at) = (
                self.window_for(fence).map(|w| w.hwnd()),
                window::cursor_pos(),
            );
            tracing::info!(
                file_ext = ext.as_str(),
                "run as administrator: a shortcut to a Store app, in a process of its own"
            );
            let verb = pecofence_ipc::shell::VERB_RUNAS;
            self.shell_host
                .borrow_mut()
                .run_verb(verb, &[path], (at.x, at.y), owner);
            return;
        }
        if !file {
            tracing::info!(
                place = shell::path_place(&path),
                file_ext = ext.as_str(),
                "run as administrator: Windows has no such entry for this item"
            );
            return;
        }
        let owner = open_owner(
            self.window_for(fence)
                .map_or(self.control.hwnd(), |w| w.hwnd()),
            None,
        );
        let done = self.launches_done.clone();
        let control = self.control.hwnd().0 as isize;
        let under_way = OpenUnderWay::new();
        let spawned = std::thread::Builder::new()
            .name("pecofence-run-as-admin".into())
            .spawn(move || {
                let _under_way = under_way;
                // The shell's verbs want an STA.
                let _sta = pecofence_platform::com::OleGuard::init();
                let started = Instant::now();
                let outcome = shell::run_as_admin_file(&path, Some(owner.hwnd()));
                let ms = crate::share_log::millis(started.elapsed());
                match outcome {
                    Ok(what) => tracing::info!(
                        place = shell::path_place(&path),
                        file_ext = ext.as_str(),
                        what,
                        ms,
                        "run as administrator: started"
                    ),
                    // The UAC prompt, or Windows' box about a shortcut whose target is gone.
                    Err(e) if shell::is_user_cancelled(&e) => tracing::info!(
                        place = shell::path_place(&path),
                        file_ext = ext.as_str(),
                        ms,
                        "run as administrator: cancelled at Windows' prompt"
                    ),
                    Err(e) => {
                        tracing::warn!(
                            place = shell::path_place(&path),
                            file_ext = ext.as_str(),
                            error = %e,
                            ms,
                            "run as administrator failed"
                        );
                        // The notice comes from the UI thread (`drain_launches`).
                        if let Ok(mut d) = done.lock() {
                            d.push(Launched {
                                item: None,
                                path,
                                is_folder: false,
                                error: None,
                                decide_again: None,
                                admin_failed: true,
                            });
                        }
                        window::post_message(
                            HWND(control as *mut core::ffi::c_void),
                            WM_APP_COMMAND,
                            0,
                            0,
                        );
                    }
                }
            });
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "run as administrator: its thread failed to start");
        }
    }

    /// Ctrl+C / Ctrl+X: the files go on the clipboard exactly as Explorer puts them there (the
    /// shell's data object of the files with `Preferred DropEffect`, `clipboard::set_files`);
    /// cut items draw dimmed. The Recycle Bin and the other special items cannot be cut or
    /// copied.
    pub(super) fn clipboard_verb(&mut self, _fence: FenceId, items: &[ItemId], cut: bool) {
        let mut paths = self.shell_paths_of(items);
        paths.retain(|p| !shell::is_namespace_path(p));
        if paths.is_empty() {
            return;
        }
        self.files_to_clipboard(paths, items.to_vec(), cut);
    }

    /// Puts the files `paths` on the clipboard as a copy or a cut. `items`: the icons a cut
    /// dims (none for a file that is no icon: a search result).
    pub(super) fn files_to_clipboard(
        &mut self,
        paths: Vec<PathBuf>,
        items: Vec<ItemId>,
        cut: bool,
    ) {
        let started = Instant::now();
        // Windows finds a file of a share by asking its server (73 s without an answer in a
        // test): that is done on a thread of its own, and the clipboard is set when it is back.
        if paths.iter().any(|p| crate::state::on_share(p)) {
            let (jobs, control) = (self.light.jobs.clone(), self.control.hwnd().0 as isize);
            std::thread::spawn(move || {
                let _com = pecofence_platform::com::MtaGuard::init();
                let refs: Vec<&Path> = paths.iter().map(|p| p.as_path()).collect();
                let parsed = pecofence_platform::dragdrop::parse_files(&refs);
                let job: super::light_host::UiJob = Box::new(move |app: &mut App| {
                    let result = clipboard::set_parsed_files(&parsed, cut);
                    app.clipboard_set(result, &items, paths.len(), cut, started)
                });
                Self::post_job(&jobs, control, job);
            });
            return;
        }
        let refs: Vec<&std::path::Path> = paths.iter().map(|p| p.as_path()).collect();
        let _loads =
            pecofence_platform::shell_menu::LoadWatch::new(if cut { "Cut" } else { "Copy" });
        let result = clipboard::set_files(&refs, cut);
        self.clipboard_set(result, &items, paths.len(), cut, started);
    }

    /// The files of `clipboard_verb` are on the clipboard, or not: cut items draw dimmed.
    fn clipboard_set(
        &mut self,
        result: pecofence_platform::Result<()>,
        items: &[ItemId],
        count: usize,
        cut: bool,
        started: Instant,
    ) {
        let ms = crate::share_log::millis(started.elapsed());
        if let Err(e) = result {
            tracing::warn!(error = %e, cut, ms, "files not put on the clipboard");
            return;
        }
        tracing::info!(count, cut, ms, "files put on the clipboard");
        self.cut_items = if cut {
            items.iter().copied().collect()
        } else {
            HashSet::new()
        };
        self.cut_clip_seq = clipboard::sequence();
        self.push_cut_items();
    }

    pub(super) fn push_cut_items(&self) {
        for w in self.fences.values() {
            w.set_cut_items(&self.cut_items);
        }
    }

    /// The clipboard changed since our cut (Explorer pasted, another copy happened): undim.
    pub(super) fn check_cut_clipboard(&mut self) {
        if !self.cut_items.is_empty() && clipboard::sequence() != self.cut_clip_seq {
            tracing::debug!(
                items = self.cut_items.len(),
                "the clipboard no longer holds our cut: the icons get their full look back"
            );
            self.cut_items.clear();
            self.push_cut_items();
        }
    }

    /// Esc after Ctrl+X: the cut is taken back. Explorer's desktop does the same (measured on
    /// Windows Server 2025: the icon is whole again and the clipboard is empty; a click
    /// elsewhere leaves both as they are). The clipboard is emptied only while it still
    /// holds our cut, and never under a paste of it that is still running.
    pub(super) fn cancel_cut(&mut self) {
        if self.cut_items.is_empty() || self.cut_paste.is_some() {
            return;
        }
        let ours = clipboard::sequence() == self.cut_clip_seq;
        tracing::info!(
            items = self.cut_items.len(),
            clipboard_emptied = ours,
            "Esc: cut taken back"
        );
        // A paste of it that still waits for a share does not begin any more.
        let seq = self.cut_clip_seq;
        self.paste_waits.retain(|w| !(w.cut && w.seq == seq));
        if ours {
            clipboard::clear();
        }
        self.cut_items.clear();
        self.push_cut_items();
    }

    /// Ctrl+V / 粘贴: the clipboard's files land in `fence` — desktop items change membership,
    /// foreign files move / copy to the desktop (or the portal's folder) first. Pasting copies
    /// into the folder they already live in makes Explorer's "xxx - 副本" duplicates, which go
    /// into `fence` too (`claim_pasted_duplicates`). What was pasted is selected there
    /// (`select_pasted`).
    pub(super) fn paste_into(&mut self, fence: FenceId) {
        // A note (便签) holds no files: Ctrl+V on it does nothing.
        if self
            .state
            .fence(fence)
            .is_some_and(|f| f.tool.is_some() || f.smart.is_some())
        {
            tracing::info!(%fence, "paste into a tool or smart fence ignored");
            return;
        }
        let Some((paths, cut)) = clipboard::file_list() else {
            self.paste_shell_items(fence);
            return;
        };
        let portal = self.state.portal_path(fence);
        let dest = portal.clone().or_else(shell::user_desktop);
        if (paths.iter().chain(&dest)).any(|p| crate::state::on_share(p)) {
            self.ask_share_for_paste(fence, portal, dest, paths, cut);
            return;
        }
        self.paste_files(fence, paths, cut, None);
    }

    /// A share can keep whoever asks it for a file waiting until the network gives up (21 s at
    /// a paste into a fence on a share that had gone silent, every fence stood still): what the
    /// paste of `paths` has to know is asked on a thread of its own, and the paste begins when
    /// it is back (`share_answered_paste`).
    fn ask_share_for_paste(
        &mut self,
        fence: FenceId,
        portal: Option<PathBuf>,
        dest: Option<PathBuf>,
        paths: Vec<PathBuf>,
        cut: bool,
    ) {
        let (since, seq) = (Instant::now(), clipboard::sequence());
        self.paste_waits.retain(|w| w.since.elapsed() < PASTE_WAIT);
        // Pressed again meanwhile: the first press pastes. Files that were cut move once.
        let same = |w: &PasteWait| {
            let place = w.fence == fence && w.portal == portal;
            w.dropped.is_none() && w.seq == seq && (cut || place)
        };
        if self.paste_waits.iter().any(same) {
            tracing::info!(%fence, cut, "paste: pressed again while the first one waits for the share, left to that one");
            return;
        }
        tracing::info!(%fence, files = paths.len(), cut, folder_fence = portal.is_some(), "paste: files or folder on a share, asked on a thread of its own");
        let wait = PasteWait {
            since,
            fence,
            portal,
            seq,
            cut,
            dropped: None,
        };
        self.ask_share(wait, paths, dest);
    }

    /// Files let go on the folder fence `to`, whose folder is on a share: which names are taken
    /// there is asked as at a paste, and the files go into the folder with the answer.
    pub(super) fn ask_share_for_drop(
        &mut self,
        to: FenceId,
        paths: Vec<PathBuf>,
        mode: TransferMode,
    ) {
        // Now, not when the share answers: the user may be typing somewhere else by then.
        self.keys_to_dropped(to);
        let since = Instant::now();
        let portal = self.state.portal_path(to);
        self.paste_waits.retain(|w| w.since.elapsed() < PASTE_WAIT);
        let same = |w: &PasteWait| {
            let place = w.fence == to && w.portal == portal;
            place && w.dropped.as_ref().is_some_and(|(p, _)| *p == paths)
        };
        if self.paste_waits.iter().any(same) {
            tracing::info!(fence = %to, "drop: the same files again while the first drop waits for the share, left to that one");
            return;
        }
        tracing::info!(fence = %to, files = paths.len(), ?mode, "drop: folder on a share, asked on a thread of its own");
        let wait = PasteWait {
            since,
            fence: to,
            portal: portal.clone(),
            seq: 0,
            cut: false,
            dropped: Some((paths.clone(), mode)),
        };
        self.ask_share(wait, paths, portal);
    }

    /// Asks the share for `wait` on a thread of its own; `share_answered_paste` gets the answer.
    fn ask_share(&mut self, wait: PasteWait, paths: Vec<PathBuf>, dest: Option<PathBuf>) {
        let (jobs, control) = (self.light.jobs.clone(), self.control.hwnd().0 as isize);
        let (since, seq, cut) = (wait.since, wait.seq, wait.cut);
        let kind = (wait.portal.is_some(), cut, wait.dropped.is_some());
        std::thread::spawn(move || {
            let look = PasteLook::ask(&paths, dest.as_deref(), kind, seq);
            let job: super::light_host::UiJob =
                Box::new(move |app: &mut App| app.share_answered_paste(since, paths, cut, look));
            Self::post_job(&jobs, control, job);
        });
        self.paste_waits.push(wait);
    }

    /// The share has answered, or the network gave up: the paste begins, unless its fence is
    /// gone or shows another folder, the cut was taken back, or the answer came too late.
    fn share_answered_paste(
        &mut self,
        since: Instant,
        paths: Vec<PathBuf>,
        cut: bool,
        look: PasteLook,
    ) {
        let ms = crate::share_log::millis(since.elapsed());
        let at = self.paste_waits.iter().position(|w| w.since == since);
        let Some(w) = at.map(|at| self.paste_waits.remove(at)) else {
            tracing::info!(ms, "paste: the share answered, the paste was taken back");
            return;
        };
        let late = since.elapsed() >= PASTE_WAIT;
        let there = (self.state.fence(w.fence))
            .is_some_and(|f| f.tool.is_none() && f.smart.is_none())
            && self.state.portal_path(w.fence) == w.portal;
        tracing::info!(fence = %w.fence, ms, dropped = w.dropped.is_some(), missing = look.missing, silent = look.silent, late, there, "paste: the share answered; it goes on unless late or its fence or folder is no longer there");
        if late {
            const NO_NETWORK_PATH: windows_core::HRESULT =
                windows_core::HRESULT(0x8007_0035_u32 as i32);
            let why = pecofence_platform::Error::from_hresult(NO_NETWORK_PATH).message();
            let text = match w.dropped {
                Some(_) => "移动到文件夹失败：{0}",
                None => "粘贴失败：{0}",
            };
            self.toast(pecofence_core::i18n::format(text, &[why]));
        } else if let (true, Some((_, mode))) = (there, &w.dropped) {
            self.drop_into_portal(paths, w.fence, *mode, Some(&look.taken));
        } else if there {
            self.paste_files(w.fence, paths, cut, Some(look));
        }
    }

    /// `paste_into` for the files `paths` of the clipboard. `asked`: what the disk says about
    /// them, None to ask it here (nothing is on a share).
    fn paste_files(
        &mut self,
        fence: FenceId,
        paths: Vec<PathBuf>,
        cut: bool,
        asked: Option<PasteLook>,
    ) {
        // GitHub #270: files copied in a virtual machine and pasted on the host failed with
        // 「系统找不到指定的文件」. Such a clipboard names files that are not on this disk and
        // also carries their contents; Explorer then writes the contents out, so the paste
        // goes through the shell as it does for a .zip's files.
        let missing = match &asked {
            Some(a) => a.missing,
            None => paths.iter().filter(|p| !p.exists()).count(),
        };
        if missing > 0 {
            // (Not when a share gave no answer: the shell's drop runs on this thread and would
            // wait for it. Nor when the clipboard holds something else by now.)
            let can_ask =
                (asked.as_ref()).is_none_or(|a| !a.silent && clipboard::sequence() == a.seq);
            let through_shell = can_ask && clipboard::shell_items().is_some();
            tracing::info!(
                %fence,
                files = paths.len(),
                missing,
                cut,
                through_shell,
                "paste: files the clipboard names are not on the disk; through the shell when it carries their contents"
            );
            if through_shell {
                self.paste_shell_items(fence);
                return;
            }
        }
        let dest = self.state.portal_path(fence).or_else(shell::user_desktop);
        if !cut && let Some(dest) = dest.as_ref() {
            if all_in(&paths, dest) {
                let owner = self.window_for(fence).map(|w| w.hwnd());
                let known = asked.map_or_else(|| dir_entries(dest), |a| a.entries);
                let running = self.fileops_running;
                let made = fileops::MadePaths::default();
                self.start_fileop(FileOp {
                    paths: paths.clone(),
                    dest: dest.clone(),
                    copy: true,
                    rename_on_collision: true,
                    owner,
                    then: FileOpThen::Duplicate { made: made.clone() },
                });
                if self.fileops_running > running {
                    // The copies go into the fence pasted into, whatever the rules say (as a
                    // drop into it does), and are selected there.
                    tracing::debug!(%fence, files = paths.len(), dir = %dest.display(), "paste copies files within their folder");
                    self.paste_dups.push(PasteDup {
                        serial: self.fileop_serial,
                        fence,
                        dir: dest.clone(),
                        known,
                        sources: paths,
                        made,
                        reports: 0,
                    });
                    self.pasted = Some(self.paste_started(fence, Vec::new()));
                }
                return;
            }
        }
        // Where the pasted files will be: in a folder fence's folder, else on the desktop
        // (files already there stay where they are and only change fence).
        let portal = self.state.portal_path(fence).is_some();
        let desktops = [shell::user_desktop(), shell::public_desktop()];
        let expected: Vec<PathBuf> = paths
            .iter()
            .filter_map(|p| {
                let on_desktop = !portal
                    && p.parent()
                        .is_some_and(|par| desktops.iter().flatten().any(|d| d == par));
                if on_desktop {
                    return Some(p.clone());
                }
                Some(dest.as_ref()?.join(shell::transferred_name(p)?))
            })
            .collect();
        // In a folder fence a name that is taken in the folder waits for the answer to
        // Windows' question: skipped, the file there is not the pasted one (`Pasted::held`).
        // On the desktop the drop handler below finds those names itself.
        let (held, expected): (Vec<PathBuf>, Vec<PathBuf>) = expected.into_iter().partition(|p| {
            let taken = || {
                asked
                    .as_ref()
                    .map_or_else(|| p.exists(), |a| a.taken.contains(p))
            };
            portal && !paths.contains(p) && taken()
        });
        let mut pasted = self.paste_started(fence, expected);
        pasted.held = held;
        self.pasted = Some(pasted);
        let running = self.fileops_running;
        self.handle(Command::ExternalDrop {
            paths,
            to: fence,
            mode: if cut {
                TransferMode::Move
            } else {
                TransferMode::Copy
            },
            place: None,
        });
        self.select_pasted();
        if cut {
            let seq = asked.map_or_else(clipboard::sequence, |a| a.seq);
            if self.fileops_running > running {
                // Foreign files are still being moved by a worker: emptied when it succeeds,
                // so a cancelled conflict dialog leaves the files on the clipboard for another
                // try (`on_fileop_done`). The serial names that operation (another transfer
                // finishing first must not settle this paste); the sequence number tells
                // whether the clipboard still holds this paste by then.
                self.cut_paste = Some((self.fileop_serial, seq));
            } else if clipboard::sequence() == seq {
                self.finish_cut_paste();
            }
        }
    }

    /// Ctrl+V on Explorer's desktop itself (after a click on an empty spot of it, or Win+D):
    /// Windows' desktop pastes nothing while its icons are hidden, and the keys go to it, not
    /// to a fence. So while it is in front and PecoFence hides its icons, Ctrl+V is registered
    /// for the desktop (`on_desktop_paste_key` decides at each press by the window in front
    /// then: our own windows bring no foreground event). Runs when another program's window
    /// comes to the front, at the start, and when the icons are hidden or shown.
    pub(super) fn follow_desktop_paste(&mut self, foreground: HWND) {
        let want = self.desktop_in_front(foreground)
            && self.state.inbox_id().is_some()
            && self.state.config.settings.hide_real_icons
            && !self.no_hide_icons
            && !self.windows_desktop;
        if want == DESKTOP_PASTE_KEY.get() {
            return;
        }
        if want {
            let ok = hotkey::register(
                self.control.hwnd(),
                HOTKEY_DESKTOP_PASTE,
                hotkey::mods::CONTROL | hotkey::mods::NOREPEAT,
                VK_V,
            );
            if !ok {
                tracing::info!("Ctrl+V on the desktop: taken by another program, left to it");
                return;
            }
        } else {
            hotkey::unregister(self.control.hwnd(), HOTKEY_DESKTOP_PASTE);
        }
        DESKTOP_PASTE_KEY.set(want);
        tracing::debug!(on = want, "Ctrl+V on the desktop pastes into 「桌面」");
    }

    /// Is `front` Explorer's desktop window (Progman, a WorkerW, the view in them)?
    pub(super) fn desktop_in_front(&self, front: HWND) -> bool {
        self.anchor
            .try_borrow()
            .is_ok_and(|a| a.as_ref().is_some_and(|a| a.is_desktop_window(front)))
    }

    /// `HOTKEY_DESKTOP_PASTE` was pressed: decided by the window in front now. Explorer's
    /// desktop with its icons hidden: a paste into 「桌面」 is queued (it runs once this
    /// message is done). Anything else in front (a fence, its name box, the settings, another
    /// program): false, and the caller hands the key back (`pass_on_desktop_paste`).
    pub(super) fn on_desktop_paste_key(&mut self) -> bool {
        let front = desktop::foreground_window();
        let on_desktop = self.desktop_in_front(front);
        let hidden = pecofence_platform::shell_icons::desktop_icons_hidden();
        let inbox = self.state.inbox_id();
        tracing::info!(
            on_desktop,
            icons_hidden = hidden,
            inbox = inbox.is_some(),
            front = %desktop::class_name(desktop::root_ancestor(front)),
            "Ctrl+V while the desktop's shortcut is registered"
        );
        match inbox.filter(|_| on_desktop && hidden) {
            Some(inbox) => {
                self.queue.push(Command::Paste { fence: inbox });
                true
            }
            None => {
                self.follow_desktop_paste(front);
                false
            }
        }
    }

    /// Pastes what only the shell can write out: files copied inside a .zip, an Outlook
    /// attachment, a phone's photos (the clipboard has their contents or their shell items, no
    /// file paths, `clipboard::shell_items`). The clipboard's data object goes to the
    /// destination folder's own drop target, as Explorer's 粘贴 does: the shell writes the files
    /// and asks about names that are taken. That runs a modal loop, so the paste only gets ready
    /// here and the control window runs it once the App is free (`take_shell_paste`,
    /// `finish_shell_paste`). What lands on the desktop for a virtual fence goes into that fence
    /// and is selected, as any pasted file.
    fn paste_shell_items(&mut self, fence: FenceId) {
        let Some((data, cut)) = clipboard::shell_items() else {
            tracing::info!(%fence, clipboard = %clipboard::describe(), "nothing to paste: no files on the clipboard");
            return;
        };
        let names = dragdrop::file_group_descriptor_names(&data);
        drop(data);
        let portal = self.state.portal_path(fence);
        let on_desktop = portal.is_none();
        let Some(dest) = portal.or_else(shell::user_desktop) else {
            return;
        };
        let before = dir_entries(&dest);
        // The files the source describes are routed into the fence before they appear, so the
        // rules never file them elsewhere first (a phone's files describe no names: those are
        // routed when the paste is over).
        let expected = crate::fence_window::shell_drop_landed(&dest, &before, &before, &names);
        if on_desktop {
            for path in &expected {
                self.pending_routes.push(PendingRoute {
                    fence,
                    path: path.clone(),
                    since: Instant::now(),
                    rename: false,
                });
            }
        }
        self.pasted = Some(self.paste_started(fence, expected.clone()));
        tracing::info!(%fence, cut, described = names.len(), folder = %dest.display(), "paste through the shell queued: items without file paths (a .zip's files, an attachment)");
        self.shell_paste = Some(ShellPaste {
            fence,
            dest,
            before,
            names,
            routed: if on_desktop { expected } else { Vec::new() },
            on_desktop,
        });
        window::post_message(self.control.hwnd(), WM_APP_COMMAND, 0, 0);
    }

    /// The paste `paste_shell_items` got ready, for the control window to run with no App
    /// borrow (`run_shell_paste`).
    pub(super) fn take_shell_paste(&mut self) -> Option<ShellPaste> {
        self.shell_paste.take()
    }

    /// The shell's part of a paste is over: what landed goes into the fence and is selected.
    /// Whether Windows' undo list holds such a paste is not known, so Ctrl+Z stops at it and
    /// says so, rather than undo an older step the user did not mean (an older paste).
    pub(super) fn finish_shell_paste(&mut self, job: ShellPaste, effect: dragdrop::DropEffect) {
        let ShellPaste {
            fence,
            dest,
            before,
            names,
            routed,
            on_desktop,
        } = job;
        let landed =
            crate::fence_window::shell_drop_landed(&dest, &before, &dir_entries(&dest), &names);
        tracing::info!(
            %fence,
            ?effect,
            described = names.len(),
            landed = landed.len(),
            folder = %dest.display(),
            "pasted through the shell"
        );
        // A move the source finishes later (a file cut inside a .zip) reports no effect: what
        // arrived decides. Nothing yet: the routes stay for files still to come, and expire.
        let arrived = landed.iter().any(|p| p.exists());
        if effect == dragdrop::DropEffect::None && !arrived {
            return;
        }
        self.pending_routes.retain(|r| !routed.contains(&r.path));
        self.note_fileop_for_undo(SHELL_PASTE_STEP, false);
        if let Some(p) = self.pasted.as_mut().filter(|p| p.fence == fence) {
            // The shell's dialogs may have waited for the user: the files count as just pasted.
            p.since = Instant::now();
            for path in &landed {
                if !p.paths.contains(path) {
                    p.paths.push(path.clone());
                }
            }
        }
        self.shell_drop_landed(
            fence,
            if on_desktop { landed } else { Vec::new() },
            on_desktop,
            false,
            None,
        );
        self.select_pasted();
    }

    /// Copies that pastes still running have made so far go into the fence pasted into: a
    /// route for each (it bypasses the rules) and a place in the selection to come. Called
    /// before a desktop sync, so a copy never shows in the fence the rules would pick, and
    /// when the paste `done` has finished, which forgets that paste.
    ///
    /// Where the icon goes is decided by the names (`pasted_duplicates`): the folder's change
    /// can come before the shell has reported the copy, and a route is all a name earns. What
    /// is selected (and so what Delete or F2 act on next) are only the copies the shell has
    /// reported for the operation, as what Ctrl+Z takes back (`FileOpThen::Duplicate`):
    /// another program's 「报告 final.txt」 that came beside a copied 「报告.txt」 is not.
    pub(super) fn claim_pasted_duplicates(&mut self, done: Option<u64>) {
        let mut dups = std::mem::take(&mut self.paste_dups);
        for d in &mut dups {
            let fence = d.fence;
            let virtual_fence = self.state.portal_path(fence).is_none();
            let started = Instant::now();
            // (In a folder fence the names decide nothing, and a share may not answer.)
            let now = if !virtual_fence && crate::state::on_share(&d.dir) {
                HashSet::new()
            } else {
                dir_entries(&d.dir)
            };
            let by_name = pasted_duplicates(&d.known, &now, &d.sources);
            // The reports that came since the last look, each looked at once: the copies are
            // the ones in the paste's own folder (what a copied folder holds is reported too).
            // The whole list was copied and compared item against item at every sync.
            let dir_key = ItemKey::from_path(&d.dir.to_string_lossy());
            let (reports, fresh): (usize, Vec<PathBuf>) = match d.made.lock() {
                Ok(made) => {
                    let fresh = (made.get(d.reports..).unwrap_or_default().iter())
                        .filter(|(p, _)| {
                            p.parent().is_some_and(|at| {
                                ItemKey::from_path(&at.to_string_lossy()) == dir_key
                            })
                        })
                        .map(|(p, _)| p.clone())
                        .collect();
                    (made.len(), fresh)
                }
                Err(_) => (d.reports, Vec::new()),
            };
            let new_reports = reports.saturating_sub(d.reports);
            d.reports = reports;
            if by_name.is_empty() && new_reports == 0 {
                continue;
            }
            if let Some(p) = self.pasted.as_mut().filter(|p| p.fence == fence) {
                p.paths.extend(fresh.iter().cloned());
            }
            let newly_selected = fresh.len();
            let found = by_name.len();
            for path in by_name.into_iter().chain(fresh) {
                if d.known.insert(path.clone())
                    && virtual_fence
                    && !self.pending_routes.iter().any(|r| r.path == path)
                {
                    self.pending_routes.push(PendingRoute {
                        fence,
                        path,
                        since: Instant::now(),
                        rename: false,
                    });
                }
            }
            tracing::info!(
                %fence,
                by_name = found,
                new_reports,
                reports,
                newly_selected,
                virtual_fence,
                ms = started.elapsed().as_secs_f32() * 1000.0,
                "pasted copies found"
            );
        }
        if let Some(serial) = done {
            dups.retain(|d| d.serial != serial);
        }
        self.paste_dups = dups;
    }

    /// The record of a paste into `fence` that starts now and will bring `paths`: it notes
    /// what the fence has selected, so `select_pasted` can tell whether the user selected
    /// something else since.
    pub(super) fn paste_started(&self, fence: FenceId, paths: Vec<PathBuf>) -> Pasted {
        let left = self
            .window_for(fence)
            .filter(|w| w.active_fence() == fence)
            .map(|w| w.selected_items().into_iter().collect())
            .unwrap_or_default();
        Pasted {
            fence,
            paths,
            chosen: Vec::new(),
            left,
            since: Instant::now(),
            held: Vec::new(),
            op: None,
            beside: false,
        }
    }

    /// Selects what the last paste put into its fence, as far as it shows there by now, with
    /// the first of them as the keyboard cursor (Explorer selects what it pasted). Runs again
    /// when more of it has arrived, and adds that to the selection only while the selection is
    /// still what the paste left: once the user has selected something else, or the paste is
    /// too long ago, the rest arrives unselected. Forgotten once everything is selected.
    pub(super) fn select_pasted(&mut self) {
        let Some(p) = self.pasted.as_ref() else {
            return;
        };
        let fence = p.fence;
        // Checked before anything is selected: a file that comes only now is not "what I just
        // pasted" any more.
        if self.fileops_running == 0 && p.since.elapsed().as_secs() > PENDING_CREATION_SECS {
            tracing::debug!(%fence, "pasted files are no longer selected: the paste is too long ago");
            self.pasted = None;
            return;
        }
        let Some(w) = self.window_for(fence).filter(|w| w.active_fence() == fence) else {
            return;
        };
        let now: HashSet<ItemId> = w.selected_items().into_iter().collect();
        if now != p.left {
            tracing::debug!(
                %fence,
                selected = now.len(),
                left = p.left.len(),
                "pasted files are no longer selected: the selection changed since the paste"
            );
            self.pasted = None;
            return;
        }
        let copying = self.paste_dups.iter().any(|d| d.fence == fence);
        let keys: Vec<ItemKey> = p
            .paths
            .iter()
            .map(|path| ItemKey::from_path(&path.to_string_lossy()))
            .collect();
        let ids: Vec<ItemId> = self
            .state
            .fence(fence)
            .map(|f| {
                self.state
                    .items_of(f)
                    .into_iter()
                    .filter(|it| keys.contains(&it.key))
                    .map(|it| it.id)
                    .collect()
            })
            .unwrap_or_default();
        if self.filter_hides(fence, &ids) {
            self.show_past_filter(fence, &ids, "pasted into the fence");
            return self.select_pasted();
        }
        let mut chosen = p.chosen.clone();
        let renaming = w.renaming_item().is_some();
        if renaming {
            tracing::debug!(%fence, arrived = ids.len(), "pasted files wait: a name box is open in the fence");
        }
        if let Some(want) = pasted_to_select(&chosen, &ids, renaming) {
            let got = w.select_items(&want);
            tracing::debug!(
                %fence,
                pasted = keys.len(),
                arrived = ids.len(),
                selected = got.len(),
                "pasted files selected"
            );
            // None of them shows: the selection is untouched.
            if !got.is_empty() {
                chosen = got;
            }
        }
        // A drop beside this fence that still takes files (`BesideDrop`) keeps the record:
        // the later files join it while the selection is still what it left.
        let claiming = p.beside
            && self
                .beside_drop
                .as_ref()
                .is_some_and(|c| c.fence == fence && Instant::now() < c.until);
        let done = !copying
            && !claiming
            && p.held.is_empty()
            && ids.len() >= keys.len()
            && ids.iter().all(|id| chosen.contains(id));
        if done {
            self.pasted = None;
        } else if let Some(p) = self.pasted.as_mut()
            && p.chosen != chosen
        {
            p.left = chosen.iter().copied().collect();
            p.chosen = chosen;
        }
    }

    /// Explorer empties the clipboard after pasting cut files.
    pub(super) fn finish_cut_paste(&mut self) {
        self.cut_paste = None;
        clipboard::clear();
        self.cut_items.clear();
        self.push_cut_items();
    }

    /// Before many items open at once (Enter on a selection, the item menu's 打开): up to
    /// [`MANY_OPENS`] open without a question, as in File Explorer; beyond that Explorer opens
    /// nothing, and the fences opened every one (179 programs within 3.7 s in a test, a slip of
    /// Ctrl+A and Enter). They ask now, with 否 as the default button. True: open them.
    pub(super) fn confirm_many_opens(&mut self, from: FenceId, count: usize) -> bool {
        if count <= crate::commands::MANY_OPENS {
            return true;
        }
        let owner = self
            .window_for(from)
            .map(|w| w.hwnd())
            .unwrap_or(self.control.hwnd());
        let prompt = pecofence_core::i18n::format("要打开这 {0} 个项目吗？", &[count.to_string()]);
        let yes = window::confirm(owner, &prompt, pecofence_core::i18n::text("打开"));
        tracing::info!(count, yes, "many items opened at once: asked first");
        yes
    }

    /// Enter on more than [`MANY_OPENS`] selected items of `from`: asked, then each opens as
    /// one of several does (a folder in Explorer), through the queue so that each open counts
    /// as before.
    pub(super) fn launch_many(&mut self, items: Vec<ItemId>, from: FenceId) {
        if !self.confirm_many_opens(from, items.len()) {
            return;
        }
        for item in items {
            self.queue.push(Command::LaunchItem {
                item,
                from,
                inside: false,
            });
        }
    }

    /// Opens `item`, which the user picked in fence `from`. `inside`: a folder may open inside
    /// the fence; false opens it in Explorer (one of several items opened at once, a Peek search
    /// match).
    pub(super) fn launch(&mut self, item: ItemId, from: FenceId, inside: bool) {
        if let Some(a) = self.anchor.borrow_mut().as_mut() {
            a.note_started();
        }
        self.launch_decided(item, from, inside, false);
        // What was looked for by typing is found: the fence shows everything again.
        if self.typed_filter == Some(from) {
            self.end_typed_filter("an item was opened");
        }
    }

    /// [`Self::launch`]. `downloaded`: the item is a shortcut that was only online, and its
    /// launch thread has just downloaded it and handed it back (`start_launch`). Before the
    /// download nobody could read where it points, so what depends on that (a folder that
    /// opens inside the fence, a program the Store edition opens another way) is decided here
    /// once more, and the thread started now opens it without another round.
    fn launch_decided(&mut self, item: ItemId, from: FenceId, inside: bool, downloaded: bool) {
        let Some((path, is_folder)) = self
            .state
            .item(item)
            .and_then(|it| Some((PathBuf::from(it.path()?), it.is_folder)))
        else {
            return;
        };
        let (portal, navigate) = self.state.fence(from).map_or((false, false), |f| {
            (
                f.kind == FenceKind::FolderPortal,
                inside && f.navigates_folders(),
            )
        });
        // An icon of a folder shown in a fence whose file is gone: the folder was renamed or
        // deleted and the fence has not noticed yet (its watcher follows a renamed folder; the
        // check for that runs once a minute). Explorer would put up its "Windows cannot find"
        // box inside the call below, and every fence would wait until it is closed. The fence
        // is read again instead and shows what is there now.
        if self.state.is_portal_item(item)
            && let Some(dir) = self.state.portal_path(from)
            && !path.exists()
        {
            tracing::info!(fence = %from, place = shell::path_place(&path), "launch: the file is gone; its fence is re-read");
            self.portal_watchers.remove(&from);
            self.refresh_portals_in(std::slice::from_ref(&dir));
            return;
        }
        // A folder inside a navigating portal opens in place (Fences "Navigate"). Two portals
        // can show the same folder, so only the one the item was opened from navigates.
        if portal && navigate && is_folder && self.state.is_portal_item(item) {
            self.portal_enter(from, &path);
            return;
        }
        // A regular fence with 「双击文件夹或文件夹快捷方式时在此栅栏内打开」 (off by default) shows a
        // folder, or a folder shortcut's target, inside itself, as Explorer opens it in its own
        // window.
        if !portal
            && navigate
            && let Some(dir) = folder_to_open(&path, is_folder)
            && self.open_folder_in_fence(from, &dir)
        {
            if !self.state.is_portal_item(item) {
                self.state.set_opened_by(from, item);
            }
            self.note_opened(item);
            return;
        }
        // GitHub #244: the Store edition installed on another drive does not see that drive's
        // `\Users\<name>\AppData`, so a shortcut to a program there would only bring up Windows'
        // "the item has been changed or moved" box. A process outside the package opens it.
        if let Some(target) = hidden_from_package(&path) {
            let outcome = shell::shell_execute_outside(&path);
            tracing::info!(
                place = shell::path_place(&target),
                started = outcome.is_ok(),
                error = outcome.as_ref().err().map(|e| e.to_string()),
                "launch: the shortcut's program is hidden from the Store edition here; opened through rundll32"
            );
            if outcome.is_ok() {
                self.note_opened(item);
                return;
            }
        }
        let again = (!downloaded).then_some(inside);
        self.start_launch(Some((item, from)), path, is_folder, again);
    }

    /// Opens `path` with the shell on a thread of its own; `drain_launches` takes the outcome
    /// (`item`: the fence item it is and the fence it was opened from). The shell's call comes
    /// back only once the program has started, and for a cloud file that is only online (a
    /// program or a shortcut in a OneDrive folder) Windows downloads the file first: minutes
    /// for a big one. On the UI thread no fence did anything until then (feedback #226: 375 s
    /// in the reporter's log; 13 s in a test with a download of 15 s).
    /// `again`: a shortcut that is only online is handed back once it is downloaded, for
    /// `launch_decided` to decide with what it points to (`inside` as `launch` got it); None
    /// opens it here.
    pub(super) fn start_launch(
        &mut self,
        item: Option<(ItemId, FenceId)>,
        path: PathBuf,
        is_folder: bool,
        again: Option<bool>,
    ) {
        let done = self.launches_done.clone();
        let control = self.control.hwnd().0 as isize;
        // Enter on a Peek search result: the Peek has begun to end a moment ago and its search
        // box, still in front while it fades, goes with it; a hidden owner that belongs to it
        // would go along, before or after the Peek's last frame. It stands alone and takes
        // the foreground now, so that the UAC prompt of a program that asks for administrator
        // rights, which comes later, has an owner in front (GitHub #284: the prompt waited in
        // the taskbar when it came after the box had gone: 5 of 5 with the prompt's program
        // held for 0.6 s, about 1 in 10 without). Nothing gets the foreground back afterwards;
        // the Peek fades as it did. With the Peek's window in front and the Peek not ending,
        // the owner is remembered for its end (`peek_open_stands_alone`).
        let front = desktop::class_name(desktop::foreground_window());
        let of_peek = self.peek.is_some()
            && (front == crate::peek::PEEK_CLASS || front == crate::peek_search::SEARCH_CLASS);
        // Where the open is asked from: the Peek's window in front, else the icon's fence.
        let from = if of_peek {
            Some(desktop::foreground_window())
        } else {
            let fence = item.as_ref().map(|(_, fence)| *fence);
            fence.and_then(|f| self.window_for(f)).map(|w| w.hwnd())
        };
        let owner = open_owner(self.control.hwnd(), from);
        if of_peek && owner.of_front() {
            let ending = self.peek.as_ref().is_some_and(|p| p.is_closing());
            let took = ending && window::open_owner_stands_alone(owner.hwnd());
            if !ending {
                self.peek_open = Some(owner.hwnd());
            }
            tracing::info!(%front, ending, took, "open: made with the Peek's window in front; its hidden owner stands alone and takes the foreground, now when the Peek is ending (took: false, the UAC prompt may wait in the taskbar), else when it ends");
        }
        let under_way = OpenUnderWay::new();
        let spawned = std::thread::Builder::new()
            .name("pecofence-launch".into())
            .spawn(move || {
                let _under_way = under_way;
                // The shell's verbs and the programs' own handlers want an STA.
                let _sta = pecofence_platform::com::OleGuard::init();
                let _loads = pecofence_platform::shell_menu::LoadWatch::new("Launch");
                let started = Instant::now();
                // A shortcut that is only online: the shell does not read such a file and says
                // that no program opens it. Read here, Windows downloads it first.
                let online_only = shell::is_online_only(&path);
                let mut decide_again = None;
                if online_only && shell::is_link(&path) {
                    let read = std::fs::read(&path).map(|b| b.len());
                    // Readable now: where it points decides how it opens (`launch_decided`).
                    decide_again = again.filter(|_| read.is_ok());
                    tracing::info!(
                        ok = read.is_ok(),
                        bytes = read.unwrap_or(0),
                        ms = crate::share_log::millis(started.elapsed()),
                        decided_again = decide_again.is_some(),
                        "launch: an online-only shortcut was downloaded before it is opened"
                    );
                }
                let error = if decide_again.is_some() {
                    None
                } else {
                    // What goes to Windows, for the log: when its "Open with" window comes
                    // instead of a program (the foreground line that follows names the class
                    // "Open With"), the kind of file and the user's pick for it say why.
                    let ext = shell::log_ext(&path);
                    let target = (ext == "lnk")
                        .then(|| shell::shortcut_target_expanded(&path))
                        .flatten();
                    let target_ext = target.as_deref().map(shell::log_ext);
                    let users_choice = (!is_folder)
                        .then(|| shell::kind_has_user_choice(target.as_deref().unwrap_or(&path)))
                        .flatten();
                    // Feedback #161: the program registered for the kind is gone (uninstalled,
                    // or updated into another folder). ShellExecute would end in Windows' box
                    // 「找不到应用程序」 and nothing more; File Explorer's double-click brings
                    // Windows' "Open with" window, where another program is picked. So does a
                    // fence. A shortcut is Windows' to resolve ("Problem with Shortcut").
                    let program_gone = !is_folder && ext != "lnk" && shell::kind_program_gone(&path);
                    // The program Windows has for the kind: a document that "does not open"
                    // went to a program that cannot read its kind (feedback #338: Word got
                    // Google Docs pointer files), which the kind alone does not show.
                    let opens_with = match is_folder {
                        true => "folder".to_string(),
                        false => shell::log_program(target.as_deref().unwrap_or(&path)),
                    };
                    tracing::info!(
                        file_ext = ext.as_str(),
                        target_ext = target_ext.as_deref(),
                        opens_with = opens_with.as_str(),
                        place = shell::path_place(&path),
                        folder = is_folder,
                        fence_icon = item.is_some(),
                        users_choice,
                        program_gone,
                        "open: the item goes to Windows with its default verb; Windows picks the program (opens_with: the file name of the program it has for the kind, none where it has none or asks) and shows its own Open with window when no program or several can open the kind and the user picked none (users_choice), and once after a new program announced itself for the kind; a kind whose registered program file is gone (program_gone) is handed to that window, as File Explorer's double-click does"
                    );
                    let verb = program_gone.then_some("openas");
                    let error = shell::shell_execute(&path, verb, Some(owner.hwnd()))
                        .err()
                        .map(|e| e.to_string());
                    if error.is_some() {
                        // 0x800704C7 says only that Windows showed a box of its own and it
                        // was closed. Which box it can have been is in what Windows makes of
                        // the file (feedback #363, #161).
                        let f = shell::open_facts(&path, target.as_deref().unwrap_or(&path));
                        tracing::info!(
                            file_ext = ext.as_str(),
                            place = shell::path_place(&path),
                            zone = f.zone,
                            launch = f.launch,
                            marked = f.marked,
                            low_label = f.low_label,
                            command = f.command,
                            program_gone = f.program_gone,
                            app = f.app,
                            handler_object = f.handler_object,
                            "open: it did not end in a program; what Windows makes of the file. zone: its security zone (0 this computer, 3 internet, 4 restricted sites; a file here is in zone 3 when it is marked as downloaded (marked) or its integrity label is low (low_label)). launch: Windows' setting for starting programs from that zone (0 allow, 1 ask: its security warning, 3 disable: its box that the Internet security settings prevented the file from being opened, for programs and shortcuts, in File Explorer too). The kind's program: command (its verb has a command line), program_gone (the program file of that line is not there, as this process sees it), app (a Store app opens the kind), handler_object (a handler object does)"
                        );
                    }
                    error
                };
                // A program that did not open: what it asks Windows for at its start says which
                // of Windows' rules it met (feedback #384 could not be read from its log).
                if error.is_some()
                    && let Some((_, asks)) = shell::program_asks(&path)
                {
                    tracing::info!(
                        admin = asks.admin,
                        ui_access = asks.ui_access,
                        store_edition = pecofence_platform::process::is_packaged(),
                        "open: a program did not open; what its manifest asks Windows for at its start (admin: administrator rights; ui_access: uiAccess; Windows refuses the two together to a package's process, which the Store edition is)"
                    );
                }
                let ms = crate::share_log::millis(started.elapsed());
                if ms >= 1000.0 && decide_again.is_none() {
                    let ext = shell::log_ext(&path);
                    tracing::info!(
                        ms,
                        ok = error.is_none(),
                        online_only,
                        file_ext = ext.as_str(),
                        place = shell::path_place(&path),
                        "launch: the shell took long to open the item (online_only: Windows downloaded the file first; a target on a computer that does not answer and a box of Windows left open take as long)"
                    );
                }
                if let Ok(mut d) = done.lock() {
                    d.push(Launched {
                        item,
                        path,
                        is_folder,
                        error,
                        decide_again,
                        admin_failed: false,
                    });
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
                // Until `drain_launches` takes the outcome the pointer over the fences says
                // that the double-click was taken (`Behavior::opening_in_background`).
                let under_way = self.ctx.behavior.opening.get() + 1;
                self.ctx.behavior.opening.set(under_way);
                self.ctx.behavior.opening_since.set(Some(Instant::now()));
                // Said anew for this open when the first look finds the plain arrow.
                self.ctx.behavior.opening_plain.set(false);
                tracing::debug!(
                    under_way,
                    "launch: started on a thread of its own; the pointer over the fences shows 'working in background' until it ends"
                );
                window::refresh_cursor();
            }
            Err(e) => tracing::warn!(error = %e, "launch thread failed to start"),
        }
    }

    /// The launches that ended (called from the command pump): an item that opened counts as
    /// opened, a failure goes to the log.
    pub(super) fn drain_launches(&mut self) {
        let done: Vec<Launched> = self
            .launches_done
            .lock()
            .map(|mut d| d.drain(..).collect())
            .unwrap_or_default();
        for l in done {
            let Launched {
                item,
                path,
                is_folder,
                error,
                decide_again,
                admin_failed,
            } = l;
            if admin_failed {
                self.toast(pecofence_core::i18n::text("无法以管理员身份运行。").to_string());
                continue;
            }
            let under_way = self.ctx.behavior.opening.get().saturating_sub(1);
            self.ctx.behavior.opening.set(under_way);
            tracing::debug!(
                under_way,
                ok = error.is_none(),
                "launch: ended; the pointer over the fences is the plain arrow again when none is under way"
            );
            window::refresh_cursor();
            match (error, item, decide_again) {
                // A downloaded shortcut: opened as `launch` opens one it can read.
                (_, Some((item, from)), Some(inside)) => {
                    self.launch_decided(item, from, inside, true)
                }
                (Some(error), _, _) => {
                    tracing::warn!(path = %path.display(), place = shell::path_place(&path), %error, "launch failed")
                }
                (None, Some((item, from)), None) => {
                    self.note_opened(item);
                    self.folder_opened(item, from, &path, is_folder);
                    // After the folder tip, which shows at the same moment when it is due.
                    self.offer_rating_after_open();
                }
                (None, None, _) => {}
            }
        }
    }

    /// 功能提示: a folder (or a shortcut to one) opened in Explorer may earn the folder tip.
    /// The cheap checks come first: a shortcut's target is read only when the tip could show.
    fn folder_opened(&mut self, item: ItemId, from: FenceId, path: &Path, is_folder: bool) {
        let often = self
            .state
            .item(item)
            .is_some_and(|it| it.open_count >= super::welcome::FOLDER_TIP_OPENS);
        if !often || !self.notices || !self.state.config.settings.feature_tips {
            return;
        }
        if let Some(dir) = folder_to_open(path, is_folder) {
            self.offer_folder_tip(item, from, &dir);
        }
    }

    /// Counts an open of `item`; a fence sorted by open count reorders, at once when the
    /// pointer is elsewhere and otherwise when the pointer has left it. With the pointer on
    /// the fence (the icon was just double-clicked) the new order slid another icon under the
    /// pointer within 0.4 s, and a second double-click on the same spot opened that one
    /// (stress round 2026-11-27: three double-clicks on one spot opened three programs).
    fn note_opened(&mut self, item: ItemId) {
        self.state.note_opened(item);
        // Saved with the next save: another change's, the one-minute housekeeping's, or the
        // one at the exit. A save 0.8 s after every opened file wrote the whole configuration
        // once per file (200 files opened: 196 writes, 7.9 MB).
        let sorted: Vec<FenceId> = self
            .state
            .fences()
            .iter()
            .filter(|f| f.view.sort == SortMode::OpenCount && f.contains_item(item))
            .map(|f| f.id)
            .collect();
        for f in sorted {
            let pointer_on_it = self
                .window_for(f)
                .is_some_and(|w| w.pointer_inside() && w.active_fence() == f);
            tracing::debug!(
                fence = %f,
                pointer_on_it,
                waiting = self.resort_waiting.len(),
                "opened from a fence sorted by open count: the new order comes now, or when the pointer has left the fence"
            );
            if !pointer_on_it {
                self.refresh_fence(f);
            } else if !self.resort_waiting.contains(&f) {
                self.resort_waiting.push(f);
            }
        }
    }

    /// The pointer left the window of `fence`: the fences in it that waited with their new
    /// order by open count (`note_opened`) take it now.
    pub(super) fn resort_after_pointer_left(&mut self, fence: FenceId) {
        if self.resort_waiting.is_empty() {
            return;
        }
        let host = self.state.host_of(fence);
        let (now, later): (Vec<FenceId>, Vec<FenceId>) = std::mem::take(&mut self.resort_waiting)
            .into_iter()
            .partition(|f| self.state.host_of(*f) == host);
        self.resort_waiting = later;
        for f in now {
            tracing::debug!(fence = %f, "the pointer left the fence: its icons take the order by open count");
            self.refresh_fence(f);
        }
    }

    /// Moves items into `to`. Virtual fences only change membership (files stay put), also while
    /// they show a folder opened in them; a portal as source or target means a real file move
    /// (portal = folder view).
    /// The user moved `items` into `to`: one step of Ctrl+Z in the fences, unless files move
    /// into a folder (Windows undoes those).
    pub(super) fn move_items(&mut self, items: &[ItemId], to: FenceId) {
        self.move_items_at(items, to, None);
    }

    /// [`Self::move_items`] for icons dropped between the icons of a 手动 fence: they go before
    /// display index `at` of `to` (counted before they arrived) instead of after the others.
    pub(super) fn move_items_at(&mut self, items: &[ItemId], to: FenceId, at: Option<usize>) {
        let places = if self.state.move_target_folder(to).is_none() {
            self.state.item_places(items)
        } else {
            Vec::new()
        };
        self.read_places_for_moved(items, to);
        if self.move_items_placed(items, to, at) > 0 {
            self.note_items_for_undo(to, places);
        }
    }

    /// The user dragged `items` to display index `index` of their own fence (手动 order):
    /// one step of Ctrl+Z, which puts the order back.
    pub(super) fn reorder_items(&mut self, fence: FenceId, items: &[ItemId], index: usize) {
        let query = self.fence_filter(fence);
        let folder_order = self.state.portal_order(fence);
        let places = if folder_order.is_none() {
            self.state.manual_places(fence)
        } else {
            Vec::new()
        };
        if self
            .state
            .reorder_visible_items(fence, items, index, |item| {
                query
                    .as_deref()
                    .is_none_or(|q| filter::filter_keeps(item, q))
            })
        {
            if let Some((folder, order)) = folder_order {
                self.note_folder_order_for_undo(fence, folder, order);
            } else {
                self.note_order_for_undo(fence, places, Vec::new());
            }
            self.refresh_fence(fence);
            self.schedule_save();
        }
    }

    /// Icons dropped on the bare desktop, or on the icons of a freely placed 「桌面」: back to
    /// the inbox, as 「移出栅栏」 in the item menu does. The rules sent a shortcut straight
    /// back to 「程序」, so it could not be taken out of its fence by dragging (feedback #49).
    /// 自由摆放: they stay where they were dropped.
    pub(super) fn move_items_to_inbox(
        &mut self,
        items: &[ItemId],
        at: Option<crate::commands::DesktopDrop>,
    ) {
        // 「桌面」, or the loose area of the monitor they were let go on (feedback #283).
        let cursor = at.as_ref().map(|at| at.cursor);
        let desk = match cursor {
            Some(pt) => self.loose_area_at(pt),
            None => self.state.inbox_id(),
        };
        // Only as many as the desktop has free cells for: the others stay in their fences.
        let (items, at) = self.keep_room_on_desktop(items, at, desk);
        let items = &items[..];
        if items.is_empty() {
            return;
        }
        // Windows shows its own desktop icons (「Windows 桌面图标」 显示): each file's icon is
        // on that desktop already, wherever Windows has it. Explorer puts them where they
        // were let go, as a drag on the Windows desktop would.
        if let Some(at) = at.as_ref().filter(|at| at.bare)
            && !pecofence_platform::shell_icons::desktop_icons_hidden()
        {
            self.place_windows_icons(items, at);
        }
        // Files of a folder fence let go on the bare desktop: they are moved to the desktop
        // and become new icons of 「桌面」 a moment later. They land where they were let go,
        // as the new icons of a right-click on the desktop do (`desktop_menu_at`).
        if let Some(at) = at.as_ref().filter(|at| at.bare)
            && items.iter().any(|id| self.state.is_portal_item(*id))
        {
            tracing::info!(
                cursor = ?at.cursor,
                items = items.len(),
                "files of a folder fence let go on the desktop: their icons will land at that point"
            );
            self.desktop_menu_at = Some((
                Instant::now() + super::fences::MENU_PLACE_FOR,
                POINT {
                    x: at.cursor.0,
                    y: at.cursor.1,
                },
            ));
        }
        let placed = desk
            .zip(at)
            .is_some_and(|(inbox, at)| self.drop_on_free_desktop(inbox, items, &at));
        if !placed && let Some(inbox) = desk {
            // A loose area without a window (new, or empty until now) cannot say which cells
            // they were let go on: they land at that point as the new icons of a right-click.
            if let Some((x, y)) = cursor
                && !self.fences.contains_key(&inbox)
                && self.state.inbox_id() != Some(inbox)
            {
                let until = Instant::now() + super::fences::MENU_PLACE_FOR;
                self.desktop_menu_at = Some((until, POINT { x, y }));
            }
            // 像桌面一样排列: icons of 「桌面」 itself dropped on the empty desktop beside
            // them go to the end of the columns (sorted 手动), as on a desktop that
            // arranges its icons.
            let arranged = self
                .fences
                .get(&inbox)
                .is_some_and(|w| w.is_desktop_arranged());
            let own = self
                .state
                .fence(inbox)
                .filter(|f| items.iter().all(|i| f.contains_item(*i)));
            if let Some(end) = own.filter(|_| arranged).map(|f| f.items.len()) {
                self.reorder_items(inbox, items, end);
            } else {
                tracing::debug!(items = items.len(), "dropped on the desktop: inbox");
                self.move_items(items, inbox);
            }
        }
        if let Some(inbox) = desk {
            self.show_dropped(items, inbox);
        }
    }

    /// 「桌面」 arranged like the desktop has only so many whole cells that no other fence
    /// covers. Icons dragged there beyond that number went past the screen's right edge, as
    /// on a full Windows desktop, where nobody saw them again. They stay in their fences now,
    /// where the user sees them, and glide back to their cells from where they were let go.
    /// Returns the icons that go to the desktop, and the drop with their places only.
    fn keep_room_on_desktop(
        &mut self,
        items: &[ItemId],
        at: Option<crate::commands::DesktopDrop>,
        inbox: Option<FenceId>,
    ) -> (Vec<ItemId>, Option<crate::commands::DesktopDrop>) {
        let room = inbox
            .and_then(|id| self.fences.get(&id))
            .and_then(|w| w.desktop_room());
        let (Some(inbox), Some(room)) = (inbox, room) else {
            return (items.to_vec(), at);
        };
        let own = |id: &ItemId| {
            self.state
                .fence(inbox)
                .is_some_and(|f| f.contains_item(*id))
        };
        let mut left = room;
        let (mut go, mut stay) = (Vec::new(), Vec::new());
        for id in items {
            if own(id) {
                go.push(*id);
            } else if left > 0 {
                left -= 1;
                go.push(*id);
            } else {
                stay.push(*id);
            }
        }
        if stay.is_empty() {
            return (go, at);
        }
        tracing::info!(
            dropped = items.len(),
            free_cells = room,
            stay = stay.len(),
            "icons let go on a desktop without enough free cells: the ones without a cell stay in their fences"
        );
        let Some(at) = at else {
            return (go, None);
        };
        // Back into their cells from where they were let go.
        let mut back: Vec<(FenceId, Vec<(ItemId, (i32, i32))>)> = Vec::new();
        for (fence, r) in self.state.item_places(&stay) {
            let Some(centre) = at.centres.iter().find(|(id, _)| *id == r.item_id) else {
                continue;
            };
            let host = self.state.host_of(fence);
            match back.iter_mut().find(|(f, _)| *f == host) {
                Some((_, list)) => list.push(*centre),
                None => back.push((host, vec![*centre])),
            }
        }
        for (host, centres) in back {
            if let Some(w) = self.fences.get(&host) {
                w.land_moved_icons(&crate::commands::DesktopDrop {
                    cursor: at.cursor,
                    centres,
                    picture_dy: 0,
                    bare: false,
                });
            }
        }
        let centres = at
            .centres
            .iter()
            .filter(|(id, _)| go.contains(id))
            .copied()
            .collect();
        (go, Some(crate::commands::DesktopDrop { centres, ..at }))
    }

    /// Asks Explorer to put the Windows desktop icons of `items` where they were let go
    /// (`at.centres`), on a worker thread: Explorer answers the calls itself. Items without a
    /// file on the desktop (a folder fence's, which arrive later) are left out.
    fn place_windows_icons(&self, items: &[ItemId], at: &crate::commands::DesktopDrop) {
        let wanted: Vec<(String, (i32, i32))> = items
            .iter()
            .filter(|id| !self.state.is_portal_item(**id))
            .filter_map(|id| {
                let path = self.state.item(*id)?.path()?.to_string();
                let (x, y) = at.centres.iter().find(|(i, _)| i == id)?.1;
                Some((path, (x, y + at.picture_dy)))
            })
            .collect();
        if wanted.is_empty() {
            return;
        }
        let spawned = std::thread::Builder::new()
            .name("pecofence-desktop-place".into())
            .spawn(move || {
                let _com = pecofence_platform::com::MtaGuard::init();
                match pecofence_platform::shell_icons::place_desktop_icons(&wanted) {
                    Ok(placed) => tracing::info!(
                        icons = wanted.len(),
                        placed,
                        first = ?wanted.first().map(|w| w.1),
                        "icons let go on the Windows desktop: Explorer put its icons there"
                    ),
                    Err((step, error)) => tracing::info!(
                        icons = wanted.len(),
                        step,
                        %error,
                        "icons let go on the Windows desktop: Explorer did not place its icons"
                    ),
                }
            });
        if let Err(error) = spawned {
            tracing::warn!(%error, "no thread to place the Windows desktop icons");
        }
    }

    /// The fence an icon let go on the bare desktop at `pt` (screen px) was meant for: the
    /// nearest fence window whose edge is no further away than the gap fences keep between
    /// them (the strip between two snapped fences, a slip of a few pixels past an edge). The
    /// tab it shows takes the icons. None when no fence is that near, or the nearest one
    /// shows a folder (its files would move), a tool or a search.
    pub(super) fn fence_beside(&self, pt: (i32, i32)) -> Option<FenceId> {
        let Some((far, gap, to, takes)) = self.fence_near(pt) else {
            tracing::debug!(
                ?pt,
                "icons let go on the bare desktop: no fence beside the point"
            );
            return None;
        };
        tracing::info!(
            ?pt,
            fence = %to,
            far_px = far,
            gap_px = gap,
            takes,
            "icons let go on the desktop beside a fence: they go into it (unless it shows a folder, a tool or a search)"
        );
        takes.then_some(to)
    }

    /// [`Self::fence_beside`] without a word in the log, for a drag still held there: how far
    /// the nearest fence is (px), the gap that counts, the tab it shows, and whether that tab
    /// takes icons.
    pub(super) fn fence_near(&self, pt: (i32, i32)) -> Option<(i32, i32, FenceId, bool)> {
        let near = self
            .fences
            .iter()
            .filter(|(_, w)| {
                pecofence_platform::desktop::is_visible(w.hwnd())
                    && !crate::anchor::is_desktop_fence(w.hwnd())
            })
            .map(|(id, w)| {
                let r = w.rect();
                let dx = (r.left - pt.0).max(pt.0 - (r.right - 1)).max(0);
                let dy = (r.top - pt.1).max(pt.1 - (r.bottom - 1)).max(0);
                (dx.max(dy), self.gap_px(w.hwnd()).max(4), *id)
            })
            .filter(|(far, gap, _)| far <= gap)
            .min_by_key(|(far, _, _)| *far);
        let (far, gap, host) = near?;
        let to = self.state.active_tab_of(host);
        let takes = self.state.move_target_folder(to).is_none()
            && self.state.fence(to).is_some_and(|f| f.holds_items());
        Some((far, gap, to, takes))
    }

    /// The one selected icon of the fence that has the keyboard, and the fence it is in.
    pub(super) fn icon_with_keyboard(&self) -> Option<(ItemId, FenceId)> {
        let front = desktop::foreground_window();
        let window = self.fences.values().find(|w| w.hwnd() == front)?;
        let &[item] = window.selected_items().as_slice() else {
            return None;
        };
        Some((item, self.fence_of_item(item)?))
    }

    /// Icons the user dragged into `to` from another fence, or onto the desktop: they are
    /// selected there with the first one scrolled into view, and that fence takes the
    /// keyboard, as File Explorer selects the files dropped into a folder window and brings
    /// it to the front. The user sees where they landed (a sorted fence puts them by name, a
    /// long one after its last icon), and F2, Delete or Enter go on with them. During a Peek
    /// the keys stay with the dimmer.
    pub(super) fn show_dropped(&mut self, items: &[ItemId], to: FenceId) -> Vec<ItemId> {
        self.show_past_filter(to, items, "dropped into the fence");
        let host = self.state.host_of(to);
        let selected = self
            .fences
            .get(&host)
            .map(|w| w.select_items(items))
            .unwrap_or_default();
        tracing::debug!(
            fence = %to,
            dropped = items.len(),
            selected = selected.len(),
            peek = self.peek.is_some(),
            "icons dropped into a fence: selected there, the fence takes the keyboard"
        );
        if !selected.is_empty() {
            self.keys_to_dropped(to);
        }
        selected
    }

    /// Files dragged out of a folder fence into `to`, or out of any fence into a folder
    /// fence, are carried there by a file operation and show later, as new icons
    /// (`show_dropped` finds none of the dragged ones there). They are selected when they
    /// show, as files dropped by another program are (`dropped_files_expected`), and `to`
    /// takes the keys now. `selected`: the dragged icons that are there already.
    pub(super) fn dropped_files_coming(
        &mut self,
        to: FenceId,
        coming: Vec<PathBuf>,
        selected: Vec<ItemId>,
    ) {
        if coming.is_empty() {
            return;
        }
        if selected.is_empty() {
            // What was selected there before is not what the keys are meant for.
            if let Some(w) = self.window_for(to) {
                w.end_item_selection();
            }
        }
        tracing::info!(
            fence = %to,
            files = coming.len(),
            there_already = selected.len(),
            "icons dropped into a fence travel as files: selected when they show, the fence takes the keyboard"
        );
        let mut record = self.paste_started(to, coming);
        record.chosen = selected;
        self.pasted = Some(record);
        self.keys_to_dropped(to);
    }

    /// Where the files of `items` will be once a drop into `to` has carried them there: in the
    /// folder a folder fence shows, or on the desktop for the files of a folder fence dropped
    /// into another fence. Without the names that are taken there already (the file that is
    /// there may stay, when the user answers "skip"), and without the icons that only change
    /// their fence.
    pub(super) fn dropped_files_paths(&self, items: &[ItemId], to: FenceId) -> Vec<PathBuf> {
        let folder = self.state.move_target_folder(to);
        let into = match &folder {
            Some(folder) => Some(folder.clone()),
            None if self.state.fence(to).is_some_and(|f| f.holds_items()) => shell::user_desktop(),
            None => None,
        };
        let Some(into) = into else {
            return Vec::new();
        };
        items
            .iter()
            .filter(|id| folder.is_some() || self.state.is_portal_item(**id))
            .filter_map(|id| self.state.item(*id))
            .filter(|it| !it.is_namespace())
            .filter_map(|it| it.path().map(PathBuf::from))
            .filter(|p| p.parent() != Some(into.as_path()))
            .filter_map(|p| p.file_name().map(|n| into.join(n)))
            .filter(|p| !p.exists())
            .collect()
    }

    /// The fence icons were just dropped into takes the keys: F2, Delete or Enter go on with
    /// what was dropped. During a Peek the dimmer keeps the keyboard and hands the keys to the
    /// fence clicked last, which is the one the icons were dragged out of: from now on to
    /// this one. Also for what another program dropped (`dropped_files_expected`).
    pub(super) fn keys_to_dropped(&mut self, to: FenceId) {
        let host = self.state.host_of(to);
        if self.peek.is_some() {
            if let Some(w) = self.fences.get(&host) {
                crate::peek::set_key_fence(w.hwnd());
            }
            return;
        }
        // 「桌面」 arranged like the desktop has no title row for `give_keyboard` to see it at:
        // the icons were let go on it, so it is in sight.
        let on_desktop = self
            .fences
            .get(&host)
            .is_some_and(|w| w.is_desktop_arranged());
        if on_desktop && crate::rename::active_target().is_none() && !crate::note_edit::is_open() {
            let got = self.fences.get(&host).is_some_and(|w| w.take_keyboard());
            tracing::debug!(fence = %to, got, "icons dropped on the desktop: 「桌面」 takes the keyboard");
        } else {
            self.give_keyboard(host, "icons dropped into it");
        }
    }

    /// [`Self::move_items`] without the undo step; returns how many fence entries moved.
    pub(super) fn move_items_unrecorded(&mut self, items: &[ItemId], to: FenceId) -> usize {
        self.read_places_for_moved(items, to);
        self.move_items_placed(items, to, None)
    }

    /// Icons moved to 「桌面」 with no place pointed at (移出栅栏, 移动到, the command line; a
    /// drop has given its icons cells by now) take their places on Windows' desktop.
    fn read_places_for_moved(&mut self, items: &[ItemId], to: FenceId) {
        if self.state.inbox_id() != Some(to) || self.desktop_menu_at.is_some() {
            return;
        }
        let mut back = items.to_vec();
        back.retain(|id| !self.state.is_portal_item(*id));
        self.windows_places_for_returning(back);
    }

    /// [`Self::move_items_at`] without the undo step; returns how many fence entries moved.
    pub(super) fn move_items_placed(
        &mut self,
        items: &[ItemId],
        to: FenceId,
        at: Option<usize>,
    ) -> usize {
        // A smart or tool fence takes nothing: refused before a folder fence's file is moved
        // out to the desktop on its way there.
        if self.state.move_target_folder(to).is_none()
            && let Some(f) = self.state.fence(to).filter(|f| !f.holds_items())
        {
            let kind = if f.smart.is_some() { "smart" } else { "tool" };
            tracing::info!(fence = %to, kind, items = items.len(), "move refused: the fence holds no items");
            return 0;
        }
        if self.state.move_target_folder(to).is_some() {
            // Namespace items cannot be moved into a folder; they stay where they are.
            let paths: Vec<PathBuf> = items
                .iter()
                .filter_map(|id| self.state.item(*id))
                .filter(|it| !it.is_namespace())
                .filter_map(|it| it.path().map(PathBuf::from))
                .collect();
            self.move_files_into_portal(paths, to);
            return 0;
        }
        let (portal_items, desktop_items): (Vec<ItemId>, Vec<ItemId>) = items
            .iter()
            .copied()
            .partition(|id| self.state.is_portal_item(*id));
        if !portal_items.is_empty() {
            self.move_portal_items_to_desktop(&portal_items, to, at);
        }
        if desktop_items.is_empty() {
            return 0;
        }
        let affected: Vec<FenceId> = self
            .state
            .fences()
            .iter()
            .filter(|f| f.id == to || f.items.iter().any(|r| desktop_items.contains(&r.item_id)))
            .map(|f| f.id)
            .collect();
        let moved = self.state.move_items(&desktop_items, to);
        if moved > 0 {
            if let Some(index) = at {
                // Before the windows are refreshed, so the icons glide straight to that place.
                let placed = self.state.reorder_items(to, &desktop_items, index);
                tracing::debug!(
                    fence = %to,
                    index,
                    moved,
                    placed,
                    "icons dropped between the icons of a fence: placed there (false: not a 手动 fence)"
                );
            }
            for id in affected {
                self.refresh_fence(id);
            }
            self.schedule_save();
        }
        moved
    }
}

/// The icons a paste selects now: the pasted ones it selected before (`chosen`) plus those
/// that have `arrived` since. None when nothing new has arrived, and while a name box is open
/// in the fence (F2 on a file that arrived earlier): selecting scrolls, and a scroll closes
/// the box with whatever is typed so far, so the paste waits for the next change of the files.
pub(super) fn pasted_to_select(
    chosen: &[ItemId],
    arrived: &[ItemId],
    renaming: bool,
) -> Option<Vec<ItemId>> {
    if renaming || arrived.iter().all(|id| chosen.contains(id)) {
        return None;
    }
    let mut want = chosen.to_vec();
    want.extend(arrived.iter().copied().filter(|id| !chosen.contains(id)));
    Some(want)
}

/// The entries directly in `dir` (before and after a paste that copies within it).
fn dir_entries(dir: &Path) -> HashSet<PathBuf> {
    std::fs::read_dir(dir)
        .map(|rd| rd.flatten().map(|e| e.path()).collect())
        .unwrap_or_default()
}

/// The copies a paste of `sources` has made in their own folder so far: the entries of `now`
/// that `known` does not hold and whose name is a source's name with a space and more added
/// to its stem ("报告 - 副本.txt", "报告 - Copy (2).txt" for 报告.txt) or, as for a folder, to
/// the whole name ("v1.2 - Copy"), so a file another program puts into the folder meanwhile
/// is not taken for one. Sorted by path.
pub(super) fn pasted_duplicates(
    known: &HashSet<PathBuf>,
    now: &HashSet<PathBuf>,
    sources: &[PathBuf],
) -> Vec<PathBuf> {
    let lower = |s: Option<&std::ffi::OsStr>| s.map(|s| s.to_string_lossy().to_lowercase());
    // Per source: its name and its stem, each with the space a copy's name goes on with, and
    // its extension.
    let names: Vec<(String, String, Option<String>)> = sources
        .iter()
        .filter_map(|p| {
            Some((
                lower(p.file_name())? + " ",
                lower(p.file_stem())? + " ",
                lower(p.extension()),
            ))
        })
        .collect();
    let mut copies: Vec<PathBuf> = now
        .difference(known)
        .filter(|p| {
            let (Some(name), Some(stem)) = (lower(p.file_name()), lower(p.file_stem())) else {
                return false;
            };
            let ext = lower(p.extension());
            names.iter().any(|(full, s, e)| {
                name.starts_with(full.as_str()) || (*e == ext && stem.starts_with(s.as_str()))
            })
        })
        .cloned()
        .collect();
    copies.sort();
    copies
}

/// For the Store edition: the program of the `.lnk` at `path` when it lies where the package
/// sees its own data instead of the real folders and this process therefore cannot see it
/// (`shell::under_package_view_of_appdata`, GitHub #244). Cheap for other files: the shortcut
/// is read only in the Store edition, the disk only for such a target.
fn hidden_from_package(path: &Path) -> Option<PathBuf> {
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
        || !pecofence_platform::process::is_packaged()
    {
        return None;
    }
    shell::shortcut_target_expanded(path)
        .filter(|t| shell::under_package_view_of_appdata(t) && !t.exists())
}

/// The folder that double-clicking the item at `path` opens: the item itself, or the folder a
/// `.lnk` shortcut points to.
fn folder_to_open(path: &Path, is_folder: bool) -> Option<PathBuf> {
    if is_folder {
        return Some(path.to_path_buf());
    }
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
    {
        return None;
    }
    shell::shortcut_target_expanded(path).filter(|target| target.is_dir())
}
