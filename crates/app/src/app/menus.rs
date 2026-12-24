//! Popup menus (tray, item, fence, details header) and their command ids.

use super::tools::TOOL_MENU_ENTRIES;
use super::*;
use crate::layout::ICON_SIZE_PRESETS;
use crate::shell_host::{
    Asked, BUILD_LIMIT, Built, EXPAND_LIMIT, Event, MenuId, ShellHost, Without,
};
use pecofence_ipc::shell::Entry;
use pecofence_platform::tray::MenuRow;

// Tray / menu command ids.
const CMD_TOGGLE_FENCES: u32 = 1;
const CMD_NEW_FENCE: u32 = 2;
const CMD_APPLY_RULES: u32 = 3;
const CMD_SETTINGS: u32 = 4;
const CMD_REPAIR_ICONS: u32 = 5;
const CMD_HIDE_ICONS_AGAIN: u32 = 6;
const CMD_FEEDBACK: u32 = 7;
const CMD_EXIT: u32 = 9;
const CMD_PEEK: u32 = 10;
const CMD_WINDOWS_DESKTOP: u32 = 15;
/// 新建便签 (tray menu; only while 小工具 is on).
const CMD_NEW_NOTE: u32 = 16;
/// The tray's 新建小工具: 20 and the `TOOL_MENU_ENTRIES` - 1 ids after it (see
/// `App::add_new_tool`).
const CMD_NEW_TOOL: u32 = 20;
/// Tray 「在桌面显示文件夹」 entries: 11..=14 (see `App::show_folder_submenu`).
const CMD_SHOW_FOLDER: u32 = 11;
/// The tray's 新建智能栅栏…: the smart fence editor for a new fence.
const CMD_NEW_SMART: u32 = 30;
/// 「更新到 0.3.3」 while a newer version is known.
const CMD_UPDATE: u32 = 31;
/// 「恢复右键菜单里的 Windows 菜单项」, while they are off after three ends of the shell helper.
const CMD_WINDOWS_MENU_ON: u32 = 32;
const CMD_ITEM_OPEN: u32 = 100;
const CMD_ITEM_LOCATION: u32 = 101;
/// Canonical verb of Windows' 打开文件所在的位置 on a shortcut (its target's folder).
const SHELL_VERB_TARGET_LOCATION: &str = "opencontaining";
/// Windows' 共享, a button of the command row in Windows 11's look.
const SHELL_VERB_SHARE: &str = "Windows.ModernShare";
/// Windows' entries of a shortcut's menu that look up its program: 打开文件所在的位置 and
/// 添加到收藏夹 (measured for GitHub #244; `run_hidden_in_explorer`).
const VERBS_THAT_NEED_THE_TARGET: [&str; 2] = [SHELL_VERB_TARGET_LOCATION, "pintohomefile"];
const CMD_ITEM_PROPERTIES: u32 = 102;
const CMD_ITEM_TO_INBOX: u32 = 103;
const CMD_ITEM_PORTAL: u32 = 104;
const CMD_ITEM_RENAME: u32 = 105;
const CMD_ITEM_DELETE: u32 = 106;
const CMD_ITEM_EMPTY_BIN: u32 = 107;
/// 剪切 / 复制 of our own: Windows' rows of these verbs choose them, and a menu without
/// Windows' part has rows of ours for them.
const CMD_ITEM_CUT: u32 = 111;
const CMD_ITEM_COPY: u32 = 112;
/// 以管理员身份运行: one program, batch file or management console, or a shortcut to it, through
/// Windows' UAC prompt.
const CMD_ITEM_RUNAS: u32 = 119;
/// 像桌面一样排列 and 栅栏选项… in the item menu of the arranged 「桌面」 fence, whose own fence
/// menu is out of reach (its window is only the icon cells).
const CMD_ITEM_DESKTOP_LAYOUT: u32 = 108;
const CMD_ITEM_FENCE_OPTIONS: u32 = 109;
/// 自由摆放 in the item menu of the arranged 「桌面」 fence, below 像桌面一样排列.
const CMD_ITEM_FREE_PLACEMENT: u32 = 118;
/// 以后把 .pdf 文件都放到这里: an extension rule to this fence.
const CMD_ITEM_EXT_RULE: u32 = 110;
const CMD_FENCE_OPEN_FOLDER: u32 = 332;
/// 排序方式 in the menu of an icon of a 「桌面」 arranged like the desktop: the rows of the fence
/// menu's submenu in the same order (`CMD_FENCE_SORT_MANUAL` + n is this + n). Below
/// `CMD_ITEM_MOVE_BASE`, whose rows go on for a thousand fences.
const CMD_ITEM_SORT_FIRST: u32 = 130;
const CMD_ITEM_SORT_LAST: u32 =
    CMD_ITEM_SORT_FIRST + (CMD_FENCE_SORT_DESCENDING - CMD_FENCE_SORT_MANUAL);
const CMD_ITEM_MOVE_BASE: u32 = 200;

/// Windows' part of an icon menu or of Peek's, built by the shell helper: its name there, the
/// verbs whose rows are PecoFence's own business (the command each chooses; 0: the row stays
/// out, an entry of ours stands for it), and the verb of each entry of the build.
pub(super) struct ShellPart {
    pub id: MenuId,
    own: Vec<(&'static str, u32)>,
    verbs: Vec<(u32, String)>,
}

impl ShellPart {
    /// Windows' entries for `entries` as rows of `menu`, where its next item would go.
    pub fn add(
        menu: &PopupMenu,
        id: MenuId,
        entries: &[Entry],
        own: Vec<(&'static str, u32)>,
    ) -> Self {
        menu.set_rows(0, &shell_rows(entries, &own));
        // What Windows' part has, without its texts: a report of a missing row starts here.
        tracing::debug!(
            verbs = ?entries.iter().filter(|e| !e.separator).map(|e| (&e.verb, e.sub.is_some())).collect::<Vec<_>>(),
            "item menu: Windows' part, by verb and whether it opens a submenu"
        );
        let verbs = entries.iter().map(|e| (e.id, e.verb.clone())).collect();
        Self { id, own, verbs }
    }

    /// The canonical verb of the Windows entry `cmd`, empty when it has none.
    pub fn verb(&self, cmd: u32) -> &str {
        let found = self.verbs.iter().find(|(id, _)| *id == cmd);
        found.map_or("", |(_, verb)| verb.as_str())
    }
}

/// Whether the Windows entry that returned was 固定到“开始” or its opposite and Windows refused
/// it (`denied`: 0x80070005), which it does to every program but Explorer.
pub(super) fn start_pin_refused(verb: Option<&str>, denied: bool) -> bool {
    denied
        && verb.is_some_and(|v| {
            v.eq_ignore_ascii_case("PinToStartScreen")
                || v.eq_ignore_ascii_case("UnpinFromStartScreen")
        })
}

/// Windows' rows as a menu takes them. A row with a verb of `own` chooses that command of
/// ours in Windows' place, with Windows' text and icon, or stays out (command 0). A row its
/// extension draws itself shows its text and icon, and stays out when it has no text.
/// Separators at the ends and doubled ones go: the part lies between separators of our own.
fn shell_rows(entries: &[Entry], own: &[(&'static str, u32)]) -> Vec<MenuRow> {
    let mut rows: Vec<MenuRow> = Vec::new();
    // Windows' own rows without a picture get one from the icon font where the menu has
    // Windows 11's look, whose rows have one each.
    let w11 = pecofence_platform::tray::windows_11_menus();
    for (i, e) in entries.iter().enumerate() {
        let ours = own
            .iter()
            .find(|(verb, _)| e.verb.eq_ignore_ascii_case(verb));
        if ours.is_some_and(|(_, cmd)| *cmd == 0)
            || (e.drawn && e.text.is_empty())
            || (e.separator && rows.last().is_none_or(|r| r.separator))
        {
            continue;
        }
        // 创建快捷方式 stood with 删除 and 重命名, which are buttons there: it joins the rows above.
        if w11 && e.verb.eq_ignore_ascii_case("link") && rows.last().is_some_and(|r| r.separator) {
            rows.pop();
        }
        // 发送到 has no verb; it is the submenu before 剪切.
        let next = || entries[i + 1..].iter().find(|e| !e.separator);
        let send_to = |e: &Entry| {
            e.verb.is_empty() && e.sub.is_some() && next().is_some_and(|n| n.verb == "cut")
        };
        let glyph = match w11 {
            true if send_to(e) => Some(glyph::SEND),
            true => glyph::of_verb(&e.verb),
            false => None,
        };
        // Windows' own picture of such a row (共享) is the one of its classic menu.
        let icon = e.icon.as_ref().filter(|_| glyph.is_none());
        rows.push(MenuRow {
            id: ours.map_or(e.id, |(_, cmd)| *cmd),
            text: e.text.clone(),
            separator: e.separator,
            grey: e.grey,
            checked: e.checked,
            radio: e.radio,
            default: e.default,
            icon: icon.and_then(|p| Some((p.w, p.h, p.pixels()?))),
            glyph,
            mark: e.mark,
            sub: e.sub.as_ref().map(|s| (s.id, shell_rows(&s.entries, &[]))),
        });
    }
    if rows.last().is_some_and(|r| r.separator) {
        rows.pop();
    }
    rows
}

/// The open icon menu or Peek's menu with a Windows part. The App is busy in the menu until
/// it closes, so what happens to that part meanwhile is done from here.
struct LiveMenu {
    host: Rc<RefCell<ShellHost>>,
    popup: Rc<PopupMenu>,
    id: MenuId,
    own: Vec<(&'static str, u32)>,
}

thread_local! {
    static LIVE_MENU: RefCell<Option<LiveMenu>> = const { RefCell::new(None) };
}

/// A submenu of Windows' part of the open menu opens (发送到, 打开方式): the rows the helper
/// has for it now. One grey row when it does not answer within `EXPAND_LIMIT` (a short
/// wait: the menu does not stand still for a slow extension), and when it has no row yet
/// (发送到 gets its rows in the half second after): Windows does not open a submenu without a
/// row. Rows that come later arrive through `live_menu_changes`, the late answer's too.
fn live_submenu_opens(sub: u32) {
    LIVE_MENU.with(|live| {
        let Ok(live) = live.try_borrow() else { return };
        let (Some(live), started) = (live.as_ref(), Instant::now()) else {
            return;
        };
        let Ok(mut host) = live.host.try_borrow_mut() else {
            return;
        };
        let entries = host.expand(live.id, sub, started + EXPAND_LIMIT);
        let grey = MenuRow {
            text: "…".into(),
            grey: true,
            ..MenuRow::default()
        };
        let mut rows = entries
            .as_deref()
            .map_or(Vec::new(), |e| shell_rows(e, &[]));
        if rows.is_empty() {
            rows.push(grey);
        }
        live.popup.set_rows(sub, &rows);
        tracing::info!(
            sub,
            answered = entries.is_some(),
            rows = rows.len(),
            ms = crate::share_log::millis(started.elapsed()),
            "item menu: a submenu of Windows' part opens"
        );
    });
}

/// Rows of Windows' part of the open menu changed in the helper after they were sent (a
/// packaged program's command answered, 发送到 got another row): the menu takes them.
pub(super) fn live_menu_changes() {
    LIVE_MENU.with(|live| {
        let Ok(live) = live.try_borrow() else { return };
        let Some(live) = live.as_ref() else { return };
        let Ok(mut host) = live.host.try_borrow_mut() else {
            return;
        };
        for (sub, entries) in host.changes(live.id) {
            let rows = shell_rows(&entries, if sub == 0 { &live.own } else { &[] });
            let known = live.popup.set_rows(sub, &rows);
            tracing::info!(
                sub,
                rows = rows.len(),
                known,
                "item menu: rows of Windows' part changed while it is open"
            );
        }
    });
}

/// `items` with `lead` first and the others in their order: Windows builds its part of a menu for
/// the first file it is given.
fn lead_first(items: &[ItemId], lead: Option<ItemId>) -> Vec<ItemId> {
    let mut ordered = items.to_vec();
    if let Some(at) = lead.and_then(|l| ordered.iter().position(|id| *id == l)) {
        ordered[..=at].rotate_right(1);
    }
    ordered
}

/// Says how long an icon's menu took from its command to the screen (`built`: the part
/// until it was built). Times only: 0.5.4 also named the modules the wait was in, from a
/// thread that looked at this thread's call stack every 4 ms. Those looks read the function
/// tables of other programs' menu extensions, which Windows can unload at that moment, and
/// such a read ended the program (feedback #276).
fn log_item_menu_wait(started: Instant, built: Duration) {
    let ms = crate::share_log::millis;
    let Some(on_screen) = pecofence_platform::tray::menu_on_screen_at() else {
        tracing::info!(
            build_ms = ms(built),
            "item menu closed before it was on screen"
        );
        return;
    };
    let wait = on_screen.saturating_duration_since(started);
    tracing::info!(
        ms = ms(wait),
        build_ms = ms(built),
        show_ms = ms(wait.saturating_sub(built)),
        "item menu on screen"
    );
}

/// Command-id range handed to Explorer's `IContextMenu`.
const CMD_SHELL_FIRST: u32 = 0x1000;
const CMD_SHELL_LAST: u32 = 0x6FFF;
const CMD_FENCE_ROLL: u32 = 301;
const CMD_FENCE_DELETE: u32 = 303;
const CMD_FENCE_NEW: u32 = 304;
/// 新建便签 in the fence menu (only while 小工具 is on).
const CMD_FENCE_NEW_NOTE: u32 = 307;
/// 编辑便签 in a note's fence menu.
const CMD_FENCE_EDIT_NOTE: u32 = 308;
/// 添加待办 in a note's fence menu.
const CMD_FENCE_ADD_TODO: u32 = 309;
/// 显示秒 in a clock's fence menu.
const CMD_FENCE_CLOCK_SECONDS: u32 = 515;
/// The fence menu's 新建小工具: 520 and the `TOOL_MENU_ENTRIES` - 1 ids after it.
const CMD_FENCE_NEW_TOOL: u32 = 520;
/// The fence menu's 新建智能栅栏… (the editor for a new fence) and a smart fence's 编辑条件….
const CMD_FENCE_NEW_SMART: u32 = 530;
// Each 新建小工具 stays clear of the next command.
const _: () = assert!(
    CMD_NEW_TOOL + TOOL_MENU_ENTRIES <= CMD_NEW_SMART
        && CMD_FENCE_NEW_TOOL + TOOL_MENU_ENTRIES <= CMD_FENCE_NEW_SMART
);
const CMD_FENCE_SMART_EDIT: u32 = 546;
/// 筛选… / 清除筛选 in the menu of a fence that can be filtered (`App::filterable`).
const CMD_FENCE_FILTER: u32 = 540;
const CMD_FENCE_FILTER_CLEAR: u32 = 541;
/// 把筛选存为智能栅栏 in a filtered fence's menu.
const CMD_FENCE_SAVE_SMART: u32 = 542;
/// A smart fence's 立即刷新, 在资源管理器中打开文件夹 and 启动 / 安装 Everything.
const CMD_FENCE_SMART_REFRESH: u32 = 543;
const CMD_FENCE_SMART_FOLDER: u32 = 544;
const CMD_FENCE_SMART_EVERYTHING: u32 = 545;
/// 脚本栅栏 in its fence menu: 立即运行, 选择脚本…, 打开脚本所在的文件夹, and 运行间隔's
/// entries (one per `ScriptSpec::INTERVALS`).
const CMD_FENCE_SCRIPT_RUN: u32 = 500;
const CMD_FENCE_SCRIPT_EDIT: u32 = 509;
const CMD_FENCE_SCRIPT_PICK: u32 = 501;
const CMD_FENCE_SCRIPT_FOLDER: u32 = 502;
const CMD_FENCE_SCRIPT_INTERVAL_BASE: u32 = 1900;
/// A plugin fence's 插件设置: the settings page at this fence's settings.
const CMD_FENCE_PLUGIN_SETTINGS: u32 = 1930;
/// A local plugin's fence: 打开插件日志, the file its author reads (`light_host::dev_log`).
const CMD_FENCE_PLUGIN_LOG: u32 = 1931;
/// The inbox's 为空时自动隐藏 (in place of 删除栅栏).
const CMD_FENCE_HIDE_EMPTY: u32 = 305;
const CMD_FENCE_DESKTOP_LAYOUT: u32 = 306;
/// 自由摆放 in the 「桌面」 fence menu (on only while it is arranged like the desktop).
const CMD_FENCE_FREE_PLACEMENT: u32 = 398;
/// 小图标 … 大图标: one id per `layout::ICON_SIZE_PRESETS` entry, in its order.
const CMD_FENCE_ICON_FIRST: u32 = 310;
const CMD_FENCE_ICON_LAST: u32 = CMD_FENCE_ICON_FIRST + ICON_SIZE_PRESETS.len() as u32 - 1;
const CMD_FENCE_SORT_MANUAL: u32 = 320;
const CMD_FENCE_SORT_NAME: u32 = 321;
const CMD_FENCE_SORT_TYPE: u32 = 322;
const CMD_FENCE_SORT_DATE: u32 = 323;
const CMD_FENCE_SORT_SIZE: u32 = 324;
const CMD_FENCE_SORT_ASCENDING: u32 = 325;
const CMD_FENCE_SORT_OPENED: u32 = 326;
const CMD_FENCE_SORT_GROUP: u32 = 327;
const CMD_FENCE_SORT_FOLDERS_FIRST: u32 = 328;
/// The last of the rows of 排序方式 (`CMD_ITEM_SORT_LAST` counts on it).
const CMD_FENCE_SORT_DESCENDING: u32 = 329;
const CMD_FENCE_LOCK: u32 = 333;
/// 适应内容大小: the height that shows every icon, as a double-click on the bottom edge does.
const CMD_FENCE_FIT: u32 = 334;
const CMD_FENCE_RENAME: u32 = 330;
/// Opens the settings page on the 「栅栏」 tab for this fence.
const CMD_FENCE_OPTIONS: u32 = 331;
const CMD_FENCE_NEW_FOLDER: u32 = 340;
const CMD_FENCE_NEW_TEXT: u32 = 341;
const CMD_FENCE_PASTE: u32 = 342;
/// 撤销 (the fence menu, while there is something to undo): what Ctrl+Z does.
const CMD_FENCE_UNDO: u32 = 343;
/// 新建 › a kind of file Explorer's 新建 offers (the index in `shell_new::new_kinds`).
const CMD_FENCE_NEW_KIND: u32 = 1840;
const _: () = assert!(CMD_FENCE_NEW_KIND + 24 < CMD_FENCE_SCRIPT_INTERVAL_BASE);
const CMD_FENCE_VIEW_ICONS: u32 = 360;
const CMD_FENCE_VIEW_LIST: u32 = 361;
const CMD_FENCE_VIEW_DETAILS: u32 = 362;
const CMD_TAB_NEW: u32 = 370;
const CMD_TAB_DETACH: u32 = 371;
const CMD_TAB_MOVE_LEFT: u32 = 372;
const CMD_TAB_MOVE_RIGHT: u32 = 373;
/// Details header context menu (column chooser).
const CMD_COL_NAME: u32 = 420;
const CMD_COL_DATE: u32 = 421;
const CMD_COL_TYPE: u32 = 422;
const CMD_COL_SIZE: u32 = 423;
const CMD_COL_RESET_WIDTHS: u32 = 424;
const CMD_PORTAL_UP: u32 = 380;
const CMD_PORTAL_HOME: u32 = 381;
/// Fence-menu 「在桌面显示文件夹」 entries: 390..=393.
const CMD_FENCE_SHOW_FOLDER: u32 = 390;
/// 在哪个虚拟桌面显示 ▸ 所有虚拟桌面, then one entry per desktop (base + Task View index).
const CMD_FENCE_VD_ALL: u32 = 1960;
const CMD_FENCE_VD_BASE: u32 = 1961;
const VD_MENU_MAX: usize = 39;
/// "合并到 ▸ <host>" entries: base + index into `host_fences()`.
const CMD_TAB_ATTACH_BASE: u32 = 2000;
// The open-ended BASE ranges must not swallow neighbouring fixed ids (a 400 base once
// captured the title-colour / spacing items and merged the fence into a random host).
const _: () = assert!(
    CMD_TAB_ATTACH_BASE > CMD_COL_RESET_WIDTHS && CMD_TAB_ATTACH_BASE + 1000 <= CMD_SHELL_FIRST
);
// A plugin's own entries stand between the tabs' range and the shell's.
const _: () = assert!(
    super::launch::CMD_PLUGIN_MENU >= CMD_TAB_ATTACH_BASE + 1000
        && super::launch::CMD_PLUGIN_MENU_END <= CMD_SHELL_FIRST
);
const _: () = assert!(
    CMD_FENCE_SCRIPT_INTERVAL_BASE + 10 < CMD_FENCE_VD_ALL
        && CMD_FENCE_VD_BASE + VD_MENU_MAX as u32 <= CMD_TAB_ATTACH_BASE
);

/// Segoe Fluent Icons glyphs beside the tray, fence and icon menu items (`PopupMenu::icon`).
/// Check items keep their check mark (an item bitmap would take its place), so the lock is a
/// pair of commands like 收起 / 展开. Outline glyphs only: filled badges outweigh the rest.
pub(super) mod glyph {
    pub const CHEVRON_UP: char = '\u{E70E}';
    pub const CHEVRON_DOWN: char = '\u{E70D}';
    pub const RENAME: char = '\u{E8AC}';
    /// Edit (a pencil): 编辑便签, 编辑脚本. In Segoe MDL2 Assets too.
    pub const EDIT: char = '\u{E70F}';
    /// CheckboxComposite (a ticked box): 添加待办. In Segoe MDL2 Assets too.
    pub const TODO: char = '\u{E73A}';
    pub const FOLDER_OPEN: char = '\u{E838}';
    pub const UP: char = '\u{E74A}';
    pub const HOME: char = '\u{E80F}';
    pub const VIEW_ALL: char = '\u{E8A9}';
    pub const SORT: char = '\u{E8CB}';
    pub const ADD: char = '\u{E710}';
    pub const DOCUMENT: char = '\u{E8A5}';
    pub const PASTE: char = '\u{E77F}';
    /// Undo: 撤销 in the fence menu. In Segoe MDL2 Assets too.
    pub const UNDO: char = '\u{E7A7}';
    pub const SETTING: char = '\u{E713}';
    pub const ADD_TO: char = '\u{ECC8}';
    /// QuickNote: 新建便签.
    pub const NOTE: char = '\u{E70B}';
    /// Clock: 新建时钟.
    pub const CLOCK: char = '\u{E121}';
    /// Code: 新建脚本栅栏; Play: 立即运行.
    pub const CODE: char = '\u{E943}';
    pub const PLAY: char = '\u{E768}';
    pub const FOLDER: char = '\u{E8B7}';
    /// 新建智能栅栏: a magnifier, as smart fences show before their title.
    pub const SEARCH: char = '\u{E721}';
    /// A smart fence's 立即刷新.
    pub const REFRESH: char = '\u{E72C}';
    /// A smart fence's 编辑条件…: a filter.
    pub const FILTER: char = '\u{E71C}';
    /// Favicon: a frame with a title strip, like a fence with tabs.
    pub const TAB: char = '\u{E737}';
    pub const LOCK: char = '\u{E72E}';
    /// FitPage: 适应内容大小.
    pub const FIT: char = '\u{E9A6}';
    pub const UNLOCK: char = '\u{E785}';
    pub const DELETE: char = '\u{E74D}';
    /// The icon menu's own entries: OpenInNewWindow (打开), Clear (清空回收站), Import (移动到栅栏:
    /// an arrow into a tray), Remove (移出栅栏). All four are in Segoe MDL2 Assets too.
    pub const OPEN: char = '\u{E8A7}';
    pub const CLEAR: char = '\u{E894}';
    pub const MOVE_TO: char = '\u{E8B5}';
    pub const REMOVE: char = '\u{E738}';
    pub const COPY: char = '\u{E8C8}';
    /// CommandPrompt, a box with a path's signs: 复制路径 in the menu of a Peek search result.
    pub const COPY_PATH: char = '\u{E756}';
    pub const CUT: char = '\u{E8C6}';
    pub const SHARE: char = '\u{E72D}';
    pub const SEND: char = '\u{E724}';
    /// Windows' own rows in Windows 11's look, by their verbs: People (授予访问权限), OpenWith,
    /// Print, Link, History, Pin, FavoriteStar and those above. All in Segoe MDL2 Assets too.
    const OF_VERBS: [(&str, char); 23] = [
        ("cut", CUT),
        ("copy", COPY),
        ("paste", PASTE),
        ("delete", DELETE),
        ("rename", RENAME),
        ("properties", REPAIR),
        ("Windows.Share", '\u{E716}'),
        ("Windows.ModernShare", SHARE),
        ("runas", SHIELD),
        ("unpinfromstartscreen", '\u{E77A}'),
        ("setdesktopwallpaper", '\u{E91B}'),
        ("rotate90", '\u{E7AD}'),
        ("rotate270", '\u{E89E}'),
        ("openas", '\u{E7AC}'),
        ("opencontaining", FOLDER_OPEN),
        ("edit", EDIT),
        ("print", '\u{E749}'),
        ("copyaspath", COPY_PATH),
        ("link", '\u{E71B}'),
        ("PreviousVersions", '\u{E81C}'),
        ("pintostartscreen", '\u{E718}'),
        ("pintohome", '\u{E718}'),
        ("pintohomefile", '\u{E734}'),
    ];
    /// The files of File Explorer's own menu that stand for these glyphs in Windows 11's look
    /// (`windows_icons`). A glyph that is not here has no such file: 移动到栅栏, 打印, 发送到.
    pub const FILES: pecofence_platform::windows_icons::Files = &[
        (OPEN, "windows.openinnewwindow"),
        (FOLDER_OPEN, "windows.openfolder"),
        (SHIELD, "RunAsAdmin"),
        (CLEAR, "windows.recyclebin.empty"),
        (CUT, "windows.cut"),
        (COPY, "windows.copy"),
        (COPY_PATH, "windows.copyaspath"),
        (PASTE, "windows.paste"),
        (RENAME, "windows.rename"),
        (SHARE, "Windows.ModernShare"),
        (DELETE, "windows.ribbondelete"),
        (REPAIR, "windows.properties"),
        (BROOM, "windows.cleanup"),
        (SETTING, "windows.folderoptions"),
        (SORT, "SortBy"),
        (VIEW_ALL, "View"),
        (ADD, "windows.newitem"),
        (ADD_TO, "windows.expandall"),
        (UNDO, "windows.undo"),
        (REFRESH, "windows.refresh"),
        (FILTER, "SearchFilter"),
        (HOME, "addressbar.home"),
        (MONITOR, "addressbar.desktop"),
        ('\u{E7AC}', "windows.openwith"),
        ('\u{E718}', "windows.pintohome"),
        ('\u{E77A}', "windows.unpinfromstartscreen"),
        ('\u{E734}', "windows.quickaccess"),
        ('\u{E91B}', "windows.setdesktopwallpaper"),
        ('\u{E7AD}', "windows.rotate90"),
        ('\u{E89E}', "windows.rotate270"),
    ];
    pub fn of_verb(verb: &str) -> Option<char> {
        let found = OF_VERBS.iter().find(|(v, _)| verb.eq_ignore_ascii_case(v));
        found.map(|(_, glyph)| *glyph)
    }
    /// Shield: 以管理员身份运行 (Windows' UAC prompt).
    pub const SHIELD: char = '\u{E7EF}';
    pub const VIEW: char = '\u{E890}';
    /// Hide (Fluent ED1A). Segoe MDL2 Assets has no crossed-out eye, so Windows 10 shows RedEye.
    pub fn hide() -> char {
        if pecofence_platform::fonts::fluent_icons() {
            '\u{ED1A}'
        } else {
            '\u{E7B3}'
        }
    }
    pub const TASK_VIEW: char = '\u{E7C4}';
    pub const BROOM: char = '\u{EA99}';
    pub const MONITOR: char = '\u{E7F4}';
    pub const REPAIR: char = '\u{E90F}';
    pub const MESSAGE: char = '\u{E8BD}';
    /// SignOut (F3B1). Segoe MDL2 Assets of Windows 10 1809 does not have it yet (an empty box
    /// showed beside 退出 PecoFence, #219), so that font shows PowerButton.
    pub fn exit() -> char {
        if pecofence_platform::fonts::icon_font_has('\u{F3B1}') {
            '\u{F3B1}'
        } else {
            '\u{E7E8}'
        }
    }

    /// Every glyph the menus show, for the test below.
    #[cfg(test)]
    pub fn all() -> Vec<char> {
        vec![
            CHEVRON_UP,
            CHEVRON_DOWN,
            RENAME,
            FOLDER_OPEN,
            UP,
            HOME,
            VIEW_ALL,
            SORT,
            ADD,
            DOCUMENT,
            PASTE,
            UNDO,
            SETTING,
            ADD_TO,
            NOTE,
            CLOCK,
            CODE,
            PLAY,
            FOLDER,
            SEARCH,
            REFRESH,
            FILTER,
            TAB,
            LOCK,
            FIT,
            UNLOCK,
            DELETE,
            OPEN,
            CLEAR,
            MOVE_TO,
            REMOVE,
            COPY,
            COPY_PATH,
            CUT,
            SHARE,
            SEND,
            VIEW,
            SHIELD,
            hide(),
            TASK_VIEW,
            BROOM,
            MONITOR,
            REPAIR,
            MESSAGE,
            exit(),
        ]
        .into_iter()
        .chain(OF_VERBS.map(|(_, glyph)| glyph))
        .collect()
    }
}

/// Our `text` for an entry with the access letter that `windows`, Windows' text for it, has:
/// 剪切 and `剪切(&T)` give `剪切(&T)\tCtrl+X`, Couper and `Co&uper` give `Co&uper`. A letter the
/// text does not have goes behind it in brackets, as Windows writes it in Chinese.
fn lettered(text: &str, windows: &str) -> String {
    let letter = (windows.split('&').nth(1)).and_then(|rest| rest.chars().next());
    let Some(letter) = letter.filter(|c| c.is_alphanumeric()) else {
        return text.to_string();
    };
    let (label, shortcut) = text.split_at(text.find('\t').unwrap_or(text.len()));
    let same = |c: char| c.to_lowercase().eq(letter.to_lowercase());
    match label.char_indices().find(|(_, c)| same(*c)) {
        Some((at, _)) => format!("{}&{}{shortcut}", &label[..at], &label[at..]),
        None => format!("{label}(&{letter}){shortcut}"),
    }
}

/// A fence's or a virtual desktop's name as a menu label. A menu takes a single `&` for an
/// access key and drops it (「A&B」 read 「AB」), puts what follows a tab into the shortcut
/// column, and grows as wide as its longest row: `&` is doubled, a tab or line break
/// becomes a space, and a name wider than 24 Chinese characters (48 Latin letters) ends in
/// an ellipsis.
fn menu_label(name: &str) -> String {
    const MAX_WIDTH: usize = 48;
    let mut out = String::with_capacity(name.len() + 2);
    let mut width = 0;
    for c in name.chars() {
        // Chinese, Japanese, Korean and emoji are about twice as wide as a Latin letter.
        width += if c as u32 >= 0x1100 { 2 } else { 1 };
        if width > MAX_WIDTH {
            out.push('…');
            break;
        }
        match c {
            '&' => out.push_str("&&"),
            '\t' | '\n' | '\r' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

impl App {
    pub(super) fn show_tray_menu(&mut self, x: i32, y: i32) {
        let hidden = self
            .anchor
            .borrow()
            .as_ref()
            .is_some_and(|a| a.fences_hidden());
        pecofence_platform::tray::menu_opens_at(x, y);
        let menu = PopupMenu::new();
        // A newer version stays offered at the top until it is installed.
        if let Some(version) = self.update_offered() {
            // While its setup downloads the item says so and takes no click.
            let downloading = self.update_downloading();
            let label = if downloading {
                pecofence_core::i18n::text("正在下载新版本…").to_string()
            } else {
                pecofence_core::i18n::format("更新到 {0}", &[version])
            };
            menu.item(CMD_UPDATE, &label, false, downloading)
                .icon(glyph::REFRESH)
                .separator();
        }
        // After three ends of the shell helper the item menus have no Windows part: the way back.
        if self.windows_menu_off() {
            menu.item(
                CMD_WINDOWS_MENU_ON,
                pecofence_core::i18n::text("恢复右键菜单里的 Windows 菜单项"),
                false,
                false,
            )
            .icon(glyph::REPAIR)
            .separator();
        }
        // While 「临时显示 Windows 桌面」 is on, 「回到栅栏」 is the one way back: 「显示所有栅栏」
        // would do the same, and 「重新隐藏桌面图标」 would leave neither fences nor icons.
        menu.item(
            CMD_TOGGLE_FENCES,
            if hidden {
                pecofence_core::i18n::text("显示所有栅栏")
            } else {
                pecofence_core::i18n::text("隐藏所有栅栏")
            },
            false,
            self.windows_desktop,
        )
        .icon(if hidden { glyph::VIEW } else { glyph::hide() })
        .item(
            CMD_WINDOWS_DESKTOP,
            &self.windows_desktop_menu_text(),
            false,
            false,
        )
        .icon(glyph::MONITOR)
        // Three groups: what shows, what is made new, what acts on all fences.
        .separator()
        .item(
            CMD_NEW_FENCE,
            pecofence_core::i18n::text("新建栅栏"),
            false,
            false,
        )
        .icon(glyph::ADD_TO);
        if self.state.config.settings.tools.enabled {
            menu.item(
                CMD_NEW_NOTE,
                pecofence_core::i18n::text("新建便签"),
                false,
                false,
            )
            .icon(glyph::NOTE);
            self.add_new_tool(&menu, CMD_NEW_TOOL);
        }
        menu.submenu(
            pecofence_core::i18n::text("在桌面显示文件夹"),
            Self::show_folder_submenu(CMD_SHOW_FOLDER),
        )
        .icon(glyph::FOLDER)
        .item(
            CMD_NEW_SMART,
            pecofence_core::i18n::text("新建智能栅栏…"),
            false,
            false,
        )
        .icon(glyph::SEARCH)
        .separator()
        .item(
            CMD_PEEK,
            &match self.peek_hotkey {
                Some(h) => {
                    pecofence_core::i18n::format("速览所有栅栏\t{0}", &[peek_hotkey_label(h)])
                }
                None if self.state.config.settings.peek.enabled
                    && self.state.config.settings.peek.double_ctrl =>
                {
                    pecofence_core::i18n::format(
                        "速览所有栅栏\t{0}",
                        &[pecofence_core::i18n::text("双击 Ctrl").to_string()],
                    )
                }
                None => pecofence_core::i18n::text("速览所有栅栏").to_string(),
            },
            false,
            false,
        )
        .icon(glyph::TASK_VIEW)
        .item(
            CMD_APPLY_RULES,
            pecofence_core::i18n::text("立即应用整理规则"),
            false,
            false,
        )
        .icon(glyph::BROOM);
        // Autostart and monitor swapping live on the settings page; the icon repair stays as
        // the rescue path when the desktop is left without icons.
        menu.separator()
            .item(
                CMD_HIDE_ICONS_AGAIN,
                if pecofence_platform::shell_icons::desktop_icons_hidden() {
                    pecofence_core::i18n::text("恢复显示桌面图标")
                } else {
                    pecofence_core::i18n::text("重新隐藏桌面图标")
                },
                false,
                self.windows_desktop,
            )
            .icon(glyph::MONITOR)
            .item(
                CMD_REPAIR_ICONS,
                pecofence_core::i18n::text("修复桌面图标（图标消失时使用）"),
                false,
                false,
            )
            .icon(glyph::REPAIR)
            .item(
                CMD_FEEDBACK,
                pecofence_core::i18n::text("发送反馈…"),
                false,
                false,
            )
            .icon(glyph::MESSAGE)
            .item(
                CMD_SETTINGS,
                pecofence_core::i18n::text("设置…"),
                false,
                false,
            )
            .icon(glyph::SETTING)
            .separator()
            .item(
                CMD_EXIT,
                pecofence_core::i18n::text("退出 PecoFence"),
                false,
                false,
            )
            .icon(glyph::exit());
        // A sign-out while a menu is open ends the process before the menu returns, and the
        // menu keeps TIMER_SAVE from saving meanwhile: save pending changes first.
        self.state.save_if_dirty();
        let owner = self.control.hwnd();
        // Our own entries only: in the look of Windows 11's menus where Windows has it.
        menu.windows_11_look();
        let cmd = self.track_menu("tray", || menu.show(owner, x, y));
        match cmd {
            CMD_TOGGLE_FENCES => self.toggle_all_fences("tray menu"),
            CMD_WINDOWS_DESKTOP => self.set_windows_desktop(!self.windows_desktop, "tray menu"),
            CMD_PEEK => self.queue.push(Command::TogglePeek),
            CMD_NEW_FENCE => self.queue.push(Command::NewFence { x, y: y - 300 }),
            CMD_NEW_NOTE => self.new_plugin_fence("notes", x, y - 300),
            c if (CMD_NEW_TOOL..CMD_NEW_TOOL + TOOL_MENU_ENTRIES).contains(&c) => {
                self.new_tool_command(c - CMD_NEW_TOOL, x, y - 300)
            }
            c if (CMD_SHOW_FOLDER..CMD_SHOW_FOLDER + 4).contains(&c) => {
                self.show_folder_command(c - CMD_SHOW_FOLDER, x, y - 300, None)
            }
            CMD_NEW_SMART => self.queue.push(Command::OpenSmartEditor {
                fence: None,
                x,
                y: y - 300,
                by: "tray menu",
            }),
            CMD_APPLY_RULES => self.queue.push(Command::ApplyRulesNow),
            CMD_UPDATE => self.update_now("tray menu"),
            CMD_WINDOWS_MENU_ON => self.turn_windows_menu_on(),
            CMD_REPAIR_ICONS => self.set_desktop_icons_hidden(false),
            CMD_HIDE_ICONS_AGAIN => {
                self.set_desktop_icons_hidden(
                    !pecofence_platform::shell_icons::desktop_icons_hidden(),
                );
            }
            CMD_FEEDBACK => self.open_feedback(false),
            CMD_SETTINGS => self.queue.push(Command::OpenSettings),
            CMD_EXIT => self.queue.push(Command::Quit("tray menu")),
            _ => {}
        }
    }

    /// The right button went down on `items` (`lead`: the one under the pointer) at the screen
    /// point `at`: the helper builds Windows' part of their menu while the button is held.
    pub(super) fn item_menu_pressed(&self, items: &[ItemId], lead: ItemId, at: (i32, i32)) {
        let paths = self.shell_paths_of(&lead_first(items, Some(lead)));
        let extended = window::key_down(msg::VK_SHIFT);
        let range = (CMD_SHELL_FIRST, CMD_SHELL_LAST);
        let mut host = self.shell_host.borrow_mut();
        host.ask_early(&paths, extended, range, at);
    }

    pub(super) fn show_item_menu(
        &mut self,
        fence: FenceId,
        items: Vec<ItemId>,
        lead: Option<ItemId>,
        (x, y): (i32, i32),
        keys: bool,
    ) {
        if items.is_empty() {
            return;
        }
        // What the user waits for: from here to the menu on screen. The fences' animations go on
        // from here, while Windows' part is built, as they do while the menu is open.
        let started = Instant::now();
        self.begin_menu_frames();
        let asked = if keys { Asked::Keys } else { Asked::Pointer };
        let Some((menu, part, paths)) =
            self.build_item_menu(fence, &items, lead, Some((x, y)), asked)
        else {
            // The person did something else before the menu was built: no menu.
            self.end_menu_frames("item", 0);
            return;
        };
        let built = started.elapsed();
        let owner = self
            .window_for(fence)
            .map(|w| w.hwnd())
            .unwrap_or(self.control.hwnd());
        // Saved first, as for the tray menu.
        self.state.save_if_dirty();
        let cmd = self.track_shell_menu("item", menu, part.as_ref(), owner, x, y);
        log_item_menu_wait(started, built);
        // The desktop test of the buttons, column by column, wants the command and not its work.
        #[cfg(debug_assertions)]
        let cmd = match std::env::var_os("PECOFENCE_TEST_MENU_DRY") {
            Some(_) => 0,
            None => cmd,
        };
        if let Some(part) = part.as_ref()
            && (CMD_SHELL_FIRST..=CMD_SHELL_LAST).contains(&cmd)
        {
            let verb = part.verb(cmd);
            // The folder of the icon the menu was made for, as Explorer's view gives its own.
            let directory = paths
                .first()
                .and_then(|p| p.parent())
                .filter(|d| d.is_absolute());
            tracing::info!(
                cmd,
                %verb,
                count = paths.len(),
                in_folder = directory.is_some(),
                "shell verb invoked"
            );
            // Shift at the moment of choosing, as Explorer's verbs take it.
            let shift = window::key_down(msg::VK_SHIFT);
            let location = verb.eq_ignore_ascii_case(SHELL_VERB_TARGET_LOCATION);
            let before = location.then(pecofence_platform::dialogs::explorer_windows);
            // GitHub #244: the entries that look up a shortcut's program end in Windows' box
            // "Problem with Shortcut" when the helper, which is in the package too, cannot see
            // the program. Explorer's own process runs them for such a shortcut.
            if let [p] = &paths[..]
                && VERBS_THAT_NEED_THE_TARGET
                    .iter()
                    .any(|v| verb.eq_ignore_ascii_case(v))
                && self.run_hidden_in_explorer(p, verb)
            {
                self.shell_host.borrow_mut().menu_closed(part.id);
                return;
            }
            // The entry runs in the helper that built the menu, or not at all. A window it
            // opens there gives the fence the keyboard back when it closes (`fence_of`).
            let mut host = self.shell_host.borrow_mut();
            let handed = host.invoke(part.id, cmd, (x, y), shift, directory, Some(owner));
            host.menu_closed(part.id);
            drop(host);
            self.shell_verb_run = handed.then(|| verb.to_string());
            if !handed {
                self.toast(pecofence_core::i18n::text("这一项没有执行，请再试一次。").to_string());
            } else if let Some(before) = before
                && let [p] = &paths[..]
            {
                pecofence_platform::dialogs::select_after_open(p.clone(), true, before);
            }
            // Deletions / moves are picked up by the desktop watcher. What a namespace item's
            // verb changes (hide This PC) arrives as a shell notification; a resync is asked
            // for when the entry has returned, in case that channel is unavailable.
            self.shell_resync = handed
                && items
                    .iter()
                    .any(|id| self.state.item(*id).is_some_and(|it| it.is_namespace()));
            return;
        }
        if let Some(part) = &part {
            self.shell_host.borrow_mut().menu_closed(part.id);
        }
        match cmd {
            CMD_ITEM_OPEN if !self.confirm_many_opens(fence, items.len()) => {}
            CMD_ITEM_OPEN => {
                // Several folders cannot all open inside the fence: Explorer gets each.
                let inside = items.len() == 1;
                for id in &items {
                    self.launch(*id, fence, inside);
                }
            }
            CMD_ITEM_RUNAS => self.run_as_admin(fence, &items),
            CMD_ITEM_LOCATION => {
                if let Some(item) = items.first().and_then(|id| self.state.item(*id))
                    && !item.is_namespace()
                    && let Some(p) = item.path()
                {
                    use std::os::windows::process::CommandExt;
                    let before = pecofence_platform::dialogs::explorer_windows();
                    // `/select,"<path>"`: quoted as a whole (what `arg` does for a name with
                    // a space), the argument makes Explorer open Documents instead.
                    let _ = std::process::Command::new("explorer.exe")
                        .raw_arg(format!("/select,\"{p}\""))
                        .spawn();
                    pecofence_platform::dialogs::select_after_open(p.into(), false, before);
                }
            }
            CMD_ITEM_PROPERTIES => self.show_properties(fence, &items, Some((x, y))),
            CMD_ITEM_CUT => self.clipboard_verb(fence, &items, true),
            CMD_ITEM_COPY => self.clipboard_verb(fence, &items, false),
            CMD_ITEM_TO_INBOX if self.state.smart_spec(fence).is_none() => {
                if let Some(inbox) = self.state.inbox_id() {
                    self.move_items(&items, inbox);
                }
            }
            CMD_ITEM_PORTAL => {
                if let Some(folder) = self.single_folder_of(&items) {
                    self.create_portal(folder, x, y, Some(fence));
                }
            }
            CMD_ITEM_RENAME => {
                // The box opens on the icon under the pointer.
                self.rename_items(fence, lead.unwrap_or(items[0]), items);
            }
            CMD_ITEM_DELETE => self.delete_items(fence, &items, window::key_down(msg::VK_SHIFT)),
            CMD_ITEM_EMPTY_BIN => self.start_empty_recycle_bin(owner),
            CMD_ITEM_DESKTOP_LAYOUT => {
                self.set_fence_desktop_layout(fence, false, "item menu");
                // An open settings page shows this switch too.
                self.push_settings_state();
            }
            CMD_ITEM_FREE_PLACEMENT => {
                let on = self.state.fence(fence).is_some_and(|f| f.free_placement);
                self.set_fence_free_placement(fence, !on, "item menu");
                self.push_settings_state();
            }
            CMD_ITEM_FENCE_OPTIONS => self.open_fence_options(fence),
            CMD_ITEM_EXT_RULE => {
                if let Some(ext) = self.ext_rule_offer(fence, &items) {
                    self.add_ext_rule(fence, &ext, owner);
                }
            }
            c if (CMD_ITEM_SORT_FIRST..=CMD_ITEM_SORT_LAST).contains(&c) => {
                let row = c - CMD_ITEM_SORT_FIRST + CMD_FENCE_SORT_MANUAL;
                self.fence_sort_command(fence, row, "icon menu");
                self.push_settings_state();
            }
            c if c >= CMD_ITEM_MOVE_BASE
                && c < CMD_ITEM_MOVE_BASE + 1000
                && self.state.smart_spec(fence).is_none() =>
            {
                let idx = (c - CMD_ITEM_MOVE_BASE) as usize;
                if let Some(target) = self.state.fences().get(idx).map(|f| f.id) {
                    self.move_items(&items, target);
                }
            }
            _ => {}
        }
    }

    /// Shows `menu` at the pointer and returns its command. While it is open its Windows
    /// part (`part`) is live: a submenu is filled when it opens, and rows that change late
    /// in the helper change in the menu.
    pub(super) fn track_shell_menu(
        &mut self,
        kind: &'static str,
        menu: PopupMenu,
        part: Option<&ShellPart>,
        owner: HWND,
        x: i32,
        y: i32,
    ) -> u32 {
        let popup = Rc::new(menu);
        if let Some(part) = part {
            popup.on_submenu(live_submenu_opens);
            let (host, popup, own) = (self.shell_host.clone(), popup.clone(), part.own.clone());
            let live = LiveMenu {
                host,
                popup,
                id: part.id,
                own,
            };
            LIVE_MENU.with(|l| *l.borrow_mut() = Some(live));
        }
        let cmd = self.track_menu(kind, || popup.show_context(owner, x, y));
        LIVE_MENU.with(|l| l.borrow_mut().take());
        cmd
    }

    /// The folder behind a single selected folder item (在桌面显示此文件夹).
    fn single_folder_of(&self, items: &[ItemId]) -> Option<PathBuf> {
        match items {
            [only] => self
                .state
                .item(*only)
                .filter(|it| it.is_folder)
                .and_then(|it| it.path().map(PathBuf::from)),
            _ => None,
        }
    }

    /// What the threads of the shell helper's module left for this one (`ShellHost::events`).
    pub(super) fn on_shell_events(&mut self) {
        // A drop or a paste whose helper process ended before it was over: what it did is
        // not known. One notice, and the folders are read again.
        if super::helper_drop::take_lost() {
            tracing::warn!(
                "a drop's helper process ended before the drop was over: one notice, the folders are read again"
            );
            self.toast(pecofence_core::i18n::text("文件操作没有完成，请检查文件。").to_string());
            window::post_message(self.control.hwnd(), WM_APP_FS_CHANGED, 1, 0);
        }
        let events = self.shell_host.borrow_mut().events();
        for event in events {
            match event {
                Event::Done {
                    in_front,
                    fence,
                    denied,
                } => {
                    // 固定到“开始” and 从“开始”屏幕取消固定 (GitHub #322): Windows runs them for
                    // Explorer alone and answers every other program "access is denied", also
                    // one that asks Explorer's own automation object (measured on build 26100:
                    // the helper, a script, the desktop view's Shell.Application, its verb on the
                    // selection). The entry did nothing and said nothing. The notice says where
                    // it works: Windows' own desktop, which the tray menu shows.
                    let verb = self.shell_verb_run.take().unwrap_or_default();
                    if start_pin_refused(Some(&verb), denied) {
                        tracing::info!(
                            %verb,
                            "a Windows entry was refused: Windows pins to Start for Explorer alone; the notice says where it works"
                        );
                        self.toast(
                            pecofence_core::i18n::text(
                                "“开始”的固定和取消固定只能在 Windows 自己的桌面上做。请在托盘菜单选“临时显示 Windows 桌面”，再右键这个图标。",
                            )
                            .to_string(),
                        );
                    }
                    // The entry opened no window: the fence it was chosen in has the keyboard
                    // again. One that did is watched by the foreground hook (`fence_of`).
                    let fence = HWND(fence as *mut core::ffi::c_void);
                    let back = in_front && self.fences.values().any(|w| w.hwnd() == fence);
                    let claimed = back && window::claim_foreground(fence);
                    let resync = std::mem::take(&mut self.shell_resync);
                    tracing::info!(in_front, claimed, resync, "a Windows entry has returned");
                    if resync {
                        window::post_message(self.control.hwnd(), WM_APP_FS_CHANGED, 1, 0);
                    }
                }
                Event::NotRun => self
                    .toast(pecofence_core::i18n::text("这一项没有执行，请再试一次。").to_string()),
                Event::Died { crash, off } => self.on_shell_helper_died(crash.as_deref(), off),
                Event::DialogLost => self.toast(
                    pecofence_core::i18n::text("文件对话框意外关闭了，请再试一次。").to_string(),
                ),
                Event::VerbFailed { verb } => {
                    let text = if verb == pecofence_ipc::shell::VERB_RUNAS {
                        pecofence_core::i18n::text("无法以管理员身份运行。")
                    } else {
                        pecofence_core::i18n::text("无法打开属性。")
                    };
                    self.toast(text.to_string());
                }
            }
        }
    }

    /// Whether the single selected file is one Windows can start with its "runas" verb
    /// (以管理员身份运行): a program, a batch file, a management console or a shortcut to one, as in
    /// Explorer's own menu; and whether it is a shortcut to a Store app, which has the entry
    /// when Windows' own rows have it. Neither for folders, documents, installer packages and
    /// selections of several items.
    fn admin_file_of(&self, items: &[ItemId]) -> (bool, bool) {
        let [only] = items else { return (false, false) };
        let path = self.state.item(*only).filter(|it| !it.is_namespace());
        let Some(path) = path.and_then(|it| it.path().map(PathBuf::from)) else {
            return (false, false);
        };
        let file = shell::can_run_as_admin_file(&path);
        (file, !file && shell::is_app_shortcut(&path))
    }

    /// Test dump (`--test-script item-menu`): the menu a right-click on `item` would show.
    pub(super) fn item_menu_labels(&self, fence: FenceId, item: ItemId) -> Vec<String> {
        let menu = self.build_item_menu(fence, &[item], None, None, Asked::Rows);
        menu.map_or_else(Vec::new, |(menu, ..)| menu.labels())
    }

    /// The item context menu: our commands, then Explorer's own menu for the same files.
    /// `lead` is the item under the pointer (or with the keyboard focus) when several are
    /// selected: Windows builds its part for the first file it is given, as Explorer builds it
    /// for the one that was right-clicked. `at`: the screen point the menu opens at, none
    /// for the test dump. `asked`: how (see `ShellHost::build`); `None` when the person did
    /// something else before Windows' part was built, and no menu is to come.
    fn build_item_menu(
        &self,
        fence: FenceId,
        items: &[ItemId],
        lead: Option<ItemId>,
        at: Option<(i32, i32)>,
        asked: Asked,
    ) -> Option<(PopupMenu, Option<ShellPart>, Vec<PathBuf>)> {
        let started = Instant::now();
        if let Some((x, y)) = at {
            pecofence_platform::tray::menu_opens_at(x, y);
        }
        let menu = PopupMenu::new();
        // Namespace items (Recycle Bin, ...) have no file: rename and "open location" are off.
        let single_namespace = matches!(
            items[..],
            [only] if self.state.item(only).is_some_and(|it| it.is_namespace())
        );
        // The Recycle Bin's own 清空回收站 takes the place of the shell's: in the Store edition
        // the shell in this process never hears of files other programs recycled, and its entry
        // stayed grey with the bin full.
        let single_bin = matches!(
            items[..],
            [only] if self
                .state
                .item(only)
                .and_then(|it| it.path())
                .is_some_and(|p| shell::is_recycle_bin_path(Path::new(p)))
        );
        // The one file that Windows' "runas" verb can start (a program, a batch file, …).
        let (admin_file, app_shortcut) = self.admin_file_of(items);
        // Explorer's own menu (send to / copy / delete / pin / extensions …) goes into the empty
        // menu first: Windows and the menu extensions work out where their entries go from
        // the top of the menu, and filled in below ours some landed in another group (编辑
        // under 发送到, 还原以前的版本 first). Ours go in above it afterwards.
        let ordered = lead_first(items, lead);
        if ordered[..] != *items {
            tracing::info!(
                items = items.len(),
                was_at = items.iter().position(|id| *id == ordered[0]),
                "item menu: Windows' part is built for the item under the pointer"
            );
        }
        let paths = self.shell_paths_of(&ordered);
        // The parts of the build, for the log: each is the time since `started` at its end.
        let paths_done = started.elapsed();
        // The shell helper builds it in its own process and sends the rows: no menu
        // extension of another program is loaded here. The wait ends `BUILD_LIMIT` after the
        // click at the latest, and the menu then shows with our own entries.
        let extended = window::key_down(msg::VK_SHIFT);
        let range = (CMD_SHELL_FIRST, CMD_SHELL_LAST);
        let (by, limit) = ("ItemMenu", started + BUILD_LIMIT);
        let mut host = self.shell_host.borrow_mut();
        let built = host.build(&paths, extended, range, by, at, limit, asked);
        drop(host);
        let (id, entries, helper_ms, without) = match built {
            Built::Menu { menu, entries, ms } => (Some(menu), entries, ms, None),
            Built::Without(Without::Cancelled(_)) => return None,
            Built::Without(without) => (None, Vec::new(), 0, Some(without)),
        };
        // The helper's own time is `query_ms` in the log; `bind_ms` is what the way there
        // and back took on top (a helper that had to be started first, the pipe).
        let queried = started.elapsed();
        let helper = Duration::from_millis(helper_ms.into()).min(queried - paths_done);
        let bound = queried - helper;
        let has = |verb: &str| entries.iter().any(|e| e.verb.eq_ignore_ascii_case(verb));
        // A shortcut to a Store app may be elevated when Windows' own rows say so.
        let admin = admin_file || (app_shortcut && has("runas"));
        // Windows' own 打开文件所在的位置 is there (a shortcut): ours stays out.
        let target_location = has(SHELL_VERB_TARGET_LOCATION);
        // Explorer's own 打开 / 删除 (and 重命名 where it adds one, 清空回收站 for the bin)
        // duplicate ours, and so does its 以管理员身份运行 when ours is there. Its 剪切, 复制
        // and 属性 stay where they are and choose our commands: no clipboard data and no
        // property sheet in a process that may be replaced, or in this one.
        // In Windows 11's look (菜单样式) the menu is arranged as File Explorer's own: 剪切,
        // 复制, 重命名, 共享 and 删除 are buttons side by side and 属性 is the last row, so
        // Windows' rows for them stay out.
        let w11 = pecofence_platform::tray::windows_11_menus();
        let command = |cmd: u32| if w11 { 0 } else { cmd };
        let mut own = vec![("open", 0), ("delete", 0), ("rename", 0), ("empty", 0)];
        own.extend([
            ("cut", command(CMD_ITEM_CUT)),
            ("copy", command(CMD_ITEM_COPY)),
        ]);
        own.push(("properties", command(CMD_ITEM_PROPERTIES)));
        own.extend(admin.then_some(("runas", 0)));
        let share = entries
            .iter()
            .find(|e| w11 && e.verb.eq_ignore_ascii_case(SHELL_VERB_SHARE));
        own.extend(share.map(|_| (SHELL_VERB_SHARE, 0)));
        let part = id.map(|id| ShellPart::add(&menu, id, &entries, own));
        // For the log: what Windows sent (`shell_ids`), and what of it is in the menu
        // (`shell_rows`: without the rows our own stand for, the rows with nothing to show
        // and doubled separators).
        let (shell_items, shell_rows) = (entries.len(), menu.len());
        let verbs_done = started.elapsed();
        menu.insert_from(0);
        // 剪切, 复制 and 属性 are not for the Recycle Bin and the other special icons, which
        // cannot be cut or copied; 重命名 and 删除 not for a special icon alone.
        let no_files = paths.iter().all(|p| shell::is_namespace_path(p));
        let some_file = |id: &ItemId| self.state.item(*id).is_some_and(|it| !it.is_namespace());
        let can_rename = items.iter().any(some_file);
        // The letters of Explorer's 打开(O), 重命名(M) and 删除(D): they do not show, and
        // work as there (right-click, then M).
        let rename = || {
            menu.item(
                CMD_ITEM_RENAME,
                pecofence_core::i18n::text("重命名\tF2"),
                false,
                false,
            )
            .icon(glyph::RENAME)
            .key('M');
        };
        let delete = || {
            menu.item(
                CMD_ITEM_DELETE,
                pecofence_core::i18n::text("删除\tDelete"),
                false,
                false,
            )
            .icon(glyph::DELETE)
            .key('D');
        };
        // Windows' text of a row that ours stands for.
        let windows = |verb: &str| {
            let row = (entries.iter()).find(|e| e.verb.eq_ignore_ascii_case(verb));
            row.map_or("", |e| e.text.as_str())
        };
        let buttons = || {
            let before = menu.len();
            if !no_files {
                let cut = lettered(pecofence_core::i18n::text("剪切\tCtrl+X"), windows("cut"));
                let copy = lettered(pecofence_core::i18n::text("复制\tCtrl+C"), windows("copy"));
                menu.item(CMD_ITEM_CUT, &cut, false, false)
                    .icon(glyph::CUT)
                    .key('T')
                    .item(CMD_ITEM_COPY, &copy, false, false)
                    .icon(glyph::COPY)
                    .key('C');
            }
            if can_rename {
                rename();
            }
            if let Some(share) = share {
                let text = lettered(pecofence_core::i18n::text("共享"), &share.text);
                menu.item(share.id, &text, false, share.grey)
                    .icon(glyph::SHARE);
            }
            if can_rename {
                delete();
            }
            menu.len() - before
        };
        // PecoFence's own entries have a glyph each, as in the fence menu and the tray menu.
        menu.item(
            CMD_ITEM_OPEN,
            pecofence_core::i18n::text("打开\tEnter"),
            false,
            false,
        )
        .icon(glyph::OPEN)
        .key('O')
        .default_item(CMD_ITEM_OPEN);
        if admin {
            menu.item(
                CMD_ITEM_RUNAS,
                pecofence_core::i18n::text("以管理员身份运行\tCtrl+Shift+Enter"),
                false,
                false,
            )
            .icon(glyph::SHIELD);
        }
        if single_bin {
            // A bin too big to answer quickly is taken for full.
            let full = shell::recycle_bin_has_items_now(Duration::from_millis(200)).unwrap_or(true);
            menu.item(
                CMD_ITEM_EMPTY_BIN,
                pecofence_core::i18n::text("清空回收站"),
                false,
                !full,
            )
            .icon(glyph::CLEAR);
        }
        // A shortcut gets Windows' own 打开文件所在的位置: it opens the target's folder with the
        // target selected, as on Explorer's desktop. Ours, under the same name, would select
        // the shortcut itself, so Windows' entry stays alone.
        // What can never apply to this selection stays out, as in Explorer's menus, rather than
        // stand there greyed: 打开文件所在位置 for several icons or a special icon (回收站,
        // 此电脑), 重命名 and 删除 for a special icon.
        let one_file = items.len() == 1 && !single_namespace;
        if !target_location && one_file {
            menu.item(
                CMD_ITEM_LOCATION,
                pecofence_core::i18n::text("打开文件所在位置"),
                false,
                false,
            )
            .icon(glyph::FOLDER_OPEN);
        }
        // Where 剪切, 复制, 重命名, 共享 and 删除 go in Windows 11's look when they are no buttons.
        let after_open = menu.len() - shell_rows;
        if can_rename && !w11 {
            rename();
            delete();
        }
        menu.separator();
        if self.single_folder_of(items).is_some() {
            menu.item(
                CMD_ITEM_PORTAL,
                pecofence_core::i18n::text("在桌面显示此文件夹"),
                false,
                false,
            )
            .icon(glyph::FOLDER);
        }
        // A smart fence's results are files where they are: they have no fence to move to,
        // and 移出 would move the real file to the desktop (open, rename, delete, properties
        // and the Windows menu stay).
        if self.state.smart_spec(fence).is_none() {
            let inbox = self.state.inbox_id();
            let from_portal = self.state.portal_path(fence).is_some();
            let move_menu = PopupMenu::new();
            let targets: Vec<(u32, String, bool)> = self
                .state
                .fences()
                .iter()
                .enumerate()
                // A tool or smart fence holds no items; a folder fence takes the files into its
                // folder (the index stays the fence's own).
                .filter(|(_, f)| f.holds_items() || self.state.move_target_folder(f.id).is_some())
                .map(|(i, f)| {
                    let label = if self.state.move_target_folder(f.id).is_some() {
                        pecofence_core::i18n::format(
                            "{0}（文件会移到此文件夹）",
                            &[menu_label(&self.state.display_title(f))],
                        )
                    } else if from_portal {
                        pecofence_core::i18n::format(
                            "{0}（文件会移到桌面）",
                            &[menu_label(&f.title)],
                        )
                    } else {
                        menu_label(&f.title)
                    };
                    (CMD_ITEM_MOVE_BASE + i as u32, label, f.id == fence)
                })
                .collect();
            for (id, title, disabled) in &targets {
                move_menu.item(*id, title, false, *disabled);
            }
            menu.submenu(pecofence_core::i18n::text("移动到栅栏"), move_menu)
                .icon(glyph::MOVE_TO);
            if let Some(ext) = self.ext_rule_offer(fence, items) {
                menu.item(
                    CMD_ITEM_EXT_RULE,
                    &pecofence_core::i18n::format("以后把 {0} 文件都放到这里", &[ext]),
                    false,
                    false,
                )
                .icon(glyph::BROOM);
            }
            // Nothing to move out of 「桌面」 itself.
            if inbox != Some(fence) {
                menu.item(
                    CMD_ITEM_TO_INBOX,
                    if self.state.portal_path(fence).is_some() {
                        pecofence_core::i18n::text("移出到桌面（移动文件）")
                    } else {
                        pecofence_core::i18n::text("移出栅栏（放回“桌面”）")
                    },
                    false,
                    false,
                )
                .icon(glyph::REMOVE);
            }
        }
        if self
            .window_for(fence)
            .is_some_and(|w| w.is_desktop_arranged())
        {
            menu.separator()
                .item(
                    CMD_ITEM_DESKTOP_LAYOUT,
                    pecofence_core::i18n::text("像桌面一样排列"),
                    true,
                    false,
                )
                .item(
                    CMD_ITEM_FREE_PLACEMENT,
                    pecofence_core::i18n::text("自由摆放"),
                    self.state.fence(fence).is_some_and(|f| f.free_placement),
                    false,
                );
            // 排序方式 here too (GitHub #331): the menu of 「桌面」 itself opens only from the
            // empty corner of an icon's cell, and the bare desktop between the icons is Windows'.
            if let Some(f) = self.state.fence(fence) {
                menu.submenu(
                    pecofence_core::i18n::text("排序方式"),
                    self.sort_submenu(f, CMD_ITEM_SORT_FIRST),
                )
                .icon(glyph::SORT);
            }
            menu.item(
                CMD_ITEM_FENCE_OPTIONS,
                pecofence_core::i18n::text("栅栏选项…"),
                false,
                false,
            )
            .icon(glyph::SETTING);
        }
        menu.separator();
        menu.append_again();
        // 剪切, 复制 and 属性 are always ours. Windows' part has rows for them, which choose
        // our commands; without them the rows are ours too, in Explorer's place and by the
        // code of Ctrl+X, Ctrl+C and Alt+Enter.
        if !w11 && !has("cut") && !(part.is_some() && no_files) {
            menu.item(
                CMD_ITEM_CUT,
                pecofence_core::i18n::text("剪切\tCtrl+X"),
                false,
                no_files,
            )
            .key('T')
            .item(
                CMD_ITEM_COPY,
                pecofence_core::i18n::text("复制\tCtrl+C"),
                false,
                no_files,
            )
            .key('C')
            .separator();
        }
        if w11 || !has("properties") {
            let text = pecofence_core::i18n::text("属性\tAlt+Enter");
            let text = lettered(text, windows("properties"));
            menu.item(CMD_ITEM_PROPERTIES, &text, false, false).key('R');
            if w11 {
                menu.icon(glyph::REPAIR);
            }
        }
        menu.tidy_separators();
        if w11 {
            // Beside the pointer, as in File Explorer's menu: below the rows when the menu comes
            // up over the icon.
            match at.map_or(Some(false), |at| menu.command_row_place(at)) {
                Some(true) => {
                    menu.separator();
                    menu.command_row(buttons());
                }
                Some(false) => {
                    menu.insert_from(0);
                    menu.command_row(buttons());
                    menu.separator();
                }
                None => {
                    menu.insert_from(after_open);
                    buttons();
                }
            }
            menu.append_again();
            menu.tidy_separators();
        }
        menu.windows_11_look();
        {
            // Where the build's time went: finding the files, binding Windows' menu object,
            // Windows' and the menu extensions' entries (QueryContextMenu), reading the
            // entries' verbs, PecoFence's own entries.
            let total = started.elapsed();
            let ms = crate::share_log::millis;
            let (paths_ms, bind_ms, query_ms, verbs_ms, own_ms) = (
                ms(paths_done),
                ms(bound - paths_done),
                ms(queried - bound),
                ms(verbs_done - queried),
                ms(total - verbs_done),
            );
            if target_location {
                tracing::info!(
                    items = items.len(),
                    shell_ids = shell_items,
                    shell_rows,
                    rows = menu.len(),
                    own_location = false,
                    ms = total.as_millis() as u64,
                    paths_ms,
                    bind_ms,
                    query_ms,
                    verbs_ms,
                    own_ms,
                    "item menu built: Windows' open file location (shortcut target) replaces ours"
                );
            } else {
                tracing::info!(
                    items = items.len(),
                    shell_ids = shell_items,
                    shell_rows,
                    rows = menu.len(),
                    own_location = true,
                    ms = total.as_millis() as u64,
                    paths_ms,
                    bind_ms,
                    query_ms,
                    verbs_ms,
                    own_ms,
                    reason = ?without,
                    "item menu built"
                );
            }
        }
        Some((menu, part, paths))
    }

    /// The rows of 排序方式 for fence `f`, their commands counted from `first` in the order of
    /// `CMD_FENCE_SORT_MANUAL` and the ones after it: the fence menu's own, or
    /// `CMD_ITEM_SORT_FIRST` in the menu of a loose icon.
    fn sort_submenu(&self, f: &pecofence_core::Fence, first: u32) -> PopupMenu {
        let id = |cmd: u32| first + (cmd - CMD_FENCE_SORT_MANUAL);
        // The tick follows the displayed order. Smart search results cannot be reordered.
        let sort = self.state.shown_sort(f);
        let descending = sort.descending(f.view.reverse);
        let sort_menu = PopupMenu::new();
        sort_menu
            .item(
                id(CMD_FENCE_SORT_MANUAL),
                pecofence_core::i18n::text("手动"),
                sort == SortMode::Manual,
                !self.state.keeps_manual_order(f),
            )
            .radio()
            .item(
                id(CMD_FENCE_SORT_NAME),
                pecofence_core::i18n::text("按名称"),
                sort == SortMode::Name,
                false,
            )
            .radio()
            .item(
                id(CMD_FENCE_SORT_TYPE),
                pecofence_core::i18n::text("按类型"),
                sort == SortMode::Type,
                false,
            )
            .radio()
            .item(
                id(CMD_FENCE_SORT_DATE),
                pecofence_core::i18n::text("按修改日期"),
                sort == SortMode::Date,
                false,
            )
            .radio()
            .item(
                id(CMD_FENCE_SORT_SIZE),
                pecofence_core::i18n::text("按大小"),
                sort == SortMode::Size,
                false,
            )
            .radio()
            .item(
                id(CMD_FENCE_SORT_OPENED),
                pecofence_core::i18n::text("按打开次数"),
                sort == SortMode::OpenCount,
                false,
            )
            .radio()
            .separator()
            .item(
                id(CMD_FENCE_SORT_ASCENDING),
                pecofence_core::i18n::text("升序"),
                !descending,
                false,
            )
            .radio()
            .item(
                id(CMD_FENCE_SORT_DESCENDING),
                pecofence_core::i18n::text("降序"),
                descending,
                false,
            )
            .radio()
            .separator()
            .item(
                id(CMD_FENCE_SORT_FOLDERS_FIRST),
                pecofence_core::i18n::text("文件夹优先"),
                f.view.folders_first,
                false,
            )
            .separator()
            .item(
                id(CMD_FENCE_SORT_GROUP),
                pecofence_core::i18n::text("按时间分组"),
                f.view.group_by_date,
                false,
            );
        sort_menu
    }

    /// A row of 排序方式 chosen for `fence`, in its own menu or in the menu of a loose icon.
    /// On a 「桌面」 that places its icons freely every row lines the icons up from the top left,
    /// also the order that is ticked already (GitHub #331: the way to tidy the icons again
    /// without leaving 自由摆放), and the cells they stood in are one step of Ctrl+Z.
    fn fence_sort_command(&mut self, fence: FenceId, cmd: u32, why: &str) {
        let Some(f) = self.state.fence(fence).cloned() else {
            return;
        };
        let cells: Vec<(ItemId, [u16; 2])> = if f.free_placement {
            (f.desktop_cells.iter()).map(|(i, c)| (*i, *c)).collect()
        } else {
            Vec::new()
        };
        match cmd {
            CMD_FENCE_SORT_ASCENDING | CMD_FENCE_SORT_DESCENDING => {
                self.set_sort_direction(fence, cmd == CMD_FENCE_SORT_DESCENDING);
                self.state.line_up_free_cells(fence);
            }
            CMD_FENCE_SORT_FOLDERS_FIRST => {
                self.state.set_folders_first(fence, !f.view.folders_first)
            }
            // Also switches to date order; `refresh_fence` pushes the flag, the re-sorted
            // items, the header indicator and the auto height.
            CMD_FENCE_SORT_GROUP => {
                if !f.view.group_by_date {
                    self.start_sort_direction(fence, SortMode::Date);
                }
                self.state.set_group_by_date(fence, !f.view.group_by_date)
            }
            _ => {
                let sort = match cmd {
                    CMD_FENCE_SORT_NAME => SortMode::Name,
                    CMD_FENCE_SORT_TYPE => SortMode::Type,
                    CMD_FENCE_SORT_DATE => SortMode::Date,
                    CMD_FENCE_SORT_SIZE => SortMode::Size,
                    CMD_FENCE_SORT_OPENED => SortMode::OpenCount,
                    _ => SortMode::Manual,
                };
                self.start_sort_direction(fence, sort);
                self.state.set_sort(fence, sort);
                // The ticked order chosen again changes nothing above: the icons line up all
                // the same.
                self.state.line_up_free_cells(fence);
            }
        }
        let lined_up = !cells.is_empty()
            && (self.state.fence(fence)).is_some_and(|f| f.desktop_cells.is_empty());
        tracing::info!(%fence, cmd, why, lined_up, cells = cells.len(), "sort order chosen in a menu");
        if lined_up {
            self.note_order_for_undo(fence, Vec::new(), cells);
        }
        self.refresh_fence(fence);
        self.schedule_save();
    }

    /// 升序 or 降序 of the order the fence shows.
    pub(super) fn set_sort_direction(&mut self, fence: FenceId, descending: bool) {
        if let Some(f) = self.state.fence(fence) {
            let reverse = self.state.shown_sort(f).descending(false) != descending;
            self.state.set_reverse(fence, reverse);
        }
    }

    /// Before the user's choice of another order: it starts in its own first direction, as in
    /// File Explorer (按修改日期 with the newest on top, whatever 按名称 was in). 手动 starts from
    /// the icons as they stand and keeps the direction.
    pub(super) fn start_sort_direction(&mut self, fence: FenceId, sort: SortMode) {
        if sort != SortMode::Manual
            && (self.state.fence(fence)).is_some_and(|f| self.state.shown_sort(f) != sort)
        {
            self.state.set_reverse(fence, false);
        }
    }

    /// Fence background / title menu. Frequent actions only; per-fence properties (appearance,
    /// spacing, auto height, quick-hide exclusion, dock, portal flags) live on the settings
    /// page's 「栅栏」 tab, reached through 栅栏选项….
    pub(super) fn show_fence_menu(&mut self, fence: FenceId, x: i32, y: i32) {
        // `fence` may be a tab: window-level items (roll, lock) act on its host `h`, content
        // items (view, sort, new, delete) on the fence itself.
        let Some(f) = self.state.fence(fence).cloned() else {
            return;
        };
        let host = self.state.host_of(fence);
        let h = self.state.fence(host).cloned().unwrap_or_else(|| f.clone());
        pecofence_platform::tray::menu_opens_at(x, y);
        let menu = PopupMenu::new();
        // What 新建 offers beside 文件夹 and 文本文档, where the fence takes new files.
        let new_kinds = if f.tool.is_none() && f.smart.is_none() {
            pecofence_platform::shell_new::new_kinds()
        } else {
            Vec::new()
        };
        let rolled = self.fences.get(&host).is_some_and(|w| w.is_rolled());
        // 像桌面一样排列 places itself: no roll, no lock.
        let arranged = self
            .fences
            .get(&host)
            .is_some_and(|w| w.is_desktop_arranged());
        menu.item(
            CMD_FENCE_ROLL,
            if rolled {
                pecofence_core::i18n::text("展开")
            } else {
                pecofence_core::i18n::text("收起")
            },
            false,
            arranged,
        )
        .icon(if rolled {
            glyph::CHEVRON_DOWN
        } else {
            glyph::CHEVRON_UP
        })
        .item(
            CMD_FENCE_RENAME,
            pecofence_core::i18n::text("重命名"),
            false,
            false,
        )
        .icon(glyph::RENAME);
        if self.filterable(fence) {
            menu.item(
                CMD_FENCE_FILTER,
                pecofence_core::i18n::text("筛选…\tCtrl+F"),
                false,
                false,
            )
            .icon(glyph::SEARCH);
            if self.fence_filter(fence).is_some() {
                menu.item(
                    CMD_FENCE_FILTER_CLEAR,
                    pecofence_core::i18n::text("清除筛选\tEsc"),
                    false,
                    false,
                );
            }
            // A virtual collection has no search folder to save.
            if self.fence_filter(fence).is_some()
                && (f.smart.is_some() || self.state.portal_path(fence).is_some())
            {
                // A 任一 search of two rows or more and the filter cannot be one search: the
                // filter would be one more 任一 row, and the fence would show far more.
                let any_rows = f
                    .smart
                    .as_ref()
                    .filter(|s| s.matching == pecofence_core::smart::SmartMatch::Any)
                    .map_or(0, |s| s.rows());
                let off = any_rows >= 2;
                if off {
                    tracing::info!(%fence, rows = any_rows, "save filter as smart fence: off for an any search of several rows");
                }
                menu.item(
                    CMD_FENCE_SAVE_SMART,
                    pecofence_core::i18n::text("把筛选存为智能栅栏"),
                    false,
                    off,
                )
                .icon(glyph::SEARCH);
                if off {
                    menu.tip(pecofence_core::i18n::text(
                        "这个栅栏的条件是“任一”，筛选不能存为智能栅栏。",
                    ));
                }
            }
        }
        // 智能栅栏: change the search, run it now, see its folders, start or get Everything.
        if let Some(spec) = f.smart.as_ref() {
            menu.item(
                CMD_FENCE_SMART_EDIT,
                pecofence_core::i18n::text("编辑条件…"),
                false,
                false,
            )
            .icon(glyph::FILTER)
            .item(
                CMD_FENCE_SMART_REFRESH,
                pecofence_core::i18n::text("立即刷新\tF5"),
                false,
                false,
            )
            .icon(glyph::REFRESH);
            if !spec.folders.is_empty() {
                menu.item(
                    CMD_FENCE_SMART_FOLDER,
                    pecofence_core::i18n::text("在资源管理器中打开文件夹"),
                    false,
                    false,
                )
                .icon(glyph::FOLDER_OPEN);
            }
            if self.smart_needs_everything(fence) {
                menu.item(
                    CMD_FENCE_SMART_EVERYTHING,
                    super::smart::everything_action_label(),
                    false,
                    self.everything_installing,
                );
            }
        }
        let portal_dir = self.state.portal_path(fence);
        if portal_dir.is_some() {
            menu.item(
                CMD_FENCE_OPEN_FOLDER,
                pecofence_core::i18n::text("在资源管理器中打开文件夹"),
                false,
                false,
            )
            .icon(glyph::FOLDER_OPEN);
            if self.state.can_go_up(fence) {
                menu.item(
                    CMD_PORTAL_UP,
                    pecofence_core::i18n::text("返回上一级\tBackspace"),
                    false,
                    false,
                )
                .icon(glyph::UP);
            }
            if self.state.portal_navigated(fence) {
                menu.item(
                    CMD_PORTAL_HOME,
                    pecofence_core::i18n::text("返回最初的文件夹"),
                    false,
                    false,
                )
                .icon(glyph::HOME);
            }
        }
        menu.separator();
        let tabs = self.state.tabs_of(host);
        let tab_idx = tabs.iter().position(|t| *t == fence).unwrap_or(0);
        // A tool fence (小工具) has no items to view, sort, create or paste: its own rows
        // stand in their place.
        if f.tool == Some(pecofence_core::FenceTool::Note) {
            menu.item(
                CMD_FENCE_EDIT_NOTE,
                pecofence_core::i18n::text("编辑便签"),
                false,
                false,
            )
            .icon(glyph::EDIT)
            .item(
                CMD_FENCE_ADD_TODO,
                pecofence_core::i18n::text("添加待办"),
                false,
                false,
            )
            .icon(glyph::TODO);
        } else if f.tool == Some(pecofence_core::FenceTool::Script) {
            let spec = self.state.config.scripts.get(&fence);
            let has_path = spec.is_some_and(|s| !s.path.is_empty());
            let plugin = spec.and_then(|s| super::plugins::plugin_id(&s.path));
            if let Some(id) = plugin {
                // A plugin fence whose view holds a note (the notes plugin) is edited as a note.
                if self.state.note_inputs.contains(&fence) {
                    menu.item(
                        CMD_FENCE_EDIT_NOTE,
                        pecofence_core::i18n::text("编辑便签"),
                        false,
                        false,
                    )
                    .icon(glyph::EDIT)
                    .item(
                        CMD_FENCE_ADD_TODO,
                        pecofence_core::i18n::text("添加待办"),
                        false,
                        false,
                    )
                    .icon(glyph::TODO);
                }
                // A plugin fence: its settings and details on the settings page, and a restart.
                // Items and shortcuts are settings of the fence too.
                let has_settings = self.plugin(id).is_some_and(|p| {
                    let m = &p.manifest;
                    !m.settings.is_empty()
                        || m.permissions.launch
                        || !m.permissions.commands.is_empty()
                });
                menu.item(
                    CMD_FENCE_PLUGIN_SETTINGS,
                    pecofence_core::i18n::text("插件设置"),
                    false,
                    !has_settings,
                )
                .icon(glyph::SETTING)
                .item(
                    CMD_FENCE_SCRIPT_PICK,
                    pecofence_core::i18n::text("插件详情"),
                    false,
                    false,
                )
                .icon(glyph::DOCUMENT)
                .item(
                    CMD_FENCE_SCRIPT_RUN,
                    pecofence_core::i18n::text("重新启动插件"),
                    false,
                    false,
                )
                .icon(glyph::REFRESH);
                if self.state.config.plugins.local.contains_key(id) {
                    let label = pecofence_core::i18n::text("打开插件日志");
                    menu.item(CMD_FENCE_PLUGIN_LOG, label, false, false)
                        .icon(glyph::DOCUMENT);
                }
                self.add_plugin_menu(&menu, fence, id, (x, y));
            } else {
                let interval = spec.map_or(0, |s| s.interval_minutes);
                let interval_menu = PopupMenu::new();
                for (i, minutes) in pecofence_core::ScriptSpec::INTERVALS
                    .into_iter()
                    .enumerate()
                {
                    let label = if minutes == 1 {
                        pecofence_core::i18n::text("1 分钟").to_string()
                    } else if minutes == 60 {
                        pecofence_core::i18n::text("1 小时").to_string()
                    } else if minutes < 60 {
                        pecofence_core::i18n::format("{0} 分钟", &[minutes.to_string()])
                    } else {
                        pecofence_core::i18n::format("{0} 小时", &[(minutes / 60).to_string()])
                    };
                    interval_menu
                        .item(
                            CMD_FENCE_SCRIPT_INTERVAL_BASE + i as u32,
                            &label,
                            interval == minutes,
                            false,
                        )
                        .radio();
                }
                menu.item(
                    CMD_FENCE_SCRIPT_RUN,
                    pecofence_core::i18n::text("立即运行"),
                    false,
                    !has_path,
                )
                .icon(glyph::PLAY)
                .item(
                    CMD_FENCE_SCRIPT_PICK,
                    pecofence_core::i18n::text("选择脚本…"),
                    false,
                    false,
                )
                .icon(glyph::DOCUMENT)
                .submenu(pecofence_core::i18n::text("运行间隔"), interval_menu)
                .icon(glyph::CLOCK)
                .item(
                    CMD_FENCE_SCRIPT_EDIT,
                    pecofence_core::i18n::text("编辑脚本"),
                    false,
                    !has_path,
                )
                .icon(glyph::EDIT)
                .item(
                    CMD_FENCE_SCRIPT_FOLDER,
                    pecofence_core::i18n::text("打开脚本所在的文件夹"),
                    false,
                    !has_path,
                )
                .icon(glyph::FOLDER_OPEN);
            }
        } else if f.tool == Some(pecofence_core::FenceTool::Clock) {
            // An entry with an icon shows no check mark: like 锁定位置和大小, it names what a
            // click does now.
            let label = if self.state.config.settings.tools.clock_seconds {
                pecofence_core::i18n::text("不显示秒")
            } else {
                pecofence_core::i18n::text("显示秒")
            };
            menu.item(CMD_FENCE_CLOCK_SECONDS, label, false, false)
                .icon(glyph::CLOCK);
        } else {
            // One choice of several shows a bullet when it is the chosen one, a switch a check
            // mark, as in Explorer's 查看 and 排序方式.
            let view_menu = PopupMenu::new();
            view_menu
                .item(
                    CMD_FENCE_VIEW_ICONS,
                    pecofence_core::i18n::text("图标"),
                    f.view.layout == ViewLayout::Icons,
                    false,
                )
                .radio()
                .item(
                    CMD_FENCE_VIEW_LIST,
                    pecofence_core::i18n::text("列表"),
                    f.view.layout == ViewLayout::List,
                    false,
                )
                .radio()
                .item(
                    CMD_FENCE_VIEW_DETAILS,
                    pecofence_core::i18n::text("详细信息"),
                    f.view.layout == ViewLayout::Details,
                    false,
                )
                .radio()
                .separator();
            // A size between the presets (the settings slider) checks none of them.
            let names = [
                pecofence_core::i18n::text("小图标"),
                pecofence_core::i18n::text("中等图标"),
                pecofence_core::i18n::text("较大图标"),
                pecofence_core::i18n::text("大图标"),
            ];
            for (cmd, (size, name)) in
                (CMD_FENCE_ICON_FIRST..).zip(ICON_SIZE_PRESETS.into_iter().zip(names))
            {
                view_menu
                    .item(cmd, name, f.view.icon_size == size, false)
                    .radio();
            }
            // The letters of Explorer's 查看(V), 排序方式(O), 新建(W), 粘贴(P) and 撤消(U).
            menu.submenu(pecofence_core::i18n::text("视图"), view_menu)
                .icon(glyph::VIEW_ALL)
                .key('V');
            let sort_menu = self.sort_submenu(&f, CMD_FENCE_SORT_MANUAL);
            menu.submenu(pecofence_core::i18n::text("排序方式"), sort_menu)
                .icon(glyph::SORT)
                .key('O');
            let new_menu = PopupMenu::new();
            new_menu
                .item(
                    CMD_FENCE_NEW_FOLDER,
                    pecofence_core::i18n::text("新建\x04文件夹"),
                    false,
                    false,
                )
                .icon(glyph::FOLDER)
                .item(
                    CMD_FENCE_NEW_TEXT,
                    pecofence_core::i18n::text("文本文档"),
                    false,
                    false,
                )
                .icon(glyph::DOCUMENT);
            // The other kinds Explorer's 新建 has on this PC (a Word document, a picture, an
            // archive …), under the names Windows gives them.
            for (i, kind) in new_kinds.iter().enumerate() {
                new_menu.item(
                    CMD_FENCE_NEW_KIND + i as u32,
                    &menu_label(&kind.name),
                    false,
                    false,
                );
            }
            new_menu.separator().item(
                CMD_TAB_NEW,
                pecofence_core::i18n::text("新建\x04标签页"),
                false,
                false,
            );
            // A smart fence shows a search: nothing is made or pasted into it.
            if f.smart.is_none() {
                menu.submenu(pecofence_core::i18n::text("新建"), new_menu)
                    .icon(glyph::ADD)
                    .key('W')
                    .item(
                        CMD_FENCE_PASTE,
                        pecofence_core::i18n::text("粘贴\tCtrl+V"),
                        false,
                        !clipboard::has_file_list(),
                    )
                    .icon(glyph::PASTE)
                    .key('P');
            }
        }
        // What Ctrl+Z would undo now (a delete, a move, a rename, a merge, …): Explorer has
        // the entry in this place, for whoever looks for it with the mouse. Every kind of
        // fence has it, and the 标签页 submenu below.
        if !self.undo.is_empty() {
            menu.item(
                CMD_FENCE_UNDO,
                &format!("{}\tCtrl+Z", pecofence_core::i18n::text("撤销")),
                false,
                false,
            )
            .icon(glyph::UNDO)
            .key('U');
        }
        // Tabbed fences (Fences 6): split a tab out, move it along the strip, or merge this
        // fence into another window. Hidden when none of that applies. A tool (小工具) that is
        // switched off has no window to merge into.
        let other_hosts: Vec<(u32, String)> = self
            .state
            .host_fences()
            .iter()
            .enumerate()
            .filter(|(_, o)| o.id != host)
            .filter(|(_, o)| o.tool.is_none() || self.fences.contains_key(&o.id))
            // A window of another virtual desktop is not on screen to merge into.
            .filter(|(_, o)| self.on_current_desktop(o.id))
            .filter(|(_, o)| {
                !self
                    .fences
                    .get(&o.id)
                    .is_some_and(|w| w.is_desktop_arranged())
            })
            .map(|(i, o)| (CMD_TAB_ATTACH_BASE + i as u32, o.title.clone()))
            .collect();
        let other_hosts = if self
            .fences
            .get(&host)
            .is_some_and(|w| w.is_desktop_arranged())
        {
            Vec::new()
        } else {
            other_hosts
        };
        if tabs.len() >= 2 || !other_hosts.is_empty() {
            let tab_menu = PopupMenu::new();
            if tabs.len() >= 2 {
                // A left tab column moves its tabs up and down.
                let (earlier, later) =
                    if self.ctx.behavior.tab_bar.get() == pecofence_core::TabBar::Left {
                        (
                            pecofence_core::i18n::text("上移"),
                            pecofence_core::i18n::text("下移"),
                        )
                    } else {
                        (
                            pecofence_core::i18n::text("左移"),
                            pecofence_core::i18n::text("右移"),
                        )
                    };
                tab_menu
                    .item(CMD_TAB_MOVE_LEFT, earlier, false, tab_idx == 0)
                    .item(CMD_TAB_MOVE_RIGHT, later, false, tab_idx + 1 >= tabs.len())
                    .item(
                        CMD_TAB_DETACH,
                        pecofence_core::i18n::text("拆出为独立栅栏"),
                        false,
                        false,
                    );
            }
            if !other_hosts.is_empty() {
                if tabs.len() >= 2 {
                    tab_menu.separator();
                }
                let attach_menu = PopupMenu::new();
                for (id, title) in &other_hosts {
                    attach_menu.item(*id, &menu_label(title), false, false);
                }
                tab_menu.submenu(pecofence_core::i18n::text("合并到…"), attach_menu);
            }
            menu.submenu(pecofence_core::i18n::text("标签页"), tab_menu)
                .icon(glyph::TAB);
        }
        // This fence's own settings, then (last) 添加到桌面 with what makes something new on
        // the desktop, as Explorer keeps 新建 in a submenu below the object's own commands.
        menu.separator();
        // Fences of icons fit their height to them; nothing to fit while it is rolled, sized
        // by 自动高度 already, locked, or placed like the desktop.
        if f.tool.is_none() {
            menu.item(
                CMD_FENCE_FIT,
                pecofence_core::i18n::text("适应内容大小"),
                false,
                arranged || rolled || h.locked || h.view.auto_height,
            )
            .icon(glyph::FIT);
        }
        menu.item(
            CMD_FENCE_LOCK,
            if h.locked {
                pecofence_core::i18n::text("解除锁定")
            } else {
                pecofence_core::i18n::text("锁定位置和大小")
            },
            false,
            arranged,
        )
        .icon(if h.locked { glyph::UNLOCK } else { glyph::LOCK });
        // 在哪个虚拟桌面显示: offered once there is more than one virtual desktop (or the
        // window is bound to one already). 「桌面」 shows on every desktop: new desktop items
        // land there.
        // A window that holds 「桌面」 as one of its tabs counts as 「桌面」.
        let holds_inbox = self.state.window_holds_inbox(fence);
        let desktops = if holds_inbox {
            Vec::new()
        } else {
            self.desktop_labels()
        };
        if desktops.len() > 1 || (!holds_inbox && !h.virtual_desktops.is_empty()) {
            let vd_menu = PopupMenu::new();
            vd_menu
                .item(
                    CMD_FENCE_VD_ALL,
                    pecofence_core::i18n::text("所有虚拟桌面"),
                    h.virtual_desktops.is_empty(),
                    false,
                )
                .separator();
            for (i, (key, label, current)) in desktops.iter().enumerate().take(VD_MENU_MAX) {
                let label = menu_label(label);
                let label = if *current {
                    pecofence_core::i18n::format("{0}（当前）", std::slice::from_ref(&label))
                } else {
                    label
                };
                let on = h
                    .virtual_desktops
                    .iter()
                    .any(|d| d.eq_ignore_ascii_case(key));
                vd_menu.item(CMD_FENCE_VD_BASE + i as u32, &label, on, false);
            }
            menu.submenu(pecofence_core::i18n::text("在哪个虚拟桌面显示"), vd_menu)
                .icon(glyph::TASK_VIEW);
        }
        menu.item(
            CMD_FENCE_OPTIONS,
            pecofence_core::i18n::text("栅栏选项…"),
            false,
            false,
        )
        .icon(glyph::SETTING);
        // The inbox cannot go (new desktop items land there), but it can stay out of sight
        // while it is empty.
        if f.kind == FenceKind::Inbox {
            menu.item(
                CMD_FENCE_HIDE_EMPTY,
                pecofence_core::i18n::text("为空时自动隐藏"),
                f.hide_when_empty,
                false,
            )
            .item(
                CMD_FENCE_DESKTOP_LAYOUT,
                pecofence_core::i18n::text("像桌面一样排列"),
                f.desktop_layout,
                false,
            )
            .item(
                CMD_FENCE_FREE_PLACEMENT,
                pecofence_core::i18n::text("自由摆放"),
                f.free_placement,
                !f.desktop_layout,
            );
        } else {
            menu.item(
                CMD_FENCE_DELETE,
                pecofence_core::i18n::text("删除栅栏"),
                false,
                false,
            )
            .icon(glyph::DELETE);
        }
        let add_menu = PopupMenu::new();
        add_menu
            .item(
                CMD_FENCE_NEW,
                pecofence_core::i18n::text("新建栅栏"),
                false,
                false,
            )
            .icon(glyph::ADD_TO);
        if self.state.config.settings.tools.enabled {
            add_menu
                .item(
                    CMD_FENCE_NEW_NOTE,
                    pecofence_core::i18n::text("新建便签"),
                    false,
                    false,
                )
                .icon(glyph::NOTE);
            self.add_new_tool(&add_menu, CMD_FENCE_NEW_TOOL);
        }
        add_menu
            .submenu(
                pecofence_core::i18n::text("在桌面显示文件夹"),
                Self::show_folder_submenu(CMD_FENCE_SHOW_FOLDER),
            )
            .icon(glyph::FOLDER)
            .item(
                CMD_FENCE_NEW_SMART,
                pecofence_core::i18n::text("新建智能栅栏…"),
                false,
                false,
            )
            .icon(glyph::SEARCH);
        menu.separator()
            .submenu(pecofence_core::i18n::text("添加到桌面"), add_menu)
            .icon(glyph::MONITOR);
        tracing::info!(
            fence = %fence,
            host = %host,
            labels = ?menu.labels(),
            "fence menu built"
        );
        let owner = self
            .fences
            .get(&host)
            .map(|w| w.hwnd())
            .unwrap_or(self.control.hwnd());
        // Saved first, as for the tray menu.
        self.state.save_if_dirty();
        // Our own entries only: in the look of Windows 11's menus where Windows has it.
        menu.windows_11_look();
        let cmd = self.track_menu("fence", || menu.show_context(owner, x, y));
        tracing::info!(cmd, "fence menu closed");
        match cmd {
            CMD_FENCE_ROLL => self.toggle_roll(host),
            CMD_FENCE_RENAME => self.begin_rename(fence),
            CMD_TAB_NEW if !self.fence_room_or_notice() => {}
            CMD_TAB_NEW => {
                let rect = self.fences.get(&host).map(|w| w.rect()).unwrap_or(RECT {
                    left: x,
                    top: y,
                    right: x + 240,
                    bottom: y + 200,
                });
                if let Some(id) = self
                    .state
                    .new_fence(pecofence_core::i18n::text("新标签页"), rect)
                {
                    self.state.attach_tab(id, host);
                    self.resync_windows();
                    self.apply_fence_view(host);
                    self.schedule_save();
                }
            }
            CMD_TAB_DETACH => {
                if let Some(change) = self.detach_tab(fence, x, y, false) {
                    self.note_split_for_undo(change, false);
                }
            }
            CMD_TAB_MOVE_LEFT => self.reorder_tab(host, fence, tab_idx.saturating_sub(1)),
            CMD_TAB_MOVE_RIGHT => self.reorder_tab(host, fence, tab_idx + 1),
            CMD_FENCE_PASTE => self.paste_into(fence),
            CMD_FENCE_UNDO => self.undo_last("fence menu"),
            c if c >= CMD_TAB_ATTACH_BASE
                && c < CMD_TAB_ATTACH_BASE + self.state.host_fences().len() as u32 =>
            {
                let idx = (c - CMD_TAB_ATTACH_BASE) as usize;
                // The merged window's tabs in their order (attach_tab adds them in storage
                // order, which may interleave them with the target's tabs).
                let moved = self.state.tabs_of(fence);
                // Where a window of its own stood: Ctrl+Z puts it back there.
                let before = (self.state.host_of(fence) == fence)
                    .then(|| self.state.fence(fence).map(|f| self.state.fence_px_rect(f)))
                    .flatten();
                if let Some(target) = self.state.host_fences().get(idx).map(|o| o.id)
                    && self.state.attach_tab(fence, target)
                {
                    for tab in &moved {
                        self.state.reorder_tab(target, *tab, usize::MAX);
                    }
                    // The merged fence's own window (if it had one) goes away in resync.
                    self.resync_windows();
                    self.apply_fence_view(target);
                    if let Some(w) = self.fences.get(&target) {
                        self.queue.push(Command::RaiseFence(w.hwnd()));
                    }
                    if let Some(px) = before {
                        self.note_menu_merge_for_undo(
                            fence,
                            &moved,
                            RECT {
                                left: px.left,
                                top: px.top,
                                right: px.right,
                                bottom: px.bottom,
                            },
                        );
                        // Its window had the keyboard and is gone (as after a merge by drag).
                        self.give_keyboard(target, "a fence merged into it");
                    }
                    self.schedule_save();
                }
            }
            CMD_FENCE_OPEN_FOLDER => self.open_portal_folder(fence, "fence menu"),
            CMD_PORTAL_UP => self.portal_up(fence),
            CMD_FENCE_FILTER => self.open_fence_filter(fence, "fence menu", false),
            CMD_FENCE_FILTER_CLEAR => self.set_fence_filter(fence, String::new(), "fence menu"),
            CMD_FENCE_SAVE_SMART => self.save_filter_as_smart(fence, x, y),
            CMD_FENCE_SMART_REFRESH => self.run_smart(fence, "fence menu"),
            CMD_FENCE_SMART_FOLDER => {
                // Each folder the search takes in its own Explorer window.
                let dirs = self
                    .state
                    .smart_spec(fence)
                    .map(|s| s.folders.clone())
                    .unwrap_or_default();
                // On a thread of its own, one after the other (`open_detached`).
                std::thread::spawn(move || {
                    let _ole = pecofence_platform::com::OleGuard::init();
                    let opened = dirs
                        .iter()
                        .filter(|d| {
                            super::portals::open_folder_in_explorer(std::path::Path::new(d))
                        })
                        .count();
                    tracing::info!(%fence, folders = dirs.len(), opened, "smart fence: its folders opened in Explorer");
                });
            }
            CMD_FENCE_SMART_EVERYTHING => self.start_or_install_everything("fence menu"),
            c if (CMD_FENCE_SHOW_FOLDER..CMD_FENCE_SHOW_FOLDER + 4).contains(&c) => {
                self.show_folder_command(c - CMD_FENCE_SHOW_FOLDER, x, y, Some(host))
            }
            CMD_FENCE_NEW_SMART => self.queue.push(Command::OpenSmartEditor {
                fence: None,
                x,
                y,
                by: "fence menu",
            }),
            CMD_FENCE_SMART_EDIT => self.queue.push(Command::OpenSmartEditor {
                fence: Some(fence),
                x,
                y,
                by: "fence menu",
            }),
            CMD_PORTAL_HOME => {
                if self.state.portal_home(fence) {
                    self.after_portal_navigation(fence, -1, None);
                }
            }
            CMD_FENCE_NEW_FOLDER => self.create_desktop_item(fence, true),
            CMD_FENCE_NEW_TEXT => self.create_desktop_item(fence, false),
            c if (CMD_FENCE_NEW_KIND..CMD_FENCE_NEW_KIND + new_kinds.len() as u32).contains(&c) => {
                self.create_desktop_item_of(
                    fence,
                    super::items::NewItem::Kind(&new_kinds[(c - CMD_FENCE_NEW_KIND) as usize]),
                )
            }
            CMD_FENCE_ICON_FIRST..=CMD_FENCE_ICON_LAST => {
                let size = ICON_SIZE_PRESETS[(cmd - CMD_FENCE_ICON_FIRST) as usize];
                self.apply_icon_size(fence, size);
            }
            CMD_FENCE_VIEW_ICONS | CMD_FENCE_VIEW_LIST | CMD_FENCE_VIEW_DETAILS => {
                let layout = match cmd {
                    CMD_FENCE_VIEW_LIST => ViewLayout::List,
                    CMD_FENCE_VIEW_DETAILS => ViewLayout::Details,
                    _ => ViewLayout::Icons,
                };
                self.state.set_layout(fence, layout);
                self.show_grid(fence);
                self.apply_cell_snap(fence);
                self.apply_auto_height(fence);
                self.schedule_save();
            }
            CMD_FENCE_SORT_MANUAL..=CMD_FENCE_SORT_DESCENDING => {
                self.fence_sort_command(fence, cmd, "fence menu")
            }
            CMD_FENCE_LOCK => self.set_fence_locked(host, !h.locked),
            CMD_FENCE_VD_ALL => {
                self.set_fence_desktops(host, Vec::new(), "fence menu");
            }
            c if (CMD_FENCE_VD_BASE..CMD_FENCE_VD_BASE + desktops.len() as u32).contains(&c) => {
                let key = desktops[(c - CMD_FENCE_VD_BASE) as usize].0.clone();
                self.set_fence_desktops(host, vec![key], "fence menu");
            }
            CMD_FENCE_FIT => self.fit_to_content_by_user(fence, "fence menu"),
            CMD_FENCE_OPTIONS => self.open_fence_options(fence),
            CMD_FENCE_NEW => {
                let rect = self.place_new_fence(3, 200.0, x, y, Some(host));
                self.create_fence_with_rename(rect);
            }
            CMD_FENCE_NEW_NOTE => self.new_plugin_fence("notes", x, y),
            c if (CMD_FENCE_NEW_TOOL..CMD_FENCE_NEW_TOOL + TOOL_MENU_ENTRIES).contains(&c) => {
                self.new_tool_command(c - CMD_FENCE_NEW_TOOL, x, y)
            }
            CMD_FENCE_CLOCK_SECONDS => {
                let mut settings = self.state.config.settings.clone();
                settings.tools.clock_seconds = !settings.tools.clock_seconds;
                self.apply_settings(settings, "clock menu");
            }
            CMD_FENCE_EDIT_NOTE => self.edit_note(fence, None),
            CMD_FENCE_ADD_TODO => self.add_note_todo(fence),
            CMD_FENCE_SCRIPT_RUN => self.refresh_script(fence),
            CMD_FENCE_SCRIPT_EDIT => self.edit_script(fence),
            CMD_FENCE_SCRIPT_PICK => {
                let spec = self.state.config.scripts.get(&fence);
                match spec
                    .and_then(|s| super::plugins::plugin_id(&s.path))
                    .map(str::to_string)
                {
                    Some(id) => self.show_plugin(&id, None),
                    None => self.pick_script_for(fence),
                }
            }
            CMD_FENCE_SCRIPT_FOLDER => self.open_script_folder(fence),
            c if (super::launch::CMD_PLUGIN_MENU..super::launch::CMD_PLUGIN_MENU_END)
                .contains(&c) =>
            {
                self.plugin_menu_chosen(fence, (c - super::launch::CMD_PLUGIN_MENU) as usize)
            }
            CMD_FENCE_PLUGIN_SETTINGS => {
                let spec = self.state.config.scripts.get(&fence);
                let id = spec.and_then(|s| super::plugins::plugin_id(&s.path));
                if let Some(id) = id.map(str::to_string) {
                    self.show_plugin(&id, Some(fence));
                }
            }
            CMD_FENCE_PLUGIN_LOG => {
                let spec = self.state.config.scripts.get(&fence);
                if let Some(id) = spec.and_then(|s| super::plugins::plugin_id(&s.path)) {
                    let log = self.plugins.local_log(id);
                    let started = std::process::Command::new("notepad.exe").arg(log).spawn();
                    tracing::info!(%fence, ok = started.is_ok(), "plugin fence: its log opened in Notepad");
                }
            }
            c if (CMD_FENCE_SCRIPT_INTERVAL_BASE
                ..CMD_FENCE_SCRIPT_INTERVAL_BASE
                    + pecofence_core::ScriptSpec::INTERVALS.len() as u32)
                .contains(&c) =>
            {
                let minutes = pecofence_core::ScriptSpec::INTERVALS
                    [(c - CMD_FENCE_SCRIPT_INTERVAL_BASE) as usize];
                self.set_script_interval(fence, minutes);
            }
            CMD_FENCE_DELETE => self.delete_fence_from_menu(fence),
            CMD_FENCE_HIDE_EMPTY => self.set_fence_hide_when_empty(fence, !f.hide_when_empty),
            CMD_FENCE_DESKTOP_LAYOUT => {
                self.set_fence_desktop_layout(fence, !f.desktop_layout, "fence menu")
            }
            CMD_FENCE_FREE_PLACEMENT => {
                self.set_fence_free_placement(fence, !f.free_placement, "fence menu")
            }
            _ => return,
        }
        // An open settings page shows these fences too; keep it current.
        self.push_settings_state();
    }

    /// Right-click on the Details header: Explorer's column chooser (名称 always on).
    pub(super) fn show_header_menu(&mut self, fence: FenceId, x: i32, y: i32) {
        let Some(f) = self.state.fence(fence).cloned() else {
            return;
        };
        let mut vis = f.view.columns_visible.unwrap_or([true; 3]);
        let menu = PopupMenu::new();
        menu.item(CMD_COL_NAME, pecofence_core::i18n::text("名称"), true, true)
            .item(
                CMD_COL_DATE,
                pecofence_core::i18n::text("修改日期"),
                vis[0],
                false,
            )
            .item(
                CMD_COL_TYPE,
                pecofence_core::i18n::text("类型"),
                vis[1],
                false,
            )
            .item(
                CMD_COL_SIZE,
                pecofence_core::i18n::text("大小"),
                vis[2],
                false,
            )
            .separator()
            .item(
                CMD_COL_RESET_WIDTHS,
                pecofence_core::i18n::text("恢复默认列宽"),
                false,
                false,
            );
        let owner = self
            .window_for(fence)
            .map(|w| w.hwnd())
            .unwrap_or(self.control.hwnd());
        // Saved first, as for the tray menu.
        self.state.save_if_dirty();
        let cmd = self.track_menu("columns", || menu.show_context(owner, x, y));
        match cmd {
            CMD_COL_DATE | CMD_COL_TYPE | CMD_COL_SIZE => {
                let i = match cmd {
                    CMD_COL_DATE => 0,
                    CMD_COL_TYPE => 1,
                    _ => 2,
                };
                vis[i] = !vis[i];
                self.state.set_columns_visible(fence, vis);
                if let Some(w) = self.window_for(fence)
                    && w.active_fence() == fence
                {
                    w.set_columns_visible(vis);
                }
                self.apply_auto_height(fence);
                self.schedule_save();
            }
            CMD_COL_RESET_WIDTHS => {
                let widths = crate::layout::DetailColumns::DEFAULT_WIDTHS;
                self.state.set_column_widths(fence, widths);
                if let Some(w) = self.window_for(fence)
                    && w.active_fence() == fence
                {
                    w.set_column_widths(widths);
                }
                self.schedule_save();
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    /// GitHub #322: the notice is for the two verbs of Start alone, and only when Windows
    /// refused them.
    #[test]
    fn a_refused_pin_to_start_is_told_and_nothing_else() {
        assert!(super::start_pin_refused(Some("PinToStartScreen"), true));
        assert!(super::start_pin_refused(Some("unpinfromstartscreen"), true));
        assert!(!super::start_pin_refused(Some("PinToStartScreen"), false));
        assert!(!super::start_pin_refused(Some("properties"), true));
        assert!(!super::start_pin_refused(None, true));
    }

    /// A row of ours in Windows' place keeps Windows' access letter, in every language.
    #[test]
    fn a_row_in_windows_place_has_its_letter() {
        let same = |text: &str, windows: &str, want: &str| {
            assert_eq!(super::lettered(text, windows), want);
        };
        same("剪切\tCtrl+X", "剪切(&T)", "剪切(&T)\tCtrl+X");
        same("Cut\tCtrl+X", "Cu&t", "Cu&t\tCtrl+X");
        same("Couper\tCtrl+X", "Co&uper", "Co&uper\tCtrl+X");
        same("Share", "共享(&S)", "&Share");
        same("复制\tCtrl+C", "", "复制\tCtrl+C");
        same("共享", "A && B", "共享");
    }

    /// A glyph the icon font of this Windows lacks is drawn as an empty box beside the menu
    /// item (退出 PecoFence on Windows 10 1809, #219).
    #[test]
    fn a_name_in_a_menu_keeps_its_ampersand_and_stays_short() {
        assert_eq!(super::menu_label("A&B 文件 & 资料"), "A&&B 文件 && 资料");
        assert_eq!(super::menu_label("制表\t符"), "制表 符");
        assert_eq!(super::menu_label("工作"), "工作");
        let cut = super::menu_label(&"季".repeat(25));
        assert_eq!(cut, format!("{}…", "季".repeat(24)));
        assert_eq!(super::menu_label(&"季".repeat(24)), "季".repeat(24));
        assert_eq!(
            super::menu_label(&"a".repeat(49)),
            format!("{}…", "a".repeat(48))
        );
    }

    #[test]
    fn the_icon_font_has_every_menu_glyph() {
        for glyph in super::glyph::all() {
            assert!(
                pecofence_platform::fonts::icon_font_has(glyph),
                "U+{:04X} is not in {}",
                glyph as u32,
                pecofence_platform::fonts::icon_face()
            );
        }
    }
}
