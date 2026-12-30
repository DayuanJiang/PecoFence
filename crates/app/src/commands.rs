//! UI-thread command queue: window handlers push commands and poke the control window; the
//! `App` drains them outside any handler, so no `RefCell` is ever borrowed re-entrantly.

use pecofence_core::{FenceId, ItemId};
use pecofence_platform::window::Window;
use pecofence_platform::{HWND, RECT, msg};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;

pub const WM_APP_COMMAND: u32 = msg::WM_APP + 1;
/// File Explorer opens up to this many selected files with Enter and none beyond that; the
/// fences ask before they open more (`Command::LaunchItems`, the item menu's 打开).
pub const MANY_OPENS: usize = 15;
/// Backspace pressed in a fence that is filtered by typing, as the text of
/// `Command::TypeFenceFilter`: the last letter in the filter box goes.
pub const BACKSPACE: &str = "\u{8}";
/// Set in the key of `Command::FilterKeyToFence` for Ctrl and Shift as they were when it was
/// pressed (Alt is `edit::KEY_ALT`): they may be up again when the command runs.
pub const KEY_CTRL: u32 = 0x4_0000;
pub const KEY_SHIFT: u32 = 0x8_0000;
/// A folder watcher queued events; `wparam != 0` asks for a desktop sync whatever the batch
/// holds (a menu verb that changed a namespace item).
pub const WM_APP_FS_CHANGED: u32 = msg::WM_APP + 2;
pub const WM_APP_TRAY: u32 = msg::WM_APP + 3;
/// The wallpaper registry key changed (worker thread → UI thread). wparam 1: a foreground
/// change (lparam the window); 2: the foreground window is on another virtual desktop.
pub const WM_APP_WALLPAPER: u32 = msg::WM_APP + 6;
/// The wallpaper reader answered (`WallpaperReader`, worker thread → UI thread).
pub const WM_APP_WALLPAPER_READ: u32 = msg::WM_APP + 30;
/// Posted by the compositor frame clock (`FrameClock`) when a fence asked for a frame.
pub const WM_APP_FRAME: u32 = msg::WM_APP + 7;
/// Posted to a fence window (from the compositor's callback thread) when its whole-window
/// fade finished; wparam = the fade generation it belongs to.
pub const WM_APP_FADE_DONE: u32 = msg::WM_APP + 8;
/// Posted to a fence window when a tab-switch cross-fade finished; wparam = generation.
pub const WM_APP_TAB_SWAP_DONE: u32 = msg::WM_APP + 9;
/// Sent to a fence window by the desktop anchor: wparam 1 = show (fade in), 0 = hide (fade
/// out, then `ShowWindow(SW_HIDE)`). The fence manages its shadow itself; returns 1.
pub const WM_APP_SET_VISIBLE: u32 = msg::WM_APP + 10;
/// Posted by a fence window to itself when another program minimized it (`WM_SIZE` with
/// `SIZE_MINIMIZED`): it restores itself once that message is done.
pub const WM_APP_UNMINIMIZE: u32 = msg::WM_APP + 25;
/// Posted to the control window after Peek's background focus handoff completes. `wparam` is
/// the dimmer HWND, so a stale completion from an earlier Peek can be ignored.
pub const WM_APP_PEEK_FOCUSED: u32 = msg::WM_APP + 11;
/// Posted by the shell (`SHChangeNotifyRegister`) when the Recycle Bin's contents or the
/// desktop namespace changed; `wparam`/`lparam` carry the notification to release.
pub const WM_APP_SHELL_CHANGED: u32 = msg::WM_APP + 12;
/// Posted by the worker that decoded another virtual desktop's wallpaper in advance.
pub const WM_APP_PREWARM_DONE: u32 = msg::WM_APP + 13;
/// A thread of the shell helper's module left something for the UI thread
/// (`ShellHost::events`, `ShellHost::changes`).
pub const WM_APP_SHELL_HOST: u32 = msg::WM_APP + 36;
/// wparam 0: the live wallpaper capture worker finished; 1: the desktop came to the front;
/// 2: fences that were hidden show again (`fences_shown_again`).
pub const WM_APP_LIVE_WALLPAPER: u32 = msg::WM_APP + 14;

/// The control window, once the App runs.
pub static CONTROL: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// Fences that were hidden show again: a live wallpaper's stream is looked at right away,
/// so their glass has the picture as it is now.
pub fn fences_shown_again() {
    let control = CONTROL.load(std::sync::atomic::Ordering::Relaxed);
    if control != 0 {
        let control = HWND(control as *mut core::ffi::c_void);
        pecofence_platform::window::post_message(control, WM_APP_LIVE_WALLPAPER, 2, 0);
    }
}
/// Sent to a fence window while another fence is dragged over it: returns the width in device
/// px of its left tab column (0 without one). Such a fence has no title row; its column takes
/// the merge drop instead, also while the fence is collapsed to it.
pub const WM_APP_TAB_RAIL: u32 = msg::WM_APP + 15;
/// The startup wallpaper worker finished after the fences went up (worker thread → UI thread).
pub const WM_APP_STARTUP_BACKDROPS: u32 = msg::WM_APP + 16;
/// The Store edition's startup switch was read on a worker (worker thread → UI thread).
pub const WM_APP_STARTUP_TASK: u32 = msg::WM_APP + 17;
/// A file in the custom themes folder changed (watcher thread → UI thread).
pub const WM_APP_THEMES_CHANGED: u32 = msg::WM_APP + 18;
/// 像桌面一样排列: the fence window takes its new shape (posted, so SetWindowRgn's own
/// messages never arrive while the view is borrowed).
pub const WM_APP_DESKTOP_SHAPE: u32 = msg::WM_APP + 19;
/// 脚本栅栏: a script run ended on its worker thread; the App collects the result.
pub const WM_APP_SCRIPT_DONE: u32 = msg::WM_APP + 20;
/// 搜索整台电脑: the Everything install ended (wParam: 1 done, 0 failed, 2 no winget).
pub const WM_APP_EVERYTHING_SETUP: u32 = msg::WM_APP + 21;
/// 对话框跳转 offer: a file dialog and an Explorer folder to offer (`dialog_jump::take_offer`).
pub const WM_APP_DIALOG_OFFER: u32 = msg::WM_APP + 22;
/// 智能栅栏: a folder read without Everything finished on its worker.
pub const WM_APP_SMART_READ: u32 = msg::WM_APP + 32;
/// 智能栅栏: a smart fence's own folder watcher saw a change (the fences wait in
/// `SmartState::changed`).
pub const WM_APP_SMART_FS: u32 = msg::WM_APP + 33;
/// A save of the configuration failed on the saver thread (`state::saver_for`); the App takes
/// the failure and says so on the tray.
pub const WM_APP_SAVE_FAILED: u32 = msg::WM_APP + 23;
/// The thread that waited for a save in an action's place is done (`App::after_save`): the
/// action goes on.
pub const WM_APP_AFTER_SAVE: u32 = msg::WM_APP + 46;
/// A save of the configuration is in its file, told by the saver thread once after
/// `state::tell_next_write` asked for it (a layout taken over from an earlier copy waits for
/// that).
pub const WM_APP_SAVE_WRITTEN: u32 = msg::WM_APP + 47;
/// The graphics device of an idle rebuild is made, told by the thread that made it
/// (`App::hand_back_gpu_memory`).
pub const WM_APP_DEVICE_AHEAD: u32 = msg::WM_APP + 48;
/// An icon's name box is on screen: a worker thread waited for Windows' next frame after the
/// box was painted (`rename::notify_when_shown`), and the fence may now draw the icon without
/// its name.
pub const WM_APP_NAME_BOX_SHOWN: u32 = msg::WM_APP + 24;
/// A mouse press anywhere while a fence is zoomed (`fence_window/zoom.rs`; lParam the screen
/// point, x in the low word and y in the high word).
pub const WM_APP_ZOOM_PRESS: u32 = msg::WM_APP + 45;
/// A worker thread has the shell's names of the icons, asked again
/// (`App::follow_extensions_setting`, `Command::NamesListed`).
pub const WM_APP_NAMES_LISTED: u32 = msg::WM_APP + 52;
/// A worker thread has Explorer's answer how many of Windows' desktop icons are selected, asked
/// at the release of a rectangle on the empty desktop (`App::ask_desktop_icons_selected`;
/// wParam the question's number, lParam the count or -1).
pub const WM_APP_ICONS_SELECTED: u32 = msg::WM_APP + 51;
/// To a fence window: a worker thread has decoded the pictures of script or plugin rows that
/// wait for them (`FenceViewState::take_script_pictures`).
pub const WM_APP_SCRIPT_PICTURE: u32 = msg::WM_APP + 50;
/// To a docked fence that a hover opened: the pointer has gone on to another strip of its edge.
pub const WM_APP_DOCK_HAND_OVER: u32 = msg::WM_APP + 53;
/// A fence is on screen with the new name its name box gave it: the box can go
/// (`rename::close_when_drawn`).
pub const WM_APP_NAME_DRAWN: u32 = msg::WM_APP + 54;

/// What a file drop does with the dropped paths (Explorer's Move / Copy / Create shortcut, the
/// effect the drop target reported).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferMode {
    Move,
    Copy,
    /// Create `.lnk` shortcuts to the paths at the destination; the originals stay.
    Link,
}

/// Where dragged icons landed on the desktop (screen px): the cursor, and the centre of each
/// icon (as far from the cursor as it was when the drag started).
#[derive(Clone, Debug, PartialEq)]
pub struct DesktopDrop {
    pub cursor: (i32, i32),
    pub centres: Vec<(ItemId, (i32, i32))>,
    /// How far below its centre the middle of an icon's picture is (px).
    pub picture_dy: i32,
    /// Let go on the bare desktop, outside every fence window (not on the icons of 「桌面」).
    pub bare: bool,
}

/// Where files of another program were let go on a fence (a real drop, not a paste): they are
/// selected there once they show, as File Explorer selects what was dropped into a window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropPlace {
    /// Let go between the icons of a 手动 fence: the display index of the icon the insertion
    /// line stood before. None = after the others.
    pub at: Option<usize>,
    /// The pointer at the release (unscrolled content DIPs of the fence's window): the icons
    /// glide in from there. None with Windows' animations off, or on another tab's pill.
    pub from: Option<(f32, f32)>,
}

#[derive(Debug)]
pub enum Command {
    /// A fence window finished a move/resize; persist its geometry.
    FenceBoundsChanged {
        fence: FenceId,
        rect: RECT,
    },
    /// The user let go of a fence they were moving (not resized, not cancelled, not merged):
    /// if it now covers another fence, it moves to the nearest free spot.
    FenceDropped(FenceId),
    ToggleRollUp(FenceId),
    /// The view button of a title row was clicked: the fence (the tab that shows) goes from
    /// icons to a list, from a list or details to icons.
    ToggleView(FenceId),
    /// A rolled title row as wide as it needs (`rollUp.compactRolled`) needs another width: a
    /// clock's time got longer or shorter (9:59 to 10:00).
    RolledWidthStale(FenceId),
    /// A double-click on the bottom edge: the height that shows every icon (适应内容大小).
    FitToContent(FenceId),
    /// A hover-peeked fence was double-clicked: keep it expanded.
    CommitExpanded(FenceId),
    /// A glide the app started for a display change reached its end (it reports no bounds):
    /// the fence fits its items there, as auto height waited while it moved.
    GlideEnded(FenceId),
    /// Open `item` from fence `from` (a folder opens in place when `from` is a navigating portal).
    /// `inside` is false when several items are opened at once: folders open in Explorer then.
    LaunchItem {
        item: ItemId,
        from: FenceId,
        inside: bool,
    },
    /// Open more than [`MANY_OPENS`] selected items of `from` at once (Enter): the app asks
    /// first, then opens each as `LaunchItem` does.
    LaunchItems {
        items: Vec<ItemId>,
        from: FenceId,
    },
    /// 以管理员身份运行 (Ctrl+Shift+Enter) on a selection: the single program, batch file or
    /// shortcut to one starts through Windows' UAC prompt; anything else is ignored.
    RunAsAdmin {
        fence: FenceId,
        items: Vec<ItemId>,
    },
    /// Move `items` into `to` (internal drag or menu). `at`: dropped between the icons of a
    /// 手动 fence, they go before that display index (counted before they arrived); None = after
    /// the others.
    MoveItems {
        items: Vec<ItemId>,
        to: FenceId,
        at: Option<usize>,
    },
    /// Internal drag dropped inside its own fence (手动 sort): place `items` before display
    /// index `index`.
    ReorderItems {
        fence: FenceId,
        items: Vec<ItemId>,
        index: usize,
    },
    /// Files dropped onto a folder item shown inside `fence` (Explorer moves them into the
    /// folder; Ctrl = copy, Alt / Ctrl+Shift = shortcut).
    DropIntoFolder {
        paths: Vec<PathBuf>,
        folder: PathBuf,
        fence: FenceId,
        mode: TransferMode,
    },
    /// An OLE drag out of a fence ended with a Move/Copy performed by a foreign target: resync
    /// the desktop right away instead of waiting for the watcher.
    DragOutFinished,
    /// Icons dragged out of a fence are held over the bare desktop at `pt` (screen px): the
    /// App notes the fence beside that point that would take them (`Behavior::drag_beside`),
    /// which the drag picture then names. Sent with `push_now` from the drop source.
    DragOverDesktop {
        pt: (i32, i32),
    },
    /// Folder portal: open a subfolder inside the portal / go one level up.
    PortalEnter {
        fence: FenceId,
        path: PathBuf,
    },
    PortalUp(FenceId),
    /// The mouse's forward button: back into the folder the last up (or back button) left.
    PortalForward(FenceId),
    /// A click on a folder fence's title glyph at its root folder: Explorer opens the folder.
    OpenPortalFolder(FenceId),
    /// The pointer came onto a fence: a folder it shows, or a folder a smart fence searches,
    /// that was renamed or deleted since is noticed now, before a click on one of its icons.
    PortalPointerIn(FenceId),
    /// The pointer left a fence window: a fence sorted by open count that kept its order
    /// while the pointer was on it takes the new one now (`App::note_opened`).
    PointerLeftFence(FenceId),
    /// Tab / Shift+Tab in fence window `from`: the keyboard moves to the next / previous
    /// fence in reading order. A null `from` is the Peek's first Tab or arrow key, which no
    /// fence received: the first fence (the last one for Shift+Tab).
    FocusNextFence {
        from: HWND,
        back: bool,
    },
    /// A fence window is being dragged over `target`'s title or left tab column (null = none):
    /// highlight it and, on a tabbed target, open the insertion gap at pointer screen point
    /// `at`.
    MergeHint {
        target: HWND,
        at: (i32, i32),
    },
    /// A fence window was dropped on another fence's title or tab column at pointer screen
    /// point `at`: merge it there as a tab, inserted at the slot under the pointer
    /// (`i32::MIN` = no pointer: appended).
    MergeFence {
        fence: FenceId,
        into: HWND,
        at: (i32, i32),
    },
    /// Details header divider dragged: persist the (修改日期, 类型, 大小) widths.
    SetColumnWidths {
        fence: FenceId,
        widths: [f32; 3],
    },
    /// Tab header clicked in `host`'s window.
    SwitchTab {
        host: FenceId,
        tab: FenceId,
    },
    /// A tab header was dragged out of its window (or the menu asked): split it into its own
    /// fence near (x, y). `from_drag` = torn off by dragging; the new window follows the pointer.
    DetachTab {
        tab: FenceId,
        x: i32,
        y: i32,
        from_drag: bool,
    },
    /// Esc / right button: restore the group's original ownership, order and geometry.
    CancelDetach {
        change: Box<pecofence_core::TabDetach>,
    },
    /// Tab header dragged along the strip (or menu 左移 / 右移): place it at index `to`.
    ReorderTab {
        host: FenceId,
        tab: FenceId,
        to: usize,
    },
    /// Internal drag dropped on the bare desktop: back to the inbox. `at`: where the icons
    /// landed, for 自由摆放 (None from a test script).
    MoveItemsToInbox {
        items: Vec<ItemId>,
        at: Option<DesktopDrop>,
    },
    /// 自由摆放: the 「桌面」 fence gave icons other cells than their saved ones (new icons, or
    /// ones moved off a fence or into a smaller work area): save what its latest pass placed
    /// for this monitor setup.
    DesktopCellsPlaced {
        fence: FenceId,
    },
    /// 像桌面一样排列: the icons of 「桌面」 that glided or faded out are at rest; its window,
    /// which reached to them meanwhile, fits its cells again.
    DesktopIconsAtRest,
    /// Files are about to appear on the desktop that were let go at `pt` of the bare desktop
    /// (screen px): their icons go to the cell there, as what the desktop's menu makes goes
    /// under the right-click. Known for a drag out of a fence that ended there with a copy or
    /// a shortcut (Ctrl, Alt: Explorer makes the new file); `guessed` for a drag out of
    /// another program, which is only heard as a mouse release over the bare desktop
    /// (`watch_desktop_drops`) and stands for a few seconds.
    NewDesktopIconsAt {
        pt: pecofence_platform::POINT,
        guessed: bool,
    },
    /// Files dropped from Explorer onto a fence with the effect the drop reported (Explorer's
    /// modifier table: Ctrl copy, Alt / Ctrl+Shift shortcut, otherwise move).
    ExternalDrop {
        paths: Vec<PathBuf>,
        to: FenceId,
        mode: TransferMode,
        /// Some for files let go on the fence with the mouse (`DropPlace`); None for a paste.
        place: Option<DropPlace>,
    },
    /// A link dragged from a browser onto a fence: create an Internet Shortcut (.url) like
    /// Explorer does, and file it into `to` (or write it into `folder`, the folder item it was
    /// dropped on).
    ExternalUrlDrop {
        url: String,
        name: Option<String>,
        to: FenceId,
        folder: Option<PathBuf>,
        /// Where it was let go on the fence (`DropPlace`).
        place: Option<DropPlace>,
    },
    /// Files, a text or a link dropped on plugin fence `fence` (its plugin takes them), on its
    /// row `row`, or at `point` of its web page (DIPs): its `drop` event.
    PluginDrop {
        fence: FenceId,
        paths: Vec<PathBuf>,
        text: Option<String>,
        url: Option<String>,
        row: Option<usize>,
        point: Option<(f32, f32)>,
    },
    /// A drag out of a row (its id `row`) of plugin fence `fence` ended; `dropped`: a target
    /// took it.
    PluginDragEnded {
        fence: FenceId,
        row: Option<String>,
        dropped: bool,
    },
    /// A drop onto `to` was handed to the shell's folder drop target (Outlook mail, a
    /// Start-menu app): the portals show what landed in their folders; `landed` are the desktop
    /// entries a virtual fence's drop created, to be filed into `to`. `on_desktop`: the drop
    /// went to the desktop folder (a virtual fence), so what the shell writes there a moment
    /// later goes into `to` too.
    ShellDrop {
        to: FenceId,
        landed: Vec<PathBuf>,
        on_desktop: bool,
        /// The files are still to come: the shell is moving them now, or the source writes
        /// them itself after the drop (FileZilla, WinSCP, `dragdrop::files_end_with_drop`).
        /// What is new on the desktop from here on goes into `to`.
        downloads: bool,
        /// Where it was let go on the fence (`DropPlace`).
        place: Option<DropPlace>,
    },
    /// Right-click on the Details header: column visibility menu at screen coordinates.
    HeaderMenu {
        fence: FenceId,
        x: i32,
        y: i32,
    },
    /// Ctrl+C / Ctrl+X: the shell's copy / cut verb on the selection (cut items draw dimmed).
    ClipboardVerb {
        fence: FenceId,
        items: Vec<ItemId>,
        cut: bool,
    },
    /// Ctrl+V / menu 粘贴: the clipboard's files land in `fence` (its folder for a portal).
    Paste {
        fence: FenceId,
    },
    /// Ctrl+Shift+N: 新建文件夹 in `fence`.
    NewFolder {
        fence: FenceId,
    },
    /// Ctrl+wheel over the item area: step the active tab's icon size (Explorer/Fences habit).
    StepIconSize {
        fence: FenceId,
        larger: bool,
    },
    /// Alt+Enter / menu: open the shell Properties sheet for the selection.
    ItemProperties {
        fence: FenceId,
        items: Vec<ItemId>,
    },
    /// F5: re-read this fence's contents (desktop or portal folder) and its icons.
    RefreshFence(FenceId),
    /// Context menu on a fence's title/background at screen coordinates.
    FenceMenu {
        fence: FenceId,
        x: i32,
        y: i32,
    },
    /// The right button went down on an item: its menu is asked for now, and [`Self::ItemMenu`]
    /// shows it at the release. The fields are those of `ItemMenu`.
    ItemMenuPressed {
        items: Vec<ItemId>,
        lead: ItemId,
        x: i32,
        y: i32,
    },
    /// Context menu on an item at screen coordinates.
    ItemMenu {
        fence: FenceId,
        items: Vec<ItemId>,
        /// The item under the pointer or with the keyboard focus, when it is one of `items`.
        lead: Option<ItemId>,
        x: i32,
        y: i32,
        /// Asked for with the keyboard (the Menu key, Shift+F10): the keys that follow are
        /// for the menu.
        keys: bool,
    },
    RenameFence {
        fence: FenceId,
        title: String,
    },
    /// A fence just made has faded in: its title opens for editing
    /// (`FenceWindow::rename_after_fade_in`).
    BeginFenceRename(FenceId),
    /// F2 while the pointer is on a fence's title row: its name box opens, as 「重命名」 in
    /// its menu does.
    EditFenceName(FenceId),
    /// F2, a second click on an item's name, or a new item: open the inline rename popup.
    /// `selection` (F2): it names the other selected items too (`App::rename_items`).
    RenameItem {
        fence: FenceId,
        item: ItemId,
        selection: bool,
    },
    /// The rename popup committed a new display name for an item (file gets renamed), and for
    /// `rest`, the others of the selection it was opened for.
    /// `restore_focus` holds the fence of the item when the popup had the keyboard as it
    /// closed (Enter, or the view scrolling under it), else None (a click elsewhere).
    RenameItemCommit {
        item: ItemId,
        rest: Vec<ItemId>,
        name: String,
        restore_focus: Option<FenceId>,
    },
    /// The item rename popup closed without committing (Esc, another name box opening).
    /// `restore_focus`: it had the keyboard as it closed.
    ItemRenameCancelled {
        fence: FenceId,
        item: ItemId,
        restore_focus: bool,
    },
    /// Enter in the rename popup with a name holding a reserved character: the editor stays
    /// open, the App says why.
    RenameItemInvalid,
    /// Enter in the rename popup of an item with any other name: the App closes the popup
    /// (which commits), or keeps it open and says why under it (another file has the name).
    RenameItemEnter {
        item: ItemId,
        name: String,
    },
    /// Close the open inline rename popup (the view scrolled under it): commit or cancel.
    EndItemRename {
        commit: bool,
    },
    /// Delete key: hand the selection to the shell's delete (Recycle Bin, confirmations).
    /// `permanent` = Shift held (Explorer's Shift+Delete skips the Recycle Bin).
    DeleteItems {
        fence: FenceId,
        items: Vec<ItemId>,
        permanent: bool,
    },
    /// A composition surface reported `DXGI_ERROR_DEVICE_REMOVED`: rebuild the render stack.
    DeviceLost,
    /// The name box over this fence's title, or the editor of this note, closed while it had
    /// the keyboard (Enter or Esc): the fence takes the keyboard, so the next key reaches it
    /// and not the taskbar.
    FocusFence(FenceId),
    DeleteFence(FenceId),
    /// 「新建栅栏」 in Windows' desktop menu, chosen in the Store edition (`crates/deskmenu`).
    NewFenceFromDesktopMenu,
    NewFence {
        x: i32,
        y: i32,
    },
    /// 便签与待办: a new note fence near the screen point (tray / fence menu, settings page).
    NewNote {
        x: i32,
        y: i32,
    },
    /// 时钟: a new clock fence near the screen point (none while the desktop has one).
    NewClock {
        x: i32,
        y: i32,
    },
    /// 网页层: the window of this host fence shows a web plugin: start its page.
    StartWebFence(FenceId),
    /// 网页层: a page's `pf.*` call (`App::web_call`), answered to that page.
    WebCall {
        page: std::rc::Weak<crate::web_plugin::WebFence>,
        id: serde_json::Value,
        call: String,
        args: serde_json::Value,
    },
    /// 网页层: a page loads anew by itself (`location.reload()`, another page of its own): it is
    /// made again at `uri`.
    WebPageReload {
        page: std::rc::Weak<crate::web_plugin::WebFence>,
        uri: String,
    },
    /// 网页层: a page shows a web notification (`notify`): PecoFence's corner card, as `pf.notify`.
    WebNotification {
        fence: FenceId,
        title: String,
        body: String,
    },
    /// 网页层: a page's browser or render process ended, or the page hung.
    WebPageFailed {
        page: std::rc::Weak<crate::web_plugin::WebFence>,
        failure: crate::web_plugin::Failure,
    },
    /// 新建智能栅栏… (`fence` None; the new fence goes near the screen point) or 编辑条件… of a
    /// smart fence: the smart fence editor.
    OpenSmartEditor {
        fence: Option<FenceId>,
        x: i32,
        y: i32,
        by: &'static str,
    },
    /// Everything answered a smart fence's search (`WM_COPYDATA` to the control window).
    SmartResults {
        kind: usize,
        bytes: Vec<u8>,
    },
    /// Ctrl+F or 筛选… opens the filter box.
    OpenFenceFilter(FenceId),
    /// Text typed in a fence without Ctrl+F: its filter box opens with it, or goes on with the
    /// filter the fence has. Empty: an input method needs the box before its first letter.
    /// [`BACKSPACE`]: the last letter goes.
    TypeFenceFilter(FenceId, String),
    /// A key pressed in the filter box that is for the icons (`filter_box::on_key`): the fence
    /// takes the keyboard, then the key (0: the keyboard alone).
    FilterKeyToFence(FenceId, u32),
    /// Enter in a box opened by typing: the selected match opens and the filter goes.
    AcceptFenceFilter(FenceId),
    /// The keyboard may have left a fence that is filtered by typing (`App::watch_typed_filter`).
    WatchTypedFilter,
    /// The filter box's text changed (empty: no filter).
    FenceFilterText {
        fence: FenceId,
        text: String,
    },
    /// The filter box closed (the filter stays as typed).
    FenceFilterClosed(FenceId),
    /// Esc in a filtered fence, or 清除筛选 in its menu: the fence shows everything again.
    ClearFenceFilter(FenceId),
    /// A click on a note's text: open its editor, the caret at that place of the text
    /// (UTF-16 units).
    EditNote {
        fence: FenceId,
        caret: Option<usize>,
    },
    /// A click on a to-do's check box in a note.
    ToggleNoteLine {
        fence: FenceId,
        line: usize,
    },
    /// A to-do of a note was dragged from line `from` to line `to` of its text.
    MoveNoteLine {
        fence: FenceId,
        from: usize,
        to: usize,
    },
    /// A click on a web address in a note's text (not while it is edited): its line and its
    /// start in the line's text (UTF-16 units).
    OpenNoteLink {
        fence: FenceId,
        line: usize,
        start: usize,
    },
    /// 脚本栅栏: a click on a clickable row of the script's output.
    ScriptRowClicked {
        fence: FenceId,
        /// The row or cell as the window had it: the app looks it up in its newest rows.
        target: crate::fence_window::ScriptTarget,
        /// Where a slider was pressed or dragged to, 0 to 1.
        fraction: Option<f32>,
        /// Sent while a slider is dragged: only a script that keeps running gets these.
        dragging: bool,
        /// The second click of a double-click: the row's `dblaction=` runs.
        double: bool,
    },
    /// A plugin fence: the button was let go on a row or cell that a new view no longer has;
    /// the press does nothing.
    ScriptPressCancelled {
        fence: FenceId,
    },
    /// 脚本栅栏: the pictures of the new rows of `fence` that the app keeps aside are decoded
    /// (`serial`: the number `FenceWindow::prepare_script_pictures` gave the wait).
    ScriptPicturesReady {
        fence: FenceId,
        serial: u32,
    },
    /// A script fence's content turned to light text or back (the wallpaper behind it, the
    /// theme): its light plugin's `pf.theme` follows.
    FenceInkChanged {
        fence: FenceId,
        light_text: bool,
    },
    /// A plugin fence's text box closed: its text (None after Esc in a one-line box), and
    /// whether a box of several lines was left with Ctrl+Enter.
    PluginLineClosed {
        fence: FenceId,
        target: crate::fence_window::ScriptTarget,
        text: Option<String>,
        submit: bool,
    },
    /// A plugin fence: the button went down on (`up`: came up after a press on) the row, cell,
    /// piece or drawn shape `target`; `at`: the pointer from the target's top left (DIPs);
    /// `keys`: Ctrl, Shift and Alt held.
    PluginPointer {
        fence: FenceId,
        target: crate::fence_window::ScriptTarget,
        up: bool,
        at: (f32, f32),
        keys: [bool; 3],
    },
    /// A plugin fence that has the keyboard: a key went down that PecoFence does not keep for
    /// itself (the DOM's `keydown`). `keys`: Ctrl, Shift and Alt held; `repeat`: the key is
    /// held down.
    PluginKey {
        fence: FenceId,
        key: String,
        keys: [bool; 3],
        repeat: bool,
    },
    /// A plugin fence: the fence's menu opens on the row with this id (the DOM's `contextmenu`).
    PluginContextMenu {
        fence: FenceId,
        row: Option<String>,
    },
    /// A plugin fence: the user dragged a `draggable` row to stand before another row of its
    /// siblings (None: at their end).
    PluginReorder {
        fence: FenceId,
        target: crate::fence_window::ScriptTarget,
        before: Option<crate::fence_window::ScriptTarget>,
    },
    /// A plugin fence's open text box: its text changed under the user's hands (sent for a
    /// plugin that listens to `input`).
    PluginLineTyped {
        fence: FenceId,
        target: crate::fence_window::ScriptTarget,
        text: String,
    },
    /// A plugin fence: the text box of row `row`, which stands inside a container, may stand
    /// elsewhere now (the content's width or the scale changed): its open editor closes, with
    /// its text.
    PluginLineMoved {
        fence: FenceId,
        row: usize,
    },
    /// A plugin fence's box that is typed in on the fence: its menu (撤销, 剪切, 复制, 粘贴,
    /// 全选) opens at screen point `at`.
    PluginBoxMenu {
        fence: FenceId,
        at: (i32, i32),
    },
    /// A press in a fence while a box of another fence is typed in: that box closes with its
    /// text (a clock or a script fence takes no keyboard, so the box's fence hears nothing).
    EndPluginBox,
    /// A plugin fence: the pointer went onto row `row`, which tells its plugin (`hover:
    /// "event"`), or (None) off such a row. The row as the window had it: the app looks it up
    /// in its newest rows, as a click's.
    PluginHover {
        fence: FenceId,
        row: Option<crate::fence_window::ScriptTarget>,
    },
    /// A plugin fence: whole notches of the wheel over a `wheel: true` row or cell (`target`,
    /// as the window had it), positive away from the user.
    PluginWheel {
        fence: FenceId,
        target: crate::fence_window::ScriptTarget,
        steps: i32,
    },
    /// A click on the row under a fence's empty-state text (a smart fence that needs
    /// Everything: 「启动 Everything」 / 「安装 Everything」).
    EmptyActionClicked {
        fence: FenceId,
    },
    /// The note editor holds this text and selection now (UTF-16 units, line breaks `\n`;
    /// the caret is at `active`): the note's fence draws them.
    NoteEditState {
        fence: FenceId,
        text: String,
        anchor: usize,
        active: usize,
    },
    /// The caret of the note being edited shows or hides (its blink).
    NoteCaretBlink {
        fence: FenceId,
        on: bool,
    },
    /// The mouse in the text of the note being edited: the caret goes to `offset` (`extend`
    /// keeps the other end of the selection, `word` takes the word there).
    NoteCaret {
        fence: FenceId,
        offset: usize,
        extend: bool,
        word: bool,
    },
    /// Up or Down in the note editor: the caret goes one line on screen up (`dir` < 0) or
    /// down, as the fence wraps the text.
    NoteCaretLine {
        fence: FenceId,
        dir: i8,
        extend: bool,
    },
    /// A right-click in the text of the note being edited: the editor's own text menu opens
    /// at this screen point.
    NoteEditMenu {
        x: i32,
        y: i32,
    },
    /// A press in a fence window while a note editor is open: the editor saves and closes
    /// (a tool fence takes no focus, so the editor would not notice the click).
    EndNoteEdit,
    /// The note editor closed with this text.
    NoteEdited {
        fence: FenceId,
        text: String,
    },
    /// Offer a fence with these screen bounds (a desktop marquee that touched no fence).
    NewFenceRect(RECT),
    /// 「桌面」's "+N" mark was clicked: these icons found no cell on the screen and go into a
    /// new fence.
    DesktopSpillClicked {
        items: Vec<ItemId>,
    },
    /// The buttons that offer were clicked, or went away.
    MarqueeOffer(crate::marquee_offer::OfferEvent),
    /// A press / drag / release on the empty desktop: selects the fences the marquee touches.
    DesktopMarquee(crate::anchor::MarqueeEvent),
    /// A click elsewhere ended the desktop fence selection.
    ClearFenceSelection,
    /// Esc in a fence whose icons wait on the clipboard after Ctrl+X: the cut is taken back.
    CancelCut,
    /// A press in the fence window `except` ends the icon selection of every other fence.
    EndItemSelection {
        except: HWND,
    },
    /// Peek hotkey: float all fences above the current windows (again = end).
    TogglePeek,
    /// End the peek; the reason (a fixed text) goes to the log.
    EndPeek(&'static str),
    /// A window of the Peek (the search box, a dimmer) lost the keyboard to a window of another
    /// thread, which Windows does not name with the message (`App::peek_keyboard_left`).
    PeekKeyboardLeft,
    /// A file drag out of a fence started: during a Peek the dimmer fades away while it runs.
    PeekDragStarted,
    /// That drag ended; `elsewhere`: it was dropped on another program's window, which ends a
    /// Peek. Otherwise (cancelled, or dropped on a fence or the desktop) the dimmer comes back.
    PeekDragEnded {
        elsewhere: bool,
    },
    /// A drag out of a fence during a Peek is let go over another program's window (sent at
    /// the release, before that window takes the drop). The window may ask a question while our
    /// thread waits for its answer (File Explorer's 「替换或跳过文件」, #238): the Peek ends at
    /// once, so its dimmer and the floating fences do not cover the question.
    PeekDropElsewhere,
    /// A mouse button went down in a fence during a Peek while the search box had the keyboard
    /// (feedback #240) or no window had it: the keyboard goes to the dimmer, which hands the
    /// keys a fence uses (Delete, F2, Ctrl+C / X / V, Enter, the arrows) on to that fence.
    PeekKeysToFence,
    /// Text typed during a Peek while the search box did not have the keyboard: opens the
    /// box with it, or adds it to the box, which takes the keyboard.
    PeekSearchType(String),
    /// The Peek search box text changed.
    PeekSearchChanged,
    /// The box of a search that ended has faded out: it can be dropped.
    PeekSearchFaded,
    /// Up / Down in the search box: highlight the previous (-1) or next (+1) match.
    PeekSearchStep(i32),
    /// PageUp / PageDown in the search box: highlight the row this many pages up (-1) or down
    /// (+1), stopping at the ends; `i32::MIN` / `i32::MAX`: the first / last row (Home / End).
    PeekSearchPage(i32),
    /// The wheel over the search list: scroll it by this many rows (down is positive).
    PeekSearchScroll(i32),
    /// Enter in the search box: open the highlighted match.
    PeekSearchOpen,
    /// A click on a row of the search list, or its Ctrl+digit: open that row.
    PeekSearchOpenRow(usize),
    /// Ctrl+Enter in the search box: open the folder holding the highlighted match.
    PeekSearchOpenFolder,
    /// Right (caret at the end), Ctrl+O, the menu key or Shift+F10 in the search box: the
    /// highlighted match's actions, under its row.
    PeekSearchActions,
    /// A right-click on a row of the search list: highlight it and show its actions at the
    /// pointer (`x`, `y`: screen pixels).
    PeekSearchRowMenu {
        row: usize,
        x: i32,
        y: i32,
    },
    /// Everything answered a search query (`WM_COPYDATA` to the search box).
    EverythingResults {
        kind: usize,
        bytes: Vec<u8>,
    },
    ApplyRulesNow,
    OpenSettings,
    /// Settings window on the 「栅栏」 page with this fence selected.
    OpenOptionsForFence(FenceId),
    RedrawAll,
    /// Leave; the reason (a fixed text) goes to the log.
    Quit(&'static str),
    /// A window was destroyed (unregister).
    WindowGone(HWND),
    /// The browser process of Settings or of the smart fence editor (the window) ended: its
    /// page is loaded again in the same window (`App::host_browser_gone`).
    HostBrowserGone(HWND),
    /// The settings window became the active window (back from Windows' Startup page, say).
    SettingsActivated,
    /// A retired fence window (deleted / merged) finished fading out: destroy it now.
    FadeOutDone(HWND),
    /// A tool fence's window was shown, hidden, rolled up or opened: its plugin learns it.
    ToolShownChanged,
    /// A menu started in this window of another program (`dnd::watch_desktop_drops`).
    MenuStarted(HWND),
    /// The user clicked a fence: bring it above the other fences.
    RaiseFence(HWND),
    /// A hover peek (or a file drag resting on its title) opened a rolled fence: above the
    /// other fences while it is open (#197).
    RaiseForHover(HWND),
    /// The pointer came back to a fence before its hover expansion rolled up.
    ResumeHoverFront(HWND),
    /// That peek rolled it up again: back to its place among the other fences.
    EndHoverRaise(HWND),
    /// End the temporary placement above normal windows when the fence leaves the top edge.
    EndHoverFront(HWND),
    /// The pointer rested at the edge of the screen over the strip of this docked fence.
    DockEdgeRested(FenceId),
    /// A docked fence was shown or hidden.
    DockedShown,
    RolledFrontChanged,
    /// A zoom ended (`fence_window/zoom.rs`): the fence's auto height, which waited, is
    /// measured again.
    ZoomEnded(FenceId),
    /// The icons of an auto-height fence made room for dragged icons of another fence, or
    /// that room closed (`DropGap`): the window is as tall as its icons with the room
    /// (`App::follow_drop_room`; the layout keeps the fence's own height).
    DropRoomResized(FenceId),
    /// A plugin fence made from the plugin list or a menu drew its first rows: its height
    /// becomes theirs and 16 DIPs more (the height in px). The fence is the one its window
    /// shows; a window with several tabs sends none.
    FirstRowsDrawn(FenceId, i32),
    /// Details-view header click: sort by that column (again = reverse).
    SortColumn {
        fence: FenceId,
        sort: pecofence_core::SortMode,
    },
    /// WebView2 answered the settings window or the smart fence editor (its environment, a
    /// window's controller): `App::load_hosts` goes on.
    BrowserStep,
    /// JSON message from the settings page.
    SettingsMessage(String),
    /// The thread that asked the shell for the icons' names is done
    /// (`App::follow_extensions_setting`).
    NamesListed,
    /// JSON message from the smart fence editor's page.
    EditorMessage(String),
    /// The rating notice was clicked or went away (see `notice.rs`).
    Notice(isize, crate::notice::NoticeEvent),
    /// F6 in fence window `from` (null: in the Peek, before a fence has the keys): the
    /// keyboard goes to the card on screen, if there is one.
    CardKeys {
        from: HWND,
    },
    /// F6 or Esc on the card that has the keyboard, or it was closed by a key: the keyboard
    /// goes back where it came from.
    CardKeysBack,
    /// Ctrl+Z in a fence (see `app/undo.rs`).
    Undo,
}

#[derive(Clone)]
pub struct CommandQueue {
    queue: Rc<RefCell<VecDeque<Command>>>,
    control: Rc<RefCell<Option<HWND>>>,
}

impl CommandQueue {
    pub fn new() -> Self {
        Self {
            queue: Rc::new(RefCell::new(VecDeque::new())),
            control: Rc::new(RefCell::new(None)),
        }
    }

    pub fn attach(&self, control: &Window) {
        *self.control.borrow_mut() = Some(control.hwnd());
    }

    pub fn push(&self, cmd: Command) {
        self.queue.borrow_mut().push_back(cmd);
        if let Some(h) = *self.control.borrow() {
            // SAFETY-free: PostMessage through the platform wrapper.
            pecofence_platform::window::post_message(h, WM_APP_COMMAND, 0, 0);
        }
    }

    /// Like [`Self::push`], and runs the queue now (a sent message instead of a posted one):
    /// for the moment before a call that keeps the thread waiting without dispatching posted
    /// messages. Only from a window handler that holds no borrow of the App or a fence view;
    /// while the App is busy the command waits in the queue as with `push`.
    pub fn push_now(&self, cmd: Command) {
        self.queue.borrow_mut().push_back(cmd);
        if let Some(h) = *self.control.borrow() {
            pecofence_platform::window::send_message(h, WM_APP_COMMAND, 0, 0);
        }
    }

    pub fn drain(&self) -> Vec<Command> {
        self.queue.borrow_mut().drain(..).collect()
    }
}
