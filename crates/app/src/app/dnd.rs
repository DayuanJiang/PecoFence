//! Drop handling that moves real files: transfers into portals / folder items, .lnk and .url creation.

use super::*;

/// File name (without `.url`) for a dropped link: the browser's suggested title, else the URL's
/// host and last path segment, else a generic name. Illegal characters become `-`.
pub fn url_shortcut_base_name(name: Option<&str>, url: &str) -> String {
    let sanitize = |s: &str| -> String {
        let s: String = s
            .chars()
            .map(|c| match c {
                '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
                c if c.is_control() => ' ',
                c => c,
            })
            .collect();
        s.trim().trim_end_matches('.').chars().take(120).collect()
    };
    if let Some(n) = name {
        let n = n.trim();
        let n = n
            .strip_suffix(".url")
            .or_else(|| n.strip_suffix(".URL"))
            .unwrap_or(n);
        let n = sanitize(n);
        if !n.is_empty() {
            return n;
        }
    }
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    let mut parts = rest.split('/').filter(|p| !p.is_empty());
    let host = parts.next().unwrap_or("");
    let last = parts.next_back();
    let n = match (host.is_empty(), last) {
        (false, Some(seg)) => sanitize(&format!("{host} - {seg}")),
        (false, None) => sanitize(host),
        _ => String::new(),
    };
    if n.is_empty() {
        pecofence_core::i18n::text("新建 Internet 快捷方式").to_string()
    } else {
        n
    }
}

/// `EVENT_SYSTEM_CAPTURESTART`: a window took the mouse.
const SYSTEM_CAPTURESTART: u32 = 0x0008;
/// `EVENT_SYSTEM_CAPTUREEND`: a window let go of the mouse.
const SYSTEM_CAPTUREEND: u32 = 0x0009;
/// The class of the hidden window `DoDragDrop` captures the mouse with for the length of a
/// drag (OLE's clipboard window of the dragging thread): File Explorer, browsers and every
/// program that drags through OLE end their drags with a release by it.
const DRAG_CAPTURE_CLASS: &str = "CLIPBRDWNDCLASS";
use pecofence_platform::winevent::{SYSTEM_MENUPOPUPEND, SYSTEM_MENUPOPUPSTART, SYSTEM_MENUSTART};
/// How long a mouse release over the bare desktop stands for a drop there
/// (`watch_desktop_drops`): the dropped files show on the desktop well within it.
pub(super) const DROP_PLACE_FOR: Duration = Duration::from_secs(3);
/// The longest a drop on the bare desktop goes on taking the files that keep arriving (each
/// one within `DROP_PLACE_FOR` of the one before): a stream of new desktop files that never
/// pauses is not one drop for ever.
pub(super) const DROP_CLAIM_MAX: Duration = Duration::from_secs(120);
/// A menu that opens this close to such a release is the one a right-button drag ends in.
const DROP_MENU_WITHIN: Duration = Duration::from_secs(1);
/// No menu stays open this long: a count of open menus older than this is a lost one.
const DROP_MENU_STALE: Duration = Duration::from_secs(600);

/// Files dragged out of another program onto the bare desktop are taken by Explorer's desktop:
/// PecoFence only sees new files there, and put their icons into the first free cell, far
/// from where they were let go (the Windows desktop leaves them there). This hook hears every
/// window of another program let go of the mouse. When that window is the one Windows' drag
/// and drop holds the mouse with (`DRAG_CAPTURE_CLASS`), the left button is up and the pointer
/// is over the bare desktop, a drag ended there, and the icons that are new in the next
/// seconds go to that place (`Command::NewDesktopIconsAt`, guessed). Any other release there
/// (a text selection or a window resize that ends over the desktop) is no drop and changes
/// nothing. The desktop's own drags do not count; a drag ended with Esc has the button still
/// down.
///
/// A right-button drag ends in the desktop's menu (复制到当前位置, 移动到当前位置 ...), and the
/// files come only when a row is picked, however long the menu stood: a menu that opened with
/// the release makes the place stand again from the moment it closes.
///
/// The same hook tells the fences' grab frames when a drag of another program starts and
/// ends (`shadow::set_drag`): they take no drop, so they are away for as long as it lasts.
pub(super) fn watch_desktop_drops(
    queue: CommandQueue,
) -> Option<pecofence_platform::winevent::WinEventHook> {
    // The last release taken for a drop, and the menus open in other programs (a submenu
    // counts too) with the time the first of them opened.
    let mut let_go: Option<(Instant, pecofence_platform::POINT)> = None;
    let mut menus = 0u32;
    let mut menu_since: Option<Instant> = None;
    // The window that holds the mouse for a drag of another program that is on.
    let mut dragging: Option<HWND> = None;
    let hook = pecofence_platform::winevent::WinEventHook::install(
        SYSTEM_MENUSTART,
        SYSTEM_CAPTUREEND,
        Box::new(move |event, captured| {
            match event {
                // The desktop's own menu, when it is a classic one, is known by this
                // (`DesktopAnchor::on_menu_started`).
                SYSTEM_MENUSTART => {
                    queue.push(Command::MenuStarted(captured));
                    return;
                }
                SYSTEM_MENUPOPUPSTART => {
                    // A count that never came back to zero (a program ended with its menu
                    // open) starts again.
                    if menu_since.is_none_or(|t| t.elapsed() > DROP_MENU_STALE) {
                        menus = 0;
                    }
                    if menus == 0 {
                        menu_since = Some(Instant::now());
                    }
                    menus += 1;
                    return;
                }
                SYSTEM_MENUPOPUPEND => {
                    menus = menus.saturating_sub(1);
                    if menus > 0 {
                        return;
                    }
                    if let (Some(menu), Some((at, pt))) = (menu_since.take(), let_go.take()) {
                        let apart = menu.max(at) - menu.min(at);
                        let ms_open = menu.elapsed().as_millis() as u64;
                        let taken = apart <= DROP_MENU_WITHIN;
                        tracing::debug!(
                            x = pt.x,
                            y = pt.y,
                            ms_open,
                            taken,
                            "a menu that opened with a release over the bare desktop closed: what it makes goes where the files were let go"
                        );
                        if taken {
                            queue.push(Command::NewDesktopIconsAt { pt, guessed: true });
                        }
                    }
                    return;
                }
                SYSTEM_CAPTURESTART => {
                    // A drag of another program is on: the fences' grab frames are out of
                    // its way until it ends (`shadow::set_drag`).
                    if desktop::class_name(captured) == DRAG_CAPTURE_CLASS {
                        dragging = Some(captured);
                        crate::shadow::set_drag(crate::shadow::DRAG_FOREIGN, true);
                    }
                    return;
                }
                SYSTEM_CAPTUREEND => {}
                _ => return,
            }
            // The drag has ended, dropped or not: its window let go of the mouse. The window
            // is known from the start of the drag, for by now it may be gone (its program
            // ended) and have no class to ask for. An end that is not heard at all is
            // noticed by `shadow::watch_foreign_drag`.
            let drag =
                dragging == Some(captured) || desktop::class_name(captured) == DRAG_CAPTURE_CLASS;
            if !drag {
                return;
            }
            // What is under the pointer is asked while the grab frames are still out of the
            // way: they are back at once (`shadow::set_drag`), and one of them under a file
            // let go just beside a fence is not the desktop.
            let pt = window::cursor_pos();
            let under = desktop::class_name(desktop::root_ancestor(desktop::window_from_point(
                pt.x, pt.y,
            )));
            dragging = None;
            crate::shadow::set_drag(crate::shadow::DRAG_FOREIGN, false);
            if window::key_down_async(msg::VK_LBUTTON) {
                return;
            }
            if !matches!(
                under.as_str(),
                "Progman" | "WorkerW" | "SHELLDLL_DefView" | "SysListView32"
            ) {
                return;
            }
            if desktop::window_thread(captured) == desktop::window_thread(desktop::shell_window()) {
                return;
            }
            tracing::debug!(
                x = pt.x,
                y = pt.y,
                "a drag of another program ended over the bare desktop: new icons of the next seconds go there"
            );
            let_go = Some((Instant::now(), pt));
            queue.push(Command::NewDesktopIconsAt { pt, guessed: true });
        }),
    );
    if let Err(error) = &hook {
        tracing::warn!(%error, "drops on the bare desktop are not heard: the hook failed");
    }
    hook.ok()
}

impl App {
    /// Moves real files into a portal's folder (drop from Explorer, drag from another fence,
    /// menu "移动到栅栏"). Uses the shell so collisions/undo behave like Explorer.
    pub(super) fn move_files_into_portal(&mut self, paths: Vec<PathBuf>, to: FenceId) {
        self.transfer_files_into_portal(paths, to, TransferMode::Move);
    }

    pub(super) fn transfer_files_into_portal(
        &mut self,
        paths: Vec<PathBuf>,
        to: FenceId,
        mode: TransferMode,
    ) {
        let Some(dest) = self.state.portal_path(to) else {
            return;
        };
        self.transfer_files_into_folder(paths, dest, to, mode);
    }

    /// Files of another program let go on the folder fence `to` go into its folder. `taken`: the
    /// places there whose names are taken, asked beforehand of a share (`ask_share_for_drop`).
    pub(super) fn drop_into_portal(
        &mut self,
        paths: Vec<PathBuf>,
        to: FenceId,
        mode: TransferMode,
        taken: Option<&HashSet<PathBuf>>,
    ) {
        if let Some(dir) = self.state.portal_path(to) {
            // Explorer selects what was dropped into a folder window: the folder fence selects
            // it too, and scrolls to it. A name that is taken in the folder waits for the
            // answer to Windows' question: skipped, the file there is not the dropped one.
            let (held, expected): (Vec<PathBuf>, Vec<PathBuf>) = paths
                .iter()
                .filter_map(|p| shell::transferred_name(p).map(|n| dir.join(n)))
                .partition(|p| taken.map_or_else(|| p.exists(), |t| t.contains(p)));
            if taken.is_none() {
                self.dropped_files_expected(to, expected, held, &[], None);
            } else {
                // (The fence took the keyboard when the files were let go.)
                let mut pasted = self.paste_started(to, expected);
                pasted.held = held;
                self.pasted = Some(pasted);
            }
        }
        let running = self.fileops_running;
        self.transfer_files_into_portal(paths, to, mode);
        self.pasted_carried_by_last_op(to, running);
    }

    /// Creates Explorer-style `.lnk` shortcuts to `paths` in `dir` (the Link drop effect: Alt or
    /// Ctrl+Shift, or 创建快捷方式 from the right-drag menu). Returns the shortcuts written.
    pub(super) fn create_shortcuts_in(&self, paths: &[PathBuf], dir: &Path) -> Vec<PathBuf> {
        let mut made = Vec::new();
        // Failures are logged per path but reported once: a multi-selection dropped on a
        // read-only folder must not raise one balloon per file.
        let mut failed = 0usize;
        let mut first_error = None;
        for p in paths {
            match shell::create_shortcut(p, dir) {
                Ok(lnk) => made.push(lnk),
                Err(e) => {
                    tracing::warn!(error = %e, path = %p.display(), "creating shortcut failed");
                    failed += 1;
                    first_error.get_or_insert(e);
                }
            }
        }
        if let (Some(t), Some(e)) = (&self.tray, first_error) {
            let text = if failed == 1 {
                pecofence_core::i18n::format("无法创建快捷方式：{0}", &[e.to_string()])
            } else {
                pecofence_core::i18n::format(
                    "无法创建 {0} 个快捷方式：{1}",
                    &[failed.to_string(), e.to_string()],
                )
            };
            t.show_info("PecoFence", &text, true);
        }
        made
    }

    /// Moves (Ctrl: copies; Alt / Ctrl+Shift: creates shortcuts to) real files into `dest` with
    /// the shell's file operation — a portal's folder, or a folder item that was the drop target
    /// inside `owner_fence`. Files already in `dest`, the folder itself and its ancestors are
    /// skipped.
    pub(super) fn transfer_files_into_folder(
        &mut self,
        paths: Vec<PathBuf>,
        dest: PathBuf,
        owner_fence: FenceId,
        mode: TransferMode,
    ) {
        let paths = crate::fence_window::filter_folder_paths(paths, &dest);
        if paths.is_empty() {
            return;
        }
        if shell::is_recycle_bin_path(&dest) {
            // Only a move recycles; the fence window already clamps the effect to Move.
            if mode == TransferMode::Move {
                self.recycle_paths(paths, owner_fence);
            }
            return;
        }
        if mode == TransferMode::Link {
            let made = self.create_shortcuts_in(&paths, &dest);
            tracing::info!(count = made.len(), dest = %dest.display(), "shortcuts placed into folder");
            self.note_created_for_undo(made);
            self.refresh_portals();
            return;
        }
        let copy = mode == TransferMode::Copy;
        let owner = self.window_for(owner_fence).map(|w| w.hwnd());
        // Off the UI thread: the operation takes hundreds of ms on a OneDrive folder and the
        // drop's layout motion is running right now. The outcome lands in `on_fileop_done`.
        self.start_fileop(FileOp {
            paths: paths.clone(),
            dest: dest.clone(),
            copy,
            rename_on_collision: false,
            owner,
            then: FileOpThen::IntoFolder {
                dest,
                copy,
                sources: paths,
                made: Default::default(),
            },
        });
    }

    /// Files dropped on the Recycle Bin item: the shell's delete, as when dropping on
    /// Explorer's own bin (its confirmation dialog; Shift held = permanent).
    fn recycle_paths(&mut self, paths: Vec<PathBuf>, owner_fence: FenceId) {
        let owner = self
            .window_for(owner_fence)
            .map(|w| w.hwnd())
            .unwrap_or(self.control.hwnd());
        let permanent = window::key_down(msg::VK_SHIFT);
        tracing::info!(count = paths.len(), permanent, "dropped on the Recycle Bin");
        self.start_shell_delete(paths, owner, permanent);
    }

    /// Files of another program were let go on `to` and will show at `expected` (the desktop,
    /// or a folder fence's folder): they are selected there once they show and the first is
    /// scrolled into view, as File Explorer does with what is dropped into a window (the
    /// record a paste keeps, `select_pasted`). Those of `routed` (on their way to the desktop
    /// for a virtual fence) also land where they were let go: in front of the icon the
    /// insertion line stood before, gliding in from the pointer (`RoutePlace`).
    /// `held`: the ones whose name is taken at the destination. The file that stands there is
    /// not the dropped one until Windows has replaced it (`Pasted::held`).
    pub(super) fn dropped_files_expected(
        &mut self,
        to: FenceId,
        expected: Vec<PathBuf>,
        held: Vec<PathBuf>,
        routed: &[PathBuf],
        place: Option<crate::commands::DropPlace>,
    ) {
        let before = place.and_then(|p| p.at).and_then(|i| {
            self.state
                .fence(to)
                .and_then(|f| self.state.items_of(f).get(i).map(|it| it.id))
        });
        let from = place.and_then(|p| p.from);
        if before.is_some() || from.is_some() {
            for path in routed {
                self.route_places
                    .insert(path.clone(), RoutePlace { before, from });
            }
        }
        tracing::info!(
            fence = %to,
            files = expected.len(),
            routed = routed.len(),
            index = place.and_then(|p| p.at).map_or(-1, |i| i as i64),
            anchor = before.is_some(),
            glide = from.is_some(),
            "dropped files: selected when they show, placed where they were let go"
        );
        let mut pasted = self.paste_started(to, expected);
        pasted.held = held;
        self.pasted = Some(pasted);
        // The fence takes the keyboard, as Windows' desktop does when files are dropped on
        // it: Delete, F2 and Ctrl+Z then reach what was just dropped. During a Peek the dimmer
        // keeps the keyboard and hands the keys to this fence from now on. The same as for
        // icons of our own dropped there (`keys_to_dropped`).
        self.keys_to_dropped(to);
    }

    /// The shell's folder drop target took a drop onto `to` (Outlook mail, a Start-menu app): a
    /// portal or folder target only needs its listing refreshed; for a virtual fence what the
    /// shell put on the desktop (`landed`) goes straight into `to` (a PendingRoute bypasses the
    /// rules and waits for files the shell is still copying).
    pub(super) fn shell_drop_landed(
        &mut self,
        to: FenceId,
        landed: Vec<PathBuf>,
        on_desktop: bool,
        downloads: bool,
        place: Option<crate::commands::DropPlace>,
    ) {
        // Some drops are written only after `Drop` returned (the shortcut to This PC or the
        // Recycle Bin dragged off the Windows desktop), and not always under the name the
        // source described: a Store app dragged out of the Start menu's list is written as a
        // shortcut named after the app. The route for the described name then waited for a
        // file that never came, and the shortcut went where the rules put a new file, not
        // into the fence it was dropped on (feedback #253). While nothing of the drop is on
        // the desktop yet, the shortcuts that come next are claimed, see `on_fs_changed`.
        let written = landed.iter().filter(|p| p.exists()).count();
        let claims = on_desktop && written == 0;
        tracing::info!(%to, landed = landed.len(), written, claims, downloads, "shell drop finished");
        // The claim of a drop that began ends with it, unless its files are still to come.
        if self.beside_drop.as_ref().is_some_and(|c| c.downloads) {
            self.beside_drop = None;
        }
        if claims && downloads {
            // FileZilla starts its download now, WinSCP asks first: whatever comes is claimed.
            let end = Instant::now() + DROP_CLAIM_MAX;
            self.beside_drop = Some(super::BesideDrop {
                fence: to,
                until: end,
                end,
                downloads,
                claimed: Vec::new(),
            });
        } else if claims {
            self.shell_drop_claim = Some((to, Instant::now()));
        }
        if landed.is_empty() {
            self.refresh_portals();
            return;
        }
        if place.is_some() {
            // Let go on the fence with the mouse (a paste keeps its own record): selected when
            // it shows, at the place it was let go.
            self.dropped_files_expected(to, landed.clone(), Vec::new(), &landed, place);
        }
        for path in landed {
            self.pending_routes.push(PendingRoute {
                fence: to,
                path,
                since: Instant::now(),
                rename: false,
            });
        }
        let report = self.sync_desktop_if_available("shell drop");
        self.route_pending_creation();
        if report.changed() {
            self.refresh_all();
            self.schedule_save();
        }
    }

    /// Browser link dropped on a fence: write the Internet Shortcut Explorer would write and file
    /// it into `to` (desktop items route through a PendingRoute; a portal's folder shows it), or
    /// into `folder` when it was dropped onto a folder item.
    pub(super) fn create_url_shortcut(
        &mut self,
        url: String,
        name: Option<String>,
        to: FenceId,
        folder: Option<PathBuf>,
        place: Option<crate::commands::DropPlace>,
    ) {
        let portal_dir = self.state.portal_path(to);
        let on_desktop = folder.is_none() && portal_dir.is_none();
        let Some(dir) = folder.or(portal_dir).or_else(shell::user_desktop) else {
            return;
        };
        let base = url_shortcut_base_name(name.as_deref(), &url);
        let mut path = dir.join(format!("{base}.url"));
        let mut n = 2;
        while path.exists() {
            path = dir.join(format!("{base} ({n}).url"));
            n += 1;
        }
        // `create_new`: a file another program put there since the check is not truncated.
        let written = std::fs::File::create_new(&path).and_then(|mut f| {
            use std::io::Write;
            f.write_all(format!("[InternetShortcut]\r\nURL={url}\r\n").as_bytes())
        });
        match written {
            Ok(()) => {
                tracing::info!(path = %path.display(), %to, "internet shortcut created from a link drop");
                self.note_created_for_undo(vec![path.clone()]);
                if !on_desktop {
                    // Not a desktop item: the portals showing that folder list it.
                    self.refresh_portals();
                    return;
                }
                if place.is_some() {
                    self.dropped_files_expected(
                        to,
                        vec![path.clone()],
                        Vec::new(),
                        std::slice::from_ref(&path),
                        place,
                    );
                }
                self.pending_routes.push(PendingRoute {
                    fence: to,
                    path,
                    since: Instant::now(),
                    rename: false,
                });
            }
            Err(e) => {
                tracing::warn!(error = %e, "creating internet shortcut failed");
                if let Some(t) = &self.tray {
                    t.show_info(
                        "PecoFence",
                        &pecofence_core::i18n::format(
                            "无法创建 Internet 快捷方式：{0}",
                            &[e.to_string()],
                        ),
                        true,
                    );
                }
            }
        }
    }
}
