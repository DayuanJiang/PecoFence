//! Result shapes. Enumerations that the settings page already exposes as strings (`opacity`,
//! `layout`, `sort`, …) stay strings here, so `fence get` output can be fed straight back into
//! `fence set`.

use pecofence_core::NormGeometry;
use pecofence_core::rules::{Rule, Target, Unmatched};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A rectangle in physical pixels, virtual-screen coordinates (the primary monitor's top-left
/// is 0,0; monitors to the left have negative `x`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "describe", derive(schemars::JsonSchema))]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl From<pecofence_core::geometry::PxRect> for Rect {
    fn from(r: pecofence_core::geometry::PxRect) -> Self {
        Self {
            x: r.left,
            y: r.top,
            w: r.right - r.left,
            h: r.bottom - r.top,
        }
    }
}

impl From<Rect> for pecofence_core::geometry::PxRect {
    fn from(r: Rect) -> Self {
        Self {
            left: r.x,
            top: r.y,
            right: r.x + r.w,
            bottom: r.y + r.h,
        }
    }
}

impl Rect {
    /// Parses `x,y,w,h` (the CLI's `--rect` syntax).
    pub fn parse(text: &str) -> Result<Self, String> {
        let parts: Vec<&str> = text.split(',').map(str::trim).collect();
        if parts.len() != 4 {
            return Err(format!("expected x,y,w,h but got {text:?}"));
        }
        let mut n = [0i32; 4];
        for (i, p) in parts.iter().enumerate() {
            n[i] = p
                .parse()
                .map_err(|_| format!("{p:?} in {text:?} is not an integer"))?;
        }
        if n[2] <= 0 || n[3] <= 0 {
            return Err(format!("width and height must be positive in {text:?}"));
        }
        Ok(Self {
            x: n[0],
            y: n[1],
            w: n[2],
            h: n[3],
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "describe", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StatusDto {
    pub app_version: String,
    pub protocol: u32,
    pub pid: u32,
    /// `PECOFENCE_INSTANCE` of the answering process; `null` for the main instance.
    pub instance: Option<String>,
    pub config_path: String,
    pub fence_count: usize,
    pub item_count: usize,
    pub memory_mb: f64,
    /// `light` | `dark`.
    pub theme_mode: String,
    pub desktop_icons_hidden: bool,
    /// Per connected monitor (in `monitors.list` order), what the fence backdrops make of a
    /// live wallpaper (Wallpaper Engine, Lively) on it.
    #[serde(default)]
    pub live_wallpapers: Vec<LiveWallpaperDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "describe", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LiveWallpaperDto {
    /// Monitor device id (see `monitors.list`).
    pub monitor: String,
    /// `none`: no live wallpaper covers the monitor, the backdrops show the Windows wallpaper |
    /// `pending`: one does, but no capture of it has worked yet (the Windows wallpaper until
    /// then) | `captured`: the backdrops show its latest capture | `notCapturable`: it draws
    /// nothing a capture can read (Wallpaper Engine scenes, for one), so the backdrops show a
    /// neutral colour (Liquid Glass: a see-through pane of it).
    pub state: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "describe", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MonitorDto {
    /// Stable device id used by `fences.create{monitor}` / `fences.moveToMonitor`.
    pub id: String,
    /// Human label (model name or `\\.\DISPLAY1`).
    pub label: String,
    /// Full monitor rectangle including the taskbar.
    pub rect: Rect,
    /// Area fences may occupy.
    pub work_area: Rect,
    pub dpi: u32,
    pub primary: bool,
}

/// One Windows virtual desktop (Task View order).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "describe", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct VirtualDesktopDto {
    /// Explorer's id (`{GUID}`), what a fence's `virtualDesktops` holds.
    pub id: String,
    /// Position in Task View, from 1 (`fence set ... virtualDesktops 2`).
    pub number: usize,
    /// The name given in Task View, else `Desktop N` as Task View shows it.
    pub name: String,
    pub current: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "describe", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PortalDto {
    /// Folder the portal was created for.
    pub path: String,
    /// The subfolder the portal has been navigated into, if any: `items.list` shows its
    /// contents and `items.move` to the portal puts files there. Left out at `path` itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<String>,
    /// Double-clicking a subfolder navigates inside the portal instead of opening Explorer.
    pub navigate: bool,
    /// Folder glyph shown before the title.
    pub title_icon: bool,
}

/// 脚本栅栏: what a script fence runs and how its last run went.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "describe", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ScriptDto {
    pub path: String,
    pub interval_minutes: u32,
    /// `done` | `failed` | `timedOut` | `missing` | `unsupported` | `notStarted`; absent before
    /// the first run ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    /// What the last run printed (or its error), as the fence shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    /// Unix seconds when the last run ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run: Option<i64>,
    pub running: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "describe", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FenceDto {
    pub id: Uuid,
    pub title: String,
    /// `virtual` | `inbox` | `portal`.
    pub kind: String,
    /// 小工具 shown in place of items: `note` (便签与待办; its text is `noteText`). Absent for a
    /// fence that shows items.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// A note fence's text: one line per line, `[ ]` / `[x]` at the start of a to-do.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note_text: Option<String>,
    /// A script fence's script and its last run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<ScriptDto>,
    /// 智能栅栏: `{spec, source, total, shown, query}`: the saved search, where the last run's
    /// results came from (`everything`, `folder`, `needsEverything`, `waiting`), how many
    /// matched in all and are shown, and the Everything search sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "describe", schemars(with = "Option<serde_json::Value>"))]
    pub smart: Option<serde_json::Value>,
    /// 筛选: `{text, shown}` while the fence is filtered (runtime only): the typed text and
    /// how many items the fence shows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "describe", schemars(with = "Option<serde_json::Value>"))]
    pub filter: Option<serde_json::Value>,
    /// Expanded geometry in physical px (what `fences.setBounds` sets). A hosted tab reports its
    /// host's rect (the window it is shown in). `null` while the fence's monitor is disconnected.
    pub rect: Option<Rect>,
    /// The window as currently shown (only the title bar when rolled up); `null` for hosted
    /// tabs and disconnected monitors (「桌面」 arranged like the desktop, which is shown on a
    /// connected one then, reports its window).
    pub window_rect: Option<Rect>,
    /// Monitor device id (see `monitors.list`); a hosted tab reports its host's.
    pub monitor: String,
    pub monitor_connected: bool,
    /// Saved geometry: DIPs relative to the monitor's work area, plus the anchor edge.
    pub geometry: NormGeometry,
    pub rolled_up: bool,
    pub locked: bool,
    /// The bottom edge stays put when the fence rolls up, expands or changes height (a hosted
    /// tab reports its host's).
    #[serde(default)]
    pub expand_upward: bool,
    /// Whether pointer hover raises this window above normal windows while docked at the top.
    #[serde(default)]
    pub raise_on_hover: bool,
    #[serde(default)]
    pub keep_rolled_above_windows: bool,
    /// The side edge of its screen the fence is docked at, if any: `rect` lies flush with it,
    /// with the top of the strip that shows there and the size of the open fence;
    /// `windowRect` is what shows.
    #[serde(default)]
    pub dock: Option<pecofence_core::HorizontalAnchor>,
    /// The bottom edge is the one that stays put: an `expandUpward` fence that opened upward,
    /// or rolled up with its title row at the bottom of `rect` (`fence resize` keeps it).
    #[serde(default)]
    pub bottom_anchored: bool,
    pub item_count: usize,
    /// Set when this fence is shown as a tab inside another fence's window.
    pub tab_host: Option<Uuid>,
    /// Tabs hosted by this fence (strip order), empty when it is a plain window.
    pub tabs: Vec<Uuid>,
    /// Icon edge in DIPs: 24 to 128 in steps of 4.
    pub icon_size: u32,
    /// `compact` | `normal` | `loose`: the preset nearest to `spacingPx`.
    pub spacing: String,
    /// Icon spacing in DIPs, -12 to 32 in steps of 4: what the icon cell gains in width over
    /// `normal` (compact -12, loose 16).
    #[serde(default)]
    pub spacing_px: i32,
    /// `left` | `center` | `right`: where a row of icons that does not fill the width sits;
    /// `right` fills every row from the right edge (icons view).
    #[serde(default)]
    pub icon_align: String,
    pub auto_height: bool,
    pub exclude_from_quick_hide: bool,
    /// No window while it is empty (`windowRect` is `null` then); a tab or a host of tabs
    /// stays.
    #[serde(default)]
    pub hide_when_empty: bool,
    /// The inbox, and the fence made for another monitor's loose icons (it follows the inbox's
    /// switch): drawn like the Windows desktop, its icons down columns from the top-left of its
    /// monitor around the other fences (像桌面一样排列).
    #[serde(default)]
    pub desktop_layout: bool,
    /// The same fences, while `desktopLayout`: 自由摆放, each icon stays in the grid cell it is
    /// dropped in instead of standing down the columns in order (on in a new configuration).
    #[serde(default)]
    pub free_placement: bool,
    /// 自由摆放: the grid cell `[column, row]` of each icon (by item id) on these monitors,
    /// counted from the top-left of the work area.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub desktop_cells: std::collections::BTreeMap<Uuid, [u16; 2]>,
    /// `default` | `clear` | `solid` | `transparent`.
    pub opacity: String,
    /// `#RRGGBB` or `null`.
    pub tint: Option<String>,
    /// The tint washes only the title row.
    #[serde(default)]
    pub tint_title_only: bool,
    /// This fence's bar in a tab strip: `#RRGGBB`, or `null` = its tint.
    #[serde(default)]
    pub tab_color: Option<String>,
    /// `theme` | `tint` | `white` | `black` | `#RRGGBB`.
    pub title_color: String,
    /// `small` | `normal` | `large` | `extraLarge`.
    pub title_size: String,
    /// 文字大小 of a note or script fence: `small` | `normal` | `large` | `extraLarge`
    /// (`normal` for other fences; a clock's text follows the fence size).
    #[serde(default)]
    pub text_size: String,
    /// `default` (the global `rollUp.titleOnHover`) | `hover` | `always` | `never` (no title row,
    /// the pointer does not bring it).
    #[serde(default)]
    pub title_on_hover: String,
    /// A fully transparent fence (`opacity` `transparent`) stays transparent while the pointer
    /// is over it: no glass, and a title row hidden by `titleOnHover` stays hidden.
    #[serde(default)]
    pub transparent_on_hover: bool,
    /// `icons` | `list` | `details`.
    pub layout: String,
    /// `manual` | `name` | `type` | `date` | `size` | `openCount`.
    pub sort: String,
    pub reverse: bool,
    pub group_by_date: bool,
    /// Folders above files in any sorted order (not manual, not grouped by date).
    #[serde(default)]
    pub folders_first: bool,
    /// 图标融入背景 (the setting `icons.chameleon`) takes in this fence's icons.
    #[serde(default)]
    pub blend_icons: bool,
    /// Lines of the label under each icon in the icons layout, 0 to 3 (0: no labels).
    pub label_lines: u8,
    /// Regular fences: double-clicking a folder or a folder shortcut opens it inside the fence
    /// instead of File Explorer (off by default; a portal has `portal.navigate`).
    #[serde(default)]
    pub open_folders_inside: bool,
    /// The folder a virtual fence or the inbox shows in place of its own icons (one
    /// double-clicked in it, or a subfolder of that); `null` when it shows its icons and for
    /// portals. Runtime only: `itemCount`, `items.list`, `items.move` and the item events keep
    /// to the fence's own icons meanwhile.
    #[serde(default)]
    pub opened_folder: Option<String>,
    /// The virtual desktops (ids, see `virtualDesktops.list`) its window shows on; empty = every
    /// desktop. A tab reports its window's.
    #[serde(default)]
    pub virtual_desktops: Vec<String>,
    /// Its window shows on the current virtual desktop (false: hidden until a switch there).
    #[serde(default = "super::default_true")]
    pub on_current_desktop: bool,
    pub portal: Option<PortalDto>,
    /// How the items fit the window; `null` for a tab that is not the one currently shown and
    /// for fences without a window (disconnected monitor).
    #[serde(default)]
    pub fit: Option<FitDto>,
}

/// Whether a fence's items fit its window at the current width, icon size and spacing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "describe", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FitDto {
    /// Icon columns at the current width (1 in the list and details layouts).
    pub columns: usize,
    /// Rows of items (date-group headers not counted).
    pub rows: usize,
    /// Window height in physical px that shows every item without scrolling, capped at the
    /// bottom of the work area (what `fence fit` sets).
    pub fitting_height: i32,
    /// The expanded height is shorter than the content: the fence scrolls.
    pub overflow: bool,
}

/// A geometry the app changed on its own after a request: `fences.setBounds` with auto height,
/// or an option (`iconSize`, `spacing`, `spacingPx`, `layout`, `labelLines`) that snaps the window
/// to whole icon columns and rows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "describe", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AdjustedDto {
    /// The rect that was asked for (`fences.setBounds`) or the one before the option changed.
    pub requested: Rect,
    /// The window's rect now (expanded height).
    pub applied: Rect,
    /// `autoHeight` (the height follows the content) | `cellSnap` (whole columns / rows).
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "describe", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ItemDto {
    pub id: Uuid,
    /// Display name as shown under the icon (usually without the extension).
    pub name: String,
    /// File name with extension (`Report.pdf`, `Steam.lnk`); the display name for namespace items.
    pub file_name: String,
    /// Full path; `null` for shell namespace items.
    pub path: Option<String>,
    pub is_folder: bool,
    /// Category by the same tests the `type` rule condition uses: `folders` | `programs` |
    /// `installers` | `shortcuts` | `documents` | `images` | `music` | `video` | `archives`;
    /// `namespace` for This PC / Recycle Bin and friends; `other` when no category fits.
    pub kind: String,
    /// Lower-case extension with the dot (`.pdf`), empty for folders and namespace items.
    pub ext: String,
    /// Bytes (0 for folders).
    pub size: u64,
    /// Last write time, Unix seconds (`null` when unknown).
    pub modified: Option<i64>,
    /// Creation time, Unix seconds (`null` when the file cannot be read right now).
    pub created: Option<i64>,
    /// Launches from a fence since PecoFence started tracking the item.
    pub open_count: u32,
    /// Unix seconds of the last launch from a fence (`null` = never).
    pub last_opened: Option<i64>,
    /// Resolved target of a `.lnk` (path) or `.url` (URL); `null` otherwise.
    pub shortcut_target: Option<String>,
    /// Command-line arguments of a `.lnk` (`null` when it has none).
    #[serde(default)]
    pub shortcut_arguments: Option<String>,
    /// Where a file of a cloud folder (OneDrive) is: `online` (only online), `here` (on this
    /// PC), `kept` (always kept on this PC); `null` for any other file, and for a folder
    /// whose attributes do not say.
    #[serde(default)]
    pub cloud: Option<String>,
    pub fence: Uuid,
    pub fence_title: String,
    /// `user` | `rule` | `migration` | `portal` (folder portal contents are not assigned).
    pub assigned_by: String,
    /// Name of the rule that filed the item (`assignedBy == "rule"`), or its id when the rule
    /// has since been deleted; `null` otherwise.
    pub rule: Option<String>,
}

/// One move `rules.apply` would make (`dryRun: true`) or made.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "describe", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlannedMoveDto {
    pub item: Uuid,
    pub name: String,
    pub path: Option<String>,
    pub from: Uuid,
    pub from_title: String,
    pub to: Uuid,
    pub to_title: String,
    /// The matching rule; `null` when the item goes to the default target.
    pub rule: Option<Uuid>,
    pub rule_name: Option<String>,
}

/// One entry of `items.planMove`: what `items.move` would do with an item.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "describe", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ItemMovePlanDto {
    pub item: Uuid,
    pub name: String,
    pub path: Option<String>,
    pub from: Uuid,
    pub from_title: String,
    /// `membership` (the icon changes fence, the file stays) | `fileMove` (a real move on disk:
    /// a folder portal on either side) | `none` (already there) | `skip` (see `reason`).
    pub action: String,
    /// Where the file ends up for a `fileMove`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destination: Option<String>,
    /// Why the item would stay: `exists` (the destination already has a file of that name;
    /// `items.move` skips it instead of opening Explorer's replace dialog), `notAFile` (This
    /// PC, Recycle Bin and friends cannot go into a folder) or `unsupported` (not a desktop
    /// item, or the desktop folder a portal item would go to cannot be resolved).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Names `events.subscribe` can emit; `heartbeat` keeps an idle subscription alive.
pub const EVENT_NAMES: &[&str] = &[
    "item.added",
    "item.removed",
    "item.moved",
    "fence.created",
    "fence.deleted",
    "fence.changed",
    "heartbeat",
];

/// Seconds between `heartbeat` events on an otherwise quiet subscription.
pub const EVENT_HEARTBEAT_SECS: u64 = 30;

/// One line of an `events.subscribe` stream (the `result` of an `ok` response).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "describe", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EventDto {
    /// Increases by one per event on this subscription (gaps mean the client missed nothing;
    /// the stream is never trimmed).
    pub seq: u64,
    /// Unix seconds.
    pub ts: i64,
    /// One of [`EVENT_NAMES`].
    pub event: String,
    /// `item.*` events: the item as it is now (`item.removed`: as it was last seen).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<ItemDto>,
    /// `item.moved`: the fence the item left.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_title: Option<String>,
    /// `fence.*` events: the fence as it is now (`fence.deleted`: as it was last seen).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fence: Option<FenceDto>,
    /// `fence.changed`: the `FenceDto` fields whose value changed (`title`, `rect`, `rolledUp`, …).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "describe", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SnapshotDto {
    pub id: Uuid,
    pub name: String,
    /// Unix seconds.
    pub ts: i64,
    /// Fences of the layout for the current monitor set (the ones `fences.list` would show
    /// after a restore); the first layout's when none matches.
    pub fence_count: usize,
}

/// A fence that `snapshots.planRestore` lists as added, removed, moved or updated.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "describe", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SnapshotFenceDto {
    pub id: Uuid,
    /// The title after the restore (a removed fence's title now).
    pub title: String,
    /// `moved`: the saved rectangle now and after the restore (physical px; a tab's own, kept
    /// for when it is split out again).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Rect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Rect>,
    /// `updated`: the saved fields that change besides the position, as `config export`
    /// names them (`title`, `rolledUp`, `items`, `appearance`, `tabHost`, ...).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<String>,
}

/// A daily configuration backup kept beside `config.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "describe", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BackupDto {
    /// Full path; pass it verbatim to `backups.restore`.
    pub path: String,
    /// File stem (`2026-09-24`).
    pub name: String,
}

/// One rule plus its position and the resolved target title.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "describe", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RuleEntry {
    pub index: usize,
    #[serde(flatten)]
    pub rule: Rule,
    /// Title of the target fence (`null` for the inbox).
    pub target_title: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "describe", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RuleListDto {
    pub default_target: Target,
    /// New desktop items are filed automatically.
    pub keep_updated: bool,
    /// Where applying the rules puts an item already in a fence that no rule matches.
    pub unmatched: Unmatched,
    pub list: Vec<RuleEntry>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_parses_and_converts() {
        let r = Rect::parse(" 10, 20 ,300,200").unwrap();
        assert_eq!(
            r,
            Rect {
                x: 10,
                y: 20,
                w: 300,
                h: 200
            }
        );
        let px: pecofence_core::geometry::PxRect = r.into();
        assert_eq!((px.left, px.top, px.right, px.bottom), (10, 20, 310, 220));
        assert_eq!(Rect::from(px), r);
        assert!(Rect::parse("1,2,3").is_err());
        assert!(Rect::parse("1,2,0,3").is_err());
        assert!(Rect::parse("a,2,3,4").is_err());
    }
}
