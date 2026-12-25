//! OLE drop target: internal-drag thread-local, drop-spot resolution and highlight feedback, drag dwell, in-place drag image, right-button drop menu, effect / transfer mapping, `FenceDropHandler`.

use super::*;

pub(super) fn drag_image_fits(w_dip: f32, h_dip: f32) -> bool {
    w_dip <= DRAG_IMAGE_MAX_DIP && h_dip <= DRAG_IMAGE_MAX_DIP
}

/// The items an OLE drag started from one of our fences carries (same-thread modal loop, so a
/// thread-local beside the shell data object is enough — no private clipboard format).
#[derive(Clone, Debug)]
pub(super) struct InternalDrag {
    pub(super) from: FenceId,
    pub(super) items: Vec<ItemId>,
    pub(super) paths: Vec<PathBuf>,
    /// Each item's centre less the press point (screen px): where the icons land when they
    /// are dropped on a 「桌面」 that places them freely (自由摆放).
    pub(super) offsets: Vec<(ItemId, (i32, i32))>,
    /// Dragged out of a list: an icon goes to the cell under the pointer (`landing`).
    pub(super) rows: bool,
    /// The drag picture is the icons themselves, each at its own place (`render_drag_image`
    /// answered); false = the shell's stack with the count badge, under the pointer.
    pub(super) in_place: bool,
}

/// Where an icon dragged onto the desktop lands (screen px, its centre): as far from the pointer
/// as when the drag began, or, out of a list, at the pointer: the centre of a row is anywhere, half
/// the width of its fence away.
pub(super) fn landing(cursor: (i32, i32), by: (i32, i32), rows: bool) -> (i32, i32) {
    (cursor.0 + if rows { 0 } else { by.0 }, cursor.1 + by.1)
}

thread_local! {
    pub(super) static INTERNAL_DRAG: RefCell<Option<InternalDrag>> = const { RefCell::new(None) };
    /// A drag out of a plugin row is on: PecoFence's own too, so no plugin fence takes its
    /// file as one dropped from outside.
    pub(super) static ROW_DRAG: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// What a drag would hit at a screen point inside this window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct DropSpot {
    /// A tab header (targets that tab).
    pub(super) tab: Option<usize>,
    /// A folder item (files go into the folder).
    pub(super) folder: Option<usize>,
    /// Insertion index for an internal drag over the icons of a 手动 fence: reordering inside
    /// its own fence, or the place icons of another fence land at.
    pub(super) insert: Option<usize>,
    /// An internal drag over its own fence — its own tab pill, or a content area that cannot
    /// reorder (sorted / portal): no-op, "not allowed" cursor, no highlight.
    pub(super) self_drop: bool,
    /// The pointer is on an icon that is asked whether it takes the drop (a program's
    /// shortcut): the room the icons made for the drag stays as it is meanwhile.
    pub(super) on_item: bool,
}

/// What the data object being dragged over us carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DropKind {
    None,
    /// `CF_HDROP`: files from Explorer, another program, or one of our own fences.
    Files,
    /// A browser link (`UniformResourceLocatorW`): becomes an Internet Shortcut.
    Url,
    /// Items only the shell's folder drop target takes apart (`dragdrop::has_shell_items`):
    /// Outlook mail and attachments, a Start-menu app (whose `CF_HDROP` "path" is no file),
    /// a zip's contents. The drop is handed to the destination folder's own target.
    Shell,
}

/// The kind of a drag, from what its data object offers. Our own fences' drags keep the plain
/// file path; a foreign `CF_HDROP` whose paths are not all real file paths (the Start menu's
/// `{known-folder GUID}\Steam\steam.exe`) goes to the shell when it can take the items apart.
/// `url` / `shell_items` query the (often cross-process) data object, so they only run when the
/// file list does not decide.
pub(super) fn classify_drop(
    internal: bool,
    hdrop: Option<&[PathBuf]>,
    url: impl FnOnce() -> bool,
    shell_items: impl FnOnce() -> bool,
) -> DropKind {
    let shell_items = std::cell::LazyCell::new(shell_items);
    match hdrop {
        Some(paths)
            if internal
                || (!paths.is_empty() && paths.iter().all(|p| p.is_absolute()))
                || !*shell_items =>
        {
            DropKind::Files
        }
        _ if url() => DropKind::Url,
        _ if !internal && *shell_items => DropKind::Shell,
        _ => DropKind::None,
    }
}

/// A drag that carries an address: is it only a link? A browser gives a link with a virtual
/// file named `<page title>.url`; a picture dragged off a page carries its address too, next
/// to the picture itself (`photo.png` with its contents). That one is a file: the Windows
/// desktop saves the picture, and so does the shell's drop target a fence hands it to.
pub(super) fn link_only(virtual_names: &[String]) -> bool {
    virtual_names
        .iter()
        .all(|n| n.to_ascii_lowercase().ends_with(".url"))
}

/// The effect to report for a link dropped in: it becomes a new `.url` file and nothing of
/// the source's is taken, so Link when the source offers it, else Copy. Never Move: a source
/// that is told "moved" deletes what was dragged (the general fallback order of
/// `dragdrop::resolve` is Move, Copy, Link).
pub(super) fn link_effect(allowed: u32) -> DropEffect {
    [DropEffect::Link, DropEffect::Copy]
        .into_iter()
        .find(|e| e.to_raw() & allowed != 0)
        .unwrap_or(DropEffect::None)
}

/// The effect to show for a shell drop: Explorer's modifiers for a copy from elsewhere (plain
/// = Copy, Shift = Move, Alt = Link), clipped to the source (the Start menu offers Link only).
/// The shell's own target decides the effect at the drop.
pub(super) fn shell_effect(key_state: u32, allowed: u32) -> DropEffect {
    dragdrop::resolve(dragdrop::modifier_effect(key_state, false), allowed)
}

/// The dropped file paths. Dragged off the desktop, OneDrive's and the user folder's icons put
/// their folder into the list, which is not theirs to move: next to them only the paths in a
/// desktop folder (the desktop's own files) stay.
fn dropped_paths(data: &IDataObject, internal: bool) -> Vec<PathBuf> {
    let paths = dragdrop::hdrop_paths(data);
    if internal || !dragdrop::has_desktop_namespace_item(data) {
        return paths;
    }
    let desktops = [
        pecofence_platform::shell::user_desktop(),
        pecofence_platform::shell::public_desktop(),
    ];
    paths
        .into_iter()
        .filter(|p| {
            p.parent().is_some_and(|parent| {
                desktops
                    .iter()
                    .flatten()
                    .any(|d| parent.as_os_str().eq_ignore_ascii_case(d.as_os_str()))
            })
        })
        .collect()
}

/// How many of the dragged paths are files and how many folders (for the log). What is on a
/// share counts as a file: the share is not asked, it may not answer.
fn item_kinds(paths: &[PathBuf]) -> (usize, usize) {
    let folders = (paths.iter())
        .filter(|p| !crate::state::on_share(p) && p.is_dir())
        .count();
    (paths.len() - folders, folders)
}

/// The entries directly in `dir` (the desktop, before and after a shell drop).
fn dir_entries(dir: &Path) -> HashSet<PathBuf> {
    std::fs::read_dir(dir)
        .map(|rd| rd.flatten().map(|e| e.path()).collect())
        .unwrap_or_default()
}

/// What a shell drop onto a virtual fence put on the desktop (`dir`): the entries new since
/// `before`, plus the top-level names of the virtual files the source described that were not
/// there before — the shell may still be copying them (a `folder\file.txt` entry lands as
/// `folder`).
pub fn shell_drop_landed(
    dir: &Path,
    before: &HashSet<PathBuf>,
    after: &HashSet<PathBuf>,
    descriptor_names: &[String],
) -> Vec<PathBuf> {
    let mut landed: Vec<PathBuf> = after.difference(before).cloned().collect();
    landed.sort();
    for name in descriptor_names {
        let Some(top) = Path::new(name).components().find_map(|c| match c {
            std::path::Component::Normal(s) => Some(s),
            _ => None,
        }) else {
            continue;
        };
        let path = dir.join(top);
        if !before.contains(&path) && !landed.contains(&path) {
            landed.push(path);
        }
    }
    landed
}

thread_local! {
    /// Windows' `DefaultDropEffect` (`dragdrop::default_drop_effect`), read when a drag enters
    /// a fence: asked once per drag, not per DragOver.
    static USER_DEFAULT_EFFECT: std::cell::Cell<Option<DropEffect>> = const { std::cell::Cell::new(None) };
}

/// A drag enters a fence: Windows' default effect for a plain file drag is read again.
pub(super) fn note_default_drop_effect() {
    let effect = dragdrop::default_drop_effect();
    if USER_DEFAULT_EFFECT.replace(effect) != effect {
        tracing::debug!(?effect, "Windows' DefaultDropEffect for a plain file drag");
    }
}

/// The effect to report for a file drag: Explorer's modifier table (Ctrl copy, Shift move, Alt
/// or Ctrl+Shift link; without a key the user's `DefaultDropEffect` when Windows has one)
/// clipped to what the source allows, so a COPY|LINK-only source (a zip folder, a browser's
/// download shelf) gets Copy for a plain drag instead of a Move it never offered.
///
/// `preferred`: the effect the source names as the one it would like (`Preferred DropEffect`).
/// Without a key held it decides, as in Explorer: the folder dragged out of an Explorer
/// window's address bar becomes a shortcut where a file of the same volume is moved.
pub(super) fn effect_for(
    key_state: u32,
    allowed: u32,
    same_volume: bool,
    preferred: Option<DropEffect>,
) -> DropEffect {
    let keys = dragdrop::MK_CONTROL | dragdrop::MK_SHIFT | dragdrop::MK_ALT;
    let desired = match preferred.filter(|_| key_state & keys == 0) {
        Some(preferred) => preferred,
        None => dragdrop::file_drag_effect(key_state, same_volume, USER_DEFAULT_EFFECT.get()),
    };
    dragdrop::resolve(desired, allowed)
}

/// The effect for a drop into `folder`: the modifiers decide, except over the Recycle Bin
/// item, which only ever moves (recycles), as Explorer's own bin does.
pub(super) fn folder_effect(
    folder: Option<&Path>,
    key_state: u32,
    allowed: u32,
    same_volume: bool,
    preferred: Option<DropEffect>,
) -> DropEffect {
    if folder.is_some_and(pecofence_platform::shell::is_recycle_bin_path) {
        dragdrop::resolve(DropEffect::Move, allowed)
    } else {
        effect_for(key_state, allowed, same_volume, preferred)
    }
}

pub(super) fn transfer_mode(effect: DropEffect) -> Option<TransferMode> {
    match effect {
        DropEffect::None => None,
        DropEffect::Copy => Some(TransferMode::Copy),
        DropEffect::Move => Some(TransferMode::Move),
        DropEffect::Link => Some(TransferMode::Link),
    }
}

/// The effects a right-button drag can pick from, in Explorer's menu order, limited to what
/// the source allows and this target performs (`candidates`).
pub(super) fn right_drag_choices(candidates: &[DropEffect], allowed: u32) -> Vec<DropEffect> {
    // File Explorer's order: 复制到当前位置, 移动到当前位置, 在当前位置创建快捷方式.
    [DropEffect::Copy, DropEffect::Move, DropEffect::Link]
        .into_iter()
        .filter(|e| candidates.contains(e) && e.to_raw() & allowed != 0)
        .collect()
}

/// A right-button drop of a fence's icons into `folder` (None: a folder fence): Explorer's
/// menu decides, with `effect` as its default; the Recycle Bin only offers 移动到当前位置.
fn right_drop_into_folder(
    hwnd: HWND,
    pt: DragPoint,
    effect: DropEffect,
    folder: Option<&Path>,
    allowed: u32,
) -> DropEffect {
    let candidates: &[DropEffect] =
        if folder.is_some_and(pecofence_platform::shell::is_recycle_bin_path) {
            &[DropEffect::Move]
        } else {
            &[DropEffect::Move, DropEffect::Copy, DropEffect::Link]
        };
    let chosen = right_drag_menu(hwnd, pt, effect, &right_drag_choices(candidates, allowed));
    tracing::debug!(
        ?effect,
        ?chosen,
        "right-button drop of a fence's icons into a folder"
    );
    chosen
}

pub(super) const CMD_RDRAG_MOVE: u32 = 1;
pub(super) const CMD_RDRAG_COPY: u32 = 2;
pub(super) const CMD_RDRAG_LINK: u32 = 3;
pub(super) const CMD_RDRAG_CANCEL: u32 = 4;

/// Explorer's right-button-drag menu at the drop point (复制到当前位置 / 移动到当前位置 /
/// 在当前位置创建快捷方式 / 取消; the effect the modifiers would have produced is the bold
/// default). Runs a menu loop **with no borrow held**; returns the chosen effect, `None` for
/// 取消 / Esc / a click elsewhere.
pub(super) fn right_drag_menu(
    owner: HWND,
    pt: DragPoint,
    default: DropEffect,
    choices: &[DropEffect],
) -> DropEffect {
    if choices.is_empty() {
        return DropEffect::None;
    }
    let menu = PopupMenu::new();
    for e in choices {
        match e {
            DropEffect::Move => menu.item(
                CMD_RDRAG_MOVE,
                pecofence_core::i18n::text("移动到当前位置(&M)"),
                false,
                false,
            ),
            DropEffect::Copy => menu.item(
                CMD_RDRAG_COPY,
                pecofence_core::i18n::text("复制到当前位置(&C)"),
                false,
                false,
            ),
            DropEffect::Link => menu.item(
                CMD_RDRAG_LINK,
                pecofence_core::i18n::text("在当前位置创建快捷方式(&S)"),
                false,
                false,
            ),
            DropEffect::None => &menu,
        };
    }
    menu.separator();
    menu.item(
        CMD_RDRAG_CANCEL,
        pecofence_core::i18n::text("取消"),
        false,
        false,
    );
    let default = if choices.contains(&default) {
        default
    } else {
        choices[0]
    };
    match default {
        DropEffect::Move => menu.default_item(CMD_RDRAG_MOVE),
        DropEffect::Copy => menu.default_item(CMD_RDRAG_COPY),
        DropEffect::Link => menu.default_item(CMD_RDRAG_LINK),
        DropEffect::None => &menu,
    };
    let effect = match menu.show_context(owner, pt.x, pt.y) {
        CMD_RDRAG_MOVE => DropEffect::Move,
        CMD_RDRAG_COPY => DropEffect::Copy,
        CMD_RDRAG_LINK => DropEffect::Link,
        _ => DropEffect::None,
    };
    if effect != DropEffect::None {
        pecofence_core::usage::event_with("menu", "right_drag");
    }
    effect
}

/// Drops paths that already live in `folder`, are `folder` itself or contain it (a folder can
/// neither be moved into itself nor into one of its own subfolders). Namespace items (the
/// Recycle Bin, ...) are not files and are dropped as well.
pub fn filter_folder_paths(paths: Vec<PathBuf>, folder: &Path) -> Vec<PathBuf> {
    let folder_key = ItemKey::from_path(&folder.to_string_lossy());
    let Some(fk) = folder_key.as_path().map(str::to_string) else {
        return paths;
    };
    paths
        .into_iter()
        .filter(|p| !pecofence_platform::shell::is_namespace_path(p))
        .filter(|p| {
            let key = ItemKey::from_path(&p.to_string_lossy());
            let Some(k) = key.as_path() else {
                return true;
            };
            if k == fk || fk.starts_with(&format!("{k}\\")) {
                return false;
            }
            p.parent().is_none_or(|parent| {
                ItemKey::from_path(&parent.to_string_lossy()).as_path() != Some(fk.as_str())
            })
        })
        .collect()
}

/// The drag-image badge for a target, as Explorer's folder views describe themselves
/// (`DROPDESCRIPTION`): "移动到 <栅栏>", "复制到 <文件夹>", "在 <标签> 中创建链接". `None`
/// (not allowed) clears the description so the shell shows its default "no" badge.
pub(super) fn drop_description(
    effect: DropEffect,
    insert: String,
) -> (DropImage, &'static str, String) {
    match effect {
        DropEffect::Move => (
            DropImage::Move,
            pecofence_core::i18n::text("移动到 %1"),
            insert,
        ),
        DropEffect::Copy => (
            DropImage::Copy,
            pecofence_core::i18n::text("复制到 %1"),
            insert,
        ),
        DropEffect::Link => (
            DropImage::Link,
            pecofence_core::i18n::text("在 %1 中创建链接"),
            insert,
        ),
        DropEffect::None => (DropImage::Invalid, "", String::new()),
    }
}

/// A sort order as the fence menu names it (「按名称」), for the badge of icons held over
/// their own sorted fence.
fn sort_label(sort: SortMode) -> &'static str {
    match sort {
        SortMode::Manual => "",
        SortMode::Name => pecofence_core::i18n::text("按名称"),
        SortMode::Type => pecofence_core::i18n::text("按类型"),
        SortMode::Date => pecofence_core::i18n::text("按修改日期"),
        SortMode::Size => pecofence_core::i18n::text("按大小"),
        SortMode::OpenCount => pecofence_core::i18n::text("按打开次数"),
    }
}

/// What `feedback` resolved for one DragEnter / DragOver.
pub(super) struct Feedback {
    pub(super) effect: DropEffect,
    /// Badge for the drag image; None when the view was unavailable.
    pub(super) description: Option<(DropImage, &'static str, String)>,
    pub(super) hwnd: HWND,
}

/// This window's OLE drop target: files from Explorer / other programs and our own fences (the
/// latter via `INTERNAL_DRAG`), plus browser links. Highlights the exact target while hovering
/// — a tab pill, a folder item, the insertion caret of a 手动 fence, or the whole content — and
/// keeps the shell's drag image (with its "移动到 …" badge) informed through
/// `IDropTargetHelper`, as Explorer's folder views do.
/// The most files one drop gives a plugin, and the most UTF-16 units of a dropped text.
const MAX_PLUGIN_DROP: usize = 20;
const MAX_PLUGIN_TEXT: usize = 256 * 1024;

/// What a drag gives a plugin fence that takes `takes`: the files (none of PecoFence's own
/// drags, a plugin row's too, at most 20, folders only for a launcher), the text and the http or https link, each
/// only when the plugin takes that kind; None when that is nothing.
fn plugin_payload(
    data: &IDataObject,
    takes: PluginDrops,
    internal: bool,
) -> Option<(Vec<PathBuf>, Option<String>, Option<String>)> {
    let fits = |p: &PathBuf| p.is_absolute() && (takes.folders || !p.is_dir());
    let own = internal || ROW_DRAG.with(std::cell::Cell::get);
    let mut paths = if takes.files && !own && dragdrop::has_hdrop(data) {
        dragdrop::hdrop_paths(data)
    } else {
        Vec::new()
    };
    if paths.len() > MAX_PLUGIN_DROP || !paths.iter().all(fits) {
        paths.clear();
    }
    let text = takes
        .text
        .then(|| dragdrop::dropped_text(data, MAX_PLUGIN_TEXT));
    let link = takes.links.then(|| dragdrop::inet_url(data)).flatten();
    let url = link.and_then(|u| pecofence_core::web_address::WebAddress::parse(&u));
    let (text, url) = (text.flatten(), url.map(|u| u.to_string()));
    (!paths.is_empty() || text.is_some() || url.is_some()).then_some((paths, text, url))
}

/// A plugin drop links files and copies a text or a link (never a move: the source keeps its
/// text); `kind` is what [`plugin_payload`] found.
fn plugin_effect(kind: DropKind, allowed: u32) -> DropEffect {
    let order = match kind {
        DropKind::Files => [DropEffect::Link, DropEffect::Copy],
        DropKind::Url => [DropEffect::Copy, DropEffect::Link],
        _ => return DropEffect::None,
    };
    let offered = order.into_iter().find(|e| e.to_raw() & allowed != 0);
    offered.unwrap_or(DropEffect::None)
}

/// Screen point (sx, sy) is over the tab pill of another fence than the plugin fence shown:
/// what is dropped there is not for its plugin.
fn over_other_tab(v: &FenceViewState, sx: i32, sy: i32) -> bool {
    let r = window::window_rect(v.hwnd);
    let tab = (v.tabs.len() > 1)
        .then(|| v.tab_at(sx - r.left, sy - r.top))
        .flatten();
    tab.and_then(|i| v.tabs.get(i))
        .is_some_and(|t| t.id != v.active)
}

pub(super) struct FenceDropHandler {
    pub(super) queue: CommandQueue,
    pub(super) view: Rc<RefCell<Option<FenceViewState>>>,
    pub(super) kind: DropKind,
    pub(super) behavior: Rc<Behavior>,
    /// The shell's drag-image helper (None when the shell refused to create it).
    pub(super) helper: Option<dragdrop::DropTargetHelper>,
    /// The data object of the drag in progress (DragEnter … DragLeave / Drop); the drop
    /// description is written onto it.
    pub(super) data: Option<IDataObject>,
    /// Last description written, so an unchanged badge costs no `SetData` per DragOver.
    pub(super) last_description: Option<(DropImage, &'static str, String)>,
    /// The drag is held with the right button (seen in DragEnter / DragOver, where the button
    /// is still down): the drop ends in Explorer's Move / Copy / Shortcut / Cancel menu.
    pub(super) right_button: bool,
    /// DragOver cadence of the hover in progress (diagnostics, logged at DragLeave / Drop).
    pub(super) over_stats: OverStats,
    /// Volume of the first dragged file (`dragdrop::volume_of`) and the user's desktop folder,
    /// read at DragEnter: a plain drag from another volume copies, as in Explorer.
    pub(super) source_volume: Option<String>,
    pub(super) desktop: Option<PathBuf>,
    /// The drag holds real files or folders (`CF_HDROP` paths): dropped on a program or its
    /// shortcut, they open with it, as on the Windows desktop (#198).
    pub(super) path_drag: bool,
    /// The effect another program's drag would like best (`dragdrop::preferred_effect`, read
    /// at DragEnter); none for a drag of PecoFence's own icons.
    pub(super) preferred: Option<DropEffect>,
    /// A drive is among the dragged paths (`C:\` out of This PC, which offers copy and link):
    /// only a shortcut is made of it, as on File Explorer's desktop. A copy was the whole
    /// drive into the desktop folder.
    pub(super) drive: bool,
    /// Cache both accepted and rejected shortcuts for this hover (no repeated disk/COM
    /// lookup at mouse-message rate). Dropping the target balances its DragEnter.
    pub(super) shortcut_hover: Option<(PathBuf, Option<dragdrop::ShortcutDropTarget>)>,
}

/// How smoothly the shell's drag image was fed while a drag hovered this window: OLE calls
/// DragOver at mouse-message rate and the image only moves when we answer, so a long gap or
/// a slow handler is what the user sees as the dragged icon stuttering.
#[derive(Default, Clone, Copy)]
pub(super) struct OverStats {
    pub(super) calls: u32,
    pub(super) last: Option<Instant>,
    pub(super) max_gap: Duration,
    pub(super) max_handler: Duration,
}

impl OverStats {
    fn begin(&mut self) -> Instant {
        let now = Instant::now();
        if let Some(last) = self.last {
            self.max_gap = self.max_gap.max(now.duration_since(last));
        }
        self.last = Some(now);
        self.calls += 1;
        now
    }

    fn end(&mut self, started: Instant) {
        self.max_handler = self.max_handler.max(started.elapsed());
    }

    /// Logs the hover's cadence (info when it stuttered) and resets.
    fn report(&mut self, what: &'static str) {
        let ms = crate::share_log::millis;
        if self.calls > 0 {
            if self.max_gap > Duration::from_millis(100)
                || self.max_handler > Duration::from_millis(7)
            {
                tracing::info!(
                    what,
                    calls = self.calls,
                    max_gap_ms = ms(self.max_gap),
                    max_handler_ms = ms(self.max_handler),
                    "drag hover stuttered"
                );
            } else {
                tracing::debug!(
                    what,
                    calls = self.calls,
                    max_gap_ms = ms(self.max_gap),
                    max_handler_ms = ms(self.max_handler),
                    "drag hover cadence"
                );
            }
        }
        *self = Self::default();
    }
}

impl FenceDropHandler {
    pub(super) fn internal() -> Option<InternalDrag> {
        INTERNAL_DRAG.with(|d| d.borrow().clone())
    }

    fn shortcut_feedback(
        &mut self,
        pt: Option<DragPoint>,
        key_state: u32,
        allowed: u32,
    ) -> Option<Feedback> {
        let internal = Self::internal();
        let candidate = if self.path_drag {
            pt.and_then(|pt| {
                let guard = self.view.try_borrow().ok()?;
                let v = guard.as_ref().filter(|v| !v.takes_no_drops())?;
                let rect = window::window_rect(v.hwnd);
                let i = v.drop_onto_item(pt.x - rect.left, pt.y - rect.top, internal.as_ref())?;
                let item = v.items.get(i)?;
                // A shortcut, a program file itself (a portable app's .exe), or a compressed
                // folder (.zip), which takes what is dropped on it.
                (!item.is_folder
                    && (item
                        .path
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
                        || dragdrop::is_program_path(&item.path)
                        || dragdrop::is_archive_path(&item.path))
                    && !internal
                        .as_ref()
                        .is_some_and(|d| d.items.contains(&item.id)))
                .then(|| (i, item.path.clone(), item.name.clone(), v.hwnd, pt))
            })
        } else {
            None
        };
        let Some((i, path, name, hwnd, pt)) = candidate else {
            self.shortcut_hover = None;
            return None;
        };
        let archive = dragdrop::is_archive_path(&path);
        // No view borrow across Shell calls: a drop handler can dispatch window messages.
        if self
            .shortcut_hover
            .as_ref()
            .is_none_or(|(old, _)| *old != path)
        {
            self.shortcut_hover = None;
            let bound = dragdrop::ShortcutDropTarget::bind(&path);
            let (files, folders) = self
                .data
                .as_ref()
                .map(|d| item_kinds(&dragdrop::hdrop_paths(d)))
                .unwrap_or_default();
            let reason = match &bound {
                Ok(_) if dragdrop::is_archive_path(&path) => {
                    "a zip file: the items are added to it"
                }
                Ok(_) => "a program: the items open with it",
                Err(why) => why,
            };
            let link = path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"));
            tracing::info!(
                link,
                program = bound.is_ok(),
                files,
                folders,
                reason,
                "icon under a drag of files or folders"
            );
            self.shortcut_hover = Some((path, bound.ok()));
        }
        let effect = match (&mut self.shortcut_hover, &self.data) {
            (Some((_, Some(target))), Some(data)) => {
                let effect = target.drag_over(data, key_state, pt, allowed);
                // The Shell's target writes its own badge (named after the program, in
                // Windows' language): ours goes on again.
                self.last_description = None;
                effect
            }
            // No program and no application's shortcut (a document, a folder, a broken or a
            // Store app's link): the items drop as on any other icon (into the folder a
            // shortcut points to, else into the fence).
            (Some((_, None)), _) => return None,
            _ => DropEffect::None,
        };
        if let Ok(mut guard) = self.view.try_borrow_mut()
            && let Some(v) = guard.as_mut()
        {
            v.apply_drop_feedback(Some(DropSpot {
                folder: (effect != DropEffect::None).then_some(i),
                self_drop: true,
                on_item: true,
                ..DropSpot::default()
            }));
            v.update_drag_scroll(pt);
        }
        Some(Feedback {
            effect,
            description: Some(if effect == DropEffect::None {
                drop_description(effect, String::new())
            } else if archive {
                // 「复制到 <压缩包>」 (移动 with Shift), as for a folder.
                drop_description(effect, name)
            } else {
                (
                    DropImage::Label,
                    pecofence_core::i18n::text("使用 %1 打开"),
                    name,
                )
            }),
            hwnd,
        })
    }

    /// The effects a drag of another program's files may have here: what its source allows,
    /// and for a drive the link alone.
    fn files_allowed(&self, allowed: u32) -> u32 {
        if self.drive {
            allowed & DropEffect::Link.to_raw()
        } else {
            allowed
        }
    }

    /// Resolves the target under `pt`, updates the highlights and returns the effect to report
    /// (plus the badge text for it). `allowed` is the source's effect mask.
    pub(super) fn feedback(
        &mut self,
        pt: Option<DragPoint>,
        key_state: u32,
        allowed: u32,
    ) -> Feedback {
        if let Some(feedback) = self.shortcut_feedback(pt, key_state, allowed) {
            return feedback;
        }
        let none = Feedback {
            effect: DropEffect::None,
            description: None,
            hwnd: HWND(std::ptr::null_mut()),
        };
        let Ok(mut guard) = self.view.try_borrow_mut() else {
            return none;
        };
        let Some(v) = guard.as_mut() else {
            return none;
        };
        let Some(pt) = pt else {
            // The drag left: so did the pointer, unless it is still inside the window.
            let (c, r) = (window::cursor_pos(), window::window_rect(v.hwnd));
            if !(c.x >= r.left && c.x < r.right && c.y >= r.top && c.y < r.bottom) {
                v.set_mouse_inside(false);
            }
            v.drag_scroll = None;
            if v.snap_scroll() {
                let _ = v.redraw_content();
            }
            v.apply_drop_feedback(None);
            if v.peeking {
                // Unrolled by the drag dwell: roll back once the drag has ended outside (the
                // close timer re-arms itself while the button is still down).
                window::set_timer(v.hwnd, TIMER_PEEK_CLOSE, PEEK_CLOSE_MS);
            }
            return Feedback {
                hwnd: v.hwnd,
                ..none
            };
        };
        // A drag over the fence is the pointer on it, and no mouse message says so while the
        // drag goes on: a title row that shows only under the pointer comes out (its tabs can
        // be aimed at), and a new file that arrives does not scroll the fence away under the
        // dragged icons (`reveal_arrived`).
        if !v.mouse_inside {
            tracing::debug!(fence = %v.fence_id, "a drag came over the fence: the pointer counts as on it");
            v.set_mouse_inside(true);
        }
        // Before anything below returns: a tab that takes no drop itself (a note) may stand
        // in front of the one the drag is meant for.
        let over_tab = (v.tabs.len() > 1)
            .then(|| {
                let r = window::window_rect(v.hwnd);
                v.tab_at(pt.x - r.left, pt.y - r.top)
            })
            .flatten();
        v.drag_over_tab(over_tab);
        if v.plugin_drop.is_some() && !over_other_tab(v, pt.x, pt.y) {
            let effect = plugin_effect(self.kind, allowed);
            let title = v.title.clone();
            return Feedback {
                effect,
                description: Some(drop_description(effect, title)),
                hwnd: v.hwnd,
            };
        }
        // A tool fence (便签, 时钟) holds no items and a smart fence shows a search: nothing
        // drops on them. Beside a tool, the pill of another tab still takes the drag for its
        // own fence (`drop_for_other_tab`): the drop need not wait for the tab to switch.
        let internal = Self::internal();
        if v.takes_no_drops() && !v.drop_for_other_tab(pt.x, pt.y, internal.as_ref()) {
            // The drag came off such a pill: its highlight goes.
            if v.drop_tab.is_some() {
                v.apply_drop_feedback(None);
            }
            return Feedback {
                hwnd: v.hwnd,
                ..none
            };
        }
        let mut spot = v.drop_spot_at(pt.x, pt.y, internal.as_ref());
        if internal.is_none() && self.kind != DropKind::None {
            // What another program brings (files, a link, a picture of a web page) lands
            // where it is let go, as our own icons do.
            spot.insert = v.external_insertion(&spot, pt.x, pt.y);
        }
        v.apply_drop_feedback(Some(spot));
        v.update_drag_dwell(self.behavior.hover_peek.get());
        v.update_drag_scroll(pt);
        let on_bin = spot
            .folder
            .and_then(|i| v.items.get(i))
            .is_some_and(|it| pecofence_platform::shell::is_recycle_bin_path(&it.path));
        let effect = match self.kind {
            DropKind::None => DropEffect::None,
            // A smart fence's pill takes no link and no shell items either (they would land in
            // the tab shown instead).
            DropKind::Url | DropKind::Shell if spot.self_drop => DropEffect::None,
            // A link is written as a new file: into a folder item, but not into the bin.
            DropKind::Url if on_bin => DropEffect::None,
            // A browser usually offers COPY|LINK: Link when it may, else the best it allows.
            DropKind::Url => link_effect(allowed),
            DropKind::Shell => {
                if on_bin {
                    // A mail or a Start-menu app cannot be recycled.
                    DropEffect::None
                } else {
                    shell_effect(key_state, allowed)
                }
            }
            DropKind::Files => {
                if spot.self_drop {
                    // Same-folder drag: Explorer shows "not allowed" too.
                    DropEffect::None
                } else if internal.is_some()
                    && (spot.insert.is_some() || v.drop_folder(&spot).is_none())
                {
                    // Rearranging icons or changing fence membership honours no modifiers.
                    DropEffect::Move
                } else {
                    let folder = spot
                        .folder
                        .and_then(|i| v.items.get(i))
                        .map(|it| it.path.as_path());
                    let dest = v.drop_folder(&spot).or_else(|| self.desktop.clone());
                    let same =
                        dragdrop::same_volume(self.source_volume.as_deref(), dest.as_deref());
                    let preferred = self.preferred.filter(|_| internal.is_none());
                    let allowed = self.files_allowed(allowed);
                    folder_effect(folder, key_state, allowed, same, preferred)
                }
            }
        };
        // What the badge names: the tab pill, the folder, or the fence being shown.
        let insert = if let Some(t) = spot.tab.and_then(|i| v.tabs.get(i)) {
            t.title.clone()
        } else if let Some(it) = spot.folder.and_then(|i| v.items.get(i)) {
            it.name.clone()
        } else {
            v.tabs
                .iter()
                .find(|t| t.id == v.active)
                .map(|t| t.title.clone())
                .unwrap_or_else(|| v.title.clone())
        };
        // A reorder inside its own fence takes the icons nowhere else: the badge alone, without
        // "移动到 <this fence>". So does a loose icon moved to another place of the freely
        // placed 「桌面」 (no insertion mark there): it read 「移动到 桌面」 on the desktop it
        // was on already.
        let own = internal.as_ref().is_some_and(|d| d.from == v.active);
        let own_place = v.places_freely() && spot.folder.is_none() && spot.tab.is_none();
        let reorder = own && (spot.insert.is_some() || own_place);
        // Icons held over their own sorted fence: they cannot be put elsewhere in it, and
        // the "not allowed" badge alone did not say why.
        let sorted_own = own
            && spot.self_drop
            && spot.tab.is_none()
            && spot.folder.is_none()
            && !v.rolled_up
            && v.sort != SortMode::Manual;
        let description = if reorder {
            (DropImage::Move, "", String::new())
        } else if sorted_own {
            (
                DropImage::None,
                pecofence_core::i18n::text("已%1排序，不能调整顺序"),
                sort_label(v.sort).to_string(),
            )
        } else if on_bin && effect != DropEffect::None && key_state & dragdrop::MK_SHIFT != 0 {
            // Shift on the Recycle Bin deletes for good (the drop asks first): the badge says
            // so before the release, with File Explorer's warning sign and word.
            (
                DropImage::Warning,
                pecofence_core::i18n::text("删除"),
                String::new(),
            )
        } else {
            drop_description(effect, insert)
        };
        Feedback {
            effect,
            description: Some(description),
            hwnd: v.hwnd,
        }
    }

    /// Tells the fence shown where each icon of an internal drag was let go on it
    /// (`FenceViewState::note_drop_landing`).
    fn note_landing(&self, d: &InternalDrag, pt: DragPoint) {
        if let Ok(mut guard) = self.view.try_borrow_mut()
            && let Some(v) = guard.as_mut()
        {
            v.note_drop_landing(d, pt.x, pt.y);
        }
    }

    /// Writes the badge onto the data object when it changed (no borrow held: the source may
    /// live on this thread).
    pub(super) fn describe(&mut self, description: Option<(DropImage, &'static str, String)>) {
        let (Some(desc), Some(data)) = (description, self.data.as_ref()) else {
            return;
        };
        if self.last_description.as_ref() == Some(&desc) {
            return;
        }
        tracing::debug!(image = ?desc.0, text = desc.1, about = %desc.2, "drag badge changed");
        dragdrop::set_drop_description(data, desc.0, desc.1, &desc.2);
        self.last_description = Some(desc);
    }

    /// The drag is over (left or dropped): the badge is cleared so the source's next target
    /// starts from the default image, and the data object is released.
    pub(super) fn forget_data(&mut self, clear_description: bool) {
        self.shortcut_hover = None;
        self.path_drag = false;
        if let Some(data) = self.data.take()
            && clear_description
            && self.last_description.is_some()
        {
            dragdrop::set_drop_description(&data, DropImage::Invalid, "", "");
        }
        self.last_description = None;
    }
}

impl FenceDropHandler {
    /// A drag the fence's own page started: the page gets it (`WebFence::page_drag`) and the
    /// shell's drag picture follows; None for any other drag.
    fn page_drag(
        &mut self,
        step: crate::web_plugin::DragStep,
        data: Option<&IDataObject>,
        keys: (u32, u32),
        pt: DragPoint,
    ) -> Option<DropEffect> {
        use crate::web_plugin::DragStep;
        let data = data.or(self.data.as_ref())?.clone();
        let unknown = windows_core::Interface::cast(&data).ok()?;
        // A view that is busy cannot tell whether the drag is its page's own: refused until it
        // comes in again (never taken as a drag from outside).
        let Ok(v) = self.view.try_borrow() else {
            tracing::info!(?step, "a drag over a fence whose view is busy: refused");
            self.kind = DropKind::None;
            return Some(DropEffect::None);
        };
        let (web, hwnd) = {
            let v = v.as_ref()?;
            (v.web.clone()?, v.hwnd)
        };
        drop(v);
        if !web.started_drag(&unknown) {
            return None;
        }
        let effect = DropEffect::from_raw(web.page_drag(step, &unknown, keys, pt.x, pt.y));
        self.data = (step == DragStep::Enter || step == DragStep::Over).then_some(data.clone());
        if let Some(h) = &self.helper {
            match step {
                DragStep::Enter => h.drag_enter(hwnd, &data, pt, effect),
                DragStep::Over => h.drag_over(pt, effect),
                DragStep::Leave => h.drag_leave(),
                DragStep::Drop => h.drop(&data, pt, effect),
            }
        }
        Some(effect)
    }
}

impl DropHandler for FenceDropHandler {
    fn drag_enter(
        &mut self,
        data: &IDataObject,
        key_state: u32,
        pt: DragPoint,
        allowed: u32,
    ) -> DropEffect {
        use crate::web_plugin::DragStep;
        if let Some(effect) = self.page_drag(DragStep::Enter, Some(data), (key_state, allowed), pt)
        {
            return effect;
        }
        let internal = Self::internal().is_some();
        forget_link_folder();
        note_default_drop_effect();
        // A drag of only the desktop's own items (This PC, OneDrive) has no paths left: it goes
        // to the shell, which makes their shortcuts.
        let hdrop = dragdrop::has_hdrop(data).then(|| dropped_paths(data, internal));
        self.shortcut_hover = None;
        self.kind = classify_drop(
            internal,
            hdrop.as_deref(),
            || {
                dragdrop::has_inet_url(data)
                    && {
                        let names = dragdrop::file_group_descriptor_names(data);
                        let link = link_only(&names);
                        if !link {
                            tracing::info!(
                                files = names.len(),
                                "a drag with an address and a file's contents (a picture of a web page): taken as the file"
                            );
                        }
                        link
                    }
            },
            || dragdrop::has_shell_items(data),
        );
        self.path_drag =
            self.kind == DropKind::Files && hdrop.as_ref().is_some_and(|paths| !paths.is_empty());
        self.preferred = (!internal)
            .then(|| dragdrop::preferred_effect(data))
            .flatten();
        self.drive =
            !internal && (hdrop.iter().flatten()).any(|p| p.parent().is_none() && p.has_root());
        // A plugin fence: what it takes of the drag (`Files` with files, `Url` with only a text
        // or a link), or nothing.
        let plugin = self
            .view
            .try_borrow()
            .ok()
            .and_then(|g| g.as_ref()?.plugin_drop);
        if let Some(takes) = plugin {
            let payload = plugin_payload(data, takes, internal);
            self.kind = match &payload {
                Some((paths, ..)) if !paths.is_empty() => DropKind::Files,
                Some(_) => DropKind::Url,
                None => DropKind::None,
            };
            let fits = payload.is_some();
            tracing::info!(internal, ?takes, fits, "a drag over a plugin fence");
            self.path_drag = false;
        }
        self.data = Some(data.clone());
        self.last_description = None;
        self.right_button = key_state & dragdrop::MK_RBUTTON != 0;
        (self.source_volume, self.desktop) = match self.kind {
            DropKind::Files => (
                hdrop
                    .as_ref()
                    .and_then(|p| p.first())
                    .and_then(|p| dragdrop::volume_of(p)),
                pecofence_platform::shell::user_desktop(),
            ),
            DropKind::Shell => (None, pecofence_platform::shell::user_desktop()),
            DropKind::Url | DropKind::None => (None, None),
        };
        let fb = if self.kind == DropKind::None {
            // Nothing we take: no highlight, but the helper still tracks the image over us.
            let hwnd = self
                .view
                .try_borrow()
                .ok()
                .and_then(|g| g.as_ref().map(|v| v.hwnd))
                .unwrap_or(HWND(std::ptr::null_mut()));
            Feedback {
                effect: DropEffect::None,
                description: None,
                hwnd,
            }
        } else {
            self.feedback(Some(pt), key_state, allowed)
        };
        self.describe(fb.description);
        if let Some(h) = &self.helper
            && !fb.hwnd.0.is_null()
        {
            h.drag_enter(fb.hwnd, data, pt, fb.effect);
        }
        fb.effect
    }

    fn drag_over(&mut self, key_state: u32, pt: DragPoint, allowed: u32) -> DropEffect {
        let over = crate::web_plugin::DragStep::Over;
        if let Some(effect) = self.page_drag(over, None, (key_state, allowed), pt) {
            return effect;
        }
        let started = self.over_stats.begin();
        if self.kind == DropKind::None {
            if let Some(h) = &self.helper {
                h.drag_over(pt, DropEffect::None);
            }
            self.over_stats.end(started);
            return DropEffect::None;
        }
        self.right_button = key_state & dragdrop::MK_RBUTTON != 0;
        let fb = self.feedback(Some(pt), key_state, allowed);
        self.describe(fb.description);
        if let Some(h) = &self.helper {
            h.drag_over(pt, fb.effect);
        }
        self.over_stats.end(started);
        fb.effect
    }

    fn drag_leave(&mut self) {
        let leave = crate::web_plugin::DragStep::Leave;
        let p = window::cursor_pos();
        if self
            .page_drag(leave, None, (0, 0), DragPoint { x: p.x, y: p.y })
            .is_some()
        {
            self.data = None;
            return;
        }
        self.over_stats.report("leave");
        self.feedback(None, 0, 0);
        self.forget_data(true);
        if let Some(h) = &self.helper {
            h.drag_leave();
        }
    }

    fn drop(
        &mut self,
        data: &IDataObject,
        key_state: u32,
        pt: DragPoint,
        allowed: u32,
    ) -> DropEffect {
        let step = crate::web_plugin::DragStep::Drop;
        if let Some(effect) = self.page_drag(step, Some(data), (key_state, allowed), pt) {
            return effect;
        }
        self.over_stats.report("drop");
        let drop_started = Instant::now();
        if let Some(feedback) = self.shortcut_feedback(Some(pt), key_state, allowed) {
            let (shortcut, target) = self.shortcut_hover.take().unzip();
            let target = target.flatten();
            self.kind = DropKind::None;
            self.feedback(None, 0, 0);
            self.forget_data(false);
            let right = std::mem::take(&mut self.right_button);
            if let Some(helper) = &self.helper {
                helper.drop(data, pt, feedback.effect);
            }
            // Never fall through to membership changes or file moves when a program refuses
            // the items, disappears, or fails to launch.
            let effect = target
                .filter(|_| feedback.effect != DropEffect::None)
                .map(|target| {
                    target
                        .drop_items(data, key_state, pt, allowed)
                        .unwrap_or_else(|error| {
                            tracing::warn!(%error, "drop on a program or its shortcut failed");
                            DropEffect::None
                        })
                })
                .unwrap_or(DropEffect::None);
            let (files, folders) = item_kinds(&dragdrop::hdrop_paths(data));
            tracing::info!(
                shortcut = %shortcut.unwrap_or_default().display(),
                files,
                folders,
                right,
                refused = feedback.effect == DropEffect::None,
                ?effect,
                "items dropped on a program or its shortcut, none moved"
            );
            return effect;
        }
        let kind = std::mem::replace(&mut self.kind, DropKind::None);
        let internal = Self::internal();
        let plugin = self.view.try_borrow_mut().ok().and_then(|mut g| {
            let v = (g.as_mut())
                .filter(|v| v.plugin_drop.is_some() && !over_other_tab(v, pt.x, pt.y))?;
            v.apply_drop_feedback(None);
            let r = window::window_rect(v.hwnd);
            let row = v.script_row_at(pt.x - r.left, pt.y - r.top).map(|h| h.0);
            // On a web page: the point in the page (its CSS pixels are the fence's DIPs).
            let point = v.web.as_ref().map(|_| {
                let scale = v.scale();
                let x = (pt.x - r.left - v.content_x) as f32 / scale;
                (x, (pt.y - r.top - v.content_y) as f32 / scale)
            });
            Some((v.active, v.plugin_drop?, row, point))
        });
        if let Some((fence, takes, row, point)) = plugin {
            // The files go to the plugin as they are: nothing is moved or copied.
            let effect = plugin_effect(kind, allowed);
            let payload = plugin_payload(data, takes, internal.is_some());
            if let Some((paths, text, url)) = payload.filter(|_| effect != DropEffect::None) {
                self.queue.push(Command::PluginDrop {
                    fence,
                    paths,
                    text,
                    url,
                    row,
                    point,
                });
            }
            self.forget_data(false);
            if let Some(h) = &self.helper {
                h.drop(data, pt, effect);
            }
            return effect;
        }
        // Resolve the target and clear the highlights under one borrow.
        let resolved = self.view.try_borrow_mut().ok().and_then(|mut g| {
            // Beside a tool, a drop on the pill of another tab lands in that tab.
            let takes = |v: &&mut FenceViewState| {
                let on_tab = v.drop_for_other_tab(pt.x, pt.y, internal.as_ref());
                if on_tab {
                    tracing::info!(fence = %v.active, ?kind, internal = internal.is_some(), "drop on the pill of another tab while the fence shows a tool: it goes to that tab");
                }
                !v.takes_no_drops() || on_tab
            };
            g.as_mut().filter(takes).map(|v| {
                let mut spot = v.drop_spot_at(pt.x, pt.y, internal.as_ref());
                if internal.is_none() && kind != DropKind::None {
                    spot.insert = v.external_insertion(&spot, pt.x, pt.y);
                }
                if let Some(at) = spot.insert {
                    let r = window::window_rect(v.hwnd);
                    let beside = v.hit_item(pt.x - r.left, pt.y - r.top);
                    tracing::debug!(
                        at,
                        beside = ?beside.and_then(|i| v.items.get(i)).map(|it| &it.name),
                        "icons let go in a manual fence: they go to that place in the order"
                    );
                }
                let tab_fence = spot.tab.and_then(|i| v.tabs.get(i)).map(|t| t.id);
                let folder = spot.folder.and_then(|i| v.item_drop_folder(i));
                let dest = v.drop_folder(&spot);
                v.drag_scroll = None;
                if v.snap_scroll() {
                    let _ = v.redraw_content();
                }
                // Our own icons land between the others, in the room made for them: an
                // auto-height fence keeps the height it took with the room.
                if internal.is_some() && spot.insert.is_some() {
                    v.open_gap(None, false);
                }
                v.apply_drop_feedback(None);
                let free = v.places_freely();
                let let_go = v.drop_point_dip(pt.x, pt.y);
                (
                    spot, v.active, tab_fence, folder, v.hwnd, dest, free, let_go,
                )
            })
        });
        self.forget_data(false);
        // A right-button drag ends in Explorer's Move / Copy / Shortcut / Cancel menu instead
        // of the silent default. The menu loop runs with no borrow held, after the helper has
        // taken the drag image down (`image_dropped`).
        let right = std::mem::take(&mut self.right_button) || key_state & dragdrop::MK_RBUTTON != 0;
        let mut image_dropped = false;
        let mut drop_image = |effect: DropEffect| {
            if let Some(h) = &self.helper
                && !image_dropped
            {
                image_dropped = true;
                h.drop(data, pt, effect);
            }
        };
        let mut moves_itself = false;
        let effect = 'resolve: {
            let Some((spot, active, tab_fence, folder, hwnd, dest, free, let_go)) = resolved else {
                break 'resolve DropEffect::None;
            };
            // No folder from the view: a virtual fence, whose files live on the desktop.
            let on_desktop = dest.is_none();
            let dest = dest.or_else(|| self.desktop.take());
            let same_volume =
                dragdrop::same_volume(self.source_volume.take().as_deref(), dest.as_deref());
            let to = tab_fence.unwrap_or(active);
            // What another program brings, let go on the fence shown: its place in the order
            // and where the pointer was. On another tab's pill: after that tab's icons.
            let place = DropPlace {
                at: spot.insert.filter(|_| to == active),
                from: let_go.filter(|_| to == active),
            };
            // Over its own fence, or over a pill that takes nothing (a smart fence's): whatever
            // the drag carries, nothing lands in the tab shown instead.
            if spot.self_drop {
                tracing::info!(
                    ?kind,
                    internal = internal.is_some(),
                    "drop refused: its own fence or a tab that takes nothing"
                );
                break 'resolve DropEffect::None;
            }
            let bin =
                (folder.as_deref()).is_some_and(pecofence_platform::shell::is_recycle_bin_path);
            // 7-Zip, FileZilla, WinSCP: what they drag is gone when this call returns, too
            // early for a copy of our own.
            let ends_with_drop = internal.is_none()
                && matches!(kind, DropKind::Files | DropKind::Shell)
                && !bin
                && dragdrop::files_end_with_drop(data);
            let kind = if ends_with_drop {
                DropKind::Shell
            } else {
                kind
            };
            match kind {
                DropKind::None => DropEffect::None,
                DropKind::Url => {
                    let Some(url) = dragdrop::inet_url(data) else {
                        break 'resolve DropEffect::None;
                    };
                    if folder
                        .as_deref()
                        .is_some_and(pecofence_platform::shell::is_recycle_bin_path)
                    {
                        break 'resolve DropEffect::None;
                    }
                    let mut effect = link_effect(allowed);
                    if effect == DropEffect::None {
                        break 'resolve DropEffect::None;
                    }
                    if right {
                        drop_image(effect);
                        effect = right_drag_menu(hwnd, pt, effect, &[effect]);
                        if effect == DropEffect::None {
                            break 'resolve DropEffect::None;
                        }
                    }
                    let name = dragdrop::file_group_descriptor_name(data);
                    self.queue.push(Command::ExternalUrlDrop {
                        url,
                        name,
                        to,
                        folder,
                        place: Some(place),
                    });
                    effect
                }
                DropKind::Shell => {
                    let (Some(dest), false) = (dest, bin) else {
                        break 'resolve DropEffect::None;
                    };
                    // What the shell puts on the desktop for a virtual fence is filed into it:
                    // found by comparing the desktop before and after (the shell may still be
                    // copying a large mail, so the names it described count too).
                    let before = on_desktop.then(|| dir_entries(&dest));
                    let names = if on_desktop {
                        dragdrop::file_group_descriptor_names(data)
                    } else {
                        Vec::new()
                    };
                    let report = |landed, downloads| Command::ShellDrop {
                        to,
                        landed,
                        on_desktop,
                        downloads,
                        place: Some(place),
                    };
                    if ends_with_drop {
                        // PecoFence sees the files while the shell still moves them: they show
                        // in this fence at once, not first where the rules put a new file.
                        self.queue.push(report(Vec::new(), true));
                    }
                    // The image goes before the shell's progress / conflict / menu UI.
                    drop_image(shell_effect(key_state, allowed));
                    let effect = dragdrop::shell_folder_drop(
                        &dest, data, key_state, right, pt, allowed,
                    )
                    .unwrap_or_else(|e| {
                        tracing::warn!(error = %e, folder = %dest.display(), "shell drop failed");
                        DropEffect::None
                    });
                    tracing::info!(?effect, folder = %dest.display(), "drop handed to the shell");
                    tracing::debug!(?names, "shell drop: the names its source described");
                    let landed = before
                        .map(|b| shell_drop_landed(&dest, &b, &dir_entries(&dest), &names))
                        .unwrap_or_default();
                    // Files the shell moved itself are reported as no effect.
                    if effect != DropEffect::None || ends_with_drop {
                        let downloads = ends_with_drop && effect != DropEffect::None;
                        self.queue.push(report(landed, downloads));
                    }
                    effect
                }
                DropKind::Files if internal.is_some() => {
                    let Some(d) = internal else {
                        break 'resolve DropEffect::None;
                    };
                    if spot.self_drop {
                        break 'resolve DropEffect::None;
                    }
                    if let Some(folder) = folder {
                        // Only a folder target honours the modifiers (our own source offers
                        // every effect, so `allowed` never clips them).
                        let paths = filter_folder_paths(d.paths, &folder);
                        let mut effect =
                            folder_effect(Some(&folder), key_state, allowed, same_volume, None);
                        if right && effect != DropEffect::None && !paths.is_empty() {
                            drop_image(effect);
                            effect =
                                right_drop_into_folder(hwnd, pt, effect, Some(&folder), allowed);
                        }
                        let (Some(mode), false) = (transfer_mode(effect), paths.is_empty()) else {
                            break 'resolve DropEffect::None;
                        };
                        self.queue.push(Command::DropIntoFolder {
                            paths,
                            folder,
                            fence: active,
                            mode,
                        });
                        break 'resolve effect;
                    }
                    if free {
                        // 自由摆放: dropped on the icons of 「桌面」 (its own or another fence's
                        // icons): they stay where they land, beside the icons that are there.
                        self.note_landing(&d, pt);
                        let at = DesktopDrop {
                            cursor: (pt.x, pt.y),
                            centres: d
                                .offsets
                                .iter()
                                .map(|(id, by)| (*id, landing((pt.x, pt.y), *by, d.rows)))
                                .collect(),
                            picture_dy: 0,
                            bare: false,
                        };
                        self.queue.push(Command::MoveItemsToInbox {
                            items: d.items,
                            at: Some(at),
                        });
                        break 'resolve DropEffect::Move;
                    }
                    if let Some(index) = spot.insert {
                        self.note_landing(&d, pt);
                        if d.from == active {
                            self.queue.push(Command::ReorderItems {
                                fence: active,
                                items: d.items,
                                index,
                            });
                        } else {
                            // Icons of another fence let go between these: they land there.
                            tracing::debug!(
                                index,
                                items = d.items.len(),
                                "icons of another fence dropped between the icons"
                            );
                            self.queue.push(Command::MoveItems {
                                items: d.items,
                                to: active,
                                at: Some(index),
                            });
                        }
                        break 'resolve DropEffect::Move;
                    }
                    if to == d.from {
                        break 'resolve DropEffect::None;
                    }
                    if let (false, Some(dest)) = (on_desktop, dest) {
                        // The target is a portal, a folder: the modifiers decide (Ctrl copies,
                        // Alt links) as for a drop onto a folder item.
                        let paths = filter_folder_paths(d.paths, &dest);
                        let mut effect = folder_effect(None, key_state, allowed, same_volume, None);
                        if right && effect != DropEffect::None && !paths.is_empty() {
                            drop_image(effect);
                            effect = right_drop_into_folder(hwnd, pt, effect, None, allowed);
                        }
                        let (Some(mode), false) = (transfer_mode(effect), paths.is_empty()) else {
                            break 'resolve DropEffect::None;
                        };
                        self.queue.push(Command::DropIntoFolder {
                            paths,
                            folder: dest,
                            fence: active,
                            mode,
                        });
                        break 'resolve effect;
                    }
                    if to == active {
                        self.note_landing(&d, pt);
                    }
                    self.queue.push(Command::MoveItems {
                        items: d.items,
                        to,
                        at: None,
                    });
                    DropEffect::Move
                }
                DropKind::Files => {
                    let paths = dropped_paths(data, Self::internal().is_some());
                    if paths.is_empty() {
                        break 'resolve DropEffect::None;
                    }
                    let preferred = self.preferred;
                    let allowed = self.files_allowed(allowed);
                    let mut effect = folder_effect(
                        folder.as_deref(),
                        key_state,
                        allowed,
                        same_volume,
                        preferred,
                    );
                    if effect == DropEffect::None {
                        // The source offers nothing we can do with files (LINK-only, say).
                        break 'resolve DropEffect::None;
                    }
                    let folder_paths = folder
                        .as_ref()
                        .map(|f| filter_folder_paths(paths.clone(), f));
                    if folder_paths.as_ref().is_some_and(|p| p.is_empty()) {
                        // Already in that folder / the folder itself: Explorer does nothing.
                        break 'resolve DropEffect::None;
                    }
                    if right {
                        drop_image(effect);
                        let candidates: &[DropEffect] = if folder
                            .as_deref()
                            .is_some_and(pecofence_platform::shell::is_recycle_bin_path)
                        {
                            &[DropEffect::Move]
                        } else {
                            &[DropEffect::Move, DropEffect::Copy, DropEffect::Link]
                        };
                        let choices = right_drag_choices(candidates, allowed);
                        effect = right_drag_menu(hwnd, pt, effect, &choices);
                    }
                    let Some(mode) = transfer_mode(effect) else {
                        break 'resolve DropEffect::None;
                    };
                    match (folder, folder_paths) {
                        (Some(folder), Some(paths)) => self.queue.push(Command::DropIntoFolder {
                            paths,
                            folder,
                            fence: active,
                            mode,
                        }),
                        _ => {
                            tracing::info!(
                                files = paths.len(),
                                ?mode,
                                allowed,
                                preferred = preferred.map_or(0, DropEffect::to_raw),
                                index = place.at.map_or(-1, |i| i as i64),
                                glide = place.from.is_some(),
                                "files of another program let go on a fence"
                            );
                            self.queue.push(Command::ExternalDrop {
                                paths,
                                to,
                                mode,
                                place: Some(place),
                            })
                        }
                    }
                    // PecoFence moves the files itself: the source is told so, in the two
                    // ways the shell knows (`tell_target_moves`), and must not finish a move
                    // of its own.
                    moves_itself = effect == DropEffect::Move;
                    effect
                }
            }
        };
        drop_image(effect);
        if moves_itself {
            dragdrop::tell_target_moves(data);
        }
        let spent = drop_started.elapsed();
        if spent > Duration::from_millis(8) {
            tracing::info!(
                ms = crate::share_log::millis(spent),
                ?effect,
                "slow Drop handler"
            );
        }
        if moves_itself {
            DropEffect::None
        } else {
            effect
        }
    }
}

thread_local! {
    /// The last shortcut a drag hovered and the folder it points to (None: not a folder, or
    /// not on a local drive): `link_folder` asks the shortcut once per hover, not per DragOver.
    static LINK_FOLDER: RefCell<Option<(PathBuf, Option<PathBuf>)>> = const { RefCell::new(None) };
}

/// A new drag starts: shortcuts are asked again (one may have been changed meanwhile).
pub(super) fn forget_link_folder() {
    LINK_FOLDER.with(|c| c.borrow_mut().take());
}

/// The folder a `.lnk` at `path` points to, when it is one on a local drive (fixed or
/// removable): files dropped on such a shortcut go into that folder, as on the Windows desktop
/// (feedback #121). A share or a mapped network drive is not asked (that could hold the drag
/// until the network gives up): the drop goes into the fence as before.
fn link_folder(path: &Path) -> Option<PathBuf> {
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
    {
        return None;
    }
    if let Some(known) = LINK_FOLDER.with(|c| {
        c.borrow()
            .as_ref()
            .filter(|(p, _)| p == path)
            .map(|(_, f)| f.clone())
    }) {
        return known;
    }
    let target = pecofence_platform::shell::shortcut_target_expanded(path);
    let local = target.as_deref().is_some_and(|t| {
        matches!(
            pecofence_platform::shell::drive_kind(t),
            "fixed" | "removable"
        )
    });
    let folder = target.filter(|t| local && t.is_dir());
    tracing::info!(
        local,
        folder = folder.is_some(),
        "shortcut under a drag: drop target if it points to a local folder"
    );
    LINK_FOLDER.with(|c| *c.borrow_mut() = Some((path.to_path_buf(), folder.clone())));
    folder
}

impl FenceViewState {
    /// Where files dropped on item `i` go: a folder item's own path, the Recycle Bin, or the
    /// local folder a shortcut points to (`link_folder`); None for any other item.
    pub(super) fn item_drop_folder(&self, i: usize) -> Option<PathBuf> {
        let it = self.items.get(i)?;
        if it.is_folder || pecofence_platform::shell::is_recycle_bin_path(&it.path) {
            return Some(it.path.clone());
        }
        link_folder(&it.path)
    }

    /// The folder files dropped on `spot` land in: the folder item (or the folder a shortcut
    /// item points to), else the target tab's or the shown fence's portal folder. None = the
    /// desktop (a virtual fence's files live there).
    pub(super) fn drop_folder(&self, spot: &DropSpot) -> Option<PathBuf> {
        if let Some(i) = spot.folder {
            return self.item_drop_folder(i);
        }
        match spot.tab.and_then(|i| self.tabs.get(i)) {
            Some(t) if t.id != self.active => t.folder.clone(),
            _ => self.portal_folder.clone(),
        }
    }

    /// Icons of our own were let go on this fence at screen point (sx, sy): remembers where the
    /// centre of each one's drag picture was (unscrolled content DIPs), so the list refresh the
    /// drop causes starts them there (`replace_items`) and they arrive from the pointer. The
    /// shell's stack picture (more icons than the in-place one shows) sits under the pointer.
    pub(super) fn note_drop_landing(&mut self, d: &InternalDrag, sx: i32, sy: i32) {
        // The pointer rests where the icons were let go. A move to that very point arms no
        // tip (`tip_move_at`): Windows sends one when the drag has ended and the fence posts
        // one when the icons have come to rest, and the tip of the icon just dropped came up
        // 0.4 s after the release. Windows' desktop shows none until the pointer moves.
        self.tip_move_at = Some((sx, sy));
        tracing::debug!(
            fence = %self.fence_id,
            x = sx,
            y = sy,
            "icons let go on this fence: no info tip until the pointer moves"
        );
        if !self.motion.enabled() || self.rolled_up {
            return;
        }
        let r = window::window_rect(self.hwnd);
        let scale = self.scale();
        let (cw, _) = self.content_size_px();
        let fixed = self.layout(cw as f32 / scale).fixed_top();
        let from: HashMap<ItemId, (f32, f32)> = d
            .offsets
            .iter()
            .map(|(id, (dx, dy))| {
                let (dx, dy) = if d.in_place { (*dx, *dy) } else { (0, 0) };
                let x = (sx + dx - r.left - self.content_x) as f32 / scale;
                let y = (sy + dy - r.top - self.content_y) as f32 / scale - fixed + self.scroll_y;
                (*id, (x, y))
            })
            .collect();
        tracing::debug!(
            icons = from.len(),
            in_place = d.in_place,
            x = sx,
            y = sy,
            "drop landing noted: the icons start where they were let go"
        );
        self.drop_landing = Some((Instant::now(), from));
    }

    /// Files of another program over the icons of this fence at screen point (sx, sy): the
    /// place in the 手动 order they would take, as icons of another fence do (the caret shows
    /// it). None on a tab pill, on a folder or program that takes them, in a sorted or folder
    /// fence and on a 「桌面」 that places its icons freely: there they go after the others.
    pub(super) fn external_insertion(&self, spot: &DropSpot, sx: i32, sy: i32) -> Option<usize> {
        if self.is_portal
            || spot.tab.is_some()
            || spot.folder.is_some()
            || spot.self_drop
            || self.places_freely()
        {
            return None;
        }
        let r = window::window_rect(self.hwnd);
        self.insertion_at(sx - r.left, sy - r.top)
    }

    /// Screen point (sx, sy) in unscrolled content DIPs, as `note_drop_landing` keeps the
    /// places of our own icons: where files of another program were let go, so that their
    /// icons arrive from the pointer once the files are on the desktop. None when nothing
    /// glides (Windows' animations off, a rolled-up fence).
    pub(super) fn drop_point_dip(&self, sx: i32, sy: i32) -> Option<(f32, f32)> {
        if !self.motion.enabled() || self.rolled_up {
            return None;
        }
        let r = window::window_rect(self.hwnd);
        let scale = self.scale();
        let (cw, _) = self.content_size_px();
        let fixed = self.layout(cw as f32 / scale).fixed_top();
        let x = (sx - r.left - self.content_x) as f32 / scale;
        let y = (sy - r.top - self.content_y) as f32 / scale - fixed + self.scroll_y;
        Some((x, y))
    }

    /// 自由摆放: icons of another fence were let go on the bare desktop beside this 「桌面」. The
    /// drag source ends that drop (`handler/mouse_move.rs`), so this window's drop handler,
    /// which notes the landing for icons let go on its cells, never saw it. `centres` are the
    /// icons' centres on screen when let go: they arrive from there too, instead of fading in.
    /// A landing noted for this drop already (let go on a cell) stays.
    pub(super) fn note_landing_at(&mut self, centres: &[(ItemId, (i32, i32))]) {
        if !self.motion.enabled() || self.rolled_up {
            return;
        }
        if self
            .drop_landing
            .as_ref()
            .is_some_and(|(at, _)| at.elapsed() < super::items::DROP_LANDING_MAX)
        {
            return;
        }
        let r = window::window_rect(self.hwnd);
        let scale = self.scale();
        let (cw, _) = self.content_size_px();
        let fixed = self.layout(cw as f32 / scale).fixed_top();
        let from: HashMap<ItemId, (f32, f32)> = centres
            .iter()
            .map(|(id, (sx, sy))| {
                let x = (sx - r.left - self.content_x) as f32 / scale;
                let y = (sy - r.top - self.content_y) as f32 / scale - fixed + self.scroll_y;
                (*id, (x, y))
            })
            .collect();
        tracing::debug!(
            icons = from.len(),
            "drop landing noted for icons let go on the bare desktop"
        );
        self.drop_landing = Some((Instant::now(), from));
    }

    /// 自由摆放: icons of this 「桌面」 itself were moved by hand; `centres` are their centres on
    /// screen when let go, and their new cells are placed already. Each one glides from there
    /// into its cell (167 ms decelerate, as an icon dropped into a fence arrives): it used to
    /// stand in the cell in the next frame, up to half a cell from where it was let go. The
    /// list does not change, so `replace_items` never sees this move. Returns whether any
    /// icon glides.
    pub(super) fn land_moved_icons(&mut self, centres: &[(ItemId, (i32, i32))]) -> bool {
        self.hand_moved.clear();
        if !self.motion.enabled() || self.rolled_up || !desktop::is_visible(self.hwnd) {
            return false;
        }
        let r = window::window_rect(self.hwnd);
        let scale = self.scale();
        let (cw, _) = self.content_size_px();
        let layout = self.layout(cw as f32 / scale);
        let fixed = layout.fixed_top();
        let now = Instant::now();
        let mut gliding = 0usize;
        for (id, (sx, sy)) in centres {
            let Some(i) = self.items.iter().position(|it| it.id == *id) else {
                continue;
            };
            let c = layout.cell(i);
            let x = (sx - r.left - self.content_x) as f32 / scale;
            let y = (sy - r.top - self.content_y) as f32 / scale - fixed + self.scroll_y;
            let (fx, fy) = super::items::landing_origin(x, y, &c);
            if (fx - c.x).abs() <= 0.5 && (fy - c.y).abs() <= 0.5 {
                // Let go right on its cell: no way to go (and none from its old cell, which
                // the placing of the new cells started).
                self.item_motion.remove(id);
                continue;
            }
            let glide = |from: f32, to: f32| {
                self.motion
                    .tween(from, to, motion::FAST, Curve::Decelerate, now)
            };
            let m = super::items::ItemMotion {
                x: glide(fx, c.x),
                y: glide(fy, c.y),
                alpha: Tween::at(1.0, now),
            };
            self.item_motion.insert(*id, m);
            gliding += 1;
        }
        tracing::debug!(
            icons = centres.len(),
            gliding,
            "free placement: icons moved by hand settle into their cells from where they were let go"
        );
        if gliding > 0 {
            self.frames.request();
        }
        gliding > 0
    }

    /// Insertion index for reordering at a client-pixel point inside a 手动 fence's item area.
    pub(super) fn insertion_at(&self, x_px: i32, y_px: i32) -> Option<usize> {
        if !self.takes_insertion(x_px, y_px) {
            return None;
        }
        let title_h = self.content_y;
        let (cw, _) = self.content_size_px();
        let x_px = x_px - self.content_x;
        let scale = self.scale();
        let layout = self.layout(cw as f32 / scale);
        let x = x_px as f32 / scale;
        let y = (y_px - title_h) as f32 / scale - layout.fixed_top();
        if y < 0.0 {
            return None;
        }
        Some(layout.insertion_index(x, y + self.scroll_y, self.items.len()))
    }

    /// The insertion caret in visual content DIPs (`header_h` offsets rows below the header):
    /// at the live slot, or at the last slot while the caret fades out.
    pub(super) fn insert_caret_dip(&self, header_h: f32) -> Option<Rect> {
        let i = self.drop_insert.or(self.caret_shown)?;
        let scale = self.scale();
        let (cw, _) = self.content_size_px();
        let layout = self.layout(cw as f32 / scale);
        let c = layout.insertion_caret(i, self.items.len());
        Some(Rect::from_xywh(
            c.x,
            c.y - self.scroll_y + header_h,
            c.w,
            c.h,
        ))
    }

    /// A folder item under a client-pixel point, excluding any icons being dragged. The
    /// Recycle Bin and a shortcut to a local folder count too (`item_drop_folder`).
    fn folder_drop_target(
        &self,
        x_px: i32,
        y_px: i32,
        internal: Option<&InternalDrag>,
    ) -> Option<usize> {
        let i = self.drop_onto_item(x_px, y_px, internal)?;
        let it = self.items.get(i)?;
        if internal.is_some_and(|d| d.items.contains(&it.id)) {
            return None;
        }
        self.item_drop_folder(i).map(|_| i)
    }

    /// The item a drag let go at a client-pixel point drops onto (a folder, a program), as
    /// `hit_item`. For icons of our fences over a fence that keeps icons (手动 or sorted), only
    /// the icon itself takes them; its name and the room beside it put the icons at that place
    /// in the order (手动), or into the fence where its sorting puts them. With the whole cell
    /// taking them, a fence of program shortcuts could hardly be reordered, and nothing could
    /// be moved into a full sorted one: every drop opened the dragged file with the program
    /// under it (feedback #162, then the same for sorted fences). Files being reordered
    /// within their folder use the icon too. Other drops into folders use the whole cell.
    fn drop_onto_item(
        &self,
        x_px: i32,
        y_px: i32,
        internal: Option<&InternalDrag>,
    ) -> Option<usize> {
        let i = self.hit_item(x_px, y_px)?;
        let Some(d) = internal else {
            return Some(i);
        };
        if self.places_freely()
            || self.is_portal && (d.from != self.active || self.sort != SortMode::Manual)
        {
            return Some(i);
        }
        self.on_item_icon(i, x_px, y_px).then_some(i)
    }

    /// Resolves what a drag at screen point (sx, sy) targets in this window.
    pub(super) fn drop_spot_at(
        &self,
        sx: i32,
        sy: i32,
        internal: Option<&InternalDrag>,
    ) -> DropSpot {
        let r = window::window_rect(self.hwnd);
        let (cx, cy) = (sx - r.left, sy - r.top);
        let mut spot = DropSpot::default();
        if self.tabs.len() > 1 {
            spot.tab = self.tab_at(cx, cy);
            // Items dragged onto the pill of the fence they already belong to: Explorer shows
            // "not allowed" for a same-folder drop, and the drop would be a no-op anyway.
            if let (Some(i), Some(d)) = (spot.tab, internal)
                && self.tabs.get(i).map(|t| t.id) == Some(d.from)
            {
                spot.tab = None;
                spot.self_drop = true;
                return spot;
            }
            // A smart fence's pill takes nothing: "not allowed", as over the fence itself.
            if spot
                .tab
                .is_some_and(|i| self.tabs.get(i).is_some_and(|t| !t.takes_drops))
            {
                spot.tab = None;
                spot.self_drop = true;
                return spot;
            }
        }
        if spot.tab.is_some() {
            return spot;
        }
        spot.folder = self.folder_drop_target(cx, cy, internal);
        if spot.folder.is_some() {
            return spot;
        }
        if let Some(d) = internal
            && !self.places_freely()
            && (!self.is_portal || d.from == self.active)
        {
            match self.room_insertion(cx, cy, d) {
                Some(i) => spot.insert = Some(i),
                // Its own fence takes its icons nowhere else; another fence's go after the
                // others (a sorted fence, the title row).
                None if d.from == self.active => spot.self_drop = true,
                None => {}
            }
        }
        spot
    }

    /// The fence shown is a tool, which takes no drop, and the drag at screen point (sx, sy)
    /// is on the pill of another tab that takes drops: the drop is for that tab's fence
    /// (`drop_spot_at` gives the tab alone there: no folder, no place among icons). Not while
    /// a plugin that takes drops is shown: that drag was read for the plugin when it came in.
    pub(super) fn drop_for_other_tab(
        &self,
        sx: i32,
        sy: i32,
        internal: Option<&InternalDrag>,
    ) -> bool {
        self.shows_tool()
            && self.plugin_drop.is_none()
            && (self.drop_spot_at(sx, sy, internal).tab)
                .and_then(|i| self.tabs.get(i))
                .is_some_and(|t| t.id != self.active)
    }

    /// Shows the highlights for a drag target (`None` = drag left / dropped).
    pub(super) fn apply_drop_feedback(&mut self, spot: Option<DropSpot>) {
        let (content_changed, chrome_changed) = self.set_drop_feedback(spot);
        if content_changed {
            let _ = self.redraw();
        } else if chrome_changed {
            let _ = self.redraw_chrome_only();
        }
    }

    /// Do the icons of this fence make room for dragged icons (stress round, dndin-14)?
    /// Not 「像桌面一样排列」 (its icons stand where they were put) and not a fence grouped
    /// by date (the groups decide the place): those keep the caret.
    pub(super) fn makes_room(&self) -> bool {
        !self.bare() && !self.rolled_up && self.group_spans().is_empty()
    }

    /// Is a client-pixel point in a 手动 fence's item area, where icons can be reordered?
    fn takes_insertion(&self, x_px: i32, y_px: i32) -> bool {
        if self.rolled_up || self.sort != SortMode::Manual {
            return false;
        }
        let title_h = self.content_y;
        let (cw, ch) = self.content_size_px();
        let x_px = x_px - self.content_x;
        x_px >= 0 && x_px < cw && y_px >= title_h && y_px < title_h + ch && !self.in_row_below(y_px)
    }

    /// The icons of drag `d` that stand in this fence: their indices, ascending. None when
    /// the drag comes from another fence.
    fn dragged_here(&self, d: &InternalDrag) -> Vec<usize> {
        if d.from != self.active {
            return Vec::new();
        }
        if let Some(g) = &self.gap {
            return g.own.clone();
        }
        // The fence the drag started in has the dragged icons selected: asked at every move
        // of the pointer, so the whole list is looked through only when that does not hold.
        if self.ole_drag && self.selected.len() == d.items.len() {
            let mut own: Vec<usize> = (self.selected.iter().copied())
                .filter(|&i| self.items.get(i).is_some_and(|it| d.items.contains(&it.id)))
                .collect();
            if own.len() == d.items.len() {
                own.sort_unstable();
                return own;
            }
        }
        let ids: HashSet<ItemId> = d.items.iter().copied().collect();
        (self.items.iter().enumerate())
            .filter(|(_, it)| ids.contains(&it.id))
            .map(|(i, _)| i)
            .collect()
    }

    /// Where a drag of our own puts its icons at a client-pixel point of a 手动 fence. Where
    /// the icons make room the cell under the pointer is the room, so the dragged picture
    /// stands in it; elsewhere the nearest cell boundary, where the caret shows.
    pub(super) fn room_insertion(&self, x_px: i32, y_px: i32, d: &InternalDrag) -> Option<usize> {
        if !self.makes_room() {
            return self.insertion_at(x_px, y_px);
        }
        if !self.takes_insertion(x_px, y_px) {
            return None;
        }
        let own = self.dragged_here(d);
        let rest = self.items.len() - own.len();
        let scale = self.scale();
        let (cw, _) = self.content_size_px();
        let preview = self.layout_of(cw as f32 / scale, rest + d.items.len());
        let x = (x_px - self.content_x) as f32 / scale;
        let y = (y_px - self.content_y) as f32 / scale - preview.fixed_top();
        if y < 0.0 {
            return None;
        }
        let Some(cell) = preview.hit_test(x, y + self.scroll_y, rest + d.items.len()) else {
            // Beside the cells (the padding, the room after the last icon): the nearest
            // boundary, as without a room.
            return self.insertion_at(x_px, y_px);
        };
        // The display index that leaves `cell` icons before the dragged ones.
        Some(nth_not_in(&own, cell.min(rest)).min(self.items.len()))
    }

    /// The icons make room where a drag of our own would put
    /// its icons (`insert`) once the pointer has rested there for `DROP_ROOM_DWELL_MS` (a drag
    /// that crosses the fence or is still on its way moves nothing), and close it when the drag leaves or ends.
    /// They glide with the standard motion and take their places at once with animations off.
    /// `hold`: the pointer is on an icon that takes the drop (a folder, a program): the room
    /// stays as it is, so that icon does not glide away from under the pointer.
    /// Returns whether this fence shows the place by making room (then no caret).
    pub(super) fn set_drop_gap(&mut self, insert: Option<usize>, hold: bool) -> bool {
        let internal = FenceDropHandler::internal().is_some();
        let room = insert.is_some() && internal && self.makes_room();
        let wanted = insert.filter(|_| room);
        let held = wanted.is_none() && hold && internal && self.gap.is_some();
        if held || wanted == self.gap.as_ref().map(|g| g.at) {
            if self.gap_wait.take().is_some() {
                window::kill_timer(self.hwnd, TIMER_DROP_ROOM);
            }
        } else if wanted.is_none() {
            if self.gap_wait.take().is_some() {
                window::kill_timer(self.hwnd, TIMER_DROP_ROOM);
            }
            self.open_gap(None, true);
        } else if let Some(at) = wanted {
            // The pointer has to rest: the wait starts again when it comes to another place
            // or goes on by more than a few pixels. A folder approached from the icon beside
            // it would otherwise glide away just before the pointer reaches it. With
            // animations off too: the icons then change places at once after the rest. (They
            // did so at every move of the pointer, and a folder, a program or a zip file
            // stepped aside the moment the pointer came into its cell: the icon let go on
            // its place landed beside it.)
            let c = window::cursor_pos();
            let rest = (DROP_ROOM_REST_DIP * self.scale()) as i32;
            let resting = self.gap_wait.is_some_and(|(waits, p)| {
                waits == at && (p.0 - c.x).abs().max((p.1 - c.y).abs()) <= rest
            });
            if !resting {
                self.gap_wait = Some((at, (c.x, c.y)));
                window::set_timer(self.hwnd, TIMER_DROP_ROOM, DROP_ROOM_DWELL_MS);
            }
        }
        room
    }

    /// Makes the room before display index `at`, moves it there from another place, or closes
    /// it (`None`). Only the icons that stand, or will stand, within one viewport of the
    /// visible part glide (as in `replace_items`); the others take their places at once.
    /// `refit`: an auto-height fence follows the room with its height; not when the room
    /// closes because the dragged icons land in it (the fence keeps the height it took).
    pub(super) fn open_gap(&mut self, at: Option<usize>, refit: bool) {
        let drag = FenceDropHandler::internal();
        let wanted = match (at, &drag) {
            (Some(at), Some(d)) => Some((at, d)),
            _ => None,
        };
        if wanted.map(|(at, _)| at) == self.gap.as_ref().map(|g| g.at) {
            return;
        }
        let len = self.items.len();
        // The order a drop here gives (`AppState::reorder_items`, `move_items_at`): the
        // dragged icons before display index `at`, counted without the dragged ones.
        let new = wanted.map(|(at, d)| {
            let own = self.dragged_here(d);
            let before = own.iter().filter(|&&i| i < at).count();
            DropGap {
                at,
                room: at.saturating_sub(before).min(len - own.len()),
                n: d.items.len(),
                own,
            }
        });
        let scale = self.scale();
        let (cw, _) = self.content_size_px();
        let width = cw as f32 / scale;
        let layout = self.layout(width);
        let view_h = self.scroll_view_h(&layout);
        let old_preview = self.gap_layout(width);
        let new_preview = new.as_ref().map(|g| self.layout_of(width, g.cells(len)));
        // The room of another fence's icons may have pushed rows out of view, and the wheel
        // or the edge scroll of the drag went to them: when it closes, the content ends
        // above the scroll offset. The redraw would put the offset back and the icons
        // jumped by that much in one frame before they glide. The offset goes there now and
        // every icon starts from where it stands on screen (as `replace_items` does when
        // rows are deleted at the end of the content).
        let scroll_back = if new.is_none() && self.scroll_anim.is_none() {
            (self.scroll_y - layout.max_scroll(view_h)).max(0.0)
        } else {
            0.0
        };
        self.scroll_y -= scroll_back;
        // An icon stands at most a room's width from its own cell, before and after.
        let reach = |g: Option<&DropGap>| g.map_or(0, |g| g.n + g.own.len());
        let reach = reach(self.gap.as_ref()).max(reach(new.as_ref()));
        let near = super::render::band_range(
            &layout,
            len,
            self.scroll_y - view_h,
            self.scroll_y + scroll_back + 2.0 * view_h,
        );
        let range = near.start.saturating_sub(reach)..(near.end + reach).min(len);
        let dragged: Vec<usize> = (self.gap.iter().chain(new.iter()))
            .flat_map(|g| g.own.iter().copied())
            .filter(|i| !range.contains(i))
            .collect();
        let now = Instant::now();
        let (mut looked_at, mut gliding) = (0usize, 0usize);
        for i in range.chain(dragged) {
            looked_at += 1;
            let id = self.items[i].id;
            let c = layout.cell(i);
            let prev = self.item_motion.get(&id).copied();
            let from = prev.map_or_else(
                || self.rest_origin(i, &c, old_preview.as_ref()),
                |m| (m.x.value_at(now), m.y.value_at(now)),
            );
            let from = (from.0, from.1 - scroll_back);
            let to = match (&new, &new_preview) {
                (Some(g), Some(p)) => {
                    let pc = p.cell(g.cell_of(i));
                    (pc.x, pc.y)
                }
                _ => (c.x, c.y),
            };
            if (from.0 - to.0).abs() <= 0.5 && (from.1 - to.1).abs() <= 0.5 {
                continue;
            }
            let glide = |a: f32, b: f32| {
                self.motion
                    .tween(a, b, motion::FAST, Curve::PointToPoint, now)
            };
            let m = super::items::ItemMotion {
                x: glide(from.0, to.0),
                y: glide(from.1, to.1),
                alpha: prev.map_or(Tween::at(1.0, now), |m| m.alpha),
            };
            self.item_motion.insert(id, m);
            gliding += 1;
        }
        tracing::debug!(
            fence = %self.fence_id,
            at = ?new.as_ref().map(|g| g.at),
            cell = ?new.as_ref().map(|g| g.room),
            dragged = new.as_ref().map_or(0, |g| g.n),
            icons = len,
            looked_at,
            gliding,
            scroll_back,
            animated = self.motion.enabled(),
            "drag over a place between the icons: {}",
            if new.is_some() { "they make room there" } else { "the room closes" }
        );
        // An auto-height fence is as tall as its icons. With a room for icons of another
        // fence it grows to the height it has after the drop (its last row went out of view
        // behind a scroll bar until then), and goes back when the room closes.
        let cells = |g: Option<&DropGap>| g.map_or(len, |g| g.cells(len));
        let (cells_before, cells_now) = (cells(self.gap.as_ref()), cells(new.as_ref()));
        self.gap = new;
        if self.auto_height && cells_before != cells_now {
            tracing::debug!(
                fence = %self.fence_id,
                cells_before,
                cells_now,
                refit,
                "room for dragged icons in an auto-height fence: {}",
                if refit { "its height follows" } else { "the icons land in it, the height stays" }
            );
            if refit {
                self.queue.push(Command::DropRoomResized(self.fence_id));
            }
        }
        if gliding > 0 {
            self.frames.request();
        }
    }

    /// Updates the drop highlight state without drawing; returns (content changed, chrome
    /// changed) for the caller's own redraw.
    pub(super) fn set_drop_feedback(&mut self, spot: Option<DropSpot>) -> (bool, bool) {
        let (tab, folder, insert, wash) = match spot {
            Some(s) => (
                s.tab,
                s.folder,
                s.insert,
                // Icons of another fence dropped between these: the ring says which fence takes
                // them, the caret where.
                s.tab.is_none()
                    && s.folder.is_none()
                    && (s.insert.is_none() || !self.ole_drag)
                    && !s.self_drop
                    && !self.bare(),
            ),
            None => (None, None, None, false),
        };
        let now = Instant::now();
        let plate_before = self.plate_visible_target();
        let chrome_changed = self.drop_tab != tab;
        let content_changed = self.drop_item != folder || self.drop_hover != wash;
        let insert_moved = self.drop_insert != insert;
        self.drop_tab = tab;
        self.drop_item = folder;
        self.drop_insert = insert;
        let hold = spot.is_some_and(|s| s.tab.is_none() && (s.folder.is_some() || s.on_item));
        let room_before = self.gap.as_ref().map(|g| g.at);
        let room = self.set_drop_gap(insert, hold);
        // A new place between the icons moves the caret. Where the icons make room instead
        // there is no caret, and nothing new to draw until the room is there (its timer
        // draws it): every cell the pointer crossed drew the whole content once, 1.0 ms on a
        // fence of 1920 x 1140 px and 2.5 ms with Liquid Glass.
        let caret_idle = self.caret_alpha.target() == 0.0 && self.caret_alpha.is_done(now);
        let content_changed = content_changed
            || room_before != self.gap.as_ref().map(|g| g.at)
            || (insert_moved && !(room && caret_idle));
        if self.drop_hover != wash {
            // Fluent fade in (83 ms) / direct exit (167 ms) for the fence-wide wash + ring.
            self.drop_hover = wash;
            let (to, dur) = if wash {
                (1.0, motion::FASTER)
            } else {
                (0.0, motion::FAST)
            };
            self.drop_wash
                .retarget(to, self.anim_dur(dur), Curve::Linear, now);
        }
        // The caret's position snaps between slots (a Win32 insert mark jumps too); only its
        // alpha fades, and it keeps its last slot while fading out.
        if insert.is_some() {
            self.caret_shown = insert;
        }
        // The room the icons make says where the drop goes: the caret shows only where they
        // make none (a fence grouped by date).
        let caret_to = (insert.is_some() && !room) as u8 as f32;
        if (self.caret_alpha.target() - caret_to).abs() > f32::EPSILON {
            self.caret_alpha
                .retarget(caret_to, self.anim_dur(motion::FASTER), Curve::Linear, now);
        }
        // Own selection greys out while a foreign drag hovers anything in the fence (Explorer's
        // view is inactive then): 83 ms both ways, like the wash / caret / tab fades, so the
        // one remaining drop-feedback element no longer pops. `tick` repaints the content while
        // it runs (a tab-head hover alone changes no content flag).
        let foreign =
            !self.ole_drag && (wash || folder.is_some() || insert.is_some() || tab.is_some());
        let inactive_to = foreign as u8 as f32;
        if (self.drop_inactive.target() - inactive_to).abs() > f32::EPSILON {
            self.drop_inactive.retarget(
                inactive_to,
                self.anim_dur(motion::FASTER),
                Curve::Linear,
                now,
            );
            if !self.selected.is_empty() {
                self.content_busy = true;
                self.frames.request();
            }
        }
        if spot.is_none() {
            self.end_drag_dwell();
        }
        // A fully transparent fence shows its plate while a drag is over it.
        let chrome_changed = chrome_changed || plate_before != self.plate_visible_target();
        (content_changed, chrome_changed)
    }

    /// Stops the drag dwell timers (drag left, dropped, or ended).
    pub(super) fn end_drag_dwell(&mut self) {
        if self.drag_peek_armed {
            self.drag_peek_armed = false;
            window::kill_timer(self.hwnd, TIMER_DRAG_PEEK);
        }
        self.drag_over_tab(None);
    }

    /// A drag is over the pill of tab `tab` (None: over no pill, or the drag is gone). Resting
    /// on the pill of a tab that is not shown brings that tab up after the hover delay of
    /// 「悬停等待时间」, as the taskbar brings a window up and a browser a tab, so that what is dragged
    /// can be let go at a place in it: on a program or a folder there, or between its icons
    /// (feedback #321, #213, #286). A drop on the pill itself lands in that tab as before.
    /// The pointer moving to another pill starts the wait again.
    pub(super) fn drag_over_tab(&mut self, tab: Option<usize>) {
        let to = tab
            .and_then(|i| self.tabs.get(i))
            .map(|t| t.id)
            .filter(|id| *id != self.active && (!self.rolled_up || self.peeking));
        if to == self.drag_tab_switch {
            return;
        }
        self.drag_tab_switch = to;
        if to.is_some() {
            let ms = self.behavior.hover_open_ms();
            tracing::debug!(tab = ?tab, ms, "a drag rests on another tab: it shows after the hover delay");
            window::set_timer(self.hwnd, TIMER_DRAG_TAB, ms);
        } else {
            window::kill_timer(self.hwnd, TIMER_DRAG_TAB);
        }
    }

    /// Drag dwell bookkeeping for a drag hovering this window (called from DragEnter / DragOver
    /// after the highlights were updated): arms the rolled-fence unroll once. (A tab's pill has
    /// its own wait: `drag_over_tab`.)
    pub(super) fn update_drag_dwell(&mut self, hover_peek: bool) {
        if self.rolled_up
            && !self.peeking
            && self.roll_anim.is_none()
            && hover_peek
            && !self.drag_peek_armed
        {
            // A rolled fence is one title-bar target: any position within it keeps the dwell.
            self.drag_peek_armed = true;
            let ms = self.behavior.open_wait_ms(self.dock.is_some());
            window::set_timer(self.hwnd, TIMER_DRAG_PEEK, ms);
        }
    }

    /// Renders the selected items exactly as they are on screen into a bitmap for the shell's
    /// drag image (`DI_GETDRAGIMAGE`), with the cursor's offset into it, so the translucent copy
    /// lifts off from the icons' own places instead of popping in at the cursor (Explorer's
    /// DefView answers this way for a small selection footprint). None = let the shell use its
    /// default image — the thumbnail stack with the item-count badge — which Explorer also
    /// falls back to for more than `DRAG_IMAGE_MAX_ITEMS` items or a footprint wider / taller
    /// than `DRAG_IMAGE_MAX_DIP`, so the image never blankets the drop target. In 列表 and
    /// 详细信息 a row's picture is cut at that width (icon and the start of the name).
    pub(super) fn render_drag_image(&self) -> Option<DragImage> {
        if self.rolled_up || self.selected.is_empty() {
            return None;
        }
        let scale = self.scale();
        let (cw, ch) = self.content_size_px();
        let (width_dip, height_dip) = (cw as f32 / scale, ch as f32 / scale);
        let layout = self.layout(width_dip);
        let fixed = layout.fixed_top();
        let mut idx: Vec<usize> = self
            .selected
            .iter()
            .copied()
            .filter(|i| *i < self.items.len())
            .collect();
        idx.sort_unstable();
        // Cells in visual content DIPs, clipped to the viewport like a ListView's client area.
        let cells: Vec<(usize, CellRect)> = idx
            .iter()
            .map(|&i| {
                let c = layout.cell(i);
                let (x, w) = match layout {
                    ItemLayout::Grid(_) => (c.x, c.w),
                    // A row's picture is its first part, no wider than the limit: the whole
                    // row of a fence wider than that fell back to the shell's large card,
                    // which covered four rows around the pointer.
                    ItemLayout::Rows { .. } => (0.0, width_dip.min(DRAG_IMAGE_MAX_DIP)),
                };
                (
                    i,
                    CellRect {
                        x,
                        y: c.y - self.scroll_y + fixed,
                        w,
                        h: c.h,
                    },
                )
            })
            .filter(|(_, r)| r.y + r.h > fixed && r.y < height_dip)
            .collect();
        if cells.len() > DRAG_IMAGE_MAX_ITEMS {
            return None;
        }
        let first = cells.first()?.1;
        let (mut l, mut t, mut r, mut b) = (first.x, first.y, first.x + first.w, first.y + first.h);
        for (_, c) in &cells {
            l = l.min(c.x);
            t = t.min(c.y);
            r = r.max(c.x + c.w);
            b = b.max(c.y + c.h);
        }
        let (l, t, r, b) = (
            l.max(0.0),
            t.max(fixed),
            r.min(width_dip),
            b.min(height_dip),
        );
        let (bw, bh) = (r - l, b - t);
        if bw <= 0.0 || bh <= 0.0 || !drag_image_fits(bw, bh) {
            return None;
        }
        let (w_px, h_px) = ((bw * scale).ceil() as u32, (bh * scale).ceil() as u32);
        if w_px == 0 || h_px == 0 || w_px > 4096 || h_px > 4096 {
            return None;
        }
        // The image is anchored at the press point, not the live cursor: DI_GETDRAGIMAGE
        // arrives after the pointer has moved past the drag threshold (and mouse messages
        // coalesce), so on a 22 DIP row the cursor is often already outside the footprint;
        // the press is always inside the grabbed cell. The shell clamps the offset into the
        // bitmap, so a press outside the footprint (a selection that scrolled away from the
        // grabbed item) would make the image jump to the cursor: fall back to the shell's.
        let win = window::window_rect(self.hwnd);
        let (px, py) = self.ole_drag_press;
        let (press_x, press_y) = (win.left + px, win.top + py);
        let origin_x = win.left + self.content_x + (l * scale).round() as i32;
        let origin_y = win.top + self.content_y + (t * scale).round() as i32;
        if press_x < origin_x
            || press_x >= origin_x + w_px as i32
            || press_y < origin_y
            || press_y >= origin_y + h_px as i32
        {
            return None;
        }
        let rt = self.stack.create_render_target(w_px, h_px).ok()?;
        // The names in the picture keep the colour they have in the fence.
        let theme = self
            .material_foreground()
            .with_label_color(self.behavior.label_color.get());
        let chrome = self.chrome.clone();
        // Fresh uploads for the one-off target; the shared cache belongs to the surfaces.
        let mut bitmaps = BitmapCache::new();
        let transform = Matrix3x2 {
            m11: scale,
            m12: 0.0,
            m21: 0.0,
            m22: scale,
            m31: 0.0,
            m32: 0.0,
        };
        let keys: Vec<String> = {
            let icons = self.icons.borrow();
            cells
                .iter()
                .map(|(i, _)| &self.items[*i])
                .map(|it| it.draw_key(&icons))
                .collect()
        };
        let drawn = match &layout {
            ItemLayout::Grid(grid) => {
                let items: Vec<ItemCell<'_>> = cells
                    .iter()
                    .zip(keys.iter())
                    .map(|((i, c), key)| {
                        let item = &self.items[*i];
                        ItemCell {
                            x: c.x - l,
                            y: c.y - t,
                            w: c.w,
                            h: c.h,
                            icon_key: key,
                            icon: item.icon.as_deref(),
                            label: item.label.as_deref().unwrap_or(&item.name),
                            hover: 0.0,
                            selection: 0.0,
                            pressed: false,
                            focused: false,
                            dimmed: false,
                            failed: item.icon_failed,
                            drop_target: 0.0,
                            alpha: 1.0,
                            icon_alpha: 1.0,
                            cloud: item.cloud,
                            full_label: None,
                            label_inset: super::render::label_inset(item.label_wide),
                        }
                    })
                    .collect();
                let content = ContentDraw {
                    items: &items,
                    group_headers: &[],
                    icon_size: self.icon_size as f32 * self.zoom_icon,
                    label_lines: self.label_lines,
                    line_h: grid.metrics.line_h,
                    icon_top: grid.metrics.icon_top,
                    label_gap: grid.metrics.label_gap,
                    scrollbar: None,
                    empty_text: None,
                    empty_text_height: None,
                    empty_action: None,
                    drop_highlight: 0.0,
                    marquee: None,
                    insert_caret: None,
                    insert_caret_alpha: 0.0,
                    selection_inactive: 0.0,
                    items_bottom: f32::INFINITY,
                    plates_right: f32::INFINITY,
                    corner_mark: None,
                    // A picture drawn once, for the drag: no kept pictures of names for it.
                    names_as_text: true,
                    gliding: false,
                };
                rt.draw(|session| {
                    session.set_transform(&transform);
                    chrome.draw_content(
                        session,
                        None,
                        &theme,
                        scale,
                        &mut bitmaps,
                        bw,
                        bh,
                        &content,
                    )
                })
            }
            ItemLayout::Rows { metrics, .. } => {
                let cols = self.columns_for(width_dip);
                let rows: Vec<RowCell<'_>> = cells
                    .iter()
                    .zip(keys.iter())
                    .map(|((i, c), key)| {
                        let item = &self.items[*i];
                        RowCell {
                            y: c.y - t,
                            h: c.h,
                            icon_key: key,
                            icon: item.icon.as_deref(),
                            name: item.label.as_deref().unwrap_or(&item.name),
                            date: item.date_label.as_deref().unwrap_or(""),
                            type_name: item.type_label.as_deref().unwrap_or(""),
                            size: item.size_label.as_deref().unwrap_or(""),
                            hover: 0.0,
                            selection: 0.0,
                            pressed: false,
                            focused: false,
                            dimmed: false,
                            failed: item.icon_failed,
                            drop_target: 0.0,
                            alpha: 1.0,
                            icon_alpha: 1.0,
                            cloud: item.cloud,
                        }
                    })
                    .collect();
                let draw = RowsDraw {
                    rows: &rows,
                    group_headers: &[],
                    columns: RowColumns {
                        name_x: cols.name_x - l,
                        // The name ends with the picture.
                        name_w: cols.name_w.min((bw - (cols.name_x - l)).max(0.0)),
                        date: cols.date.map(|(x, w)| (x - l, w)),
                        type_: cols.type_.map(|(x, w)| (x - l, w)),
                        size: cols.size.map(|(x, w)| (x - l, w)),
                    },
                    icon_size: metrics.icon,
                    header_h: 0.0,
                    sort_column: None,
                    sort_descending: false,
                    header_hover: &[],
                    header_pressed: None,
                    scrollbar: None,
                    empty_text: None,
                    empty_text_height: None,
                    empty_action: None,
                    drop_highlight: 0.0,
                    marquee: None,
                    insert_caret: None,
                    insert_caret_alpha: 0.0,
                    selection_inactive: 0.0,
                    rows_bottom: f32::INFINITY,
                    plates_right: f32::INFINITY,
                    gliding: false,
                };
                rt.draw(|session| {
                    session.set_transform(&transform);
                    chrome.draw_rows(session, None, &theme, scale, &mut bitmaps, bw, bh, &draw)
                })
            }
        };
        if let Err(e) = drawn {
            tracing::debug!(error = %e, "drag image render failed; shell default used");
            return None;
        }
        let bgra = rt.read_pixels().ok()?;
        // The shell places the image at cursor - offset: with the offset taken at the press
        // point the copy lands pixel-exactly over the source, displaced by whatever the pointer
        // has moved since (a ListView's LVN_BEGINDRAG anchor).
        Some(DragImage {
            width: w_px,
            height: h_px,
            offset: (press_x - origin_x, press_y - origin_y),
            bgra,
        })
    }
}
