//! Persistent data model (plan §7). Pure data + serde; no Windows types.

use crate::geometry::{WorkArea, monitor_model};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use uuid::Uuid;

pub const SCHEMA_VERSION: u32 = 1;

/// Published JSON Schema of `config.json` (`pecofence-cli describe --schema Config` prints the
/// same document). Written into the file's `$schema` field so editors validate and complete it.
pub const CONFIG_SCHEMA_URL: &str = "https://pecofence.jiang.jp/schema/config.json";

/// What `customTheme` holds for a ready-made theme starts with this (`builtin:warm`): no file
/// name can, so a theme file never takes a ready-made theme's place.
pub const READY_THEME_PREFIX: &str = "builtin:";
/// The ready-made themes of 主题风格 (纯色, 磨砂玻璃, 暖色, 夜蓝), by the name after the prefix.
pub const READY_THEMES: [&str; 4] = ["solid", "frosted", "warm", "midnight"];

/// Icon sizes a fence takes, in DIPs. Multiples of 4 keep every cell on the 4 px grid. At 24 a
/// compact cell's label still fits two CJK glyphs; at 128 the shell's 256 px icons stay sharp
/// up to 200% scaling.
pub const ICON_SIZE_MIN: u32 = 24;
pub const ICON_SIZE_MAX: u32 = 128;
pub const ICON_SIZE_STEP: u32 = 4;

/// The lowest `idleOpacity`: a fence at rest can still be seen and found again.
pub const IDLE_OPACITY_MIN: f32 = 0.1;

/// The icon size a fence takes that is nearest to `size`.
pub fn icon_size_nearest(size: u32) -> u32 {
    let size = size.clamp(ICON_SIZE_MIN, ICON_SIZE_MAX);
    (size + ICON_SIZE_STEP / 2) / ICON_SIZE_STEP * ICON_SIZE_STEP
}

/// An icon size edited by hand loads as the nearest size in range.
fn icon_size_in_range<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    Ok(icon_size_nearest(u32::deserialize(d)?))
}

/// Label lines edited by hand load as 3 at most.
fn label_lines_in_range<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
    Ok(u8::deserialize(d)?.min(3))
}

pub type FenceId = Uuid;
pub type ItemId = Uuid;
pub type RuleId = Uuid;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Config {
    /// `$schema`: URL of the JSON Schema this file follows ([`CONFIG_SCHEMA_URL`]); informative
    /// only, the app ignores its value.
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    pub schema_version: u32,
    /// The PecoFence version that last saved this file (`0.3.2`). Missing in files of 0.3.1
    /// and earlier; an older version drops it when it saves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_by: Option<String>,
    pub settings: Settings,
    /// Global item table keyed by id.
    pub items: HashMap<ItemId, Item>,
    /// One layout per monitor configuration.
    pub layouts: Vec<Layout>,
    #[serde(with = "crate::rules::saved")]
    #[cfg_attr(feature = "schema", schemars(with = "crate::rules::RuleSet"))]
    pub rules: crate::rules::RuleSet,
    #[serde(default)]
    pub undo_log: Vec<Assignment>,
    /// Saved layouts the user can return to (Fences "snapshots").
    #[serde(default)]
    pub snapshots: Vec<Snapshot>,
    /// Text of the note fences (`FenceTool::Note`), keyed by fence id. Kept out of the fences
    /// so every monitor layout shows the same text and restoring a snapshot does not take a
    /// note back to older text.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub notes: HashMap<FenceId, String>,
    /// What each script fence (`FenceTool::Script`) runs, keyed by fence id (kept like `notes`).
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub scripts: HashMap<FenceId, ScriptSpec>,
    /// The local plugins: the folders the user loaded web plugins from.
    #[serde(default, skip_serializing_if = "PluginInventory::is_empty")]
    pub plugins: PluginInventory,
    /// Paths opened from the search box (lower case) and how often: they rank higher next time.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub search_history: std::collections::BTreeMap<String, u32>,
    /// The Windows virtual desktops in Task View order as last seen while some fence was bound
    /// to one (`Fence.virtualDesktops`): where those fences go when the desktops change while
    /// PecoFence does not run, or the file moves to another PC (see [`crate::vdesk`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub virtual_desktops: Vec<crate::vdesk::DesktopRef>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema: None,
            schema_version: SCHEMA_VERSION,
            saved_by: None,
            settings: Settings::default(),
            items: HashMap::new(),
            layouts: Vec::new(),
            rules: crate::rules::RuleSet::default(),
            undo_log: Vec::new(),
            snapshots: Vec::new(),
            notes: HashMap::new(),
            scripts: HashMap::new(),
            plugins: Default::default(),
            search_history: Default::default(),
            virtual_desktops: Vec::new(),
        }
    }
}

/// The local plugins (Settings › 小工具 › 加载本地插件…), by plugin id. What was approved is not
/// here: a configuration from another computer lists a folder and starts nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PluginInventory {
    #[serde(default)]
    pub local: BTreeMap<String, LocalRegistration>,
    /// Local user choices keyed by the installation's source identity.
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        rename = "deleteOnUninstall"
    )]
    pub delete_on_uninstall: BTreeMap<String, bool>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub retained: BTreeMap<String, RetainedInstall>,
}

/// Only the host can associate a new installation with a previous data store.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RetainedInstall {
    pub owner: String,
    pub profile: Option<Uuid>,
}

impl PluginInventory {
    fn is_empty(&self) -> bool {
        self.local.is_empty() && self.delete_on_uninstall.is_empty() && self.retained.is_empty()
    }
}

/// A local plugin: the folder it is loaded from, where it stays.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct LocalRegistration {
    pub path: std::path::PathBuf,
}

/// A named copy of every layout (fence geometry, membership, view flags) taken at `ts`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub id: Uuid,
    pub name: String,
    pub ts: i64,
    pub layouts: Vec<Layout>,
    /// Note texts and scripts as they were, kept only by the snapshot taken before an import or
    /// a backup restore (which replace them): restoring it brings them back. Other snapshots
    /// leave the current texts alone.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub notes: HashMap<FenceId, String>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub scripts: HashMap<FenceId, ScriptSpec>,
}

pub const MAX_SNAPSHOTS: usize = 20;

/// The snapshot saved before the first tool fence became a plugin fence (升级为插件之前): it
/// keeps the fences as they were, and restoring it brings them back.
pub const BEFORE_PLUGINS: Uuid = Uuid::from_u128(0x7065_636f_6665_6e63_6550_6c75_6769_6e73);

/// 升级为插件: a fence of an earlier version's tool that a plugin does now (see
/// [`Config::plugin_moves`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginMove {
    pub fence: FenceId,
    /// `notes`, `clock`, or the plugin an unchanged built-in example names.
    pub plugin: &'static str,
}

/// Note texts and scripts by fence, kept apart from the configuration for a while (see
/// [`Config::tool_data_of`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolData {
    pub notes: HashMap<FenceId, String>,
    pub scripts: HashMap<FenceId, ScriptSpec>,
}

/// Settings the file keeps but no version acts on (planned options that were never built).
/// They stay in `config.json` because older versions require them to read the file; the CLI
/// hides them from `settings get` / the schema and refuses to set them.
pub const UNUSED_SETTINGS: &[&str] = &[
    "showRealIconsWhenFencesHidden",
    "telemetry",
    "quickHide.scope",
    "quickHide.alwaysShowAtStartup",
    "quickHide.delayMs",
    "quickHide.autoHideIdleSec",
    "quickHide.autoShowOnUse",
    "quickHide.wallpaperEngineClassWhitelist",
    "rollUp.doubleClickTitle",
    "rollUp.autoOnScreenEdge",
    "rollUp.hoverOpenMs",
    "rollUp.closeGraceMs",
];

/// 新栅栏也用这些设置 (feedback #286, #293, #279): the 外观 and 布局 of one fence, kept for the
/// fences made later. A fence that exists is not touched by it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NewFences {
    /// The name of the fence they were taken from, as it was then.
    pub from: String,
    /// Icon size, spacing, view, sort order, name lines and alignment. A new fence takes its
    /// icon size from `iconSize` (默认图标大小), which the button sets too.
    pub view: FenceView,
    /// Opacity, tint, title colour, title size and 显示标题栏.
    #[serde(default)]
    pub appearance: AppearanceOverride,
    /// `iconSize` before the button set it: 恢复默认 puts it back.
    #[serde(deserialize_with = "icon_size_in_range")]
    pub icon_size_before: u32,
}

impl NewFences {
    /// The 外观 and 布局 of `fence` in the window of `window` (its tab host or itself), as
    /// 应用到所有栅栏 takes them: what belongs to a window comes from the window's fence.
    fn of(fence: &Fence, window: &Fence, icon_size_before: u32) -> Self {
        let own = fence.appearance.clone().unwrap_or_default();
        Self {
            from: fence.title.clone(),
            view: FenceView {
                auto_height: false,
                column_widths: None,
                columns_visible: None,
                group_by_date: false,
                blend_icons: true,
                ..fence.view.clone()
            },
            appearance: AppearanceOverride {
                title_rgb: own.title_rgb,
                title_size: own.title_size,
                text_size: None,
                tab_rgb: None,
                ..window.appearance.clone().unwrap_or_default()
            },
            icon_size_before,
        }
    }
}

/// 双击空白放大 (`fence_window/zoom.rs`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(default, rename_all = "camelCase")]
pub struct Zoom {
    /// 双击栅栏空白处放大到屏幕中央（再双击收回）. Off by default: a new gesture does not
    /// change what a double-click on a fence already does for everyone (as #216's fade).
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default = "crate::i18n::Language::legacy_default")]
    pub language: crate::i18n::Language,
    pub backdrop: Backdrop,
    #[serde(default)]
    pub zoom: Zoom,
    pub theme: ThemeSetting,
    /// 菜单颜色: light or dark popup menus (the tray menu, the fence and item menus with the
    /// entries Windows adds, their tips), on their own or following `theme`.
    #[serde(default)]
    pub menu_color: MenuColor,
    /// 菜单样式: the menu of an icon, the fence menu and the tray menu compact, as Windows draws
    /// its classic menus (the default), or in the look of Windows 11's own menus. 0.5.4, the first version with the setting, had the Windows 11 look as the
    /// default and saved it into every file: `windows11` in a file that 0.5.4 saved is read as
    /// `compact`, once.
    #[serde(default)]
    pub menu_style: MenuStyle,
    /// Whole-fence opacity while idle (0.1..1); 1 disables hover fading.
    #[serde(
        default = "default_idle_opacity",
        deserialize_with = "idle_opacity_in_range"
    )]
    #[cfg_attr(feature = "schema", schemars(range(min = 0.1, max = 1.0)))]
    pub idle_opacity: f32,
    /// Material style is independent of the light/dark preference.
    #[serde(default)]
    pub theme_style: ThemeStyle,
    /// A theme by name: `builtin:<name>` is one of the ready-made themes ([`READY_THEMES`]),
    /// any other name a theme file in the configuration's `themes` folder, without `.json`.
    /// While it loads, its `base` takes the place of `themeStyle`.
    #[serde(default)]
    pub custom_theme: Option<String>,
    /// 栅栏圆角 (GitHub #310): a size for the corners of every fence, 8 by default, or the theme's
    /// own. A file without it and with a theme file of the user's own has the theme's corners
    /// (`ConfigStore::parse_file`).
    #[serde(default)]
    pub fence_corners: FenceCorners,
    /// 字体 (feedback #208): the font family of the fence titles, tabs and item names. None
    /// keeps the theme file's fonts, else Windows' (Segoe UI Variable for titles, the desktop
    /// icon font for names). A family that is not installed is ignored.
    #[serde(default)]
    pub font: Option<String>,
    /// 图标名称字号 (feedback #239, #391): the size of the item names in every fence and view,
    /// in steps from the size they have by themselves (the theme file's, else that of the names
    /// on Windows' desktop, which Windows' text size enlarges).
    #[serde(default)]
    pub label_size: TitleSize,
    /// Colour of the item names in every fence; fence titles have their own `titleColor`.
    #[serde(default)]
    pub label_color: LabelColor,
    /// Where every fence's title (or tab strip) sits in its title row.
    #[serde(default)]
    pub title_align: TitleAlign,
    /// Where a fence with two or more tabs shows them.
    #[serde(default)]
    pub tab_bar: TabBar,
    /// Icon size of new fences, in DIPs: 24 to 128 in steps of 4.
    #[serde(deserialize_with = "icon_size_in_range")]
    pub icon_size: u32,
    /// 新栅栏也用这些设置: the look and layout every new fence starts with, taken from one
    /// fence by the button on the 「栅栏」 page. null = the built-in ones.
    #[serde(default)]
    pub new_fences: Option<NewFences>,
    pub quick_hide: QuickHideSettings,
    pub roll_up: RollUpSettings,
    pub show_desktop: ShowDesktopSetting,
    pub hide_real_icons: bool,
    /// With `hideRealIcons`, Windows' desktop icons stay hidden when PecoFence exits or the
    /// session ends, so they do not show for a moment at the next sign-in before PecoFence
    /// starts. A crash still shows them.
    #[serde(default)]
    pub keep_icons_hidden: bool,
    /// While `hideRealIcons` is off, the inbox fence has no window: the items no rule files
    /// show only among Windows' own desktop icons.
    #[serde(default)]
    pub hide_inbox_when_icons_shown: bool,
    /// A rectangle drawn on the empty desktop that touches no fence shows the 「新建栅栏」 and
    /// 「在此显示文件夹…」 buttons at its corner.
    #[serde(default = "default_true")]
    pub offer_new_fence: bool,
    /// 「新建栅栏」 stands in the menu of Windows' bare desktop while PecoFence runs.
    #[serde(default = "default_true")]
    pub desktop_menu_new_fence: bool,
    /// 预览桌面 (Win+逗号) 时保持栅栏可见: the fences stay while Windows' desktop peek hides the
    /// windows, also the one of a window thumbnail on the taskbar. Off by default: on, Windows
    /// leaves the fences out of the slide between virtual desktops.
    #[serde(default)]
    pub keep_in_desktop_peek: bool,
    /// 每个虚拟桌面各用一套栅栏: a new fence shows only on the Windows virtual desktop it is made
    /// on (its `virtualDesktops`); off, new fences show on every desktop. Fences that exist keep
    /// their own choice either way.
    #[serde(default)]
    pub per_desktop_fences: bool,
    /// 功能提示: one-time cards in the corner when a feature would help right now (收起 after
    /// the 4th fence, 在桌面显示此文件夹 for a folder opened often, a rule for files of one
    /// type dragged into one fence). Off shows none of them; the first start's tips stay.
    #[serde(default = "default_true")]
    pub feature_tips: bool,
    /// 撤销提示: the first fence delete, the first 「立即应用」 of the rules and the first fence
    /// sent to another virtual desktop each show a card with 撤销 in the corner for 10 seconds,
    /// once ever. Off shows none; Ctrl+Z on a fence still undoes.
    #[serde(default = "default_true")]
    pub undo_notices: bool,
    /// 自动检查更新 (installer and ZIP editions): about a minute after start and then once a day,
    /// one request to GitHub's latest release; a new version is announced once.
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    /// 显示托盘图标: PecoFence's icon in the taskbar's notification area. Off keeps it out,
    /// except for the seconds a notification of PecoFence shows, while the item menus wait
    /// to get their Windows part back after a crash (the entry is in the icon's menu), and
    /// while none of Peek's shortcuts can be registered (速览所有栅栏 is in that menu).
    #[serde(default = "default_true")]
    pub show_tray_icon: bool,
    /// 发送使用统计: which features are used and in which order, with the version, the Windows
    /// version and a random install number (`usage.rs`). No names, paths or typed text.
    #[serde(default = "default_true")]
    pub usage_stats: bool,
    /// Unused (see [`UNUSED_SETTINGS`]).
    #[serde(default)]
    #[cfg_attr(feature = "schema", schemars(skip))]
    pub show_real_icons_when_fences_hidden: bool,
    pub snapping: SnappingSettings,
    pub zorder: ZOrderSetting,
    pub autostart: bool,
    /// Unused (see [`UNUSED_SETTINGS`]).
    #[serde(default)]
    #[cfg_attr(feature = "schema", schemars(skip))]
    pub telemetry: bool,
    /// Fences "Peek": a hotkey floats every fence above the current windows.
    #[serde(default)]
    pub peek: PeekSettings,
    /// 「临时显示 Windows 桌面」: a shortcut, written like `peek.customHotkey` ("Ctrl+Alt+D"),
    /// that hides every fence and shows the Windows desktop icons PecoFence hid, until it is
    /// pressed again. Nothing of that is saved. `null` (the default) = no shortcut; the tray
    /// menu and `pecofence-cli windows-desktop` still switch. Text that is not a usable
    /// shortcut is ignored the same way.
    #[serde(default)]
    pub windows_desktop_hotkey: Option<String>,
    #[serde(default)]
    pub icons: IconSettings,
    /// The user's Desktop folder as last seen, so a moved desktop (OneDrive, another drive) can
    /// have its item records re-pointed instead of orphaned.
    #[serde(default)]
    pub desktop_path: Option<String>,
    /// 小工具: which tools are switched on. A tool that is off runs nothing, and its fences
    /// have no window until it is switched on again.
    #[serde(default)]
    pub tools: ToolSettings,
    /// 动态壁纸实时渲染: Liquid Glass fences show a live wallpaper's frames as they come instead
    /// of a still capture.
    #[serde(default)]
    pub live_wallpaper: LiveWallpaperSettings,
}

/// 动态壁纸实时渲染: off by default, 30 fps when on. It acts where Windows.Graphics.Capture reads the
/// live wallpaper's window (Windows 11 26H2); elsewhere, and switched off, the fences show the
/// still capture taken once a minute, or the see-through pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(default, rename_all = "camelCase")]
pub struct LiveWallpaperSettings {
    /// Liquid Glass fences show the live wallpaper under them as it plays.
    pub realtime: bool,
    /// How often a second the fences take its newest frame while `realtime` is on (15, 30 or
    /// 60).
    pub fps: u32,
}

impl Default for LiveWallpaperSettings {
    fn default() -> Self {
        Self {
            realtime: false,
            fps: 30,
        }
    }
}

impl LiveWallpaperSettings {
    /// The frame rate to capture at, kept to what the settings page offers.
    pub fn fps(&self) -> u32 {
        self.fps.clamp(15, 60)
    }
}

/// 小工具: one switch for note, clock and script fences (on by default), and the other tool
/// settings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ToolSettings {
    /// 小工具: note, clock and script fences. Off hides them all and stops every script; an
    /// imported configuration with script fences switches it off until the user turns it on
    /// (see `ScriptSpec::held`).
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Clock fences show the seconds too (and redraw every second instead of every minute);
    /// 显示秒 in the clock's fence menu.
    #[serde(default)]
    pub clock_seconds: bool,
    /// 对话框跳转: an Open / Save dialog jumps to the folder of the Explorer window (or folder
    /// fence) the user comes back from, and Ctrl+G jumps there at any time.
    #[serde(default)]
    pub dialog_jump: bool,
    /// 速览搜索也找整台电脑 (速览与搜索 on the settings page): the search box also lists what
    /// the Everything file search finds.
    #[serde(default)]
    pub everything: bool,
    /// 允许插件使用 Windows 底层功能: plugins that declare programs (`system` in plugin.json)
    /// may start them. Off by default; off, `pf.run` is refused.
    #[serde(default)]
    pub allow_system: bool,
    /// A light plugin's text boxes (one line, several lines, a number) are typed in on the
    /// fence itself, with the same text drawing as at rest, in place of the popup with
    /// Windows' edit control. On by default; no row on the settings page. Off: the popup of
    /// 0.5.6 opens for every box.
    #[serde(default = "default_true")]
    pub own_editor: bool,
}

impl Default for ToolSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            clock_seconds: false,
            dialog_jump: false,
            everything: false,
            allow_system: false,
            own_editor: true,
        }
    }
}

/// What a script fence (`FenceTool::Script`) runs, and how often.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ScriptSpec {
    /// The script or program (.ps1, .py, .pyw, .cmd, .bat, .js, .mjs, .exe or .com); empty =
    /// none chosen.
    #[serde(default)]
    pub path: String,
    /// Minutes between runs, 1 to 1440. A streaming script (one that keeps running) starts again
    /// this long after it ended by itself.
    #[serde(default = "ScriptSpec::default_interval")]
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = 1440)))]
    pub interval_minutes: u32,
    /// The script came with an imported configuration and the user has not turned 小工具 on
    /// for it yet: it never runs while this is set, whatever the switch says. It stays set in
    /// snapshots and backups that keep the script.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub held: bool,
    /// A plugin fence's settings by key (its plugin.json's `settings`; see
    /// `plugins::fence_settings`).
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    #[cfg_attr(
        feature = "schema",
        schemars(with = "std::collections::BTreeMap<String, serde_json::Value>")
    )]
    pub settings: serde_json::Map<String, serde_json::Value>,
}

impl ScriptSpec {
    pub const INTERVALS: [u32; 6] = [1, 5, 15, 30, 60, 180];

    fn default_interval() -> u32 {
        30
    }

    pub fn new(path: &str) -> Self {
        Self {
            path: path.to_string(),
            interval_minutes: Self::default_interval(),
            held: false,
            settings: Default::default(),
        }
    }
}

/// A fence that shows a tool instead of desktop items.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum FenceTool {
    /// 便签与待办: lines of text (`Config::notes`); a line starting with `[ ]` or `[x]` is a
    /// to-do with a check box.
    Note,
    /// 时钟与日期: the local time, date and weekday in Windows' region format.
    Clock,
    /// 脚本栅栏: the text a script of the user's prints (`Config::scripts`), run on an interval
    /// or kept running.
    Script,
}

impl FenceTool {
    /// Whether tool fences are switched on in `tools` (one switch for every kind).
    pub fn enabled(self, tools: &ToolSettings) -> bool {
        tools.enabled
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PeekSettings {
    pub enabled: bool,
    /// Dim everything behind the fences while peeking.
    pub dim: bool,
    /// The shortcut as versions up to 0.2.0 store it; `customHotkey` replaces it when set.
    pub hotkey: PeekHotkey,
    /// Any other shortcut, as text such as `"Ctrl+Shift+F"` or `"Win+Alt+Space"`: modifiers
    /// (Win, Ctrl, Alt, Shift; Ctrl, Alt or Win needed) and a letter, digit, F1 to F24, Num0 to
    /// Num9, Space, Enter, Tab, Esc, Backspace, Insert, Delete, Home, End, PageUp, PageDown or
    /// an arrow key (Left, Up, Right, Down). `null` = use `hotkey`. Text that is not a usable
    /// shortcut is ignored the same way.
    #[serde(default)]
    pub custom_hotkey: Option<String>,
    /// Peek's shortcut is pressing Ctrl twice (Peek opens with the search box) instead of
    /// `hotkey` / `customHotkey`, which stay saved but are not registered. Setting another
    /// shortcut turns this off.
    #[serde(default)]
    pub double_ctrl: bool,
    /// 打开速览时显示搜索框 (linux.do 3135080): every Peek opens with the empty search box, as
    /// one by `doubleCtrl` does. Off, as up to 0.5.6: the box comes with the first letter typed.
    #[serde(default = "default_true")]
    pub show_search: bool,
}

impl Default for PeekSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            dim: true,
            hotkey: PeekHotkey::CtrlAltSpace,
            custom_hotkey: None,
            double_ctrl: false,
            show_search: true,
        }
    }
}

impl PeekSettings {
    /// The shortcut the user chose: `customHotkey` when it holds a usable one, else `hotkey`.
    pub fn chosen_hotkey(&self) -> crate::hotkey::Hotkey {
        self.custom_hotkey
            .as_deref()
            .and_then(|t| crate::hotkey::Hotkey::parse(t).and_then(|h| h.check()).ok())
            .unwrap_or_else(|| self.hotkey.combo())
    }

    /// Makes `h` the chosen shortcut. Ctrl+Alt+Space is written as `hotkey` alone, so the file
    /// reads the same in every version; any other goes to `customHotkey`, with `hotkey` set to
    /// Ctrl+Alt+Space for the versions that do not know that field.
    pub fn set_hotkey(&mut self, h: crate::hotkey::Hotkey) {
        self.hotkey = PeekHotkey::CtrlAltSpace;
        self.custom_hotkey = (h != crate::hotkey::CTRL_ALT_SPACE).then(|| h.to_string());
    }
}

impl Settings {
    /// The 「临时显示 Windows 桌面」 shortcut, when `windowsDesktopHotkey` holds a usable one.
    pub fn windows_desktop_hotkey(&self) -> Option<crate::hotkey::Hotkey> {
        self.windows_desktop_hotkey
            .as_deref()
            .and_then(|t| crate::hotkey::Hotkey::parse(t).and_then(|h| h.check()).ok())
    }

    /// 新栅栏也用这些设置: new fences look like `fence`, shown in the window of `window` (its
    /// tab host or itself), from now on.
    pub fn take_new_fences(&mut self, fence: &Fence, window: &Fence) {
        let before = match &self.new_fences {
            // Another fence's settings in place of the ones taken before.
            Some(n) if n.view.icon_size == self.icon_size => n.icon_size_before,
            _ => self.icon_size,
        };
        let taken = NewFences::of(fence, window, before);
        self.icon_size = taken.view.icon_size;
        self.new_fences = Some(taken);
    }

    /// 恢复默认: new fences start with the built-in settings again. 默认图标大小 goes back to
    /// what it was, unless it was changed since.
    pub fn drop_new_fences(&mut self) {
        if let Some(n) = self.new_fences.take()
            && n.view.icon_size == self.icon_size
        {
            self.icon_size = n.icon_size_before;
        }
    }

    /// Whether `fence` in the window of `window` looks as new fences do now
    /// (`take_new_fences`).
    pub fn is_like_new_fences(&self, fence: &Fence, window: &Fence) -> bool {
        self.new_fences.as_ref().is_some_and(|n| {
            let now = NewFences::of(fence, window, n.icon_size_before);
            now.view == self.new_fence_view() && now.appearance == n.appearance
        })
    }

    /// The view a new fence starts with.
    pub fn new_fence_view(&self) -> FenceView {
        FenceView {
            icon_size: self.icon_size,
            ..self
                .new_fences
                .as_ref()
                .map_or_else(FenceView::default, |n| n.view.clone())
        }
    }
}

/// The shortcuts versions up to 0.2.0 offered. Fences uses Win+Space, but Windows 10 and 11
/// keep Win+Space and Win+Shift+Space for the input switcher even with a single keyboard
/// layout, so a file that names one of them loads with Ctrl+Alt+Space (`config_store::migrate`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum PeekHotkey {
    WinSpace,
    #[default]
    CtrlAltSpace,
    WinShiftSpace,
}

impl PeekHotkey {
    pub fn combo(self) -> crate::hotkey::Hotkey {
        use crate::hotkey::{ALT, CTRL, Hotkey, SHIFT, WIN};
        match self {
            Self::WinSpace => Hotkey::new(WIN, 0x20),
            Self::CtrlAltSpace => Hotkey::new(CTRL | ALT, 0x20),
            Self::WinShiftSpace => Hotkey::new(WIN | SHIFT, 0x20),
        }
    }
}

fn default_idle_opacity() -> f32 {
    1.0
}

/// An idle opacity edited by hand loads as the nearest value in range, like an icon size: one
/// number out of range must not make the whole file unreadable (the app would then start from a
/// backup or from nothing). The command line refuses such a value before it gets here.
fn idle_opacity_in_range<'de, D: serde::Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
    Ok(f32::deserialize(d)?.clamp(IDLE_OPACITY_MIN, 1.0))
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: crate::i18n::Language::System,
            backdrop: Backdrop::Acrylic,
            zoom: Zoom::default(),
            theme: ThemeSetting::FollowWindowsMode,
            menu_color: MenuColor::FollowMode,
            menu_style: MenuStyle::Compact,
            idle_opacity: 1.0,
            theme_style: ThemeStyle::Fluent,
            custom_theme: None,
            fence_corners: FenceCorners::default(),
            font: None,
            label_size: TitleSize::Normal,
            label_color: LabelColor::Auto,
            title_align: TitleAlign::Left,
            tab_bar: TabBar::Top,
            icon_size: 48,
            new_fences: None,
            quick_hide: QuickHideSettings::default(),
            roll_up: RollUpSettings::default(),
            show_desktop: ShowDesktopSetting::KeepVisible,
            hide_real_icons: true,
            keep_icons_hidden: false,
            hide_inbox_when_icons_shown: false,
            offer_new_fence: true,
            desktop_menu_new_fence: true,
            keep_in_desktop_peek: false,
            per_desktop_fences: false,
            feature_tips: true,
            undo_notices: true,
            auto_check_updates: true,
            show_tray_icon: true,
            usage_stats: true,
            show_real_icons_when_fences_hidden: false,
            snapping: SnappingSettings::default(),
            zorder: ZOrderSetting::InsertAboveHost,
            autostart: true,
            telemetry: false,
            peek: PeekSettings::default(),
            windows_desktop_hotkey: None,
            icons: IconSettings::default(),
            desktop_path: None,
            tools: ToolSettings::default(),
            live_wallpaper: LiveWallpaperSettings::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum Backdrop {
    /// One material for all fences. Older configurations and snapshots still load.
    #[serde(alias = "micaLike", alias = "solid")]
    Acrylic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum ThemeSetting {
    FollowWindowsMode,
    FollowAppMode,
    Light,
    Dark,
}

/// 菜单颜色. Windows draws a process's menus light or dark as one (uxtheme's preferred app
/// mode), so this goes for every popup menu of PecoFence at once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum MenuColor {
    /// The light or dark of 颜色模式 (`theme`).
    #[default]
    FollowMode,
    Light,
    Dark,
}

/// 菜单样式. On Windows 10 and under a high-contrast theme all menus are compact.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum MenuStyle {
    /// 紧凑. The menus Windows draws: the compact ones of every version before 0.5.2.
    #[default]
    Compact,
    /// Rows 32 DIPs tall with a rounded highlight, and buttons side by side for 剪切, 复制,
    /// 重命名, 共享 and 删除 in the menu of an icon, as Windows 11 draws its own menus.
    Windows11,
}

/// 栅栏圆角. A size wins over the theme: a theme file's `cornerRadius` counts only with
/// `followTheme`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum FenceCorners {
    /// 跟随主题: the radius of the style or of the theme file (Fluent 8, Liquid Glass 16).
    FollowTheme,
    /// No rounding, as 0.
    Square,
    /// The radius in DIPs, stored as the bare number: 0 to 28, 8 by default.
    #[serde(untagged)]
    Px(#[cfg_attr(feature = "schema", schemars(range(max = 28)))] u8),
}

impl Default for FenceCorners {
    fn default() -> Self {
        Self::Px(8)
    }
}

impl FenceCorners {
    /// The largest radius of the list on the settings page.
    pub const MAX_PX: u8 = 28;

    /// The radius that wins over the theme's, in DIPs; None: the theme's own.
    pub fn radius(self) -> Option<f32> {
        match self {
            Self::FollowTheme => None,
            Self::Square => Some(0.0),
            Self::Px(px) => Some(f32::from(px.min(Self::MAX_PX))),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum ThemeStyle {
    #[default]
    Fluent,
    LiquidGlass,
}

/// Item name colour (「文字颜色」). Auto: each fence picks dark or light text from the
/// wallpaper under it, in Liquid Glass and in Fluent (a Fluent fence starts from the colour
/// mode's text and changes only where that would not read). The halo pairs with the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum LabelColor {
    #[default]
    Auto,
    White,
    Black,
}

/// Title position in the title row (Fences centres it). The chevron zone on the right stays
/// clear whichever is chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum TitleAlign {
    #[default]
    Left,
    Center,
    Right,
}

/// Where a tabbed fence shows its tabs: side by side in the title row, or listed in a column
/// on its left that takes the title row's place (rolled up, the fence shrinks to the column).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum TabBar {
    #[default]
    Top,
    Left,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum ShowDesktopSetting {
    KeepVisible,
    HideWithDesktop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum ZOrderSetting {
    InsertAboveHost,
    HwndBottom,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct QuickHideSettings {
    pub enabled: bool,
    // The rest is unused (see [`UNUSED_SETTINGS`]).
    #[cfg_attr(feature = "schema", schemars(skip))]
    pub scope: QuickHideScope,
    #[cfg_attr(feature = "schema", schemars(skip))]
    pub always_show_at_startup: bool,
    #[cfg_attr(feature = "schema", schemars(skip))]
    pub delay_ms: u32,
    #[cfg_attr(feature = "schema", schemars(skip))]
    pub auto_hide_idle_sec: u32,
    #[cfg_attr(feature = "schema", schemars(skip))]
    pub auto_show_on_use: bool,
    #[cfg_attr(feature = "schema", schemars(skip))]
    pub wallpaper_engine_class_whitelist: Vec<String>,
}

impl Default for QuickHideSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            scope: QuickHideScope::All,
            always_show_at_startup: true,
            delay_ms: 300,
            auto_hide_idle_sec: 0,
            auto_show_on_use: true,
            wallpaper_engine_class_whitelist: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum QuickHideScope {
    All,
    LooseOnly,
    FencesOnly,
}

/// 「悬停等待时间」 (「展开快慢」 up to 0.5.6) under 「收起的栅栏怎么展开」: the hover delay before a rolled fence expands and,
/// with 「鼠标悬停时切换标签页」, before the tab under the pointer is switched to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum HoverSpeed {
    /// 150 ms.
    Fast,
    /// Windows' mouse hover time (400 ms unless changed).
    #[default]
    Normal,
    /// 1 s.
    Slow,
}

impl HoverSpeed {
    /// The delay in ms; `system` is Windows' mouse hover time.
    pub fn delay_ms(self, system: u32) -> u32 {
        match self {
            Self::Fast => 150,
            Self::Normal => system,
            Self::Slow => 1000,
        }
    }
}

/// 「展开动画快慢」 (feedback #280): how long a fence takes to open and to roll up on the screen,
/// however it is opened. Apart from [`HoverSpeed`], the wait before a hover opens it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum RollSpeed {
    /// Open or rolled up with the next picture, as with Windows' animation effects off.
    Instant,
    /// Half the time of `normal`.
    #[default]
    Fast,
    /// Opens in 333 ms, rolls up in 167 ms: the times up to 0.5.6. (`slow`, twice as long, was in
    /// test builds of 0.5.7 only.)
    #[serde(alias = "slow")]
    Normal,
}

impl RollSpeed {
    /// What takes `normal` at `Normal` takes this long.
    pub fn time(self, normal: std::time::Duration) -> std::time::Duration {
        match self {
            Self::Instant => std::time::Duration::ZERO,
            Self::Fast => normal / 2,
            Self::Normal => normal,
        }
    }
}

/// A speed this version does not know loads as the default (as `idle_opacity_in_range`: one word
/// must not make the whole file unreadable). The command line refuses it before it gets here.
fn known_roll_speed<'de, D: serde::Deserializer<'de>>(d: D) -> Result<RollSpeed, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(RollSpeed::deserialize(value).unwrap_or_default())
}

/// (Out of range the nearest value, as `idle_opacity_in_range`.)
fn dock_wait_in_range<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    Ok(f64::deserialize(d)?.clamp(0.0, 2000.0) as u32)
}

fn dock_slide_in_range<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    Ok(f64::deserialize(d)?.clamp(50.0, 1000.0) as u32)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct RollUpSettings {
    /// Unused (see [`UNUSED_SETTINGS`]), like `auto_on_screen_edge`, `hover_open_ms` and
    /// `close_grace_ms`.
    #[cfg_attr(feature = "schema", schemars(skip))]
    pub double_click_title: bool,
    #[cfg_attr(feature = "schema", schemars(skip))]
    pub auto_on_screen_edge: bool,
    pub hover_peek: bool,
    #[cfg_attr(feature = "schema", schemars(skip))]
    pub hover_open_ms: u32,
    #[cfg_attr(feature = "schema", schemars(skip))]
    pub close_grace_ms: u32,
    /// A rolled fence expands on a single title click instead of on hover (Fences "require a
    /// click to expand"), and the next title click rolls it up again. Hover peek is ignored
    /// while this is on.
    #[serde(default)]
    pub click_to_expand: bool,
    /// How long the pointer (or a dragged file) rests on a rolled fence before it expands, and
    /// on a tab before `switch_tab_on_hover` switches to it: `normal` is Windows' mouse hover
    /// time (feedback #98).
    #[serde(default)]
    pub hover_speed: HoverSpeed,
    /// How long the animation of a fence that opens or rolls up takes (feedback #280).
    #[serde(default, deserialize_with = "known_roll_speed")]
    pub roll_speed: RollSpeed,
    /// How long the pointer rests on the strip of a fence docked at the side of the screen
    /// before the fence slides out (ms, 0 to 2000).
    #[serde(deserialize_with = "dock_wait_in_range")]
    pub dock_wait_ms: u32,
    /// How long it slides out (ms, 50 to 1000); back it takes half of that, but at least 83 ms.
    #[serde(deserialize_with = "dock_slide_in_range")]
    pub dock_slide_ms: u32,
    /// Draw the title (and tabs) only while the mouse is over the fence; a fence's
    /// `appearance.titleOnHover` overrides it.
    #[serde(default)]
    pub title_on_hover: bool,
    /// Show the scrollbar only while the mouse is inside the fence or right after scrolling.
    #[serde(default)]
    pub hide_inactive_scrollbar: bool,
    /// While a fence is expanded (a click or a hover peek), the fences stacked below it slide down
    /// out of its way and slide back when it rolls up. The saved positions stay where they were.
    #[serde(default = "default_true")]
    pub push_neighbors: bool,
    /// Resting the pointer on a tab of a tabbed fence for the hover delay switches to it, as a
    /// click would. On by default; a configuration that already says `false` keeps it.
    #[serde(default = "default_true")]
    pub switch_tab_on_hover: bool,
    /// No item count on a rolled title and no roll chevron: the title bar shows the name only.
    /// Double-clicking the title and the fence menu still roll the fence up and down.
    #[serde(default)]
    pub hide_count_and_chevron: bool,
    /// A rolled fence is only as wide as its title row needs (its name or its tabs, with the
    /// count and chevron), and opens to its own width again (GitHub #242).
    #[serde(default)]
    pub compact_rolled: bool,
}

impl Default for RollUpSettings {
    fn default() -> Self {
        Self {
            double_click_title: true,
            auto_on_screen_edge: true,
            hover_peek: true,
            hover_open_ms: 400,
            close_grace_ms: 400,
            click_to_expand: false,
            hover_speed: HoverSpeed::Normal,
            roll_speed: RollSpeed::Fast,
            dock_wait_ms: 100,
            dock_slide_ms: 100,
            title_on_hover: false,
            hide_inactive_scrollbar: false,
            push_neighbors: true,
            switch_tab_on_hover: true,
            hide_count_and_chevron: false,
            compact_rolled: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SnappingSettings {
    /// Dragged fences snap to other fences, the screen edges and the screen's centre lines
    /// (Alt held: free).
    pub enabled: bool,
    /// Gap, in DIPs, fences keep to each other and the screen edges while snapping.
    pub gap_px: i32,
    /// 「0.5 px」 in 栅栏间距 (GitHub #269, #310): the gap is one screen pixel on every screen,
    /// whatever its scale; `gapPx` then holds 1. A key of its own because a fraction in
    /// `gapPx` makes versions up to 0.5.6 refuse the whole file.
    #[serde(default)]
    pub one_pixel_gap: bool,
    /// Resizing keeps whole icon columns and rows.
    pub size_to_cells: bool,
    /// Guide lines along the edges a dragged or resized fence is level with and the screen
    /// centre lines its centre is on: where snapping pulled it, and where the hand alone put
    /// it (snapping off, or Alt held).
    pub guide_lines: bool,
    /// 允许栅栏重叠: a fence let go on another one stays there, a fence that stands open neither
    /// pushes nor stops another, and the fence pressed last is on top (`Layout::z_order`).
    /// Off: a dropped fence moves to the nearest free place and a start pulls overlaps apart.
    #[serde(default)]
    pub allow_overlap: bool,
}

impl Default for SnappingSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            gap_px: 8,
            one_pixel_gap: false,
            size_to_cells: false,
            guide_lines: true,
            allow_overlap: false,
        }
    }
}

/// Identifies a monitor across sessions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MonitorIdentity {
    /// The monitor's id: its device instance (`GSM7787#5&2C948443&0&UID24832`), else its EDID
    /// model and connector (`GSM7787#5.0`), else `\\.\DISPLAYn` (all that files from 0.1.3 and
    /// earlier have).
    pub device_path: String,
    /// GDI name (`\\.\DISPLAY1`) at save time.
    #[serde(default)]
    pub gdi_name: String,
    /// Work-area size in DIPs at save time.
    pub work_dip: [f32; 2],
    pub dpi: u32,
    /// Resolution in physical px (taskbar included). With `dpi` it is part of the set: the
    /// same monitors at another resolution or scale have a layout of their own. `[0, 0]` in
    /// layouts saved before that; such a layout takes the resolution it is next shown at.
    #[serde(default)]
    pub screen_px: [i32; 2],
}

impl MonitorIdentity {
    pub fn of(work: &WorkArea) -> Self {
        Self {
            device_path: work.device_path.clone(),
            gdi_name: work.gdi_name.clone(),
            work_dip: [work.width_dip(), work.height_dip()],
            dpi: work.dpi,
            screen_px: work.screen_px(),
        }
    }

    fn knows_mode(&self) -> bool {
        self.screen_px != [0, 0]
    }

    /// `now` runs at the resolution and scale this was saved at (or it was saved without).
    fn same_mode(&self, now: &WorkArea) -> bool {
        !self.knows_mode() || (self.screen_px == now.screen_px() && self.dpi == now.dpi)
    }

    fn gdi_name(&self) -> &str {
        if !self.gdi_name.is_empty() {
            &self.gdi_name
        } else if self.device_path.starts_with('\\') {
            &self.device_path
        } else {
            ""
        }
    }
}

/// Where the fences sit on one set of monitors. Every set shows the same fences (titles,
/// items, tabs, views): the layout shown last holds them as they are, and showing another
/// layout carries them over, keeping that layout's geometry and roll state for each fence it
/// had.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Layout {
    /// Monitor identities; the layout applies when they are the connected monitors (each found
    /// by id, model or GDI name).
    pub fingerprint: Vec<MonitorIdentity>,
    pub fences: Vec<Fence>,
    /// Raised each time the layout is shown; the highest one is the layout shown last. 0 in
    /// files from 0.1.3 and earlier, which kept separate fences per monitor set.
    #[serde(default)]
    pub shown: u64,
}

/// [`Config::layout_for`]'s answer.
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutMatch {
    pub index: usize,
    /// Per saved monitor, the index of the connected one it is.
    pub pairs: Vec<usize>,
    /// Saved id → connected id, for the monitors found under another id.
    pub renamed: Vec<(String, String)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum FenceKind {
    Virtual,
    /// The system "桌面" fence that receives everything unassigned. Exactly one per layout.
    Inbox,
    FolderPortal,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum ItemSourceSpec {
    Desktop,
    Folder {
        path: String,
        #[serde(default)]
        recursive: bool,
        #[serde(default)]
        filter: Option<String>,
    },
}

/// The side edge a rolled-up fence keeps when it is only as wide as its title
/// (`rollUp.compactRolled`): the right one at the right of the screen. A fence in the middle
/// keeps its left edge like one at the left, so the names of a column there stay in one line.
/// Also the side edge of the screen a fence is docked at (`Fence::dock`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum HorizontalAnchor {
    #[default]
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum Anchor {
    LeftTop,
    LeftBottom,
    LeftVCenter,
    RightTop,
    RightBottom,
    RightVCenter,
    HCenterTop,
    HCenterBottom,
    Center,
}

impl Anchor {
    pub const fn horizontal(self) -> HorizontalAnchor {
        match self {
            Self::RightTop | Self::RightBottom | Self::RightVCenter => HorizontalAnchor::Right,
            _ => HorizontalAnchor::Left,
        }
    }

    /// The same edge up and down, held at `side` across.
    pub fn held_at(self, side: HorizontalAnchor) -> Self {
        if self.horizontal() == side {
            return self;
        }
        match self {
            Self::RightTop => Self::LeftTop,
            Self::RightBottom => Self::LeftBottom,
            Self::RightVCenter => Self::LeftVCenter,
            Self::LeftTop | Self::HCenterTop => Self::RightTop,
            Self::LeftBottom | Self::HCenterBottom => Self::RightBottom,
            Self::LeftVCenter | Self::Center => Self::RightVCenter,
        }
    }
}

/// Fence geometry relative to a monitor's work area, in DIPs (plan §7.4).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NormGeometry {
    pub monitor: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub work_w: f32,
    pub work_h: f32,
    pub anchor: Anchor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum SortMode {
    Manual,
    Name,
    Type,
    Date,
    Size,
    /// Most-opened first (launch count kept per item).
    OpenCount,
}

impl SortMode {
    /// Whether this order runs from the largest down (降序). 修改日期, 大小 and 打开次数 start
    /// with the newest, the largest and the most opened, as in File Explorer, the others with
    /// the smallest; `reverse` (`ViewSettings::reverse`) turns each round.
    pub fn descending(self, reverse: bool) -> bool {
        matches!(self, Self::Date | Self::Size | Self::OpenCount) != reverse
    }
}

/// How a fence lays out its items (Fences 6 "view style").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum ViewLayout {
    /// Icon grid with labels underneath.
    #[default]
    Icons,
    /// Compact rows: small icon + name.
    List,
    /// Rows with sortable columns: 名称 / 修改日期 / 类型 / 大小.
    Details,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FenceView {
    /// Icon edge in DIPs in the icons view: 24 to 128 in steps of 4.
    #[serde(deserialize_with = "icon_size_in_range")]
    pub icon_size: u32,
    pub sort: SortMode,
    /// Lines of the label under each icon in the icons layout, 0 to 3 (0: no labels).
    #[serde(deserialize_with = "label_lines_in_range")]
    pub label_lines: u8,
    pub auto_height: bool,
    /// Reverse the sort order (Fences "反向").
    #[serde(default)]
    pub reverse: bool,
    #[serde(default)]
    pub layout: ViewLayout,
    /// Icon spacing in DIPs: what the icon cell gains in width over `normal`, -12 to 32 in steps
    /// of 4. The file keeps it in two keys (see `spacing_keys`).
    #[serde(flatten, with = "spacing_keys")]
    #[cfg_attr(feature = "schema", schemars(with = "spacing_keys::SpacingKeys"))]
    pub spacing: i32,
    /// Details view column widths (修改日期, 类型, 大小) in DIPs; None = defaults.
    #[serde(default)]
    pub column_widths: Option<[f32; 3]>,
    /// Details columns shown (修改日期, 类型, 大小); None = all.
    #[serde(default)]
    pub columns_visible: Option<[bool; 3]>,
    /// "按时间分组": items under 今天 / 昨天 / 本周 / 本月 / 更早 section headers (all
    /// layouts). Implies `sort == Date`.
    #[serde(default)]
    pub group_by_date: bool,
    /// Folders first: folders stay above files in any order but manual and date groups, also
    /// when reversed. Manual order and Group by date turn it off.
    #[serde(default)]
    pub folders_first: bool,
    /// 图标融入背景 (`icons.chameleon`) takes in this fence's icons (GitHub #222); false: they
    /// keep their colours while it is on.
    #[serde(default = "default_true")]
    pub blend_icons: bool,
    /// 图标对齐 (#154): where a row of icons that does not fill the width sits (icons view only).
    /// The file keeps it in two keys (see `icon_align_keys`).
    #[serde(flatten, with = "icon_align_keys")]
    #[cfg_attr(feature = "schema", schemars(with = "icon_align_keys::IconAlignKeys"))]
    pub icon_align: IconAlign,
}

/// What a fence remembers for one folder it showed: the view and the sort order, which
/// File Explorer also keeps per folder (feedback #131).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FolderView {
    /// The folder's path in lower case. Empty: the fence's own view and order (of a folder
    /// fence's own folder, of another fence's icons), kept here while it shows another folder.
    pub path: String,
    pub layout: ViewLayout,
    pub sort: SortMode,
    #[serde(default)]
    pub reverse: bool,
    #[serde(default)]
    pub group_by_date: bool,
    #[serde(default)]
    pub folders_first: bool,
}

impl FolderView {
    fn of(path: &str, view: &FenceView) -> Self {
        Self {
            path: path.to_string(),
            layout: view.layout,
            sort: view.sort,
            reverse: view.reverse,
            group_by_date: view.group_by_date,
            folders_first: view.folders_first,
        }
    }

    fn apply(&self, view: &mut FenceView) {
        view.layout = self.layout;
        view.sort = self.sort;
        view.reverse = self.reverse;
        view.group_by_date = self.group_by_date;
        view.folders_first = self.folders_first;
    }

    /// The same view and order, whatever the folder.
    fn same_view(&self, other: &Self) -> bool {
        (
            self.layout,
            self.sort,
            self.reverse,
            self.group_by_date,
            self.folders_first,
        ) == (
            other.layout,
            other.sort,
            other.reverse,
            other.group_by_date,
            other.folders_first,
        )
    }
}

impl Default for FenceView {
    fn default() -> Self {
        Self {
            icon_size: 48,
            sort: SortMode::Manual,
            label_lines: 2,
            auto_height: false,
            reverse: false,
            layout: ViewLayout::Icons,
            spacing: 0,
            column_widths: None,
            columns_visible: None,
            group_by_date: false,
            folders_first: false,
            blend_icons: true,
            icon_align: IconAlign::Left,
        }
    }
}

/// 图标对齐 of the icons view: a row that does not fill the fence width starts at the left
/// edge, or sits in the middle with the leftover width split on both sides (the last, shorter
/// row too). 右对齐 (GitHub #222) fills every row from the right edge: the first icon of a row
/// stands at the right, the next one to its left, so the first column runs down the right
/// edge of the fence. List and details rows always start at the left.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum IconAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AppearanceOverride {
    /// Colour wash over the glass (Fences per-fence colour).
    pub tint_rgb: Option<[u8; 3]>,
    /// Glass opacity multiplier (None = 1): 0.55 更透明, 1.6 更厚实, 0 全透明 — no plate at all
    /// until the pointer is over the fence.
    pub opacity: Option<f32>,
    pub backdrop: Option<Backdrop>,
    /// Title text colour (None = theme text colour).
    #[serde(default)]
    pub title_rgb: Option<[u8; 3]>,
    #[serde(default)]
    pub title_size: Option<TitleSize>,
    /// 文字大小 of a note or script fence's text (None = normal); a clock's text follows the
    /// fence size instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_size: Option<TitleSize>,
    /// The title row folds away until the pointer is over the fence (None = the global
    /// `rollUp.titleOnHover`).
    #[serde(default)]
    pub title_on_hover: Option<bool>,
    /// 「显示标题栏」 → 「不显示」 (feedback #208, GitHub #283): the open fence has no title row,
    /// its content starts at its top edge and that edge moves the fence. Rolled up it is its
    /// title row; a rename or a fence held over its top to merge brings the row for that time;
    /// with tabs along the top the row's place stays and the pointer brings it.
    /// `title_on_hover` is then unused.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub title_hidden: bool,
    /// The tint washes only the title row instead of the whole glass.
    #[serde(default)]
    pub tint_title_only: bool,
    /// This fence's bar in a tab strip (None = its tint).
    #[serde(default)]
    pub tab_rgb: Option<[u8; 3]>,
    /// 鼠标移入时保持透明 (GitHub #222): a fully transparent fence (`opacity` 0) looks under
    /// the pointer as it does at rest: no plate, and a title row folded away by title on
    /// hover stays away. It does nothing at another opacity.
    #[serde(default)]
    pub transparent_on_hover: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum TitleSize {
    Small,
    #[default]
    Normal,
    Large,
    ExtraLarge,
}

impl TitleSize {
    /// 图标名称字号: the item names' size over the one they have at `normal`, the default: 10,
    /// 12, 14 and 16 DIPs where that is Windows' 12.
    pub fn label_scale(self) -> f32 {
        match self {
            Self::Small => 10.0 / 12.0,
            Self::Normal => 1.0,
            Self::Large => 14.0 / 12.0,
            Self::ExtraLarge => 16.0 / 12.0,
        }
    }
}

/// Distance between icons in the grid (Fences "icon spacing").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum Spacing {
    Compact,
    #[default]
    Normal,
    Loose,
}

impl Spacing {
    /// Range and step of `FenceView::spacing`. The 4 DIP step keeps cell edges on whole device
    /// pixels at 125, 150 and 175% scaling. Compact is the floor: its cell already leaves only
    /// the 2 DIP highlight inset under the label.
    pub const PX_MIN: i32 = -12;
    pub const PX_MAX: i32 = 32;
    pub const PX_STEP: i32 = 4;

    /// The preset's cell width change in DIPs.
    pub fn px(self) -> i32 {
        match self {
            Spacing::Compact => -12,
            Spacing::Normal => 0,
            Spacing::Loose => 16,
        }
    }

    /// The preset closest to `px` (a tie goes to the smaller one).
    pub fn nearest(px: i32) -> Spacing {
        [Spacing::Compact, Spacing::Normal, Spacing::Loose]
            .into_iter()
            .min_by_key(|s| (s.px() - px).abs())
            .unwrap_or_default()
    }

    pub fn is_valid_px(px: i32) -> bool {
        (Self::PX_MIN..=Self::PX_MAX).contains(&px) && px % Self::PX_STEP == 0
    }
}

/// `FenceView::spacing` in a file: `spacing` holds the nearest preset, which versions without
/// `spacingPx` read, and `spacingPx` the exact value when it is no preset's, so a file with
/// presets only reads as before. Reading prefers `spacingPx`. A number edited by hand is clamped
/// to the range and rounded down to the step; a value of another type (a float, a string) fails
/// to load like any other type error.
/// 图标对齐 as the file holds it. `iconAlign` is 左对齐 or 居中, the two values versions up to
/// 0.3.3 know: any other value there makes them refuse the whole file. 右对齐 is the key
/// `iconAlignRight`, which they ignore, so they show such a fence left-aligned.
mod icon_align_keys {
    use super::IconAlign;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize, Deserialize)]
    #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
    #[serde(rename_all = "camelCase")]
    pub struct IconAlignKeys {
        /// `left` or `center` (`right` is read too).
        #[serde(default)]
        icon_align: IconAlign,
        /// 右对齐: every row fills from the right edge. It wins over `iconAlign`.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        icon_align_right: bool,
    }

    pub fn serialize<S: Serializer>(align: &IconAlign, s: S) -> Result<S::Ok, S::Error> {
        let right = *align == IconAlign::Right;
        IconAlignKeys {
            icon_align: if right { IconAlign::Left } else { *align },
            icon_align_right: right,
        }
        .serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<IconAlign, D::Error> {
        let keys = IconAlignKeys::deserialize(d)?;
        Ok(if keys.icon_align_right {
            IconAlign::Right
        } else {
            keys.icon_align
        })
    }
}

mod spacing_keys {
    use super::Spacing;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize, Deserialize)]
    #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
    #[serde(rename_all = "camelCase")]
    pub struct SpacingKeys {
        #[serde(default)]
        spacing: Spacing,
        /// Icon spacing in DIPs, -12 to 32 in steps of 4: what the icon cell gains in width over
        /// `normal`. It wins over `spacing`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        spacing_px: Option<i32>,
    }

    pub fn serialize<S: Serializer>(px: &i32, s: S) -> Result<S::Ok, S::Error> {
        let spacing = Spacing::nearest(*px);
        SpacingKeys {
            spacing,
            spacing_px: (spacing.px() != *px).then_some(*px),
        }
        .serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<i32, D::Error> {
        let keys = SpacingKeys::deserialize(d)?;
        Ok(match keys.spacing_px {
            Some(px) => {
                let px = px.clamp(Spacing::PX_MIN, Spacing::PX_MAX);
                px - (px - Spacing::PX_MIN) % Spacing::PX_STEP
            }
            None => keys.spacing.px(),
        })
    }
}

/// Global icon rendering tweaks (Fences "Icon Tint" / "Chameleon").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct IconSettings {
    /// Colourise every icon toward this colour.
    pub tint_rgb: Option<[u8; 3]>,
    /// 0..1 — how far toward the tint.
    pub tint_strength: f32,
    /// Chameleon: icons desaturate and fade so they blend with the backdrop.
    pub chameleon: bool,
    /// Windows' shortcut arrow at the bottom-left of the items Explorer draws it on.
    #[serde(default = "default_true")]
    pub shortcut_arrows: bool,
}

impl Default for IconSettings {
    fn default() -> Self {
        Self {
            tint_rgb: None,
            tint_strength: 0.6,
            chameleon: false,
            shortcut_arrows: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Fence {
    pub id: FenceId,
    pub title: String,
    pub kind: FenceKind,
    pub source: ItemSourceSpec,
    pub geometry: NormGeometry,
    pub rolled_up: bool,
    /// Height (DIPs) to restore when un-rolling.
    pub expanded_h: f32,
    pub view: FenceView,
    #[serde(default)]
    pub appearance: Option<AppearanceOverride>,
    #[serde(default)]
    pub exclude_from_quick_hide: bool,
    /// Position and size cannot be changed with the mouse (Fences "锁定").
    #[serde(default)]
    pub locked: bool,
    /// Shown as a tab inside another fence's window (Fences 6 tabbed fences). A hosted fence has
    /// no window of its own; its geometry is kept for when it is split out again.
    #[serde(default)]
    pub tab_host: Option<FenceId>,
    /// On a host: which tab's items the window shows (`None` = the host's own).
    #[serde(default)]
    pub active_tab: Option<FenceId>,
    /// On a host: strip order of its tabs (may place the host itself anywhere). Ids that are no
    /// longer tabs are ignored; tabs missing here are appended in layout order.
    #[serde(default)]
    pub tab_order: Vec<FenceId>,
    /// Folder portal: double-clicking a subfolder opens it inside the portal (Fences
    /// "Navigate"); off = open it in Explorer.
    #[serde(default = "default_true")]
    pub portal_navigate: bool,
    /// Any other fence: double-clicking a folder, or a shortcut to a folder, shows that folder
    /// inside the fence until the fence goes up from it; off (the default) = open it in Explorer.
    #[serde(default)]
    pub open_folders_inside: bool,
    /// Folder portal: hide the folder glyph before the title.
    #[serde(default)]
    pub hide_title_icon: bool,
    /// No window while it holds no items (为空时自动隐藏; a portal only at its root folder, a
    /// tab or a host of tabs never); the next item to land in it brings it back at its saved
    /// spot.
    #[serde(default)]
    pub hide_when_empty: bool,
    /// Expand upward (向上展开): the bottom edge stays put while the fence rolls up, expands or
    /// changes height, so a fence resting on the taskbar grows away from it. `geometry` is still
    /// the expanded rect; the title row sits at its bottom, rolled up and open.
    #[serde(default)]
    pub expand_upward: bool,
    /// While docked at the top, raise this window above normal windows on pointer hover.
    #[serde(default)]
    pub raise_on_hover: bool,
    /// With `expand_upward`: the bottom edge is the one that stays put (it last opened upward);
    /// its title row sits at the bottom of `geometry` instead of at the top, rolled up and open.
    #[serde(default)]
    pub bottom_anchored: bool,
    /// Docked at the left or right edge of its monitor's work area (停靠到屏幕两侧):
    /// `geometry`, the open fence, lies flush with that edge, and rolled up only a strip shows
    /// there, beside which the fence opens. A window's property, as `raise_on_hover`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dock: Option<HorizontalAnchor>,
    /// Docked: how far down the work area its strip begins, in DIPs. (The open fence begins
    /// there too, or higher where it would not fit above the bottom.)
    #[serde(default, skip_serializing_if = "is_zero")]
    pub dock_y: f32,
    /// 像桌面一样排列 (the inbox, and the fence made for another monitor's loose icons, which
    /// follows the inbox's switch): no plate, title row, rim or shadow; the icons stand down
    /// columns from the top-left of the monitor's work area, around the other fences, like the
    /// Windows desktop with 自动排列图标.
    #[serde(default)]
    pub desktop_layout: bool,
    /// 自由摆放 (with `desktop_layout`): an icon stays in the grid cell it is dropped in, as
    /// on a Windows desktop with 自动排列图标 off and 将图标与网格对齐 on. On in a new
    /// configuration, off in one saved before the option existed.
    #[serde(default)]
    pub free_placement: bool,
    /// 自由摆放: the grid cell `[column, row]` of each icon, counted from the top-left of the
    /// work area. Kept per monitor setup like `geometry` (Explorer keeps its icon positions
    /// per resolution too).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub desktop_cells: BTreeMap<ItemId, [u16; 2]>,
    /// A tool shown in place of desktop items (小工具). Such a fence holds no items: rules,
    /// drops and moves never put any in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<FenceTool>,
    /// 智能栅栏: the fence shows the live result of this search in place of desktop items, and
    /// holds none itself. Versions without it read such a fence as an empty one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smart: Option<crate::smart::SmartSpec>,
    /// The Windows virtual desktops it shows on (在哪个虚拟桌面显示), as Explorer names them in
    /// the registry (`{GUID}`); empty = every desktop. A window with tabs follows its host's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub virtual_desktops: Vec<String>,
    /// Views that differ from the inherited view, the most recently shown last. The cache
    /// limit applies to folders without a saved manual order. `view` is what the fence shows now.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folder_views: Vec<FolderView>,
    /// Manual display order per folder path, including the root. Entries are file names,
    /// case-folded like Windows paths, in forward order.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub folder_orders: BTreeMap<String, Vec<String>>,
    /// 允许栅栏重叠: its window's place among the fences, 1 for the lowest; the fence pressed
    /// last has the highest. None: no place noted, and it lies above the ones that have one
    /// (a new fence). Written and read only while `snapping.allowOverlap` is on; without it
    /// a start stacks the windows in the order of the list, as always.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub z: Option<u32>,
    #[serde(default)]
    pub items: Vec<ItemRef>,
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

impl Fence {
    /// 向上展开 applies. A docked fence opens sideways: the choice waits until it is not.
    pub fn opens_upward(&self) -> bool {
        self.expand_upward && self.dock.is_none()
    }

    pub fn new(title: &str, kind: FenceKind, geometry: NormGeometry) -> Self {
        Self {
            id: Uuid::new_v4(),
            title: title.to_string(),
            kind,
            source: ItemSourceSpec::Desktop,
            expanded_h: geometry.h,
            geometry,
            rolled_up: false,
            view: FenceView::default(),
            appearance: None,
            exclude_from_quick_hide: false,
            locked: false,
            tab_host: None,
            active_tab: None,
            tab_order: Vec::new(),
            portal_navigate: true,
            open_folders_inside: false,
            hide_title_icon: false,
            hide_when_empty: false,
            expand_upward: false,
            raise_on_hover: false,
            bottom_anchored: false,
            dock: None,
            dock_y: 0.0,
            desktop_layout: false,
            free_placement: false,
            desktop_cells: BTreeMap::new(),
            tool: None,
            smart: None,
            virtual_desktops: Vec::new(),
            z: None,
            folder_views: Vec::new(),
            folder_orders: BTreeMap::new(),
            items: Vec::new(),
        }
    }

    /// How many folder views to cache in addition to folders with a saved manual order.
    pub const MAX_FOLDER_VIEWS: usize = 50;

    /// The fence stops showing `from` and shows `to` (a folder's path in lower case; None:
    /// its own folder or its own icons). The view and sort order of `from` are remembered
    /// when they differ from the inherited view, and `view` becomes what was remembered for
    /// `to`. New folders inherit the fence's view, with Name in place of Manual.
    /// Returns whether `view` changed.
    pub fn show_folder_view(&mut self, from: Option<&str>, to: Option<&str>) -> bool {
        let before = FolderView::of("", &self.view);
        // At its own folder or icons, `view` is the fence's own; away from them it waits in
        // the entry without a path.
        let waiting = self.folder_views.iter().find(|v| v.path.is_empty());
        let own = match (from, waiting) {
            (Some(_), Some(own)) => own.clone(),
            _ => before.clone(),
        };
        let mut inherited = own.clone();
        if inherited.sort == SortMode::Manual {
            inherited.sort = SortMode::Name;
        }
        self.folder_views.retain(|v| !v.path.is_empty());
        if let Some(path) = from {
            self.folder_views.retain(|v| v.path != path);
            if !before.same_view(&inherited) {
                self.folder_views.push(FolderView::of(path, &self.view));
            }
        }
        let kept = to.and_then(|path| self.folder_views.iter().position(|v| v.path == path));
        let now = match kept {
            // Shown last: to the end.
            Some(i) => {
                let kept = self.folder_views.remove(i);
                self.folder_views.push(kept.clone());
                kept
            }
            None if to.is_some() => inherited,
            None => own.clone(),
        };
        let mut cached = self.folder_views.iter().enumerate().filter(|(_, view)| {
            !self
                .folder_orders
                .contains_key(view.path.trim_end_matches('\\'))
        });
        if let Some((oldest, _)) = cached.next()
            && cached.count() >= Self::MAX_FOLDER_VIEWS
        {
            self.folder_views.remove(oldest);
        }
        if to.is_some() {
            self.folder_views.insert(0, own);
        }
        now.apply(&mut self.view);
        !now.same_view(&before)
    }

    /// The fence shows its own folder or icons again without having gone back there (a
    /// start, an import, a snapshot: where it was is not saved): its own view and order
    /// return. Returns whether there was one waiting.
    pub fn show_own_view(&mut self) -> bool {
        match self.folder_views.iter().position(|v| v.path.is_empty()) {
            Some(i) => {
                self.folder_views.remove(i).apply(&mut self.view);
                true
            }
            None => false,
        }
    }

    /// Whether it shows on the virtual desktop `current` (`None`: Windows names no current
    /// desktop, there is only one, so every fence shows), given the desktops Windows lists
    /// (`listed`, see [`crate::vdesk::shows_on`]).
    pub fn shows_on_desktop(
        &self,
        current: Option<&str>,
        listed: &[crate::vdesk::DesktopRef],
    ) -> bool {
        crate::vdesk::shows_on(&self.virtual_desktops, current, listed)
    }

    /// Whether routed or dropped desktop items can live in this fence: not in a folder portal
    /// (it shows its folder), a tool fence or a smart fence (it shows its search).
    pub fn holds_items(&self) -> bool {
        self.kind != FenceKind::FolderPortal && self.tool.is_none() && self.smart.is_none()
    }

    pub fn contains_item(&self, id: ItemId) -> bool {
        self.items.iter().any(|r| r.item_id == id)
    }

    /// 「桌面」, or a fence made for another monitor's loose icons (feedback #283, #285):
    /// arranged like the desktop there while 「桌面」 is.
    pub fn is_loose_area(&self) -> bool {
        let made_for_it = self.kind == FenceKind::Virtual && self.desktop_layout;
        self.tab_host.is_none()
            && self.holds_items()
            && (self.kind == FenceKind::Inbox || made_for_it)
    }

    /// A double-clicked folder opens inside the fence: `portal_navigate` for a folder portal,
    /// `open_folders_inside` for any other fence.
    pub fn navigates_folders(&self) -> bool {
        if self.kind == FenceKind::FolderPortal {
            self.portal_navigate
        } else {
            self.open_folders_inside
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum AssignedBy {
    User,
    Rule(RuleId),
    Migration,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ItemRef {
    pub item_id: ItemId,
    #[serde(default)]
    pub manual_index: Option<u32>,
    pub assigned_by: AssignedBy,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum ItemKey {
    /// Lower-cased, normalized absolute path.
    Path(String),
    /// Base64 PIDL for namespace items (later).
    Pidl(String),
}

impl ItemKey {
    /// Normalizes a filesystem path into the canonical key form.
    pub fn from_path(path: &str) -> Self {
        // The key is the path the shell opens while an item has no `Item::path` yet: a letter
        // whose lowercase is more than one char ('İ' → "i\u{307}") stays as it is, or NTFS
        // would not find the file.
        let mut s: String = path
            .replace('/', "\\")
            .chars()
            .map(|c| {
                let mut lower = c.to_lowercase();
                match (lower.next(), lower.next()) {
                    (Some(l), None) => l,
                    _ => c,
                }
            })
            .collect();
        while s.ends_with('\\') && s.len() > 3 {
            s.pop();
        }
        ItemKey::Path(s)
    }

    pub fn as_path(&self) -> Option<&str> {
        match self {
            ItemKey::Path(p) => Some(p),
            ItemKey::Pidl(_) => None,
        }
    }

    /// A shell namespace item (Recycle Bin, This PC, ...) keyed by its `::{CLSID}` parsing
    /// name: no file behind it, so rename, portal and location commands do not apply.
    pub fn is_namespace(&self) -> bool {
        matches!(self, ItemKey::Path(p) if p.starts_with("::{"))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum Origin {
    #[default]
    UserDesktop,
    PublicDesktop,
    Namespace,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum IconKey {
    /// Icon shared by extension (documents, most files).
    ByExt(String),
    /// Icon specific to this file (.exe, .lnk, .ico, folders with custom icons, images).
    ByContent { path: String, mtime: i64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: ItemId,
    pub key: ItemKey,
    pub origin: Origin,
    pub display_name: String,
    #[serde(default)]
    pub file_id: Option<u128>,
    pub mtime: i64,
    pub is_folder: bool,
    pub attrs: u32,
    pub icon_key: IconKey,
    #[serde(default)]
    pub orphaned_since: Option<i64>,
    /// File size in bytes (0 for folders); used by "按大小" sorting.
    #[serde(default)]
    pub size: u64,
    /// How often the item was launched from a fence ("按打开次数" sorting).
    #[serde(default)]
    pub open_count: u32,
    /// Unix seconds of the last launch from a fence (the "闲置天数" rule condition).
    #[serde(default)]
    pub last_opened: Option<i64>,
    /// The path as spelled on disk (`ABC.zip`); `key` is its case-folded form for matching.
    /// Missing in older files until the next desktop sync.
    #[serde(default)]
    pub path: Option<String>,
}

impl Item {
    /// See [`ItemKey::is_namespace`].
    pub fn is_namespace(&self) -> bool {
        self.key.is_namespace()
    }

    /// The path to hand to the shell and other programs (open, drag, copy, CLI): the on-disk
    /// spelling, else the case-folded key.
    pub fn path(&self) -> Option<&str> {
        self.path.as_deref().or_else(|| self.key.as_path())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Assignment {
    pub ts: i64,
    pub item_id: ItemId,
    pub from: Option<FenceId>,
    pub to: FenceId,
    pub rule_id: Option<RuleId>,
}

/// Reversible change of tab ownership. Content, names and appearance are deliberately
/// excluded: cancelling a drag must not undo filesystem refreshes or unrelated edits.
#[derive(Clone, Debug)]
pub struct TabDetach {
    pub tab: FenceId,
    pub source_host: FenceId,
    pub remaining_host: FenceId,
    before: Vec<TabPlacement>,
}

#[derive(Clone, Debug)]
struct TabPlacement {
    id: FenceId,
    host: Option<FenceId>,
    active: Option<FenceId>,
    order: Vec<FenceId>,
    geometry: NormGeometry,
    rolled: bool,
    expanded_h: f32,
    auto_height: bool,
    /// 向上展开, and which end of `geometry` the rolled title row sits at.
    expand_upward: bool,
    bottom_anchored: bool,
    raise_on_hover: bool,
    dock: (Option<HorizontalAnchor>, f32),
}

impl TabPlacement {
    fn capture(fence: &Fence) -> Self {
        Self {
            id: fence.id,
            host: fence.tab_host,
            active: fence.active_tab,
            order: fence.tab_order.clone(),
            geometry: fence.geometry.clone(),
            rolled: fence.rolled_up,
            expanded_h: fence.expanded_h,
            auto_height: fence.view.auto_height,
            expand_upward: fence.expand_upward,
            bottom_anchored: fence.bottom_anchored,
            raise_on_hover: fence.raise_on_hover,
            dock: (fence.dock, fence.dock_y),
        }
    }

    fn restore(&self, fence: &mut Fence) {
        fence.tab_host = self.host;
        fence.active_tab = self.active;
        fence.tab_order = self.order.clone();
        fence.geometry = self.geometry.clone();
        fence.rolled_up = self.rolled;
        fence.expanded_h = self.expanded_h;
        fence.view.auto_height = self.auto_height;
        fence.expand_upward = self.expand_upward;
        fence.bottom_anchored = self.bottom_anchored;
        fence.raise_on_hover = self.raise_on_hover;
        (fence.dock, fence.dock_y) = self.dock;
    }
}

impl Layout {
    /// Every tab can leave, including the fence that currently owns the HWND. A
    /// remaining tab takes ownership of the group and keeps its frame and strip order.
    pub fn detach_tab(&mut self, tab: FenceId) -> Option<TabDetach> {
        self.fences.iter().find(|f| f.id == tab)?;
        let source_host = self.host_of(tab);
        let order = self.tabs_of(source_host);
        let index = order.iter().position(|id| *id == tab)?;
        if order.len() < 2 {
            return None;
        }
        let remaining: Vec<_> = order.iter().copied().filter(|id| *id != tab).collect();
        let remaining_host = if tab == source_host {
            remaining[0]
        } else {
            source_host
        };
        let active = self.active_tab_of(source_host);
        let next_active = if active == tab {
            remaining[index.min(remaining.len() - 1)]
        } else {
            active
        };
        let before: Vec<_> = self
            .fences
            .iter()
            .filter(|f| order.contains(&f.id))
            .map(TabPlacement::capture)
            .collect();
        let group = before.iter().find(|p| p.id == source_host)?.clone();
        for fence in &mut self.fences {
            if fence.id == tab {
                fence.tab_host = None;
                fence.active_tab = None;
                fence.tab_order.clear();
                // It goes where it is let go; docked stays the window it left.
                fence.dock = None;
            } else if remaining.contains(&fence.id) {
                if fence.id == remaining_host {
                    fence.tab_host = None;
                    fence.active_tab = (next_active != remaining_host).then_some(next_active);
                    fence.tab_order = remaining.clone();
                    if tab == source_host {
                        fence.geometry = group.geometry.clone();
                        fence.rolled_up = group.rolled;
                        fence.expanded_h = group.expanded_h;
                        fence.view.auto_height = group.auto_height;
                        fence.expand_upward = group.expand_upward;
                        fence.bottom_anchored = group.bottom_anchored;
                        fence.raise_on_hover = group.raise_on_hover;
                        (fence.dock, fence.dock_y) = group.dock;
                    }
                } else {
                    fence.tab_host = Some(remaining_host);
                    fence.active_tab = None;
                    fence.tab_order.clear();
                }
            }
        }
        Some(TabDetach {
            tab,
            source_host,
            remaining_host,
            before,
        })
    }

    pub fn cancel_tab_detach(&mut self, change: &TabDetach) -> bool {
        // A later delete/merge owns the state now; don't undo it with a stale drag.
        if self.host_of(change.tab) != change.tab
            || self.host_of(change.remaining_host) != change.remaining_host
            || change
                .before
                .iter()
                .any(|p| !self.fences.iter().any(|f| f.id == p.id))
        {
            return false;
        }
        let remaining = self.tabs_of(change.remaining_host);
        if remaining.len() + 1 != change.before.len()
            || change
                .before
                .iter()
                .filter(|p| p.id != change.tab)
                .any(|p| !remaining.contains(&p.id))
        {
            return false;
        }
        for placement in &change.before {
            if let Some(fence) = self.fences.iter_mut().find(|f| f.id == placement.id) {
                placement.restore(fence);
            }
        }
        true
    }

    /// The window a fence is shown in: itself, or the fence hosting it as a tab.
    pub fn host_of(&self, id: FenceId) -> FenceId {
        self.fences
            .iter()
            .find(|f| f.id == id)
            .and_then(|f| f.tab_host)
            .filter(|h| {
                self.fences
                    .iter()
                    .any(|f| f.id == *h && f.tab_host.is_none())
            })
            .unwrap_or(id)
    }

    /// Tabs of a host window in strip order: the host's `tab_order` first (pruned to ids that
    /// are still its tabs), then anything missing — the host itself, then its hosted fences in
    /// layout order. A fence that is itself hosted has no tabs; an empty `tab_order` gives the
    /// pre-reorder result.
    pub fn tabs_of(&self, host: FenceId) -> Vec<FenceId> {
        let natural: Vec<FenceId> = std::iter::once(host)
            .chain(
                self.fences
                    .iter()
                    .filter(|f| f.tab_host == Some(host))
                    .map(|f| f.id),
            )
            .collect();
        let mut out: Vec<FenceId> = Vec::with_capacity(natural.len());
        if let Some(h) = self.fences.iter().find(|f| f.id == host) {
            for id in &h.tab_order {
                if natural.contains(id) && !out.contains(id) {
                    out.push(*id);
                }
            }
        }
        for id in natural {
            if !out.contains(&id) {
                out.push(id);
            }
        }
        out
    }

    /// Places `tab` at strip index `to` (clamped) in `host`'s window. Returns false when `tab`
    /// is not one of the host's tabs or nothing changes.
    pub fn reorder_tab(&mut self, host: FenceId, tab: FenceId, to: usize) -> bool {
        let current = self.tabs_of(host);
        let Some(from) = current.iter().position(|id| *id == tab) else {
            return false;
        };
        let mut order = current.clone();
        order.remove(from);
        let to = to.min(order.len());
        order.insert(to, tab);
        if order == current {
            return false;
        }
        match self.fences.iter_mut().find(|f| f.id == host) {
            Some(h) => {
                h.tab_order = order;
                true
            }
            None => false,
        }
    }

    /// The fence whose items a host window currently shows.
    pub fn active_tab_of(&self, host: FenceId) -> FenceId {
        self.fences
            .iter()
            .find(|f| f.id == host)
            .and_then(|f| f.active_tab)
            .filter(|t| {
                self.fences
                    .iter()
                    .any(|f| f.id == *t && f.tab_host == Some(host))
            })
            .unwrap_or(host)
    }

    /// Repairs tab links after loading or deleting: dangling hosts, chains (a tab hosted by a
    /// tab) and active tabs that are not tabs any more.
    pub fn normalize_tabs(&mut self) -> bool {
        let mut changed = false;
        let ids: Vec<FenceId> = self.fences.iter().map(|f| f.id).collect();
        // Pass 1: drop dangling / self references.
        for f in &mut self.fences {
            if let Some(h) = f.tab_host
                && (h == f.id || !ids.contains(&h))
            {
                f.tab_host = None;
                changed = true;
            }
        }
        // Pass 1b: a fence whose host chain never reaches an unhosted fence sits in a cycle
        // (only a hand-edited file has one); pass 2 would never end on it.
        for i in 0..self.fences.len() {
            let mut cur = self.fences[i].tab_host;
            let mut steps = 0;
            while let Some(h) = cur
                && steps <= ids.len()
            {
                cur = self
                    .fences
                    .iter()
                    .find(|f| f.id == h)
                    .and_then(|f| f.tab_host);
                steps += 1;
            }
            if cur.is_some() {
                self.fences[i].tab_host = None;
                changed = true;
            }
        }
        // Pass 2: flatten chains — a host that is itself hosted moves its tabs up to its host.
        loop {
            let chain: Option<(FenceId, FenceId)> = self.fences.iter().find_map(|f| {
                let h = f.tab_host?;
                let host = self.fences.iter().find(|x| x.id == h)?;
                host.tab_host.map(|hh| (f.id, hh))
            });
            match chain {
                Some((id, new_host)) => {
                    if let Some(f) = self.fences.iter_mut().find(|f| f.id == id) {
                        f.tab_host = if new_host == id { None } else { Some(new_host) };
                    }
                    changed = true;
                }
                None => break,
            }
        }
        // Pass 3: active tabs must be real tabs of that host.
        let hosted: Vec<(FenceId, FenceId)> = self
            .fences
            .iter()
            .filter_map(|f| f.tab_host.map(|h| (f.id, h)))
            .collect();
        for f in &mut self.fences {
            if let Some(a) = f.active_tab
                && !hosted.iter().any(|(t, h)| *t == a && *h == f.id)
            {
                f.active_tab = None;
                changed = true;
            }
        }
        // Pass 4: tab_order only lists a host's own tabs; hosted fences keep none.
        for f in &mut self.fences {
            let before = f.tab_order.len();
            if f.tab_host.is_some() {
                f.tab_order.clear();
            } else {
                let id = f.id;
                f.tab_order
                    .retain(|t| *t == id || hosted.iter().any(|(tab, h)| tab == t && *h == id));
            }
            if f.tab_order.len() != before {
                changed = true;
            }
        }
        changed
    }
}

/// The layout for the connected `monitors`: one whose saved monitors are all found among them,
/// one each. A saved monitor is found by its id; else by model when exactly one saved and one
/// connected monitor left are that model (another port or a dock gives a monitor a new
/// instance); else, when either side has no EDID model (files from 0.1.3 and earlier saved
/// only GDI names), by GDI name. Each must also run at the resolution and scale it was saved
/// at. The layout with the most monitors found by id wins, then the one that knows the
/// resolutions over one saved without them.
pub fn layout_for(layouts: &[Layout], monitors: &[WorkArea]) -> Option<LayoutMatch> {
    let mut best: Option<((usize, usize), LayoutMatch)> = None;
    for (index, l) in layouts.iter().enumerate() {
        let Some((pairs, by_id)) = pair_monitors(&l.fingerprint, monitors) else {
            continue;
        };
        let saved = l.fingerprint.iter().zip(&pairs);
        if !saved.clone().all(|(m, &j)| m.same_mode(&monitors[j])) {
            continue;
        }
        let score = (
            by_id,
            l.fingerprint.iter().filter(|m| m.knows_mode()).count(),
        );
        if best.as_ref().is_some_and(|(b, _)| *b >= score) {
            continue;
        }
        let renamed = saved
            .filter(|(m, j)| m.device_path != monitors[**j].device_path)
            .map(|(m, &j)| (m.device_path.clone(), monitors[j].device_path.clone()))
            .collect();
        best = Some((
            score,
            LayoutMatch {
                index,
                pairs,
                renamed,
            },
        ));
    }
    best.map(|(_, m)| m)
}

/// Per saved monitor, the index of the connected one it is (see [`layout_for`]), and how many
/// were found by id. `None` unless every saved and every connected monitor pairs up.
fn pair_monitors(saved: &[MonitorIdentity], now: &[WorkArea]) -> Option<(Vec<usize>, usize)> {
    if saved.len() != now.len() {
        return None;
    }
    let mut pairs: Vec<Option<usize>> = vec![None; saved.len()];
    let mut taken = vec![false; now.len()];
    for (i, s) in saved.iter().enumerate() {
        if let Some(j) = (0..now.len()).find(|&j| !taken[j] && now[j].device_path == s.device_path)
        {
            (pairs[i], taken[j]) = (Some(j), true);
        }
    }
    let by_id = pairs.iter().flatten().count();
    for i in 0..saved.len() {
        let Some(model) = monitor_model(&saved[i].device_path).filter(|_| pairs[i].is_none())
        else {
            continue;
        };
        let rivals = (0..saved.len())
            .filter(|&k| pairs[k].is_none() && monitor_model(&saved[k].device_path) == Some(model))
            .count();
        let found: Vec<usize> = (0..now.len())
            .filter(|&j| !taken[j] && now[j].model() == Some(model))
            .collect();
        if let ([j], 1) = (found.as_slice(), rivals) {
            (pairs[i], taken[*j]) = (Some(*j), true);
        }
    }
    for i in 0..saved.len() {
        let gdi = saved[i].gdi_name();
        if pairs[i].is_some() || gdi.is_empty() {
            continue;
        }
        let saved_model = monitor_model(&saved[i].device_path);
        if let Some(j) = (0..now.len()).find(|&j| {
            !taken[j]
                && now[j].gdi_name == gdi
                && (saved_model.is_none() || now[j].model().is_none())
        }) {
            (pairs[i], taken[j]) = (Some(j), true);
        }
    }
    let pairs: Option<Vec<usize>> = pairs.into_iter().collect();
    pairs.map(|p| (p, by_id))
}

/// What [`Config::carry_fences`] did with the fences of the layout shown last.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Carried {
    /// The new layout has no spot for them: they keep the one they had.
    pub unplaced: Vec<FenceId>,
    /// On a monitor that is as it was: they keep the spot and roll state they have.
    pub stayed: Vec<FenceId>,
    /// One of `stayed` stands elsewhere or is rolled otherwise than the new layout saved it, or
    /// is new to it: its screen was arranged anew since that layout was shown.
    pub rearranged: bool,
}

/// The layout shown last (it holds the fences as they are), `None` in files from 0.1.3 and
/// earlier.
pub fn last_shown(layouts: &[Layout]) -> Option<usize> {
    layouts
        .iter()
        .enumerate()
        .filter(|(_, l)| l.shown > 0)
        .max_by_key(|(_, l)| l.shown)
        .map(|(i, _)| i)
}

impl Config {
    /// 在哪个虚拟桌面显示 is in use: some fence of a monitor layout or of a snapshot is bound to
    /// virtual desktops, or 「每个虚拟桌面各用一套栅栏」 is on. Only then is `virtual_desktops`
    /// (the desktops and their Task View names) kept in the file.
    pub fn uses_virtual_desktops(&self) -> bool {
        let bound = |layouts: &[Layout]| {
            layouts
                .iter()
                .any(|l| l.fences.iter().any(|f| !f.virtual_desktops.is_empty()))
        };
        self.settings.per_desktop_fences
            || bound(&self.layouts)
            || self.snapshots.iter().any(|s| bound(&s.layouts))
    }

    /// Most paths `search_history` keeps; the least used go first.
    pub const SEARCH_HISTORY_MAX: usize = 300;

    /// Counts one more open of `path` from the search box.
    pub fn note_search_open(&mut self, path: &str) {
        let key = path.to_lowercase();
        *self.search_history.entry(key.clone()).or_default() += 1;
        if self.search_history.len() <= Self::SEARCH_HISTORY_MAX {
            return;
        }
        // Full: older counts halve, so a path opened often lately can pass them.
        for (k, n) in self.search_history.iter_mut() {
            if *k != key {
                *n /= 2;
            }
        }
        self.search_history.retain(|k, n| *n > 0 || *k == key);
        while self.search_history.len() > Self::SEARCH_HISTORY_MAX {
            let Some(least) = self
                .search_history
                .iter()
                .filter(|(k, _)| **k != key)
                .min_by_key(|(_, n)| **n)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            self.search_history.remove(&least);
        }
    }

    /// How often `path` was opened from the search box.
    pub fn search_count(&self, path: &str) -> u32 {
        self.search_history
            .get(&path.to_lowercase())
            .copied()
            .unwrap_or(0)
    }
}

impl Config {
    /// See [`layout_for`].
    pub fn layout_for(&self, monitors: &[WorkArea]) -> Option<LayoutMatch> {
        layout_for(&self.layouts, monitors)
    }

    /// See [`last_shown`].
    pub fn last_shown(&self) -> Option<usize> {
        last_shown(&self.layouts)
    }

    /// The note texts and scripts of the tool fences in `snapshot`'s layouts, as the
    /// configuration has them now. A deleted snapshot's undo keeps them: `prune_notes` drops
    /// them with the next save when nothing else has those fences.
    pub fn tool_data_of(&self, snapshot: &Snapshot) -> ToolData {
        let ids: HashSet<FenceId> = snapshot
            .layouts
            .iter()
            .flat_map(|l| l.fences.iter())
            .filter(|f| f.tool.is_some())
            .map(|f| f.id)
            .collect();
        let pick = |id: &FenceId| ids.contains(id);
        ToolData {
            notes: (self.notes.iter())
                .filter(|(id, _)| pick(id))
                .map(|(id, text)| (*id, text.clone()))
                .collect(),
            scripts: (self.scripts.iter())
                .filter(|(id, _)| pick(id))
                .map(|(id, spec)| (*id, spec.clone()))
                .collect(),
        }
    }

    /// Puts back what [`Self::tool_data_of`] kept; texts and scripts the configuration still
    /// has (they may have been edited since) stay as they are.
    pub fn put_back_tool_data(&mut self, data: ToolData) {
        for (id, text) in data.notes {
            self.notes.entry(id).or_insert(text);
        }
        for (id, spec) in data.scripts {
            self.scripts.entry(id).or_insert(spec);
        }
    }

    /// Drops the text of notes and the scripts of script fences no layout and no snapshot has
    /// a fence for any more (a snapshot that still has the fence brings it back with them).
    /// Returns how many went.
    pub fn prune_notes(&mut self) -> usize {
        if self.notes.is_empty() && self.scripts.is_empty() {
            return 0;
        }
        let kept = |tool: FenceTool| -> HashSet<FenceId> {
            self.layouts
                .iter()
                .chain(self.snapshots.iter().flat_map(|s| s.layouts.iter()))
                .flat_map(|l| l.fences.iter())
                .filter(|f| f.tool == Some(tool))
                .map(|f| f.id)
                .collect()
        };
        // A notes plugin fence (a script fence) keeps its text in `notes` too.
        let scripts = kept(FenceTool::Script);
        let notes: HashSet<FenceId> = kept(FenceTool::Note).union(&scripts).copied().collect();
        let before = self.notes.len() + self.scripts.len();
        self.notes.retain(|id, _| notes.contains(id));
        self.scripts.retain(|id, _| scripts.contains(id));
        before - self.notes.len() - self.scripts.len()
    }

    /// The layouts and snapshots that tool fences move out of: all but [`BEFORE_PLUGINS`].
    fn movable_layouts(&mut self) -> impl Iterator<Item = &mut Layout> {
        let snapshots = self.snapshots.iter_mut().filter(|s| s.id != BEFORE_PLUGINS);
        (self.layouts.iter_mut()).chain(snapshots.flat_map(|s| s.layouts.iter_mut()))
    }

    /// 升级为插件: the fences of every layout and snapshot (but [`BEFORE_PLUGINS`]) that a
    /// plugin does now: note and clock fences, and script fences whose script `example` knows
    /// as a built-in example nobody edited (it names the plugin). Each fence once, sorted.
    pub fn plugin_moves(&self, example: impl Fn(&str) -> Option<&'static str>) -> Vec<PluginMove> {
        let snapshots = self.snapshots.iter().filter(|s| s.id != BEFORE_PLUGINS);
        let mut fences: Vec<(FenceId, FenceTool)> = (self.layouts.iter())
            .chain(snapshots.flat_map(|s| s.layouts.iter()))
            .flat_map(|l| l.fences.iter())
            .filter_map(|f| Some((f.id, f.tool?)))
            .collect();
        // A fence is in several layouts and snapshots: its script is read once.
        fences.sort_by_key(|f| f.0);
        fences.dedup();
        let mut moves: Vec<PluginMove> = (fences.into_iter())
            .filter_map(|(fence, tool)| {
                let plugin = match tool {
                    FenceTool::Note => "notes",
                    FenceTool::Clock => "clock",
                    FenceTool::Script => example(&self.scripts.get(&fence)?.path)?,
                };
                Some(PluginMove { fence, plugin })
            })
            .collect();
        moves.dedup_by_key(|m| m.fence);
        moves
    }

    /// Makes `m.fence` a fence of plugin `m.plugin` in every layout and snapshot but
    /// [`BEFORE_PLUGINS`]: a note keeps its text in `notes`, a clock takes 显示秒 along as its
    /// `seconds` setting, an example keeps its interval and `held` with default settings.
    /// [`BEFORE_PLUGINS`] keeps the example's script, which restoring it brings back; it keeps
    /// no note texts, which stay in `notes` for both kinds of fence.
    pub fn move_to_plugin(&mut self, m: &PluginMove) {
        let (mut clock, mut script) = (false, false);
        for f in self.movable_layouts().flat_map(|l| l.fences.iter_mut()) {
            if f.id == m.fence {
                clock |= f.tool == Some(FenceTool::Clock);
                script |= f.tool == Some(FenceTool::Script);
                f.tool = Some(FenceTool::Script);
            }
        }
        let path = format!("plugin:{}", m.plugin);
        // Moved before (a snapshot brought it back as it was): its plugin settings stay.
        if self.scripts.get(&m.fence).is_some_and(|s| s.path == path) {
            return;
        }
        let old = self
            .scripts
            .get(&m.fence)
            .filter(|s| !s.path.starts_with("plugin:"));
        if let Some((old, before)) = old
            .cloned()
            .zip(self.snapshots.iter_mut().find(|s| s.id == BEFORE_PLUGINS))
        {
            before.scripts.entry(m.fence).or_insert(old);
        }
        let fresh = ScriptSpec::new("");
        let spec = self.scripts.entry(m.fence).or_insert(fresh.clone());
        if !script {
            *spec = fresh;
        }
        spec.path = path;
        spec.settings.clear();
        if clock {
            let seconds = self.settings.tools.clock_seconds;
            spec.settings.insert("seconds".into(), seconds.into());
        }
    }

    /// A file from someone else about to be imported: the scripts only a snapshot can show (of
    /// fences in none of its layouts) and those its snapshots keep go, or restoring a snapshot
    /// later would start them with no word of warning. Plugin fences keep theirs: a plugin is
    /// from the store, not code of the file (the ones snapshots keep are held like the file's
    /// others). The folders a plugin fence may read were picked on another computer: they go
    /// (`__folders`). Returns how many scripts went.
    pub fn drop_imported_scripts(&mut self) -> usize {
        self.plugins.delete_on_uninstall.clear();
        self.plugins.retained.clear();
        let plugin = |s: &ScriptSpec| s.path.starts_with("plugin:");
        let shown: HashSet<FenceId> = (self.layouts.iter())
            .flat_map(|l| &l.fences)
            .map(|f| f.id)
            .collect();
        let listed = self.scripts.len();
        self.scripts.retain(|id, s| shown.contains(id) || plugin(s));
        let mut dropped = listed - self.scripts.len();
        for snapshot in &mut self.snapshots {
            let kept = snapshot.scripts.len();
            snapshot.scripts.retain(|_, s| plugin(s));
            dropped += kept - snapshot.scripts.len();
            for s in snapshot.scripts.values_mut() {
                s.held = true;
            }
        }
        let specs = (self.scripts.values_mut()).chain(
            self.snapshots
                .iter_mut()
                .flat_map(|s| s.scripts.values_mut()),
        );
        // What the user gave a plugin fence there (folders, launcher items, shortcuts, under keys
        // that start with `__`) is of that computer.
        for spec in specs {
            spec.settings.retain(|k, _| !k.starts_with("__"));
        }
        dropped
    }

    /// The plain values of plugin fences (and the snapshots' copies) under keys that
    /// `secret(plugin id, key)` says the plugin's manifest calls `secret` go: an older version
    /// may have kept such a setting as `text`. Returns how many went. (Any setting `secret`
    /// picks goes: the app drops the picked folders of a plugin this way too.)
    pub fn drop_plain_secrets(&mut self, secret: impl Fn(&str, &str) -> bool) -> usize {
        let snapshots = self
            .snapshots
            .iter_mut()
            .flat_map(|s| s.scripts.values_mut());
        let mut dropped = 0;
        for spec in self.scripts.values_mut().chain(snapshots) {
            let Some(id) = spec.path.strip_prefix("plugin:") else {
                continue;
            };
            let before = spec.settings.len();
            spec.settings.retain(|k, _| !secret(id, k));
            dropped += before - spec.settings.len();
        }
        dropped
    }

    /// Marks every script of this configuration as held (see [`ScriptSpec::held`]): it is a
    /// file from someone else about to be imported. Returns how many have a path to run.
    pub fn hold_scripts(&mut self) -> usize {
        let mut held = 0;
        for spec in self.scripts.values_mut().filter(|s| !s.path.is_empty()) {
            spec.held = true;
            held += 1;
        }
        held
    }

    /// The paths of the held scripts whose fence is in a layout: what would start once the
    /// user allows them. Sorted, so a notice lists them in one order.
    pub fn held_scripts(&self) -> Vec<&str> {
        let mut paths: Vec<&str> = self
            .layouts
            .iter()
            .flat_map(|l| l.fences.iter())
            .filter(|f| f.tool == Some(FenceTool::Script))
            .filter_map(|f| self.scripts.get(&f.id))
            .filter(|s| s.held && !s.path.is_empty())
            .map(|s| s.path.as_str())
            .collect();
        paths.sort_unstable();
        paths.dedup();
        paths
    }

    /// The user turned 小工具 on knowingly: the held scripts whose fence is in a layout may
    /// run from now on. Those only a snapshot still has stay held. Returns how many were let go.
    pub fn allow_held_scripts(&mut self) -> usize {
        let shown: HashSet<FenceId> = self
            .layouts
            .iter()
            .flat_map(|l| l.fences.iter())
            .map(|f| f.id)
            .collect();
        let mut allowed = 0;
        for (_, spec) in self
            .scripts
            .iter_mut()
            .filter(|(id, s)| s.held && shown.contains(id))
        {
            spec.held = false;
            allowed += 1;
        }
        allowed
    }

    /// Makes `index` the layout shown last; false when it already was.
    pub fn mark_shown(&mut self, index: usize) -> bool {
        let top = self.layouts.iter().map(|l| l.shown).max().unwrap_or(0);
        let tied = self
            .layouts
            .iter()
            .enumerate()
            .any(|(i, l)| i != index && l.shown == top);
        if top > 0 && self.layouts[index].shown == top && !tied {
            return false;
        }
        self.layouts[index].shown = top + 1;
        true
    }

    /// Gives layout `to` the fences of layout `from` as they are. A fence on a monitor that is
    /// connected `now` at the resolution and scale `from` has it at keeps the spot and roll
    /// state it has: that screen is as it was, so what was arranged on it stays (feedback #319:
    /// a notebook's fences went back to an older arrangement, and rolled or opened again, each
    /// time the external monitor came or went). It takes the spot `to` saved only when that one
    /// is on another monitor: the monitor it came from is back. Every other fence takes the
    /// geometry and roll state `to` saved for it; one `to` has no spot for keeps the one it had
    /// in `from`.
    pub fn carry_fences(&mut self, from: usize, to: usize, now: &[WorkArea]) -> Carried {
        type Cells = BTreeMap<ItemId, [u16; 2]>;
        type Spot = ((NormGeometry, Option<f32>), bool, f32, bool, Cells);
        let spots: HashMap<FenceId, Spot> = self.layouts[to]
            .fences
            .iter()
            .map(|f| {
                let cells = f.desktop_cells.clone();
                let anchored = f.bottom_anchored;
                (
                    f.id,
                    (
                        (f.geometry.clone(), f.dock.map(|_| f.dock_y)),
                        f.rolled_up,
                        f.expanded_h,
                        anchored,
                        cells,
                    ),
                )
            })
            .collect();
        let unchanged: Vec<String> = (self.layouts[from].fingerprint.iter())
            .filter(|m| {
                let here = |w: &&WorkArea| w.device_path == m.device_path;
                m.knows_mode() && now.iter().find(here).is_some_and(|w| m.same_mode(w))
            })
            .map(|m| m.device_path.clone())
            .collect();
        let mut fences = self.layouts[from].fences.clone();
        let mut carried = Carried::default();
        for f in &mut fences {
            let stays = unchanged.contains(&f.geometry.monitor);
            match spots.get(&f.id) {
                Some(((geometry, _), rolled_up, expanded_h, _, _))
                    if stays && geometry.monitor == f.geometry.monitor =>
                {
                    carried.rearranged |= (geometry, rolled_up, expanded_h)
                        != (&f.geometry, &f.rolled_up, &f.expanded_h);
                    carried.stayed.push(f.id);
                }
                Some(((geometry, dock_y), rolled_up, expanded_h, anchored, cells)) => {
                    f.geometry = geometry.clone();
                    // Where its strip was on these monitors, if it was docked there.
                    f.dock_y = dock_y.unwrap_or(f.dock_y);
                    // Docked, or no longer docked, since: a docked fence would stand open here
                    // because it was open as an ordinary one.
                    if f.dock.is_some() == dock_y.is_some() {
                        f.rolled_up = *rolled_up;
                    }
                    f.expanded_h = *expanded_h;
                    // The edge the rect hangs from belongs to the rect: a rolled 向上展开
                    // fence stands at the bottom of the one it saved here, or at its top.
                    f.bottom_anchored = *anchored;
                    // 自由摆放: the icon cells these monitors saved; a setup that saved none
                    // starts from the other one's (fitted into this work area when shown).
                    if !cells.is_empty() {
                        f.desktop_cells = cells.clone();
                    }
                }
                None if stays => {
                    carried.rearranged = true;
                    carried.stayed.push(f.id);
                }
                None => carried.unplaced.push(f.id),
            }
        }
        self.layouts[to].fences = fences;
        carried
    }

    /// A new layout `to` for the connected monitors `now`, about to take the fences of `from`
    /// ([`Self::carry_fences`]): a fence `from` has on a monitor that runs at another resolution
    /// or scale there than now takes its spot from the layout shown last that has that monitor
    /// at the current resolution and scale, when that layout has the fence on it. So going back
    /// to a scale shown before restores the layout made there, also with another set of monitors
    /// (a layout squeezed onto a 150 % screen is not carried back to 100 %). Returns, per fence
    /// given a spot, the layout it came from.
    pub fn seed_layout(
        &mut self,
        from: usize,
        to: usize,
        now: &[WorkArea],
    ) -> Vec<(FenceId, usize)> {
        let mut seeded = Vec::new();
        for f in &self.layouts[from].fences {
            let monitor = &f.geometry.monitor;
            let Some(area) = now.iter().find(|w| w.device_path == *monitor) else {
                continue;
            };
            let at = |l: &Layout| {
                l.fingerprint
                    .iter()
                    .find(|m| m.device_path == *monitor)
                    .is_some_and(|m| m.knows_mode() && m.same_mode(area))
            };
            if at(&self.layouts[from]) {
                continue;
            }
            let spot = self
                .layouts
                .iter()
                .enumerate()
                .filter(|(i, l)| *i != from && *i != to && at(l))
                .filter_map(|(i, l)| {
                    let g = l
                        .fences
                        .iter()
                        .find(|g| g.id == f.id && g.geometry.monitor == *monitor)?;
                    Some((l.shown, i, g))
                })
                .max_by_key(|(shown, _, _)| *shown);
            if let Some((_, i, g)) = spot {
                seeded.push((g.clone(), i));
            }
        }
        let ids = seeded.iter().map(|(g, i)| (g.id, *i)).collect();
        self.layouts[to]
            .fences
            .extend(seeded.into_iter().map(|(g, _)| g));
        ids
    }

    /// Files from 0.1.3 and earlier kept separate fences per monitor set. Brings the other
    /// layouts' fences into `into` so that none is lost: a fence only another set has is added
    /// (so one deleted on just one set comes back), and an item `into` holds only because it
    /// was routed there goes where another set had it placed by hand.
    pub fn merge_layout_fences(&mut self, into: usize) {
        let others: Vec<Layout> = (0..self.layouts.len())
            .filter(|&i| i != into)
            .map(|i| self.layouts[i].clone())
            .collect();
        let target = &mut self.layouts[into].fences;
        let has_inbox = target.iter().any(|f| f.kind == FenceKind::Inbox);
        for f in others.iter().flat_map(|l| &l.fences) {
            if target.iter().any(|t| t.id == f.id) || (f.kind == FenceKind::Inbox && has_inbox) {
                continue;
            }
            let mut f = f.clone();
            f.items.clear();
            target.push(f);
        }
        for f in others.iter().flat_map(|l| &l.fences) {
            if !target.iter().any(|t| t.id == f.id) {
                continue;
            }
            for r in f.items.iter().filter(|r| r.assigned_by == AssignedBy::User) {
                let held = target
                    .iter()
                    .flat_map(|t| &t.items)
                    .find(|t| t.item_id == r.item_id);
                if held.is_some_and(|h| h.assigned_by == AssignedBy::User) {
                    continue;
                }
                for t in target.iter_mut() {
                    t.items.retain(|x| x.item_id != r.item_id);
                }
                if let Some(t) = target.iter_mut().find(|t| t.id == f.id) {
                    t.items.push(r.clone());
                }
            }
        }
    }

    /// Drops what a broken or hand-merged file lists twice in a layout, keeping the first: a
    /// fence id seen before, and a membership of an item that an earlier fence (or an earlier
    /// entry of the same one) holds already. True when something was dropped.
    pub fn drop_duplicates(&mut self) -> bool {
        let mut changed = false;
        for layout in &mut self.layouts {
            let mut fences = HashSet::new();
            let before = layout.fences.len();
            layout.fences.retain(|f| fences.insert(f.id));
            changed |= layout.fences.len() != before;
            let mut items = HashSet::new();
            for f in &mut layout.fences {
                let before = f.items.len();
                f.items.retain(|r| items.insert(r.item_id));
                changed |= f.items.len() != before;
            }
        }
        changed
    }

    /// Gives items other ids (`map`: from, to) wherever this configuration names them: the
    /// item table and the fences of every layout and every snapshot. An imported file's items
    /// take the ids this PC has for the same files that way, so the snapshots kept from
    /// before the import still name the icons.
    pub fn rename_items(&mut self, map: &HashMap<ItemId, ItemId>) {
        if map.is_empty() {
            return;
        }
        let to = |id: ItemId| map.get(&id).copied().unwrap_or(id);
        self.items = std::mem::take(&mut self.items)
            .into_iter()
            .map(|(id, mut item)| {
                item.id = to(id);
                (item.id, item)
            })
            .collect();
        let layouts = self
            .layouts
            .iter_mut()
            .chain(self.snapshots.iter_mut().flat_map(|s| s.layouts.iter_mut()));
        for fence in layouts.flat_map(|l| l.fences.iter_mut()) {
            for r in &mut fence.items {
                r.item_id = to(r.item_id);
            }
            fence.desktop_cells = std::mem::take(&mut fence.desktop_cells)
                .into_iter()
                .map(|(id, cell)| (to(id), cell))
                .collect();
        }
    }

    pub fn fence_mut(&mut self, layout: usize, id: FenceId) -> Option<&mut Fence> {
        self.layouts
            .get_mut(layout)?
            .fences
            .iter_mut()
            .find(|f| f.id == id)
    }

    /// Which fence (if any) in `layout` holds `item`?
    pub fn fence_of_item(&self, layout: usize, item: ItemId) -> Option<FenceId> {
        self.layouts
            .get(layout)?
            .fences
            .iter()
            .find(|f| f.contains_item(item))
            .map(|f| f.id)
    }

    /// Moves `item` into `to` (removing it from any other fence in the layout).
    pub fn assign(
        &mut self,
        layout: usize,
        item: ItemId,
        to: FenceId,
        by: AssignedBy,
    ) -> Option<Assignment> {
        let from = self.fence_of_item(layout, item);
        if from == Some(to) {
            return None;
        }
        let l = self.layouts.get_mut(layout)?;
        let tpos = l.fences.iter().position(|f| f.id == to)?;
        for f in &mut l.fences {
            f.items.retain(|r| r.item_id != item);
        }
        let target = &mut l.fences[tpos];
        let rule_id = match &by {
            AssignedBy::Rule(r) => Some(*r),
            _ => None,
        };
        target.items.push(ItemRef {
            item_id: item,
            manual_index: None,
            assigned_by: by,
        });
        let a = Assignment {
            ts: now_unix(),
            item_id: item,
            from,
            to,
            rule_id,
        };
        if rule_id.is_some() {
            self.undo_log.push(a.clone());
            if self.undo_log.len() > 50 {
                let excess = self.undo_log.len() - 50;
                self.undo_log.drain(..excess);
            }
        }
        Some(a)
    }
}

fn default_true() -> bool {
    true
}

pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder fence keeps view and sort order per folder (feedback #131): a folder whose
    /// view was changed gets it back, a folder never changed takes the fence's own, and the
    /// fence's own returns at its own folder.
    #[test]
    fn folder_views_follow_the_folder_shown() {
        let mut f = Fence::new("Docs", FenceKind::FolderPortal, geo());
        f.view.sort = SortMode::Name;
        let look = |f: &Fence| (f.view.layout, f.view.sort, f.view.reverse);
        // Into a subfolder never seen: the fence's own view.
        assert!(!f.show_folder_view(None, Some(r"c:\docs\a")));
        assert_eq!(look(&f), (ViewLayout::Icons, SortMode::Name, false));
        // Changed there, then up: the fence's own again.
        f.view.layout = ViewLayout::Details;
        f.view.sort = SortMode::Date;
        f.view.reverse = true;
        assert!(f.show_folder_view(Some(r"c:\docs\a"), None));
        assert_eq!(look(&f), (ViewLayout::Icons, SortMode::Name, false));
        assert_eq!(f.folder_views.len(), 1);
        // The fence's own view changed at its own folder; another subfolder takes it.
        f.view.layout = ViewLayout::List;
        assert!(!f.show_folder_view(None, Some(r"c:\docs\b")));
        assert_eq!(look(&f), (ViewLayout::List, SortMode::Name, false));
        // From there straight into the folder that was changed: what it had.
        assert!(f.show_folder_view(Some(r"c:\docs\b"), Some(r"c:\docs\a")));
        assert_eq!(look(&f), (ViewLayout::Details, SortMode::Date, true));
        // Only folders that differ from the fence's own are kept (and its own while away).
        let paths: Vec<&str> = f.folder_views.iter().map(|v| v.path.as_str()).collect();
        assert_eq!(paths, vec!["", r"c:\docs\a"]);
        // Set back to the fence's own there: forgotten.
        f.view.layout = ViewLayout::List;
        f.view.sort = SortMode::Name;
        f.view.reverse = false;
        assert!(!f.show_folder_view(Some(r"c:\docs\a"), None));
        assert!(f.folder_views.is_empty());
        // The saved file of a fence that was inside a folder: its own view returns at the start.
        f.show_folder_view(None, Some(r"c:\docs\a"));
        f.view.layout = ViewLayout::Details;
        let saved: Fence = serde_json::from_str(&serde_json::to_string(&f).unwrap()).unwrap();
        let mut loaded = saved;
        assert!(loaded.show_own_view());
        assert_eq!(loaded.view.layout, ViewLayout::List);
        assert!(loaded.folder_views.is_empty());
        assert!(!loaded.show_own_view());
        // A configuration from before has no table and reads as before.
        let mut old = serde_json::to_value(Fence::new("x", FenceKind::Virtual, geo())).unwrap();
        assert!(old.get("folderViews").is_none());
        old.as_object_mut().unwrap().remove("folderViews");
        assert!(
            serde_json::from_value::<Fence>(old)
                .unwrap()
                .folder_views
                .is_empty()
        );
    }

    /// At most `MAX_FOLDER_VIEWS` folders are remembered: the one shown longest ago goes.
    #[test]
    fn folder_views_are_bounded() {
        let mut f = Fence::new("Docs", FenceKind::FolderPortal, geo());
        let mut from: Option<String> = None;
        for i in 0..Fence::MAX_FOLDER_VIEWS + 5 {
            let to = format!(r"c:\docs\{i}");
            f.show_folder_view(from.as_deref(), Some(&to));
            f.view.layout = ViewLayout::Details;
            from = Some(to);
        }
        f.show_folder_view(from.as_deref(), None);
        assert_eq!(f.folder_views.len(), Fence::MAX_FOLDER_VIEWS);
        assert_eq!(f.folder_views[0].path, r"c:\docs\5");
        assert_eq!(f.view.layout, ViewLayout::Icons);
        // Shown again: it moves to the end and is the last to go.
        f.show_folder_view(None, Some(r"c:\docs\5"));
        assert_eq!(f.view.layout, ViewLayout::Details);
        f.show_folder_view(Some(r"c:\docs\5"), None);
        assert_eq!(f.folder_views.last().unwrap().path, r"c:\docs\5");
    }

    #[test]
    fn search_history_counts_and_ages() {
        let mut c = Config::default();
        c.note_search_open("C:\\Docs\\A.txt");
        c.note_search_open("c:\\docs\\a.txt");
        assert_eq!(c.search_count("C:\\DOCS\\A.TXT"), 2);
        // A full history of paths opened twice still takes a new one in.
        let mut full = Config::default();
        for i in 0..Config::SEARCH_HISTORY_MAX {
            full.search_history.insert(format!("p{i}"), 2);
        }
        full.note_search_open("new");
        assert_eq!(full.search_count("new"), 1);
        assert!(full.search_history.len() <= Config::SEARCH_HISTORY_MAX);
        assert!(
            full.search_history
                .iter()
                .all(|(k, n)| k == "new" || *n == 1),
            "older counts halve"
        );
    }

    fn note_geo() -> NormGeometry {
        NormGeometry {
            monitor: "M".into(),
            x: 0.0,
            y: 0.0,
            w: 300.0,
            h: 200.0,
            work_w: 1920.0,
            work_h: 1040.0,
            anchor: Anchor::LeftTop,
        }
    }

    /// Review finding C: the desktop list is kept only while the feature is in use: a fence of a
    /// layout or a snapshot bound to desktops, or the switch on. A fresh configuration writes no
    /// `virtualDesktops` anywhere.
    #[test]
    fn virtual_desktops_are_in_use_only_with_a_binding_or_the_switch() {
        let mut c = Config::default();
        c.layouts.push(Layout {
            fingerprint: Vec::new(),
            fences: vec![Fence::new("a", FenceKind::Virtual, note_geo())],
            shown: 0,
        });
        assert!(!c.uses_virtual_desktops());
        let v = serde_json::to_value(&c).unwrap();
        assert!(!v.to_string().contains("virtualDesktops"), "{v}");
        c.settings.per_desktop_fences = true;
        assert!(c.uses_virtual_desktops());
        c.settings.per_desktop_fences = false;
        let mut snap = c.layouts.clone();
        snap[0].fences[0].virtual_desktops = vec!["{A}".into()];
        c.snapshots.push(Snapshot {
            id: Uuid::new_v4(),
            name: "s".into(),
            ts: 0,
            layouts: snap.clone(),
            notes: HashMap::new(),
            scripts: HashMap::new(),
        });
        assert!(c.uses_virtual_desktops(), "a bound fence in a snapshot");
        c.snapshots.clear();
        c.layouts = snap;
        assert!(c.uses_virtual_desktops(), "a bound fence in a layout");
    }

    /// A fence on every virtual desktop writes no `virtualDesktops` field (configs stay as they
    /// were, older versions read them); one bound to a desktop reads back bound, and shows only
    /// there (ids compare without regard to case). No current desktop shows every fence.
    #[test]
    fn virtual_desktops_round_trip() {
        let plain = Fence::new("a", FenceKind::Virtual, note_geo());
        let v = serde_json::to_value(&plain).unwrap();
        assert!(v.get("virtualDesktops").is_none());
        let back: Fence = serde_json::from_value(v).unwrap();
        assert!(back.virtual_desktops.is_empty());
        assert!(back.shows_on_desktop(Some("{A}"), &[]));
        let mut bound = plain.clone();
        bound.virtual_desktops = vec!["{0A1B}".into()];
        let v = serde_json::to_value(&bound).unwrap();
        assert_eq!(v["virtualDesktops"], serde_json::json!(["{0A1B}"]));
        let back: Fence = serde_json::from_value(v).unwrap();
        assert!(back.shows_on_desktop(Some("{0a1b}"), &[]));
        assert!(!back.shows_on_desktop(Some("{FFFF}"), &[]));
        assert!(back.shows_on_desktop(None, &[]));
    }

    #[test]
    fn docked_hover_raise_is_opt_in_and_persists() {
        let fence = Fence::new("Drawer", FenceKind::Virtual, note_geo());
        let mut old = serde_json::to_value(&fence).unwrap();
        old.as_object_mut().unwrap().remove("raiseOnHover");
        let mut restored: Fence = serde_json::from_value(old).unwrap();
        assert!(!restored.raise_on_hover);

        restored.raise_on_hover = true;
        let saved = serde_json::to_value(&restored).unwrap();
        assert_eq!(saved["raiseOnHover"], true);
        let restored: Fence = serde_json::from_value(saved).unwrap();
        assert!(restored.raise_on_hover);
    }

    /// A fence that is not docked writes no `dock` field, so files of users who never dock one
    /// stay as they were.
    #[test]
    fn dock_side_round_trips() {
        let mut fence = Fence::new("Drawer", FenceKind::Virtual, note_geo());
        let plain = serde_json::to_value(&fence).unwrap();
        assert!(plain.get("dock").is_none());
        fence.dock = Some(HorizontalAnchor::Right);
        let saved = serde_json::to_value(&fence).unwrap();
        assert_eq!(saved["dock"], "right");
        assert!(saved.get("dockY").is_none());
        fence.dock_y = 120.5;
        let saved = serde_json::to_value(&fence).unwrap();
        assert_eq!(saved["dockY"], 120.5);
        let restored: Fence = serde_json::from_value(saved).unwrap();
        assert_eq!(restored.dock, Some(HorizontalAnchor::Right));
    }

    /// A fence without a tool writes no `tool` field, so files and snapshots of users who never
    /// switch a tool on stay as they were; a note fence reads back as one.
    #[test]
    fn tool_fences_round_trip() {
        let plain = Fence::new("a", FenceKind::Virtual, note_geo());
        let v = serde_json::to_value(&plain).unwrap();
        assert!(v.get("tool").is_none());
        assert!(plain.holds_items());
        let mut note = plain.clone();
        note.tool = Some(FenceTool::Note);
        let v = serde_json::to_value(&note).unwrap();
        assert_eq!(v["tool"], serde_json::json!({"kind": "note"}));
        let back: Fence = serde_json::from_value(v).unwrap();
        assert_eq!(back.tool, Some(FenceTool::Note));
        assert!(!back.holds_items());
        // 文字大小: written only when chosen, so an appearance without it reads as before.
        let mut a = AppearanceOverride {
            tint_rgb: Some([1, 2, 3]),
            ..Default::default()
        };
        assert!(serde_json::to_value(&a).unwrap().get("textSize").is_none());
        a.text_size = Some(TitleSize::ExtraLarge);
        let v = serde_json::to_value(&a).unwrap();
        assert_eq!(v["textSize"], "extraLarge");
        let back: AppearanceOverride = serde_json::from_value(v).unwrap();
        assert_eq!(back.text_size, Some(TitleSize::ExtraLarge));
        // Settings written before 小工具 existed load with the tools on and dialog jump off, as
        // does a `tools` object of the 0.3.0 previews (one switch per tool, now ignored).
        let mut old = serde_json::to_value(Settings::default()).unwrap();
        old.as_object_mut().unwrap().remove("tools");
        let settings: Settings = serde_json::from_value(old).unwrap();
        assert!(settings.tools.enabled && !settings.tools.dialog_jump);
        let tools: ToolSettings = serde_json::from_value(
            serde_json::json!({"notes": false, "clock": true, "scripts": false, "clockSeconds": true}),
        )
        .unwrap();
        assert!(tools.enabled && tools.clock_seconds);
        assert!(FenceTool::Script.enabled(&tools) && FenceTool::Note.enabled(&tools));
    }

    /// 动态壁纸实时渲染 is off in a new configuration and in one from before it, at 30 frames a
    /// second once it is switched on; a rate outside what the settings page offers is kept
    /// inside 15 to 60.
    #[test]
    fn real_time_live_wallpaper_is_off_until_it_is_switched_on() {
        assert_eq!(
            Settings::default().live_wallpaper,
            LiveWallpaperSettings {
                realtime: false,
                fps: 30
            }
        );
        let mut old = serde_json::to_value(Settings::default()).unwrap();
        old.as_object_mut().unwrap().remove("liveWallpaper");
        let settings: Settings = serde_json::from_value(old).unwrap();
        assert!(!settings.live_wallpaper.realtime);
        assert_eq!(settings.live_wallpaper.fps(), 30);
        let on: LiveWallpaperSettings =
            serde_json::from_value(serde_json::json!({"realtime": true})).unwrap();
        assert!(on.realtime && on.fps == 30);
        let fast: LiveWallpaperSettings =
            serde_json::from_value(serde_json::json!({"fps": 240})).unwrap();
        assert_eq!((fast.realtime, fast.fps()), (false, 60));
    }

    /// 鼠标移入时保持透明 (GitHub #222) is off in a configuration from before it, and an
    /// appearance that holds only it is kept.
    #[test]
    fn transparent_on_hover_is_off_in_older_files_and_kept_when_on() {
        let mut a = serde_json::to_value(AppearanceOverride::default()).unwrap();
        assert_eq!(a["transparentOnHover"], false);
        a.as_object_mut().unwrap().remove("transparentOnHover");
        let old: AppearanceOverride = serde_json::from_value(a.clone()).unwrap();
        assert!(!old.transparent_on_hover);
        a["transparentOnHover"] = true.into();
        let on: AppearanceOverride = serde_json::from_value(a).unwrap();
        assert!(on.transparent_on_hover);
        assert_ne!(on, AppearanceOverride::default());
    }

    #[test]
    fn a_deleted_snapshot_keeps_its_note_texts_and_scripts_for_the_undo() {
        let mut c = Config::default();
        let mut note = Fence::new("n", FenceKind::Virtual, note_geo());
        note.tool = Some(FenceTool::Note);
        let mut script = Fence::new("s", FenceKind::Virtual, note_geo());
        script.tool = Some(FenceTool::Script);
        let (note_id, script_id) = (note.id, script.id);
        c.notes.insert(note_id, "[ ] milk".into());
        c.scripts.insert(script_id, ScriptSpec::new("C:/s/a.ps1"));
        // Both fences were deleted: only the snapshot taken before still has them.
        c.layouts.push(Layout {
            fingerprint: Vec::new(),
            fences: Vec::new(),
            shown: 1,
        });
        c.snapshots.push(Snapshot {
            id: Uuid::new_v4(),
            name: "删除栅栏前".into(),
            ts: 0,
            layouts: vec![Layout {
                fingerprint: Vec::new(),
                fences: vec![note, script],
                shown: 1,
            }],
            notes: Default::default(),
            scripts: Default::default(),
        });
        assert_eq!(c.prune_notes(), 0);
        // The snapshot is deleted on the page; the save that follows drops the text and the
        // script, as it should for a snapshot that stays deleted.
        let gone = c.snapshots.remove(0);
        let kept = c.tool_data_of(&gone);
        assert_eq!(c.prune_notes(), 2);
        assert!(c.notes.is_empty() && c.scripts.is_empty());
        // 撤销: the snapshot comes back with what its fences showed.
        c.snapshots.push(gone);
        c.put_back_tool_data(kept);
        assert_eq!(c.prune_notes(), 0);
        assert_eq!(c.notes.get(&note_id).map(String::as_str), Some("[ ] milk"));
        assert_eq!(c.scripts[&script_id].path, "C:/s/a.ps1");
        // A text written since the delete is not overwritten by the undo.
        let mut other = ToolData::default();
        other.notes.insert(note_id, "old".into());
        c.put_back_tool_data(other);
        assert_eq!(c.notes[&note_id], "[ ] milk");
    }

    #[test]
    fn note_text_goes_with_the_last_fence_and_snapshot() {
        let mut c = Config::default();
        let mut note = Fence::new("n", FenceKind::Virtual, note_geo());
        note.tool = Some(FenceTool::Note);
        let id = note.id;
        c.layouts.push(Layout {
            fingerprint: Vec::new(),
            fences: vec![note.clone()],
            shown: 1,
        });
        c.notes.insert(id, "[ ] a".into());
        c.notes.insert(Uuid::new_v4(), "orphan".into());
        assert_eq!(c.prune_notes(), 1);
        // Deleted from the layout but kept by a snapshot: the text stays for a restore.
        c.snapshots.push(Snapshot {
            id: Uuid::new_v4(),
            name: "s".into(),
            ts: 0,
            layouts: c.layouts.clone(),
            notes: Default::default(),
            scripts: Default::default(),
        });
        c.layouts[0].fences.clear();
        assert_eq!(c.prune_notes(), 0);
        c.snapshots.clear();
        assert_eq!(c.prune_notes(), 1);
        assert!(c.notes.is_empty());
    }

    /// A configuration as 0.3.x (`old`) or 0.4.0 wrote it: a note, a clock, an unchanged
    /// weather example, an edited GitHub example, a script of the user's own and a plain fence
    /// in two monitor layouts; a clock only a snapshot has; an undo snapshot with texts.
    fn config_with_tools(old: bool) -> (Config, [FenceId; 6]) {
        let fence = |title: &str, tool| {
            let mut f = Fence::new(title, FenceKind::Virtual, note_geo());
            f.tool = tool;
            f
        };
        let (note, clock, weather) = (
            fence("便签", Some(FenceTool::Note)),
            fence("时钟", Some(FenceTool::Clock)),
            fence("天气", Some(FenceTool::Script)),
        );
        let (github, own, plain) = (
            fence("GitHub", Some(FenceTool::Script)),
            fence("mine", Some(FenceTool::Script)),
            fence("plain", None),
        );
        let old_clock = fence("old clock", Some(FenceTool::Clock));
        let ids = [
            note.id,
            clock.id,
            weather.id,
            github.id,
            own.id,
            old_clock.id,
        ];
        let layout = Layout {
            fingerprint: Vec::new(),
            fences: vec![note, clock, weather, github, own, plain],
            shown: 1,
        };
        let mut c = Config::default();
        c.settings.tools.clock_seconds = true;
        c.layouts = vec![layout.clone(), layout.clone()];
        c.notes.insert(ids[0], "[ ] milk\n[x] rent".into());
        c.scripts.insert(ids[2], ScriptSpec::new("C:/s/天气.ps1"));
        c.scripts
            .insert(ids[3], ScriptSpec::new("C:/s/GitHub 动态.ps1"));
        c.scripts.insert(ids[4], ScriptSpec::new("C:/s/mine.ps1"));
        let mut gone = layout.clone();
        gone.fences = vec![old_clock];
        let snapshot = |name: &str, layouts| Snapshot {
            id: Uuid::new_v4(),
            name: name.into(),
            ts: 0,
            layouts,
            notes: Default::default(),
            scripts: Default::default(),
        };
        c.snapshots = vec![
            snapshot("快照 1", vec![gone]),
            snapshot("导入前", vec![layout]),
        ];
        c.snapshots[1].notes = c.notes.clone();
        c.snapshots[1].scripts = c.scripts.clone();
        // Read back as that version wrote it: the fields it did not know are missing.
        let mut v = serde_json::to_value(&c).unwrap();
        if old {
            v.as_object_mut().unwrap().remove("savedBy");
            for s in v["snapshots"].as_array_mut().unwrap() {
                s.as_object_mut().unwrap().remove("scripts");
            }
        } else {
            v["savedBy"] = "0.4.0".into();
        }
        (serde_json::from_value(v).unwrap(), ids)
    }

    #[test]
    fn tool_fences_of_0_3_and_0_4_become_plugin_fences_once() {
        let example = |path: &str| (path == "C:/s/天气.ps1").then_some("weather");
        for old in [true, false] {
            let (mut c, [note, clock, weather, github, own, old_clock]) = config_with_tools(old);
            let mut want = vec![
                (note, "notes"),
                (clock, "clock"),
                (weather, "weather"),
                (old_clock, "clock"),
            ];
            want.sort();
            let moves = c.plugin_moves(example);
            let found: Vec<_> = moves.iter().map(|m| (m.fence, m.plugin)).collect();
            assert_eq!(
                found, want,
                "each fence once, from every layout and snapshot"
            );
            // The snapshot taken before the first move keeps the fences as they were.
            let mut before = c.snapshots[0].clone();
            before.id = BEFORE_PLUGINS;
            c.snapshots.push(before.clone());
            for m in &moves {
                c.move_to_plugin(m);
            }
            let all = (c.layouts.iter()).chain(c.snapshots[..2].iter().flat_map(|s| &s.layouts));
            for id in [note, clock, weather, old_clock, github, own] {
                let mut tools = all.clone().flat_map(|l| &l.fences).filter(|f| f.id == id);
                assert!(tools.all(|f| f.tool == Some(FenceTool::Script)));
            }
            let json = |l: &Vec<Layout>| serde_json::to_string(l).unwrap();
            assert_eq!(json(&c.snapshots[2].layouts), json(&before.layouts));
            // It keeps the moved example's script for the way back, and no note texts: those
            // stay as they are when it is restored.
            let kept = &c.snapshots[2];
            assert!(kept.notes.is_empty());
            assert_eq!(kept.scripts.keys().collect::<Vec<_>>(), [&weather]);
            assert_eq!(kept.scripts[&weather].path, "C:/s/天气.ps1");
            assert_eq!(c.scripts[&note].path, "plugin:notes");
            assert_eq!(c.notes[&note], "[ ] milk\n[x] rent");
            assert_eq!(c.scripts[&clock].path, "plugin:clock");
            assert_eq!(c.scripts[&clock].settings["seconds"], true);
            assert_eq!(c.scripts[&old_clock].path, "plugin:clock");
            assert_eq!(c.scripts[&weather].path, "plugin:weather");
            assert!(c.scripts[&weather].settings.is_empty());
            assert_eq!(c.scripts[&github].path, "C:/s/GitHub 动态.ps1");
            assert_eq!(c.scripts[&own].path, "C:/s/mine.ps1");
            // The converted note keeps its text through a save.
            c.prune_notes();
            assert_eq!(c.notes[&note], "[ ] milk\n[x] rent");
            // A second run finds nothing, and moving again changes nothing.
            assert!(c.plugin_moves(example).is_empty());
            let saved = serde_json::to_value(&c).unwrap();
            for m in &moves {
                c.move_to_plugin(m);
            }
            assert!(
                serde_json::to_value(&c).unwrap() == saved,
                "a second move changed nothing"
            );
            // A snapshot from before brings the clock back as it was: it moves again and keeps
            // the settings it has as a plugin fence.
            (c.scripts.get_mut(&clock).unwrap().settings).insert("seconds".into(), false.into());
            c.layouts[1].fences[1].tool = Some(FenceTool::Clock);
            let again = c.plugin_moves(example);
            assert_eq!(again.len(), 1);
            c.move_to_plugin(&again[0]);
            assert_eq!(c.scripts[&clock].settings["seconds"], false);
            assert!(c.plugin_moves(example).is_empty());
        }
    }

    #[test]
    fn an_import_keeps_plugin_fences_without_the_folders_picked_elsewhere() {
        let (mut c, [_, _, weather, github, own, old_clock]) = config_with_tools(false);
        let picked = |path: &str, folder: &str| {
            let mut spec = ScriptSpec::new(path);
            spec.settings.insert("seconds".into(), true.into());
            spec.settings
                .insert("__folders".into(), serde_json::json!([folder]));
            spec.settings.insert(
                "__launch".into(),
                serde_json::json!([{ "id": "1", "path": "C:/x.bat", "name": "x" }]),
            );
            spec.settings
                .insert("__keys".into(), serde_json::json!({ "show": "Ctrl+Alt+L" }));
            // A device address typed there: a `lan` request would go to it here.
            spec.settings.insert(
                crate::plugins::DEVICES.into(),
                serde_json::json!({ "host": "192.168.1.20" }),
            );
            spec
        };
        // A plugin fence only a snapshot shows, one in the layouts, and a script in no layout.
        c.scripts
            .insert(old_clock, picked("plugin:clock", "C:/Users/a/Docs"));
        c.scripts.insert(weather, picked("plugin:weather", "D:/x"));
        let hidden = Uuid::new_v4();
        c.scripts.insert(hidden, ScriptSpec::new("C:/s/hidden.ps1"));
        // The undo snapshot of the file keeps three scripts and a plugin fence's entry.
        (c.snapshots[1].scripts).insert(old_clock, picked("plugin:clock", "E:/y"));
        assert_eq!(c.drop_imported_scripts(), 4);
        let mut ids: Vec<_> = c.scripts.keys().copied().collect();
        ids.sort();
        let mut want = vec![weather, github, own, old_clock];
        want.sort();
        assert_eq!(
            ids, want,
            "plugin fences keep theirs, the hidden script goes"
        );
        assert_eq!(c.snapshots[1].scripts.len(), 1);
        let kept = &c.snapshots[1].scripts[&old_clock];
        assert!(kept.held && kept.path == "plugin:clock");
        let specs = c.scripts.values().chain([kept]);
        for spec in specs {
            assert!(
                !spec.settings.keys().any(|k| k.starts_with("__")),
                "{spec:?}"
            );
        }
        assert_eq!(c.scripts[&old_clock].settings["seconds"], true);
    }

    #[test]
    fn plain_values_of_secret_settings_go_from_fences_and_snapshots() {
        let (mut c, [_, _, weather, _, _, old_clock]) = config_with_tools(false);
        let spec = |path: &str| {
            let mut spec = ScriptSpec::new(path);
            spec.settings.insert("token".into(), "plain".into());
            spec.settings.insert("city".into(), "Tokyo".into());
            let sealed = serde_json::json!({ "token": "0a0b" });
            spec.settings.insert(crate::plugins::SECRETS.into(), sealed);
            spec
        };
        c.scripts.insert(weather, spec("plugin:weather"));
        c.scripts.insert(old_clock, spec("C:/s/token.ps1"));
        (c.snapshots[1].scripts).insert(weather, spec("plugin:weather"));
        let secret = |id: &str, key: &str| id == "weather" && key == "token";
        assert_eq!(c.drop_plain_secrets(secret), 2);
        for s in [&c.scripts[&weather], &c.snapshots[1].scripts[&weather]] {
            assert!(!s.settings.contains_key("token") && s.settings.len() == 2);
        }
        assert_eq!(c.scripts[&old_clock].settings["token"], "plain");
    }

    #[test]
    fn an_imported_example_moves_with_its_hold() {
        let (mut c, [_, _, weather, ..]) = config_with_tools(false);
        c.hold_scripts();
        c.scripts.get_mut(&weather).unwrap().interval_minutes = 60;
        c.move_to_plugin(&PluginMove {
            fence: weather,
            plugin: "weather",
        });
        let spec = &c.scripts[&weather];
        assert!(spec.held && spec.interval_minutes == 60 && spec.path == "plugin:weather");
    }

    #[test]
    fn imported_scripts_stay_held_until_the_user_allows_those_on_show() {
        let script_fence = |title: &str| {
            let mut f = Fence::new(title, FenceKind::Virtual, note_geo());
            f.tool = Some(FenceTool::Script);
            f
        };
        let (shown, in_snapshot, unset) = (script_fence("a"), script_fence("b"), script_fence("c"));
        let mut c = Config::default();
        c.scripts
            .insert(shown.id, ScriptSpec::new("C:/s/shown.ps1"));
        c.scripts
            .insert(in_snapshot.id, ScriptSpec::new("C:/s/snap.cmd"));
        c.scripts.insert(unset.id, ScriptSpec::new(""));
        c.layouts.push(Layout {
            fingerprint: Vec::new(),
            fences: vec![shown.clone(), unset.clone()],
            shown: 1,
        });
        c.snapshots.push(Snapshot {
            id: Uuid::new_v4(),
            name: "s".into(),
            ts: 0,
            layouts: vec![Layout {
                fingerprint: Vec::new(),
                fences: vec![in_snapshot.clone()],
                shown: 1,
            }],
            notes: Default::default(),
            scripts: Default::default(),
        });
        assert!(c.held_scripts().is_empty());
        // The file is imported: every script with a path is held, the fence without one has
        // nothing to hold.
        assert_eq!(c.hold_scripts(), 2);
        assert!(c.scripts[&shown.id].held && c.scripts[&in_snapshot.id].held);
        assert!(!c.scripts[&unset.id].held);
        assert_eq!(c.held_scripts(), ["C:/s/shown.ps1"]);
        // The mark is written to the file (snapshots and backups keep it) and only when set.
        let json = serde_json::to_value(&c.scripts[&shown.id]).unwrap();
        assert_eq!(json["held"], true);
        assert!(
            serde_json::to_value(ScriptSpec::new("x"))
                .unwrap()
                .get("held")
                .is_none()
        );
        let back: ScriptSpec = serde_json::from_value(json).unwrap();
        assert!(back.held);
        // The user turns 小工具 on: the script on show may run, the one only a snapshot has
        // stays held for the day that snapshot is restored.
        assert_eq!(c.allow_held_scripts(), 1);
        assert!(!c.scripts[&shown.id].held && c.scripts[&in_snapshot.id].held);
        assert!(c.held_scripts().is_empty());
        // That snapshot restored: its script is on show and still held.
        c.layouts[0].fences.push(in_snapshot.clone());
        assert_eq!(c.held_scripts(), ["C:/s/snap.cmd"]);
        assert_eq!(c.allow_held_scripts(), 1);
        assert_eq!(c.allow_held_scripts(), 0);
    }

    #[test]
    fn item_keys_still_name_the_file() {
        // 'İ' lower-cases to "i\u{307}", a spelling NTFS never matches back.
        let key = ItemKey::from_path("C:/Users/İbrahim/Desktop/Plan.TXT");
        assert_eq!(key.as_path(), Some("c:\\users\\İbrahim\\desktop\\plan.txt"));
    }

    /// Feedback #25: programs got `abc.zip` for `ABC.zip`. The on-disk spelling goes out; an
    /// item saved without it falls back to the key.
    #[test]
    fn items_hand_out_the_on_disk_spelling() {
        let json = r#"{"id":"6f1c2a4e-0000-4000-8000-000000000001","key":{"path":"c:\\d\\abc.zip"},
            "origin":"userDesktop","displayName":"ABC","mtime":1,"isFolder":false,"attrs":0,
            "iconKey":{"byExt":".zip"}}"#;
        let mut item: Item = serde_json::from_str(json).unwrap();
        assert_eq!(item.path(), Some("c:\\d\\abc.zip"));
        item.path = Some(r"C:\D\ABC.zip".into());
        assert_eq!(item.path(), Some(r"C:\D\ABC.zip"));
        assert_eq!(item.key, ItemKey::from_path(r"C:\D\ABC.zip"));
        let back: Item = serde_json::from_value(serde_json::to_value(&item).unwrap()).unwrap();
        assert_eq!(back.path(), Some(r"C:\D\ABC.zip"));
    }

    #[test]
    fn idle_opacity_defaults_off_and_loads_in_range() {
        let mut json = serde_json::to_value(Settings::default()).unwrap();
        json.as_object_mut().unwrap().remove("idleOpacity");
        assert_eq!(
            serde_json::from_value::<Settings>(json.clone())
                .unwrap()
                .idle_opacity,
            1.0
        );
        for value in [0.1, 0.25, 0.45, 0.7, 1.0] {
            json["idleOpacity"] = serde_json::json!(value);
            let settings: Settings = serde_json::from_value(json.clone()).unwrap();
            assert_eq!(settings.idle_opacity, value as f32);
            let saved = serde_json::to_value(&settings).unwrap();
            assert_eq!(serde_json::from_value::<Settings>(saved).unwrap(), settings);
        }
        // A number out of range in a hand-edited file loads as the nearest one in range: the
        // rest of the file (every fence) must load.
        for (value, loaded) in [
            (0.0, 0.1),
            (-0.5, 0.1),
            (0.05, 0.1),
            (1.01, 1.0),
            (7.0, 1.0),
        ] {
            json["idleOpacity"] = serde_json::json!(value);
            let settings: Settings = serde_json::from_value(json.clone()).unwrap();
            assert_eq!(settings.idle_opacity, loaded as f32, "{value}");
        }
        for value in [serde_json::json!("0.45"), serde_json::Value::Null] {
            json["idleOpacity"] = value;
            assert!(serde_json::from_value::<Settings>(json.clone()).is_err());
        }
    }

    #[test]
    fn peek_shortcuts_read_in_both_directions() {
        use crate::hotkey::{CTRL_ALT_SPACE, Hotkey};
        // What 0.2.0 reads of `peek` (it ignores fields it does not know).
        #[derive(Deserialize)]
        struct PeekV020 {
            hotkey: PeekHotkey,
        }
        let win_alt_space = Hotkey::parse("Win+Alt+Space").unwrap();
        let mut peek = PeekSettings::default();
        peek.set_hotkey(win_alt_space);
        let json = serde_json::to_value(&peek).unwrap();
        assert_eq!(json["customHotkey"], "Win+Alt+Space");
        let old: PeekV020 = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(old.hotkey, PeekHotkey::CtrlAltSpace);
        let back: PeekSettings = serde_json::from_value(json).unwrap();
        assert_eq!(back.chosen_hotkey(), win_alt_space);
        // Ctrl+Alt+Space is stored the way 0.2.0 stores it.
        peek.set_hotkey(CTRL_ALT_SPACE);
        assert_eq!(peek, PeekSettings::default());
        assert_eq!(
            serde_json::to_value(&peek).unwrap()["customHotkey"],
            serde_json::Value::Null
        );

        // A 0.2.0 file reads its Win+Space as the choice (`config_store::migrate` replaces it).
        let v020: PeekSettings = serde_json::from_value(serde_json::json!({
            "enabled": true, "dim": true, "hotkey": "winSpace"
        }))
        .unwrap();
        assert_eq!(v020.custom_hotkey, None);
        assert_eq!(v020.chosen_hotkey().to_string(), "Win+Space");
        // Text that is no usable shortcut leaves `hotkey` in charge.
        for text in ["Ctrl+Space", "Win+L", "Ctrl+Alt+", "nonsense", ""] {
            let peek = PeekSettings {
                custom_hotkey: Some(text.into()),
                hotkey: PeekHotkey::WinShiftSpace,
                ..PeekSettings::default()
            };
            assert_eq!(
                peek.chosen_hotkey().to_string(),
                "Win+Shift+Space",
                "{text}"
            );
        }
    }

    #[test]
    fn plugin_sources_round_trip_without_altering_script_records() {
        let mut cfg = Config::default();
        cfg.scripts
            .insert(FenceId::new_v4(), ScriptSpec::new(r"D:\Scripts\hello.ps1"));
        let mut old = serde_json::to_value(&cfg).unwrap();
        let scripts = old["scripts"].clone();
        assert!(old.get("plugins").is_none());
        old["plugins"] = serde_json::json!({ "local": { "counter": { "path": "D:/counter" } } });
        let cfg: Config = serde_json::from_value(old).unwrap();
        let saved = serde_json::to_value(cfg).unwrap();
        assert_eq!(saved["scripts"], scripts);
        assert_eq!(saved["plugins"]["local"]["counter"]["path"], "D:/counter");
    }

    #[test]
    fn unused_settings_are_real_fields_and_may_be_missing() {
        let mut json = serde_json::to_value(Settings::default()).unwrap();
        for path in UNUSED_SETTINGS {
            let (parent, key) = match path.rsplit_once('.') {
                Some((p, k)) => (format!("/{p}"), k),
                None => (String::new(), *path),
            };
            let obj = json
                .pointer_mut(&parent)
                .and_then(|v| v.as_object_mut())
                .unwrap();
            assert!(obj.remove(key).is_some(), "{path} is not a Settings field");
        }
        // A file written without them (settings get output, a future version) still loads.
        let back: Settings = serde_json::from_value(json).unwrap();
        assert_eq!(
            back.quick_hide.enabled,
            Settings::default().quick_hide.enabled
        );
    }

    #[test]
    fn desktop_settings_missing_from_older_files_keep_the_old_behaviour() {
        let mut json = serde_json::to_value(Settings::default()).unwrap();
        let obj = json.as_object_mut().unwrap();
        assert!(obj.remove("offerNewFence").is_some());
        assert!(obj.remove("desktopMenuNewFence").is_some());
        assert!(obj.remove("keepInDesktopPeek").is_some());
        assert!(obj.remove("featureTips").is_some());
        assert!(obj.remove("undoNotices").is_some());
        assert!(obj.remove("hideInboxWhenIconsShown").is_some());
        assert!(obj.remove("keepIconsHidden").is_some());
        assert!(obj.remove("showTrayIcon").is_some());
        let legacy: Settings = serde_json::from_value(json).unwrap();
        assert!(legacy.show_tray_icon);
        assert!(legacy.offer_new_fence);
        assert!(legacy.desktop_menu_new_fence);
        assert!(!legacy.keep_in_desktop_peek);
        assert!(legacy.feature_tips);
        assert!(legacy.undo_notices);
        assert!(!legacy.hide_inbox_when_icons_shown);
        assert!(!legacy.keep_icons_hidden);
    }

    /// 允许栅栏重叠: a configuration written before the switch existed has neither the switch
    /// nor a fence's place in the stack, and loads with the switch off and no place. A fence
    /// without a place writes none, so with the switch off the file is as before.
    #[test]
    fn a_file_from_before_allow_overlap_loads_with_the_switch_off_and_no_places() {
        let mut settings = serde_json::to_value(Settings::default()).unwrap();
        let snapping = settings["snapping"].as_object_mut().unwrap();
        assert_eq!(snapping.remove("allowOverlap").unwrap(), false);
        let old: Settings = serde_json::from_value(settings).unwrap();
        assert!(!old.snapping.allow_overlap);
        let fence = serde_json::to_value(Fence::new("Work", FenceKind::Virtual, geo())).unwrap();
        assert!(fence.get("z").is_none(), "{fence}");
        let read: Fence = serde_json::from_value(fence).unwrap();
        assert_eq!(read.z, None);
        let mut placed = read;
        placed.z = Some(3);
        let back: Fence = serde_json::from_value(serde_json::to_value(&placed).unwrap()).unwrap();
        assert_eq!(back.z, Some(3));
    }

    #[test]
    fn theme_style_loads_legacy_settings_and_roundtrips_independently_of_mode() {
        let mut json = serde_json::to_value(Settings::default()).unwrap();
        json.as_object_mut().unwrap().remove("themeStyle");
        json.as_object_mut().unwrap().remove("titleAlign");
        json.as_object_mut().unwrap().remove("tabBar");
        json.as_object_mut().unwrap().remove("labelColor");
        json.as_object_mut().unwrap().remove("customTheme");
        json.as_object_mut().unwrap().remove("menuColor");
        json.as_object_mut().unwrap().remove("menuStyle");
        json.as_object_mut().unwrap().remove("fenceCorners");
        json.as_object_mut().unwrap().remove("labelSize");
        let legacy: Settings = serde_json::from_value(json).unwrap();
        assert_eq!(legacy.theme_style, ThemeStyle::Fluent);
        assert_eq!(legacy.fence_corners, FenceCorners::Px(8));
        // The names keep their size to the last bit: nothing is laid out again.
        assert_eq!(legacy.label_size, TitleSize::Normal);
        assert_eq!(12.3_f32 * legacy.label_size.label_scale(), 12.3);
        assert_eq!(legacy.menu_color, MenuColor::FollowMode);
        assert_eq!(legacy.menu_style, MenuStyle::Compact);
        assert_eq!(legacy.custom_theme, None);
        assert_eq!(legacy.title_align, TitleAlign::Left);
        assert_eq!(legacy.tab_bar, TabBar::Top);
        assert_eq!(legacy.label_color, LabelColor::Auto);
        for mode in [
            ThemeSetting::Light,
            ThemeSetting::Dark,
            ThemeSetting::FollowWindowsMode,
            ThemeSetting::FollowAppMode,
        ] {
            let settings = Settings {
                theme: mode,
                theme_style: ThemeStyle::LiquidGlass,
                label_color: LabelColor::White,
                menu_color: MenuColor::Light,
                menu_style: MenuStyle::Windows11,
                fence_corners: FenceCorners::Square,
                label_size: TitleSize::ExtraLarge,
                ..legacy.clone()
            };
            let json = serde_json::to_value(&settings).unwrap();
            assert_eq!(json["themeStyle"], "liquidGlass");
            assert_eq!(json["fenceCorners"], "square");
            assert_eq!(json["labelSize"], "extraLarge");
            assert_eq!(json["menuColor"], "light");
            assert_eq!(json["menuStyle"], "windows11");
            assert_eq!(json["labelColor"], "white");
            assert_eq!(serde_json::from_value::<Settings>(json).unwrap(), settings);
        }
    }

    /// 栅栏圆角: 8 for everybody who did not choose, a size as the bare number, and the two words.
    #[test]
    fn fence_corners_are_8_unless_a_size_or_the_theme_is_chosen() {
        assert_eq!(Settings::default().fence_corners.radius(), Some(8.0));
        let mut json = serde_json::to_value(Settings::default()).unwrap();
        assert_eq!(json["fenceCorners"], 8);
        for (stored, corners, radius) in [
            (serde_json::json!("square"), FenceCorners::Square, Some(0.0)),
            (serde_json::json!(0), FenceCorners::Px(0), Some(0.0)),
            (serde_json::json!(12), FenceCorners::Px(12), Some(12.0)),
            (serde_json::json!(200), FenceCorners::Px(200), Some(28.0)),
            (
                serde_json::json!("followTheme"),
                FenceCorners::FollowTheme,
                None,
            ),
        ] {
            json["fenceCorners"] = stored.clone();
            let read: Settings = serde_json::from_value(json.clone()).unwrap();
            assert_eq!(
                (read.fence_corners, read.fence_corners.radius()),
                (corners, radius)
            );
            assert_eq!(serde_json::to_value(&read).unwrap()["fenceCorners"], stored);
        }
        // A word that is none of the two is an error, as for every setting with a list.
        json["fenceCorners"] = "round".into();
        assert!(serde_json::from_value::<Settings>(json).is_err());
    }

    /// 图标对齐 右对齐 (GitHub #222) is written as `iconAlignRight` beside an `iconAlign` that
    /// versions up to 0.3.3 read (`left`), and read back.
    #[test]
    fn right_alignment_is_written_in_a_key_of_its_own() {
        let mut v = serde_json::to_value(FenceView::default()).unwrap();
        assert_eq!(v["iconAlign"], "left");
        assert!(v.get("iconAlignRight").is_none(), "written only for 右对齐");
        let right = FenceView {
            icon_align: IconAlign::Right,
            ..Default::default()
        };
        let file = serde_json::to_value(&right).unwrap();
        assert_eq!(
            (&file["iconAlign"], &file["iconAlignRight"]),
            (&"left".into(), &true.into())
        );
        let back: FenceView = serde_json::from_value(file).unwrap();
        assert_eq!(back.icon_align, IconAlign::Right);
        // 居中 as before, and a `right` in the old key is read too.
        v["iconAlign"] = "center".into();
        let centre: FenceView = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(centre.icon_align, IconAlign::Center);
        assert_eq!(
            serde_json::to_value(&centre).unwrap()["iconAlign"],
            "center"
        );
        v["iconAlign"] = "right".into();
        let view: FenceView = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(view.icon_align, IconAlign::Right);
        // A file from before 图标对齐 existed has neither key.
        v.as_object_mut().unwrap().remove("iconAlign");
        let old: FenceView = serde_json::from_value(v).unwrap();
        assert_eq!(old.icon_align, IconAlign::Left);
    }

    /// 展开动画快慢 (feedback #280): settings from before it are fast, like new ones; `slow` of the
    /// test builds is read as `normal`, and a word no version knows does not make the file
    /// unreadable.
    #[test]
    fn roll_speed_is_fast_unless_chosen() {
        use std::time::Duration;
        let read = |value: Option<serde_json::Value>| {
            let mut json = serde_json::to_value(Settings::default()).unwrap();
            let roll_up = json["rollUp"].as_object_mut().unwrap();
            assert_eq!(roll_up.remove("rollSpeed").unwrap(), "fast");
            if let Some(value) = value {
                roll_up.insert("rollSpeed".into(), value);
            }
            let settings: Settings = serde_json::from_value(json).unwrap();
            settings.roll_up.roll_speed
        };
        assert_eq!(read(None), RollSpeed::Fast);
        for (word, speed) in [
            ("instant", RollSpeed::Instant),
            ("fast", RollSpeed::Fast),
            ("normal", RollSpeed::Normal),
            ("slow", RollSpeed::Normal),
            ("later", RollSpeed::Fast),
        ] {
            assert_eq!(read(Some(word.into())), speed, "{word}");
        }
        assert_eq!(read(Some(serde_json::Value::Null)), RollSpeed::Fast);
        assert_eq!(serde_json::to_value(RollSpeed::Normal).unwrap(), "normal");
        let open = Duration::from_millis(334);
        assert_eq!(RollSpeed::Normal.time(open), open);
        assert_eq!(RollSpeed::Fast.time(open), open / 2);
        assert!(RollSpeed::Instant.time(open).is_zero());
    }

    /// The two times of docked fences: missing in a file from before them, and edited by hand.
    #[test]
    fn dock_times_missing_or_out_of_range() {
        let read = |wait: Option<f64>, slide: Option<f64>| {
            let mut json = serde_json::to_value(Settings::default()).unwrap();
            let roll_up = json["rollUp"].as_object_mut().unwrap();
            for (key, value) in [("dockWaitMs", wait), ("dockSlideMs", slide)] {
                roll_up.remove(key);
                roll_up.extend(value.map(|v| (key.to_string(), v.into())));
            }
            let s: Settings = serde_json::from_value(json).unwrap();
            (s.roll_up.dock_wait_ms, s.roll_up.dock_slide_ms)
        };
        assert_eq!(read(None, None), (100, 100));
        assert_eq!(read(Some(0.0), Some(150.0)), (0, 150));
        assert_eq!(read(Some(-5.0), Some(0.0)), (0, 50));
        assert_eq!(read(Some(1e9), Some(1e9)), (2000, 1000));
    }

    /// Settings from before `rollUp.hideCountAndChevron` keep the count and chevron; the switch
    /// saves and loads back.
    #[test]
    fn hide_count_and_chevron_defaults_off_and_roundtrips() {
        let mut json = serde_json::to_value(Settings::default()).unwrap();
        json["rollUp"]
            .as_object_mut()
            .unwrap()
            .remove("hideCountAndChevron");
        let legacy: Settings = serde_json::from_value(json).unwrap();
        assert!(!legacy.roll_up.hide_count_and_chevron);
        let mut settings = legacy;
        settings.roll_up.hide_count_and_chevron = true;
        let json = serde_json::to_value(&settings).unwrap();
        assert_eq!(json["rollUp"]["hideCountAndChevron"], true);
        assert_eq!(serde_json::from_value::<Settings>(json).unwrap(), settings);
    }

    /// New settings switch tabs on hover; a saved `false` stays off.
    #[test]
    fn switch_tab_on_hover_defaults_on_and_keeps_a_saved_choice() {
        assert!(Settings::default().roll_up.switch_tab_on_hover);
        let mut json = serde_json::to_value(Settings::default()).unwrap();
        let roll_up = json["rollUp"].as_object_mut().unwrap();
        roll_up.remove("switchTabOnHover");
        let missing: Settings = serde_json::from_value(json.clone()).unwrap();
        assert!(missing.roll_up.switch_tab_on_hover);
        json["rollUp"]["switchTabOnHover"] = false.into();
        let saved: Settings = serde_json::from_value(json).unwrap();
        assert!(!saved.roll_up.switch_tab_on_hover);
    }

    /// Fences saved before `openFoldersInside` keep opening folders in Explorer, whatever their
    /// `portalNavigate` (saved as true for every fence).
    #[test]
    fn open_folders_inside_defaults_off() {
        let mut json = serde_json::to_value(Fence::new("A", FenceKind::Virtual, geo())).unwrap();
        json.as_object_mut().unwrap().remove("openFoldersInside");
        let legacy: Fence = serde_json::from_value(json).unwrap();
        assert!(legacy.portal_navigate);
        assert!(!legacy.open_folders_inside);
    }

    /// A fence saved before `spacingPx` reads its preset's value. One saved now carries the
    /// nearest preset, and the exact value when it lies between them, and reads back the same.
    #[test]
    fn spacing_reads_spacing_px_first_and_writes_it_between_presets() {
        let fence = |spacing: &str, px: Option<serde_json::Value>| {
            let mut json =
                serde_json::to_value(Fence::new("A", FenceKind::Virtual, geo())).unwrap();
            let view = json["view"].as_object_mut().unwrap();
            view.insert("spacing".into(), spacing.into());
            view.remove("spacingPx");
            if let Some(px) = px {
                view.insert("spacingPx".into(), px);
            }
            serde_json::from_value::<Fence>(json).unwrap().view.spacing
        };
        assert_eq!(fence("compact", None), -12);
        assert_eq!(fence("normal", None), 0);
        assert_eq!(fence("loose", None), 16);
        assert_eq!(fence("loose", Some(8.into())), 8);
        assert_eq!(fence("normal", Some(serde_json::Value::Null)), 0);
        // Edited by hand: clamped, and rounded down to the step.
        assert_eq!(fence("normal", Some(1000.into())), 32);
        assert_eq!(fence("normal", Some((-1000).into())), -12);
        assert_eq!(fence("normal", Some(7.into())), 4);
        assert_eq!(fence("normal", Some((-11).into())), -12);

        for (px, preset, exact) in [
            (-12, "compact", None),
            (-8, "compact", Some(-8)),
            (-4, "normal", Some(-4)),
            (0, "normal", None),
            (8, "normal", Some(8)),
            (12, "loose", Some(12)),
            (16, "loose", None),
            (32, "loose", Some(32)),
        ] {
            let view = FenceView {
                spacing: px,
                ..Default::default()
            };
            let json = serde_json::to_value(&view).unwrap();
            assert_eq!(json["spacing"], preset, "{px}");
            assert_eq!(
                json.get("spacingPx").map(|v| v.as_i64().unwrap() as i32),
                exact,
                "{px}"
            );
            assert_eq!(serde_json::from_value::<FenceView>(json).unwrap(), view);
        }
    }

    /// Icon sizes and label lines edited by hand load in range: the size at the nearest step.
    #[test]
    fn icon_size_and_label_lines_load_in_range() {
        let view = |size: u32, lines: u8| {
            let mut json = serde_json::to_value(FenceView::default()).unwrap();
            json["iconSize"] = size.into();
            json["labelLines"] = lines.into();
            let v: FenceView = serde_json::from_value(json).unwrap();
            (v.icon_size, v.label_lines)
        };
        assert_eq!(view(48, 2), (48, 2));
        assert_eq!(view(52, 0), (52, 0));
        assert_eq!(view(49, 3), (48, 3));
        assert_eq!(view(50, 4), (52, 3));
        assert_eq!(view(16, 255), (24, 3));
        assert_eq!(view(256, 1), (128, 1));
        // The sizes of the Windows desktop a first start takes: 小 / 中 / 大图标 as they are, a
        // Ctrl+wheel size to the nearest step, the largest ones to the largest a fence takes.
        let windows = [(32, 32), (48, 48), (96, 96), (57, 56), (16, 24), (256, 128)];
        for (size, takes) in windows {
            assert_eq!(icon_size_nearest(size), takes);
        }
        let mut json = serde_json::to_value(Settings::default()).unwrap();
        json["iconSize"] = 70.into();
        assert_eq!(
            serde_json::from_value::<Settings>(json).unwrap().icon_size,
            72
        );
    }

    #[test]
    fn spacing_px_stays_in_range_on_the_step() {
        for px in [-12, -8, 0, 4, 16, 32] {
            assert!(Spacing::is_valid_px(px), "{px}");
        }
        for px in [-16, 36, 6, -2] {
            assert!(!Spacing::is_valid_px(px), "{px}");
        }
    }

    fn geo() -> NormGeometry {
        NormGeometry {
            monitor: "m".into(),
            x: 0.0,
            y: 0.0,
            w: 300.0,
            h: 200.0,
            work_w: 1920.0,
            work_h: 1040.0,
            anchor: Anchor::LeftTop,
        }
    }

    /// 新栅栏也用这些设置: a new fence starts with the 外观 and 布局 of the fence they were taken
    /// from and nothing else of it; the file keeps them, 恢复默认 takes them back with the icon
    /// size, and an icon size chosen meanwhile stays.
    #[test]
    fn new_fences_take_the_look_and_layout_of_one_fence() {
        let mut window = Fence::new("工作", FenceKind::Virtual, geo());
        window.appearance = Some(AppearanceOverride {
            opacity: Some(0.55),
            tint_rgb: Some([1, 2, 3]),
            title_rgb: Some([9, 9, 9]),
            tab_rgb: Some([4, 5, 6]),
            ..Default::default()
        });
        let mut tab = Fence::new("学习", FenceKind::Virtual, geo());
        tab.view.icon_size = 64;
        tab.view.spacing = 16;
        tab.view.sort = SortMode::Name;
        tab.view.auto_height = true;
        tab.view.column_widths = Some([90.0, 90.0, 90.0]);
        tab.appearance = Some(AppearanceOverride {
            title_size: Some(TitleSize::Large),
            opacity: Some(1.6),
            ..Default::default()
        });

        let mut settings = Settings::default();
        assert!(!settings.is_like_new_fences(&tab, &window));
        settings.take_new_fences(&tab, &window);
        assert!(settings.is_like_new_fences(&tab, &window));
        assert!(!settings.is_like_new_fences(&window, &window));
        let kept = settings.new_fences.clone().unwrap();
        // The window's plate, the tab's own title; nothing that is not in the two groups.
        assert_eq!(kept.from, "学习");
        assert_eq!(
            (kept.appearance.opacity, kept.appearance.tint_rgb),
            (Some(0.55), Some([1, 2, 3]))
        );
        assert_eq!(
            (kept.appearance.title_rgb, kept.appearance.title_size),
            (None, Some(TitleSize::Large))
        );
        assert_eq!(kept.appearance.tab_rgb, None);
        let view = settings.new_fence_view();
        assert_eq!(
            (view.icon_size, view.spacing, view.sort),
            (64, 16, SortMode::Name)
        );
        assert!(!view.auto_height && view.column_widths.is_none());
        let text = serde_json::to_string(&settings).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&text).unwrap(), settings);

        // Another fence's in place of them: 恢复默认 still knows the size before the first.
        window.view.icon_size = 96;
        settings.take_new_fences(&window, &window);
        assert_eq!(settings.new_fence_view().icon_size, 96);
        let mut back = settings.clone();
        back.drop_new_fences();
        assert_eq!(back, Settings::default());
        // 默认图标大小 moved since: new fences take it, and it stays.
        settings.icon_size = 32;
        assert_eq!(settings.new_fence_view().icon_size, 32);
        settings.drop_new_fences();
        assert_eq!((settings.icon_size, settings.new_fences), (32, None));
    }

    #[test]
    fn legacy_materials_migrate_without_changing_layout_or_appearance() {
        let mut config = Config::default();
        let mut fence = Fence::new("工作空间", FenceKind::Virtual, geo());
        fence.appearance = Some(AppearanceOverride {
            backdrop: Some(Backdrop::Acrylic),
            opacity: Some(0.55),
            tint_rgb: Some([12, 34, 56]),
            ..Default::default()
        });
        config.layouts.push(Layout {
            shown: 0,
            fingerprint: vec![],
            fences: vec![fence],
        });
        config.snapshots.push(Snapshot {
            id: Uuid::new_v4(),
            name: "旧布局".into(),
            ts: 1,
            layouts: config.layouts.clone(),
            notes: Default::default(),
            scripts: Default::default(),
        });

        for legacy in ["micaLike", "solid", "acrylic"] {
            let mut json = serde_json::to_value(&config).unwrap();
            json["settings"]["backdrop"] = legacy.into();
            json["layouts"][0]["fences"][0]["appearance"]["backdrop"] = legacy.into();
            json["snapshots"][0]["layouts"][0]["fences"][0]["appearance"]["backdrop"] =
                legacy.into();
            let migrated: Config = serde_json::from_value(json).unwrap();
            assert_eq!(migrated.settings.backdrop, Backdrop::Acrylic);
            for layout in [&migrated.layouts[0], &migrated.snapshots[0].layouts[0]] {
                let fence = &layout.fences[0];
                assert_eq!(fence.id, config.layouts[0].fences[0].id);
                assert_eq!(fence.geometry, geo());
                assert_eq!(fence.title, "工作空间");
                assert_eq!(fence.appearance, config.layouts[0].fences[0].appearance);
            }
            let saved = serde_json::to_value(migrated).unwrap();
            assert_eq!(saved["settings"]["backdrop"], "acrylic");
            assert_eq!(
                saved["layouts"][0]["fences"][0]["appearance"]["backdrop"],
                "acrylic"
            );
            assert_eq!(
                saved["snapshots"][0]["layouts"][0]["fences"][0]["appearance"]["backdrop"],
                "acrylic"
            );
        }
    }

    #[test]
    fn roundtrip_json() {
        let mut c = Config::default();
        let mut f = Fence::new("程序", FenceKind::Virtual, geo());
        let item = Item {
            id: Uuid::new_v4(),
            key: ItemKey::from_path("C:/Users/Me/Desktop/Report.docx"),
            origin: Origin::UserDesktop,
            display_name: "Report".into(),
            file_id: None,
            mtime: 1,
            is_folder: false,
            attrs: 0,
            icon_key: IconKey::ByExt(".docx".into()),
            orphaned_since: None,
            size: 0,
            open_count: 0,
            last_opened: None,
            path: Some("C:/Users/Me/Desktop/Report.docx".into()),
        };
        f.items.push(ItemRef {
            item_id: item.id,
            manual_index: Some(0),
            assigned_by: AssignedBy::User,
        });
        c.items.insert(item.id, item);
        c.layouts.push(Layout {
            shown: 0,
            fingerprint: vec![MonitorIdentity {
                gdi_name: String::new(),
                screen_px: [0, 0],
                device_path: "m".into(),
                work_dip: [1920.0, 1040.0],
                dpi: 96,
            }],
            fences: vec![f],
        });
        let json = serde_json::to_string_pretty(&c).unwrap();
        let back: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(back.layouts[0].fences[0].title, "程序");
        assert_eq!(back.items.len(), 1);
        assert_eq!(
            back.items.values().next().unwrap().key,
            ItemKey::Path("c:\\users\\me\\desktop\\report.docx".into())
        );
    }

    #[test]
    fn assign_moves_between_fences_and_logs_rule_assignments() {
        let mut c = Config::default();
        let a = Fence::new("A", FenceKind::Virtual, geo());
        let b = Fence::new("B", FenceKind::Inbox, geo());
        let (aid, bid) = (a.id, b.id);
        c.layouts.push(Layout {
            shown: 0,
            fingerprint: vec![],
            fences: vec![a, b],
        });
        let item = Uuid::new_v4();
        let rule = Uuid::new_v4();
        assert!(c.assign(0, item, bid, AssignedBy::User).is_some());
        assert_eq!(c.fence_of_item(0, item), Some(bid));
        assert!(c.undo_log.is_empty());
        let moved = c.assign(0, item, aid, AssignedBy::Rule(rule)).unwrap();
        assert_eq!(moved.from, Some(bid));
        assert_eq!(c.fence_of_item(0, item), Some(aid));
        assert_eq!(c.undo_log.len(), 1);
        assert!(c.assign(0, item, aid, AssignedBy::User).is_none());
    }

    #[test]
    fn duplicates_from_a_broken_file_keep_their_first_entry() {
        let mut c = Config::default();
        let a = Fence::new("A", FenceKind::Virtual, geo());
        let b = Fence::new("B", FenceKind::Inbox, geo());
        let mut dup = Fence::new("Dup", FenceKind::Virtual, geo());
        dup.id = a.id;
        let (aid, bid) = (a.id, b.id);
        c.layouts.push(Layout {
            shown: 0,
            fingerprint: vec![],
            fences: vec![a, b, dup],
        });
        let (x, y) = (Uuid::new_v4(), Uuid::new_v4());
        let member = |item_id| ItemRef {
            item_id,
            manual_index: None,
            assigned_by: AssignedBy::User,
        };
        c.layouts[0].fences[0].items = vec![member(x), member(x)];
        c.layouts[0].fences[1].items = vec![member(y), member(x)];
        c.layouts[0].fences[2].items = vec![member(y)];
        // Another layout lists the same fences and items: that is no duplicate.
        c.layouts.push(c.layouts[0].clone());
        c.layouts[1].fences.truncate(2);
        c.layouts[1].fences[0].items.truncate(1);
        c.layouts[1].fences[1].items.truncate(1);
        let clean = c.layouts[1].clone();

        assert!(c.drop_duplicates());
        let titles: Vec<&str> = c.layouts[0]
            .fences
            .iter()
            .map(|f| f.title.as_str())
            .collect();
        assert_eq!(titles, ["A", "B"]);
        assert_eq!(c.fence_mut(0, aid).unwrap().items, vec![member(x)]);
        assert_eq!(c.fence_mut(0, bid).unwrap().items, vec![member(y)]);
        assert_eq!(c.layouts[1].fences, clean.fences);
        assert!(!c.drop_duplicates());
    }

    #[test]
    fn renamed_items_are_renamed_in_fences_cells_and_snapshots() {
        let mut c = Config::default();
        let mut a = Fence::new("A", FenceKind::Virtual, geo());
        let (x, y, z) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let member = |item_id| ItemRef {
            item_id,
            manual_index: None,
            assigned_by: AssignedBy::User,
        };
        a.items = vec![member(x), member(y)];
        a.desktop_cells.insert(x, [2, 3]);
        c.layouts.push(Layout {
            shown: 0,
            fingerprint: vec![],
            fences: vec![a],
        });
        c.snapshots.push(Snapshot {
            id: Uuid::new_v4(),
            name: "s".into(),
            ts: 1,
            layouts: c.layouts.clone(),
            notes: Default::default(),
            scripts: Default::default(),
        });
        c.rename_items(&HashMap::from([(x, z)]));
        for fence in [
            &c.layouts[0].fences[0],
            &c.snapshots[0].layouts[0].fences[0],
        ] {
            assert_eq!(fence.items, vec![member(z), member(y)]);
            assert_eq!(fence.desktop_cells.get(&z), Some(&[2, 3]));
            assert!(!fence.desktop_cells.contains_key(&x));
        }
    }

    #[test]
    fn every_tab_can_detach_at_every_position_and_restore_the_group() {
        let orders = [
            vec![0, 1],
            vec![1, 0],
            vec![0, 1, 2],
            vec![0, 2, 1],
            vec![1, 0, 2],
            vec![1, 2, 0],
            vec![2, 0, 1],
            vec![2, 1, 0],
        ];
        for order in orders {
            for active_index in 0..order.len() {
                for detach_index in 0..order.len() {
                    for rolled in [false, true] {
                        let mut fences: Vec<_> = (0..order.len())
                            .map(|i| {
                                let mut f =
                                    Fence::new(&format!("Fence {i}"), FenceKind::Virtual, geo());
                                f.geometry.x = 100.0 * i as f32;
                                f.geometry.w = 240.0 + 40.0 * i as f32;
                                f.view.auto_height = i == 1;
                                f.items.push(ItemRef {
                                    item_id: Uuid::new_v4(),
                                    manual_index: None,
                                    assigned_by: AssignedBy::User,
                                });
                                f
                            })
                            .collect();
                        let ids: Vec<_> = fences.iter().map(|f| f.id).collect();
                        for f in &mut fences[1..] {
                            f.tab_host = Some(ids[0]);
                        }
                        let strip: Vec<_> = order.iter().map(|&i| ids[i]).collect();
                        let active = strip[active_index];
                        fences[0].tab_order = strip.clone();
                        fences[0].active_tab = (active != ids[0]).then_some(active);
                        fences[0].rolled_up = rolled;
                        // Which end of the rect the rolled title row sits at goes with it.
                        fences[0].expand_upward = rolled;
                        fences[0].raise_on_hover = rolled;
                        fences[0].dock = rolled.then_some(HorizontalAnchor::Right);
                        fences[0].bottom_anchored = rolled;
                        let before = fences.clone();
                        let mut layout = Layout {
                            shown: 0,
                            fingerprint: vec![],
                            fences,
                        };
                        let tab = strip[detach_index];
                        let change = layout.detach_tab(tab).unwrap();
                        let remaining: Vec<_> =
                            strip.iter().copied().filter(|id| *id != tab).collect();
                        let root = if tab == ids[0] { remaining[0] } else { ids[0] };
                        assert_eq!(change.source_host, ids[0]);
                        assert_eq!(change.remaining_host, root);
                        assert_eq!(layout.host_of(tab), tab);
                        assert_eq!(layout.tabs_of(tab), vec![tab]);
                        assert_eq!(layout.tabs_of(root), remaining);
                        for id in &remaining {
                            assert_eq!(layout.host_of(*id), root);
                        }
                        let next = if active == tab {
                            remaining[detach_index.min(remaining.len() - 1)]
                        } else {
                            active
                        };
                        assert_eq!(layout.active_tab_of(root), next);
                        let group = layout.fences.iter().find(|f| f.id == root).unwrap();
                        assert_eq!(group.geometry, before[0].geometry);
                        assert_eq!(group.rolled_up, rolled);
                        assert_eq!(group.view.auto_height, before[0].view.auto_height);
                        assert_eq!(group.expand_upward, before[0].expand_upward);
                        assert_eq!(group.raise_on_hover, before[0].raise_on_hover);
                        assert_eq!(group.dock, before[0].dock);
                        let torn = layout.fences.iter().find(|f| f.id == tab).unwrap();
                        assert_eq!(torn.dock, None);
                        assert_eq!(group.bottom_anchored, before[0].bottom_anchored);
                        for old in &before {
                            let current = layout.fences.iter().find(|f| f.id == old.id).unwrap();
                            assert_eq!(current.title, old.title);
                            assert_eq!(current.items, old.items);
                            assert_eq!(current.source, old.source);
                        }
                        assert!(
                            !layout.normalize_tabs(),
                            "detach must already produce a valid graph"
                        );
                        let persisted: Layout =
                            serde_json::from_str(&serde_json::to_string(&layout).unwrap()).unwrap();
                        assert_eq!(persisted.tabs_of(root), remaining);
                        assert!(layout.cancel_tab_detach(&change));
                        assert_eq!(
                            layout.fences, before,
                            "cancel must restore IDs, order, active tab and geometry"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn detach_undo_preserves_content_edits_and_rejects_a_later_merge() {
        let mut a = Fence::new("A", FenceKind::Virtual, geo());
        let mut b = Fence::new("B", FenceKind::Virtual, geo());
        let (aid, bid) = (a.id, b.id);
        b.tab_host = Some(aid);
        a.tab_order = vec![aid, bid];
        let mut layout = Layout {
            shown: 0,
            fingerprint: vec![],
            fences: vec![a, b],
        };
        let change = layout.detach_tab(aid).unwrap();
        layout.fences[0].title = "Renamed while dragging".into();
        assert!(layout.cancel_tab_detach(&change));
        assert_eq!(layout.fences[0].title, "Renamed while dragging");
        let change = layout.detach_tab(aid).unwrap();
        let other = Fence::new("Other group", FenceKind::Virtual, geo());
        let other_id = other.id;
        layout.fences.push(other);
        layout.fences[1].tab_host = Some(other_id);
        assert!(
            !layout.cancel_tab_detach(&change),
            "a later merge of the remaining group owns its state"
        );
        layout.fences[1].tab_host = None;
        layout.fences[0].tab_host = Some(bid);
        assert!(!layout.cancel_tab_detach(&change));
        let mut single = Layout {
            shown: 0,
            fingerprint: vec![],
            fences: vec![Fence::new("only", FenceKind::Virtual, geo())],
        };
        assert!(single.detach_tab(single.fences[0].id).is_none());
    }

    #[test]
    fn tabs_normalize_dangling_hosts_and_chains() {
        let mut a = Fence::new("A", FenceKind::Virtual, geo());
        let mut b = Fence::new("B", FenceKind::Virtual, geo());
        let mut c = Fence::new("C", FenceKind::Virtual, geo());
        let (aid, bid, cid) = (a.id, b.id, c.id);
        b.tab_host = Some(aid);
        c.tab_host = Some(bid); // chain: c hosted by a tab
        a.active_tab = Some(cid); // not (yet) a direct tab of a
        let mut l = Layout {
            shown: 0,
            fingerprint: vec![],
            fences: vec![a, b, c],
        };
        assert!(l.normalize_tabs());
        assert_eq!(l.tabs_of(aid), vec![aid, bid, cid]);
        assert_eq!(l.host_of(cid), aid);
        assert_eq!(l.active_tab_of(aid), cid);
        // Deleting the host leaves its tabs dangling → they become windows again.
        l.fences.remove(0);
        assert!(l.normalize_tabs());
        assert_eq!(l.host_of(bid), bid);
        assert_eq!(l.tabs_of(bid), vec![bid]);
        assert!(!l.normalize_tabs());
    }

    #[test]
    fn tabs_normalize_ends_on_a_host_cycle() {
        let mut a = Fence::new("A", FenceKind::Virtual, geo());
        let mut b = Fence::new("B", FenceKind::Virtual, geo());
        let mut c = Fence::new("C", FenceKind::Virtual, geo());
        let (aid, bid, cid) = (a.id, b.id, c.id);
        // A points into the cycle B -> C -> B and comes first, as in a hand-edited file.
        a.tab_host = Some(bid);
        b.tab_host = Some(cid);
        c.tab_host = Some(bid);
        let mut l = Layout {
            shown: 0,
            fingerprint: vec![],
            fences: vec![a, b, c],
        };
        assert!(l.normalize_tabs());
        assert_eq!(l.host_of(aid), aid);
        assert_eq!(l.host_of(cid), bid);
        assert_eq!(l.tabs_of(bid), vec![bid, cid]);
        assert!(!l.normalize_tabs());
    }

    #[test]
    fn tabs_of_honours_tab_order_and_normalize_prunes_stale_ids() {
        let a = Fence::new("A", FenceKind::Virtual, geo());
        let mut b = Fence::new("B", FenceKind::Virtual, geo());
        let mut c = Fence::new("C", FenceKind::Virtual, geo());
        let (aid, bid, cid) = (a.id, b.id, c.id);
        b.tab_host = Some(aid);
        c.tab_host = Some(aid);
        let mut l = Layout {
            shown: 0,
            fingerprint: vec![],
            fences: vec![a, b, c],
        };
        assert_eq!(l.tabs_of(aid), vec![aid, bid, cid]);
        // Host may sit anywhere in the strip.
        assert!(l.reorder_tab(aid, aid, 2));
        assert_eq!(l.tabs_of(aid), vec![bid, cid, aid]);
        // Out-of-range clamps to the end; no-op reorder reports false.
        assert!(l.reorder_tab(aid, bid, 99));
        assert_eq!(l.tabs_of(aid), vec![cid, aid, bid]);
        assert!(!l.reorder_tab(aid, bid, 5));
        assert!(!l.reorder_tab(aid, Uuid::new_v4(), 0));
        // Stale ids are pruned by normalize; a detached tab drops out of the order.
        l.fences[0].tab_order.push(Uuid::new_v4());
        l.fences[2].tab_host = None;
        assert!(l.normalize_tabs());
        assert_eq!(l.fences[0].tab_order, vec![aid, bid]);
        assert_eq!(l.tabs_of(aid), vec![aid, bid]);
        assert!(!l.normalize_tabs());
    }

    fn monitor(id: &str, gdi: &str) -> WorkArea {
        WorkArea {
            device_path: id.into(),
            gdi_name: gdi.into(),
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
            dpi: 96,
            mon_left: 0,
            mon_top: 0,
            mon_right: 1920,
            mon_bottom: 1080,
        }
    }

    fn saved(monitors: &[(&str, &str)]) -> Layout {
        Layout {
            fingerprint: monitors
                .iter()
                .map(|(id, gdi)| MonitorIdentity::of(&monitor(id, gdi)))
                .collect(),
            fences: vec![],
            shown: 0,
        }
    }

    fn found(layouts: &[Layout], now: &[(&str, &str)]) -> Option<LayoutMatch> {
        let now: Vec<WorkArea> = now.iter().map(|(id, gdi)| monitor(id, gdi)).collect();
        layout_for(layouts, &now)
    }

    const D1: &str = r"\\.\DISPLAY1";
    const D2: &str = r"\\.\DISPLAY2";

    #[test]
    fn monitors_are_found_by_id_then_model_then_gdi_name() {
        let both = [saved(&[("DEL1#B", D2), ("GSM7787#A", D1)])];
        let m = found(&both, &[("GSM7787#A", D1), ("DEL1#B", D2)]).unwrap();
        assert_eq!((m.index, m.renamed.len()), (0, 0));
        assert!(found(&both, &[("GSM7787#A", D1)]).is_none());
        // Another port or a dock: a new instance, the same model.
        let m = found(&both, &[("GSM7787#C", D3), ("DEL1#B", D2)]).unwrap();
        assert_eq!(m.renamed, vec![("GSM7787#A".into(), "GSM7787#C".into())]);
        // Two monitors of one model that both moved cannot be told apart.
        let twins = [saved(&[("GSM7787#A", D1), ("GSM7787#B", D2)])];
        assert!(found(&twins, &[("GSM7787#A", D1), ("GSM7787#C", D2)]).is_some());
        assert!(found(&twins, &[("GSM7787#C", D1), ("GSM7787#D", D2)]).is_none());
        // Files from 0.1.3 saved GDI names; a monitor without EDID has nothing else.
        let legacy = [saved(&[(D1, "")])];
        let m = found(&legacy, &[("GSM7787#5.0", D1)]).unwrap();
        assert_eq!(m.renamed, vec![(D1.into(), "GSM7787#5.0".into())]);
        assert!(found(&[saved(&[("GSM7787#A", D1)])], &[(D1, D1)]).is_some());
        // Another monitor on the same GDI source is another monitor.
        assert!(found(&[saved(&[("DEL1#X", D1)])], &[("GSM7787#A", D1)]).is_none());
        // The layout that knows the monitor by id wins over the legacy one.
        let m = found(
            &[saved(&[(D1, "")]), saved(&[("GSM7787#A", D1)])],
            &[("GSM7787#A", D1)],
        );
        assert_eq!(m.unwrap().index, 1);
    }

    const D3: &str = r"\\.\DISPLAY3";

    #[test]
    fn another_resolution_or_scale_is_another_layout() {
        let at = |w: i32, h: i32, dpi: u32| WorkArea {
            right: w,
            bottom: h - 48,
            mon_right: w,
            mon_bottom: h,
            dpi,
            ..monitor("GSM7787#A", D1)
        };
        let big = at(3840, 2160, 192);
        let known = saved(&[]);
        let known = Layout {
            fingerprint: vec![MonitorIdentity::of(&big)],
            ..known
        };
        let layouts = [known.clone()];
        assert!(layout_for(&layouts, std::slice::from_ref(&big)).is_some());
        // A taller taskbar is the same setup.
        let taskbar = WorkArea {
            bottom: 2160 - 96,
            ..big.clone()
        };
        assert!(layout_for(&layouts, &[taskbar]).is_some());
        assert!(layout_for(&layouts, &[at(1920, 1080, 96)]).is_none());
        assert!(layout_for(&layouts, &[at(3840, 2160, 144)]).is_none());
        // Saved before resolutions were: any fits, but the layout that knows them wins.
        let mut old = known.clone();
        old.fingerprint[0].screen_px = [0, 0];
        let both = [old, known];
        assert_eq!(
            layout_for(&both, std::slice::from_ref(&big)).unwrap().index,
            1
        );
        assert_eq!(layout_for(&both, &[at(1920, 1080, 96)]).unwrap().index, 0);
    }

    #[test]
    fn showing_another_set_carries_the_fences_and_keeps_its_spots() {
        let mut c = Config::default();
        let mut a = Fence::new("A", FenceKind::Virtual, geo());
        let b = Fence::new("B", FenceKind::Virtual, geo());
        let mut on_laptop = a.clone();
        on_laptop.geometry.x = 40.0;
        on_laptop.rolled_up = true;
        c.layouts.push(saved(&[("GSM7787#A", D1), ("BOE1#L", D2)]));
        c.layouts.push(saved(&[("BOE1#L", D1)]));
        c.layouts[1].fences = vec![on_laptop, b.clone()];
        // On the big set: A renamed, B deleted, C created.
        a.title = "A2".into();
        let new = Fence::new("C", FenceKind::Virtual, geo());
        c.layouts[0].fences = vec![a.clone(), new.clone()];
        assert_eq!(c.carry_fences(0, 1, &[]).unplaced, vec![new.id]);
        let l = &c.layouts[1].fences;
        assert_eq!(
            l.iter().map(|f| f.id).collect::<Vec<_>>(),
            vec![a.id, new.id]
        );
        assert_eq!(
            (l[0].title.as_str(), l[0].geometry.x, l[0].rolled_up),
            ("A2", 40.0, true)
        );
        assert_eq!(l[1].geometry, new.geometry);
    }

    /// Docked at a side edge on one set, where it is rolled up to its strip, a fence is rolled up
    /// on the other set too, where it was open last; no longer docked, it is open there again.
    /// The spot is the one saved there, and what was rolled up or opened later counts.
    #[test]
    fn a_fence_docked_on_one_set_is_rolled_up_on_the_other() {
        let mut c = Config::default();
        let mut f = Fence::new("A", FenceKind::Virtual, geo());
        c.layouts.push(saved(&[("GSM7787#A", D1), ("BOE1#L", D2)]));
        c.layouts.push(saved(&[("BOE1#L", D1)]));
        c.layouts[0].fences = vec![f.clone()];
        f.geometry.x = 40.0;
        c.layouts[1].fences = vec![f];
        let mut go = |from: usize, dock: Option<HorizontalAnchor>, rolled: bool| {
            let f = &mut c.layouts[from].fences[0];
            (f.dock, f.dock_y, f.rolled_up) = (dock, 7.0, rolled);
            c.carry_fences(from, 1 - from, &[]);
            let f = &c.layouts[1 - from].fences[0];
            (f.geometry.x, f.dock, f.rolled_up)
        };
        let (left, x) = (Some(HorizontalAnchor::Left), geo().x);
        assert_eq!(go(0, left, true), (40.0, left, true));
        assert_eq!(go(1, None, false), (x, None, false));
        assert_eq!(go(0, None, true), (40.0, None, false));
        assert_eq!(go(1, left, true), (x, left, true));
        assert_eq!(go(0, left, false), (40.0, left, true));
    }

    /// Feedback #319: a notebook with an external monitor. What was arranged on the notebook's
    /// screen while the monitor was connected stays when it goes; the monitor's own fences take
    /// the spots the notebook alone saved, and go home when it is back.
    #[test]
    fn a_fence_on_a_monitor_that_is_as_it_was_keeps_its_spot() {
        let on = |f: &Fence, monitor: &str, x: f32, rolled: bool| {
            let mut f = f.clone();
            (f.geometry.monitor, f.geometry.x, f.rolled_up) = (monitor.into(), x, rolled);
            f
        };
        let [moved, made, away] =
            ["Moved", "Made", "Away"].map(|t| Fence::new(t, FenceKind::Virtual, geo()));
        let (notebook, external) = (monitor("BOE1#L", D1), monitor("GSM7787#A", D2));
        let mut c = Config::default();
        c.layouts.push(saved(&[("BOE1#L", D1)]));
        c.layouts.push(saved(&[("BOE1#L", D1), ("GSM7787#A", D2)]));
        // The notebook alone, as it was left: the external monitor's fence parked on it.
        c.layouts[0].fences = vec![
            on(&moved, "BOE1#L", 40.0, false),
            on(&away, "BOE1#L", 900.0, false),
        ];
        // With the monitor: one fence moved and rolled on the notebook, one made there.
        c.layouts[1].fences = vec![
            on(&moved, "BOE1#L", 500.0, true),
            on(&made, "BOE1#L", 40.0, false),
            on(&away, "GSM7787#A", 100.0, false),
        ];
        let gone = c.carry_fences(1, 0, std::slice::from_ref(&notebook));
        assert_eq!(
            (gone.stayed, gone.unplaced, gone.rearranged),
            (vec![moved.id, made.id], vec![], true)
        );
        let spot = |c: &Config, l: usize, id: FenceId| {
            let f = c.layouts[l].fences.iter().find(|f| f.id == id).unwrap();
            (f.geometry.monitor.clone(), f.geometry.x, f.rolled_up)
        };
        assert_eq!(spot(&c, 0, moved.id), ("BOE1#L".into(), 500.0, true));
        assert_eq!(spot(&c, 0, made.id), ("BOE1#L".into(), 40.0, false));
        assert_eq!(spot(&c, 0, away.id), ("BOE1#L".into(), 900.0, false));
        // The monitor is back: its fence goes home, the notebook's stay; nothing was arranged anew.
        let back = c.carry_fences(0, 1, &[notebook.clone(), external]);
        assert_eq!(
            (back.stayed, back.unplaced, back.rearranged),
            (vec![moved.id, made.id], vec![], false)
        );
        assert_eq!(spot(&c, 1, away.id), ("GSM7787#A".into(), 100.0, false));
        // The notebook at another scale is another screen: the spots saved for it there count.
        c.layouts[1].fences[0].geometry.x = 700.0;
        let scaled = WorkArea {
            dpi: 144,
            ..notebook
        };
        assert!(c.carry_fences(1, 0, &[scaled]).stayed.is_empty());
        assert_eq!(spot(&c, 0, moved.id), ("BOE1#L".into(), 500.0, true));
    }

    /// The edge a 向上展开 fence keeps belongs to its spot: rolled up at the bottom of the rect
    /// one set of monitors saved, open and hanging from its top edge in the other's. With the
    /// edge left behind, the rolled title row came back at the other end of the saved rect.
    #[test]
    fn a_carried_fence_takes_the_edge_its_spot_was_saved_with() {
        let at = |f: &Fence, monitor: &str, rolled: bool, anchored: bool| {
            let mut f = f.clone();
            (f.geometry.monitor, f.rolled_up, f.bottom_anchored) =
                (monitor.into(), rolled, anchored);
            f.expand_upward = true;
            f
        };
        let shelf = Fence::new("Shelf", FenceKind::Virtual, geo());
        let (notebook, external) = (monitor("BOE1#L", D1), monitor("GSM7787#A", D2));
        let mut c = Config::default();
        c.layouts.push(saved(&[("BOE1#L", D1)]));
        c.layouts.push(saved(&[("BOE1#L", D1), ("GSM7787#A", D2)]));
        c.layouts[0].fences = vec![at(&shelf, "BOE1#L", false, false)];
        c.layouts[1].fences = vec![at(&shelf, "GSM7787#A", true, true)];
        let spot = |c: &Config, l: usize| {
            let f = &c.layouts[l].fences[0];
            (f.geometry.monitor.clone(), f.rolled_up, f.bottom_anchored)
        };
        // The monitor comes: the fence goes to its taskbar, rolled up at the rect's bottom.
        c.carry_fences(0, 1, &[notebook.clone(), external]);
        assert_eq!(spot(&c, 1), ("GSM7787#A".into(), true, true));
        // It goes: open on the notebook, hanging from its top edge.
        c.carry_fences(1, 0, std::slice::from_ref(&notebook));
        assert_eq!(spot(&c, 0), ("BOE1#L".into(), false, false));
    }

    /// Fence review S7: 100 %, then a 150 % sign-in (squeezed spots), then a second monitor at
    /// 150 %, then both at 100 %. The new 100 % set takes the main monitor's spots from the first
    /// 100 % layout; a fence moved to the second monitor keeps that spot.
    #[test]
    fn a_new_set_takes_the_spots_of_the_same_monitor_at_the_same_scale() {
        let at = |id: &str, dpi: u32| WorkArea {
            dpi,
            ..monitor(id, D1)
        };
        let set = |monitors: &[WorkArea], fences: Vec<Fence>, shown: u64| Layout {
            fingerprint: monitors.iter().map(MonitorIdentity::of).collect(),
            fences,
            shown,
        };
        let on = |f: &Fence, monitor: &str, x: f32| {
            let mut f = f.clone();
            f.geometry.monitor = monitor.into();
            f.geometry.x = x;
            f
        };
        let media = Fence::new("Media", FenceKind::Virtual, geo());
        let locked = Fence::new("Locked", FenceKind::Virtual, geo());
        let mut c = Config::default();
        c.layouts.push(set(
            &[at("M1", 96)],
            vec![on(&media, "M1", 440.0), on(&locked, "M1", 40.0)],
            1,
        ));
        c.layouts.push(set(
            &[at("M1", 144)],
            vec![on(&media, "M1", 408.0), on(&locked, "M1", 30.0)],
            2,
        ));
        c.layouts.push(set(
            &[at("M1", 144), at("M2", 144)],
            vec![on(&media, "M1", 408.0), on(&locked, "M2", 200.0)],
            3,
        ));
        let now = [at("M1", 96), at("M2", 96)];
        c.layouts.push(set(&now, vec![], 0));
        assert_eq!(c.seed_layout(2, 3, &now), vec![(media.id, 0)]);
        assert!(c.carry_fences(2, 3, &now).unplaced.contains(&locked.id));
        let l = &c.layouts[3].fences;
        let x = |id: FenceId| l.iter().find(|f| f.id == id).map(|f| f.geometry.x);
        assert_eq!((x(media.id), x(locked.id)), (Some(440.0), Some(200.0)));
        // At the scale the last layout was shown at, its spots are the right ones already.
        let now = [at("M1", 144), at("M3", 96)];
        c.layouts.push(set(&now, vec![], 0));
        assert!(c.seed_layout(2, 4, &now).is_empty());
        // A layout that has the fence on another monitor gives it no spot here: the one shown
        // before it that has it on this monitor does.
        c.layouts[0].fences[0].geometry.monitor = "M9".into();
        let now = [at("M1", 96), at("M4", 96)];
        c.layouts.push(set(&now, vec![], 0));
        assert_eq!(c.seed_layout(2, 5, &now), vec![(media.id, 3)]);
    }

    /// 自由摆放: each monitor setup keeps its own icon cells, as Explorer keeps its icon
    /// positions per resolution; a setup that saved none starts from the one shown before.
    #[test]
    fn icon_cells_stay_with_their_monitor_setup() {
        let mut c = Config::default();
        let (x, y) = (Uuid::new_v4(), Uuid::new_v4());
        let mut inbox = Fence::new("桌面", FenceKind::Inbox, geo());
        inbox.free_placement = true;
        inbox.desktop_cells = BTreeMap::from([(x, [3, 1]), (y, [0, 0])]);
        let mut on_laptop = inbox.clone();
        on_laptop.desktop_cells = BTreeMap::from([(x, [1, 4])]);
        c.layouts.push(saved(&[("GSM7787#A", D1)]));
        c.layouts.push(saved(&[("BOE1#L", D1)]));
        c.layouts.push(saved(&[("BOE1#L", D2)]));
        c.layouts[0].fences = vec![inbox.clone()];
        c.layouts[1].fences = vec![on_laptop];
        let mut never_free = inbox.clone();
        never_free.desktop_cells.clear();
        c.layouts[2].fences = vec![never_free];
        c.carry_fences(0, 1, &[]);
        assert_eq!(
            c.layouts[1].fences[0].desktop_cells,
            BTreeMap::from([(x, [1, 4])])
        );
        c.carry_fences(0, 2, &[]);
        assert_eq!(c.layouts[2].fences[0].desktop_cells, inbox.desktop_cells);
    }

    #[test]
    fn merging_old_per_set_fences_loses_none() {
        let mut c = Config::default();
        let item = |id: ItemId, by: AssignedBy| ItemRef {
            item_id: id,
            manual_index: None,
            assigned_by: by,
        };
        let (x, y, z) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let mut inbox = Fence::new("桌面", FenceKind::Inbox, geo());
        inbox.items = vec![item(y, AssignedBy::Migration)];
        let mut a = Fence::new("A", FenceKind::Virtual, geo());
        a.items = vec![item(x, AssignedBy::Rule(Uuid::new_v4()))];
        let mut other_inbox = Fence::new("桌面", FenceKind::Inbox, geo());
        other_inbox.items = vec![item(x, AssignedBy::User)];
        let mut made_there = Fence::new("N", FenceKind::Virtual, geo());
        made_there.items = vec![
            item(y, AssignedBy::User),
            item(z, AssignedBy::Rule(Uuid::new_v4())),
        ];
        c.layouts.push(saved(&[("GSM7787#A", D1)]));
        c.layouts[0].fences = vec![inbox.clone(), a.clone()];
        c.layouts.push(saved(&[("BOE1#L", D1)]));
        c.layouts[1].fences = vec![other_inbox, a.clone(), made_there.clone()];
        c.merge_layout_fences(0);
        let l = &c.layouts[0];
        let ids: Vec<FenceId> = l.fences.iter().map(|f| f.id).collect();
        assert_eq!(ids, vec![inbox.id, a.id, made_there.id]);
        // Placed by hand there, only routed here: it goes where the hand put it.
        assert_eq!(c.fence_of_item(0, y), Some(made_there.id));
        // A second inbox is not added, and what this set routed stays.
        assert_eq!(c.fence_of_item(0, x), Some(a.id));
        assert_eq!(c.fence_of_item(0, z), None);
    }

    #[test]
    fn the_layout_shown_last_is_remembered() {
        let mut c = Config::default();
        c.layouts.push(saved(&[("A#1", D1)]));
        c.layouts.push(saved(&[("B#1", D1)]));
        assert_eq!(c.last_shown(), None);
        assert!(c.mark_shown(1));
        assert!(!c.mark_shown(1));
        assert_eq!(c.last_shown(), Some(1));
        assert!(c.mark_shown(0));
        assert_eq!(c.last_shown(), Some(0));
    }
}

#[cfg(test)]
mod namespace_key_tests {
    use super::*;

    #[test]
    fn namespace_keys_are_detected_after_normalization() {
        let bin = ItemKey::from_path("::{645FF040-5081-101B-9F08-00AA002F954E}");
        assert!(bin.is_namespace());
        assert_eq!(
            bin.as_path(),
            Some("::{645ff040-5081-101b-9f08-00aa002f954e}")
        );
        assert!(!ItemKey::from_path(r"C:\Users\me\Desktop\a.txt").is_namespace());
        assert!(!ItemKey::Pidl("AAAA".into()).is_namespace());
    }
}
