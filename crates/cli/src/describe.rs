//! `describe`: a self-contained catalog for agents, generated without talking to the app.

use pecofence_ipc::schema::{SCHEMA_NAMES, schema};
use pecofence_ipc::{ErrorCode, IpcError, PROTOCOL_VERSION};
use serde_json::{Value, json};

#[cfg(test)]
use pecofence_ipc::Method;

/// One CLI leaf: command, wire method (`None` for client-only commands), summary, example.
pub struct Entry {
    pub command: &'static str,
    pub method: Option<&'static str>,
    pub summary: &'static str,
    pub example: &'static str,
}

macro_rules! entry {
    ($command:literal, $method:expr, $summary:literal, $example:literal) => {
        Entry {
            command: $command,
            method: $method,
            summary: $summary,
            example: $example,
        }
    };
}

pub const COMMANDS: &[Entry] = &[
    entry!(
        "status",
        Some("status.get"),
        "App version, pid, config path, counters; the is-it-running probe",
        "pecofence-cli status"
    ),
    entry!(
        "monitor list",
        Some("monitors.list"),
        "Connected monitors: id, rect, workArea, dpi, primary",
        "pecofence-cli monitor list"
    ),
    entry!(
        "virtual-desktop list",
        Some("virtualDesktops.list"),
        "Windows virtual desktops in Task View order: id, number, name, current",
        "pecofence-cli virtual-desktop list"
    ),
    entry!(
        "describe",
        None,
        "This catalog; --schema <Name> prints a JSON Schema (offline)",
        "pecofence-cli describe --schema Settings"
    ),
    entry!(
        "skill",
        None,
        "Print the bundled SKILL.md for coding agents (offline)",
        "pecofence-cli skill"
    ),
    entry!(
        "fence list",
        Some("fences.list"),
        "Fences of the active layout with geometry and options",
        "pecofence-cli fence list"
    ),
    entry!(
        "fence get",
        Some("fences.get"),
        "One fence",
        "pecofence-cli fence get Work"
    ),
    entry!(
        "fence create",
        Some("fences.create"),
        "New virtual fence (--rect, --monitor, or --below/--above/--right-of/--left-of FENCE [--size W,H]), folder portal (--portal DIR, --title optional) or tool fence (--tool note [--text TEXT], --tool clock, --script plugin:ID, or --script FILE for a script fence, which is deprecated: write a plugin for something new)",
        "pecofence-cli fence create --title Work --rect 100,100,600,400"
    ),
    entry!(
        "fence delete",
        Some("fences.delete"),
        "Delete; items go back to the desktop fence, rules targeting it are removed",
        "pecofence-cli fence delete Temp"
    ),
    entry!(
        "fence rename",
        Some("fences.rename"),
        "Rename",
        "pecofence-cli fence rename Work Projects"
    ),
    entry!(
        "fence refresh",
        Some("fences.refresh"),
        "Script fences: run the script now (a streaming script starts again)",
        "pecofence-cli fence refresh Weather"
    ),
    entry!(
        "fence open-folder",
        Some("fences.openFolder"),
        "Show a folder inside the fence: a subfolder of a folder fence, or any folder in a fence of icons (runtime only)",
        "pecofence-cli fence open-folder Projects 2026"
    ),
    entry!(
        "fence up",
        Some("fences.up"),
        "One folder up in a fence that shows a folder (Backspace, the mouse's back button)",
        "pecofence-cli fence up Projects"
    ),
    entry!(
        "fence forward",
        Some("fences.forward"),
        "Back into the folder the last fence up left (the mouse's forward button)",
        "pecofence-cli fence forward Projects"
    ),
    entry!(
        "fence move",
        Some("fences.setBounds"),
        "--rect or --x/--y (fences.setBounds), or --monitor (fences.moveToMonitor)",
        "pecofence-cli fence move Work --x 1200 --y 80"
    ),
    entry!(
        "fence fit",
        Some("fences.fit"),
        "Height that shows every item without scrolling (fit.fittingHeight of fence get); a tab resizes its host",
        "pecofence-cli fence fit Tools"
    ),
    entry!(
        "fence resize",
        Some("fences.setBounds"),
        "--w and/or --h, position kept",
        "pecofence-cli fence resize Work --w 800"
    ),
    entry!(
        "fence set",
        Some("fences.setOption"),
        "Per-fence option (--string forces text); --all applies to every fence one by one, skipping hosted tabs",
        "pecofence-cli fence set Work layout list"
    ),
    entry!(
        "fence roll",
        Some("fences.roll"),
        "Roll up to the title bar (rolled=true); --all",
        "pecofence-cli fence roll Work"
    ),
    entry!(
        "fence unroll",
        Some("fences.roll"),
        "Expand (rolled=false); --all",
        "pecofence-cli fence unroll --all"
    ),
    entry!(
        "fence dock-top",
        Some("fences.dockTop"),
        "Dock to the top edge of its monitor",
        "pecofence-cli fence dock-top Work"
    ),
    entry!(
        "fence merge",
        Some("fences.merge"),
        "Merge into another fence as a tab",
        "pecofence-cli fence merge Games --into Work"
    ),
    entry!(
        "fence detach",
        Some("fences.detach"),
        "Split a tab into its own window",
        "pecofence-cli fence detach Games"
    ),
    entry!(
        "fence hide-all",
        Some("fences.setVisible"),
        "Quick-hide every fence (visible=false)",
        "pecofence-cli fence hide-all"
    ),
    entry!(
        "fence show-all",
        Some("fences.setVisible"),
        "Show every fence (visible=true)",
        "pecofence-cli fence show-all"
    ),
    entry!(
        "fence open-options",
        Some("fences.openOptions"),
        "Open the Settings window on the fence's options page",
        "pecofence-cli fence open-options Work"
    ),
    entry!(
        "item list",
        Some("items.list"),
        "Items of every fence or of --fence, with kind/ext/size/modified/created/openCount/lastOpened/shortcutTarget/shortcutArguments; --kind/--ext filter client-side",
        "pecofence-cli item list --fence Work"
    ),
    entry!(
        "item rename",
        Some("items.rename"),
        "Rename the file behind an item on disk; keeps the extension unless --keep-ext false",
        "pecofence-cli item rename \"C:\\Users\\me\\Desktop\\IMG_2031.pdf\" \"2026-09 electricity bill\""
    ),
    entry!(
        "item move",
        Some("items.move"),
        "Move items (id, path, or name) or --glob matches into --to; into/out of a folder portal moves real files (--glob skips portal items unless --from names the portal); --dry-run (items.planMove) lists action/destination/skip per item",
        "pecofence-cli item move --glob \"*.pdf\" --to Docs"
    ),
    entry!(
        "settings get",
        Some("settings.get"),
        "Whole Settings or one dotted camelCase path",
        "pecofence-cli settings get peek.enabled"
    ),
    entry!(
        "settings set",
        Some("settings.patch"),
        "Set one value (JSON or text; --string forces text)",
        "pecofence-cli settings set peek.enabled false"
    ),
    entry!(
        "settings open-ui",
        Some("settings.openUi"),
        "Open the Settings window",
        "pecofence-cli settings open-ui"
    ),
    entry!(
        "rule list",
        Some("rules.get"),
        "Rules in order with defaultTarget and keepUpdated",
        "pecofence-cli rule list"
    ),
    entry!(
        "rule add",
        Some("rules.add"),
        "Add a rule from --ext/--type/--name-*/--glob/--folders-only/--files-only/--plain-files/--from-web/--json",
        "pecofence-cli rule add --name PDFs --ext pdf --to Docs"
    ),
    entry!(
        "rule remove",
        Some("rules.remove"),
        "Remove by id, index, or name",
        "pecofence-cli rule remove PDFs"
    ),
    entry!(
        "rule enable",
        Some("rules.enable"),
        "Enable (enabled=true)",
        "pecofence-cli rule enable 0"
    ),
    entry!(
        "rule disable",
        Some("rules.enable"),
        "Disable (enabled=false)",
        "pecofence-cli rule disable PDFs"
    ),
    entry!(
        "rule move",
        Some("rules.move"),
        "Reorder to a 0-based index",
        "pecofence-cli rule move PDFs --to 0"
    ),
    entry!(
        "rule import",
        Some("rules.set"),
        "Replace the whole rule set from a RuleSet JSON file or stdin (-)",
        "pecofence-cli rule import rules.json"
    ),
    entry!(
        "rule apply",
        Some("rules.apply"),
        "Re-file every desktop item through the rules now (auto snapshot when something moves); --dry-run lists the moves without making them",
        "pecofence-cli rule apply --dry-run"
    ),
    entry!(
        "plugin list",
        Some("plugins.list"),
        "Installed plugins: id, name, version, hasMethods",
        "pecofence-cli plugin list"
    ),
    entry!(
        "plugin describe",
        Some("plugins.describe"),
        "A plugin's methods: description, inputSchema, outputSchema, mutates",
        "pecofence-cli plugin describe todo"
    ),
    entry!(
        "plugin call",
        Some("plugins.call"),
        "Call a method on a fence of the plugin; the arguments with --json or --stdin (UTF-8), the plugin's result on stdout",
        "'{\"text\":\"Pay the rent\"}' | pecofence-cli plugin call todo add --fence Work --stdin"
    ),
    entry!(
        "snapshot list",
        Some("snapshots.list"),
        "Saved layout snapshots",
        "pecofence-cli snapshot list"
    ),
    entry!(
        "snapshot save",
        Some("snapshots.save"),
        "Save the current fence layout; keep the returned snapshot.id for restore",
        "pecofence-cli snapshot save before-cleanup"
    ),
    entry!(
        "snapshot restore",
        Some("snapshots.restore"),
        "Restore by id (names only while unique); the current layout is snapshotted first; --dry-run (snapshots.planRestore) lists the fences it would add, remove, move or update",
        "pecofence-cli snapshot restore 3f9c2a1e --dry-run"
    ),
    entry!(
        "snapshot delete",
        Some("snapshots.delete"),
        "Delete a snapshot by id (or unique name)",
        "pecofence-cli snapshot delete 3f9c2a1e"
    ),
    entry!(
        "config export",
        Some("config.export"),
        "Write the whole configuration to an absolute JSON path (overwrites)",
        "pecofence-cli config export C:\\Users\\me\\Desktop\\pecofence.json"
    ),
    entry!(
        "config import",
        Some("config.import"),
        "Replace the configuration from a JSON file; the current layout is snapshotted first",
        "pecofence-cli config import C:\\Users\\me\\Desktop\\pecofence.json"
    ),
    entry!(
        "config check",
        None,
        "Validate a config.json / export file offline: parse like the app, then lint rule targets, portal folders, tabs, $schema (exit 1 on errors)",
        "pecofence-cli config check C:\\Users\\me\\Desktop\\pecofence.json"
    ),
    entry!(
        "backup list",
        Some("backups.list"),
        "Daily config backups the app keeps (path, name), newest first",
        "pecofence-cli backup list"
    ),
    entry!(
        "backup restore",
        Some("backups.restore"),
        "Restore a backup by the exact path from `backup list`; the current layout is snapshotted first",
        "pecofence-cli backup restore C:\\Users\\me\\AppData\\Roaming\\PecoFence\\backups\\2026-09-23.json"
    ),
    entry!(
        "peek start",
        Some("peek.start"),
        "Float every fence above other windows; --search <TEXT> (peek.search) opens its search box with the text, as if typed",
        "pecofence-cli peek start --search invoice"
    ),
    entry!(
        "peek end",
        Some("peek.end"),
        "End Peek",
        "pecofence-cli peek end"
    ),
    entry!(
        "windows-desktop start",
        Some("windowsDesktop.start"),
        "Hide every fence and show the Windows desktop icons PecoFence hid, until windows-desktop end (not saved; a quit leaves the icons shown, as always)",
        "pecofence-cli windows-desktop start"
    ),
    entry!(
        "windows-desktop end",
        Some("windowsDesktop.end"),
        "Show the fences and hide the Windows desktop icons again",
        "pecofence-cli windows-desktop end"
    ),
    entry!(
        "watch",
        Some("events.subscribe"),
        "Stream EventDto JSON lines (item.added/removed/moved, fence.created/deleted/changed) until Ctrl+C; --fence/--events filter, --once exits after the first",
        "pecofence-cli watch --fence inbox --once"
    ),
    entry!(
        "log",
        None,
        "Print the tail of the app's log as text (not JSON); -f follows, -n lines",
        "pecofence-cli log -n 100"
    ),
    entry!(
        "paths",
        None,
        "Where PecoFence keeps config.json, backups, the log and crash dumps (offline; asks a running instance first)",
        "pecofence-cli paths"
    ),
];

/// Methods reachable only through a flag of a command listed above.
#[cfg(test)]
const EXTRA_METHODS: &[&str] = &[
    "fences.moveToMonitor",
    "items.planMove",
    "snapshots.planRestore",
    // `peek start --search`.
    "peek.search",
];

pub const ERROR_CODES: &[(ErrorCode, &str)] = &[
    (ErrorCode::PluginNotFound, "Plugin is not installed"),
    (ErrorCode::PluginMethodNotFound, "Method is not declared"),
    (
        ErrorCode::PluginFenceMismatch,
        "Fence runs a different plugin",
    ),
    (
        ErrorCode::PluginNotReady,
        "Target runtime or handler is unavailable",
    ),
    (
        ErrorCode::PluginRuntimeGone,
        "Target runtime closed or changed",
    ),
    (
        ErrorCode::PluginError,
        "Handler rejected the call; details.pluginCode is the plugin's code",
    ),
    (
        ErrorCode::NotRunning,
        "No PecoFence instance is listening (exit 3)",
    ),
    (
        ErrorCode::Timeout,
        "No reply within --timeout; the app is probably inside a menu or dialog (exit 4)",
    ),
    (
        ErrorCode::Busy,
        "Too many concurrent CLI connections; retry",
    ),
    (
        ErrorCode::Usage,
        "Malformed request, unknown method, missing or mistyped parameter (exit 2)",
    ),
    (
        ErrorCode::VersionMismatch,
        "CLI and app speak different protocol versions; update both",
    ),
    (ErrorCode::FenceNotFound, "No fence matches the selector"),
    (
        ErrorCode::AmbiguousFence,
        "Several fences match; details.candidates lists them",
    ),
    (
        ErrorCode::ItemNotFound,
        "No item matches the id, path, name, or glob",
    ),
    (
        ErrorCode::AmbiguousItem,
        "Several items share that display name; use the path or id",
    ),
    (
        ErrorCode::RuleNotFound,
        "No rule matches the id, index, or name",
    ),
    (
        ErrorCode::SnapshotNotFound,
        "No snapshot matches the id or name",
    ),
    (
        ErrorCode::InvalidValue,
        "Parameter out of range or not one of details.allowed",
    ),
    (
        ErrorCode::InvalidPath,
        "settings path does not exist in Settings",
    ),
    (
        ErrorCode::ValidationFailed,
        "The patched object did not deserialize; details.expected",
    ),
    (
        ErrorCode::LimitReached,
        "Maximum number of fences or snapshots reached",
    ),
    (
        ErrorCode::Unsupported,
        "Operation does not apply to this target (inbox fence, hosted tab)",
    ),
    (
        ErrorCode::Internal,
        "Unexpected failure in the app or the transport",
    ),
];

pub const NOTES: &[&str] = &[
    "Output is JSON only: the result on stdout, {\"error\":{code,message,hint?,details?}} on stderr. Pretty on a terminal, one line otherwise (--pretty/--compact). --fields id,title,rect.w keeps only those keys (lists element-wise; no jq needed); --ascii writes non-ASCII as \\uXXXX for readers that decode stdout with a legacy code page (Python, Windows PowerShell 5).",
    "Exit codes: 0 ok, 1 the app returned an error (or part of a --all/--glob batch failed), 2 usage, 3 not running, 4 timeout.",
    "Coordinates are physical pixels in virtual-screen space (primary monitor top-left = 0,0; monitors to the left are negative).",
    "Mutations return {changed:bool, ...}; changed:false means the state was already as requested and is not an error. fence delete (with items), rules.apply (when it moves something) and snapshot restore take an automatic layout snapshot first and add snapshotId; settings and rules are not covered by snapshots.",
    "Fence selectors: id, unique id prefix (>=6 hex), or title (exact, then unique substring); `inbox` always means the desktop fence (kind == \"inbox\" in fence list), whatever its title. Rules: id, 0-based index, or name. Snapshots: id, unique id prefix, or name (fails with snapshot_not_found when several share it; use snapshot.id from snapshot save).",
    "Folder portals show real files: item move into or out of a portal is an Explorer file move (undo with Ctrl+Z on the desktop or in a fence; snapshots do not revert it). item move --glob without --from skips portal items; pass --from <portal> to include them. A virtual fence or the inbox can show a folder opened in it by a double-click (openFoldersInside); fence get reports it as openedFolder, while item list, item move --to and watch keep seeing the fence's own icons (membership only, no file moves).",
    "Shell quoting: values starting with #, [ or * or containing spaces need quotes (Git Bash treats #ff8800 as a comment): fence set Work tint \"#ff8800\" or tint '\"#ff8800\"'. Negative numbers work bare: fence move Work --x -1800.",
    "Geometry: a hosted tab reports its host's rect and windowRect null. fence get .fit {columns, rows, fittingHeight, overflow} says whether the items fit (fence fit applies fittingHeight). When the app changes a rect on its own (autoHeight after setBounds; iconSize/spacing/spacingPx/layout/labelLines snapping to whole columns and rows) the reply carries adjusted {requested, applied, reason}.",
    "Settings paths are dotted camelCase (peek.enabled, peek.customHotkey (\"Ctrl+Shift+F\"), windowsDesktopHotkey (\"Ctrl+Alt+D\", null = none), quickHide.enabled, rollUp.hoverPeek, rollUp.hoverSpeed (fast|normal|slow: the hover delay before a rolled fence expands and before rollUp.switchTabOnHover switches tabs), rollUp.rollSpeed (instant|fast|normal: how long the animation of a fence that opens or rolls up takes; instant = none, normal = twice as long as fast; fast by default), rollUp.dockWaitMs (0 to 2000: how long the pointer rests on the strip of a fence docked at the side of the screen before it slides out), rollUp.dockSlideMs (50 to 1000: how long it slides), snapping.gapPx (0 to 64; 0.5 = one screen pixel at every scale), iconSize, newFences (the look and layout every new fence starts with, kept from one fence on the settings page; null = the built-in ones), theme, themeStyle, customTheme (a ready-made theme: builtin:solid, builtin:frosted, builtin:warm or builtin:midnight; or a theme file in the themes folder next to config.json, by name; null = the style of themeStyle), fenceCorners (栅栏圆角: 0..28|square|followTheme; a number = the radius of every fence's corners in DIPs, whatever the theme, square = 0, followTheme = the theme's own corners; 8 by default), labelSize (图标名称字号: small|normal|large|extraLarge, the size of the item names in every fence; normal by default), idleOpacity (0.1 to 1: a fence nobody uses fades to this strength and comes back under the pointer; 1 = never, the default), hideRealIcons, keepIconsHidden, featureTips (功能提示: one-time tips when a feature would help; on by default), showTrayIcon (显示托盘图标: false takes the icon out of the taskbar's notification area, settings open-ui or a second start of PecoFence opens the settings then; on by default), autoCheckUpdates (自动检查更新: the installer and ZIP editions look for a new version once a day; on by default), usageStats (发送使用统计: usage statistics, see docs/USAGE_STATS.md; on by default), liveWallpaper.realtime (动态壁纸实时渲染: Liquid Glass fences show a live wallpaper as it plays, where Windows lets its window be read (Windows 11 26H2); off by default) and liveWallpaper.fps (15|30|60: how often a second they take its newest frame; 30 by default), autostart, icons.chameleon, tools.enabled (小工具: note, clock and script fences; on by default), tools.clockSeconds|dialogJump|everything (false by default; tools.everything lets Peek's search find files on the whole computer), peek.doubleCtrl (true = Peek opens by pressing Ctrl twice instead of the shortcut; setting a shortcut turns it off), peek.showSearch (打开速览时显示搜索框: true, the default, = Peek opens with its empty search box; false = the box comes with the first letter typed), perDesktopFences (true = a new fence shows only on the current Windows virtual desktop)); see describe --schema Settings.",
    "fence set props: title (or fence rename), iconSize 24-128 in steps of 4 (the fence menu offers 32|48|64|96), spacing compact|normal|loose, spacingPx -12..32 in steps of 4 (DIPs added to the cell width; compact = -12, normal = 0, loose = 16; fence get reports both, spacing naming the nearest preset), iconAlign left|center|right (center: a row of icons that does not fill the width, the last one too, sits in the middle; right: every row fills from the right edge, the first icon at the right; icons view only), autoHeight, locked, expandUpward (opens upward from its title row where it fits above it, else downward; opened upward, the row stays where it is, along the bottom edge of the fence, with the icons above it; set on an open fence, the row goes to the bottom at once and the fence keeps its rect; fence get's bottomAnchored says which edge stays put), raiseOnHover (off by default: a rolled-up fence temporarily appears above normal windows while the pointer's hover holds it open, without taking keyboard focus, and goes back under them when it rolls up; until 0.5.6 only for a fence docked at the top), keepRolledAboveWindows (default false; keep a rolled edge fence above normal windows), dock left|right|none (none by default: the fence goes to that edge of its screen and rolls up to a strip with its name there, beside which a hover or a click opens it; rect's y is the strip's; docking switches raiseOnHover on, ending it switches that off; fence move to a place off the edge, fence dock-top and none end it), excludeFromQuickHide, opacity default|clear|solid|transparent, tint \"#RRGGBB\"|null, tintTitleOnly (the tint washes only the title row), tabColor \"#RRGGBB\"|null (the bar under a tab; null = its tint), titleColor theme|tint|white|black|\"#RRGGBB\", titleSize small|normal|large|extraLarge, textSize small|normal|large|extraLarge (note and script fences: their text, check boxes and clickable rows; a clock's text follows the fence size), titleOnHover default|hover|always|never (default follows rollUp.titleOnHover; never: the open fence has no title row, its content starts at its top edge and that edge moves it; rolled up it is its title row; tabs along the top keep the row's place), transparentOnHover (with opacity transparent: no glass and no hidden title row while the pointer is over the fence), layout icons|list|details, sort manual|name|type|date|size|openCount, reverse, groupByDate, foldersFirst (folders above files when sorted), blendIcons (false: icons.chameleon leaves this fence out), labelLines 0|1|2|3 (lines of the label under each icon; 0 = no labels), openFoldersInside (regular fences: a double-clicked folder or folder shortcut opens inside the fence; off by default), portalNavigate (portals: a double-clicked subfolder opens inside), portalTitleIcon, hideWhenEmpty (no window while the fence is empty; a tab or a host of tabs stays), desktopLayout (inbox only: drawn like the Windows desktop, icons down columns from the top-left of its monitor around the other fences), freePlacement (inbox only, while desktopLayout: an icon stays in the grid cell it is dropped in, as on a Windows desktop without auto arrange; with no cells saved yet the icons start at their places on the Windows desktop; new icons take the first free cell down the columns; fence get's desktopCells gives each icon's [column, row] on these monitors); note fences: noteText (the whole text; lines starting with [ ] or [x] are to-dos); script fences: scriptPath (full path; runs it at once), scriptInterval 1..1440 minutes; virtualDesktops all|current|<desktop numbers, names or ids, comma-separated> (the window shows only on those Windows virtual desktops and fades out on the others; all = every desktop; a window with tabs shares one choice; not the inbox; fence get reports the ids and onCurrentDesktop). --string keeps numeric-looking text (title 2024) a string.",
    "The app must be running; the CLI never edits config.json. --instance <name> only addresses a test instance started with PECOFENCE_INSTANCE=<name>. Offline exceptions: describe, skill, paths, log, config check.",
    "watch streams one EventDto per line (describe --schema EventDto) and never returns by itself; use --once from scripts (wait for one event, then run a batch such as item list + item move). Heartbeats every 30 s are hidden unless --heartbeat. item list carries kind/ext/size/modified/created/openCount/lastOpened/shortcutTarget so most items can be sorted without opening them. items.move of 20+ desktop items takes an automatic snapshot (snapshotId); with a portal on either side it replies fileMove: true and the files arrive a moment later; names that already exist at the destination are skipped (skipped[], warning) instead of opening Explorer's replace dialog.",
];

pub fn catalog() -> Value {
    let commands: Vec<Value> = COMMANDS
        .iter()
        .map(|e| {
            json!({
                "command": e.command,
                "method": e.method,
                "summary": e.summary,
                "example": e.example,
            })
        })
        .collect();
    let error_codes: Vec<Value> = ERROR_CODES
        .iter()
        .map(|(code, meaning)| json!({ "code": code, "exitCode": code.exit_code(), "meaning": meaning }))
        .collect();
    json!({
        "cli": env!("CARGO_PKG_VERSION"),
        "protocol": PROTOCOL_VERSION,
        "exitCodes": {
            "0": "success",
            "1": "the app returned an error, or part of a batch failed",
            "2": "usage error (clap message on stderr, or code usage)",
            "3": "PecoFence is not running",
            "4": "timeout waiting for the app",
        },
        "errorCodes": error_codes,
        "commands": commands,
        "schemas": SCHEMA_NAMES,
        "notes": NOTES,
    })
}

pub fn run(schema_name: Option<&str>) -> Result<Value, IpcError> {
    match schema_name {
        None => Ok(catalog()),
        Some(name) => {
            let wanted = name.trim();
            let canonical = SCHEMA_NAMES
                .iter()
                .find(|n| n.eq_ignore_ascii_case(wanted))
                .and_then(|n| schema(n));
            canonical.ok_or_else(|| {
                IpcError::usage(format!("unknown schema {name:?}"))
                    .hint("Run `pecofence-cli describe` and pick one of .schemas")
                    .details(json!({ "allowed": SCHEMA_NAMES }))
            })
        }
    }
}

/// Pretty layout tuned for reading: one line per command / error code / note, so the whole
/// catalog stays around a hundred lines instead of several hundred.
pub fn render_pretty(catalog: &Value) -> String {
    let Value::Object(map) = catalog else {
        return serde_json::to_string_pretty(catalog).unwrap_or_default();
    };
    // serde_json sorts object keys; readers want the short scalars first and the catalog last.
    const KEY_ORDER: &[&str] = &[
        "cli",
        "protocol",
        "exitCodes",
        "errorCodes",
        "commands",
        "schemas",
        "notes",
    ];
    let ordered: Vec<(&String, &Value)> = KEY_ORDER
        .iter()
        .filter_map(|k| map.get_key_value(*k))
        .chain(map.iter().filter(|(k, _)| !KEY_ORDER.contains(&k.as_str())))
        .collect();
    let mut out = String::from("{\n");
    let last = ordered.len().saturating_sub(1);
    for (i, (key, value)) in ordered.into_iter().enumerate() {
        out.push_str(&format!("  {}: ", json!(key)));
        match value {
            Value::Array(items) if items.iter().all(Value::is_string) => {
                out.push_str(&serde_json::to_string(value).unwrap_or_default());
            }
            Value::Array(items) => {
                out.push_str("[\n");
                for (j, item) in items.iter().enumerate() {
                    out.push_str("    ");
                    out.push_str(&serde_json::to_string(item).unwrap_or_default());
                    out.push_str(if j + 1 == items.len() { "\n" } else { ",\n" });
                }
                out.push_str("  ]");
            }
            Value::Object(_) => {
                let nested = serde_json::to_string_pretty(value).unwrap_or_default();
                out.push_str(&nested.replace('\n', "\n  "));
            }
            other => out.push_str(&serde_json::to_string(other).unwrap_or_default()),
        }
        out.push_str(if i == last { "\n" } else { ",\n" });
    }
    out.push('}');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// Every `const`/`enum` string in a schema that looks like a dotted method name.
    fn collect_dotted(value: &Value, out: &mut BTreeSet<String>) {
        match value {
            Value::Object(map) => {
                for (k, v) in map {
                    match (k.as_str(), v) {
                        ("const", Value::String(s)) if s.contains('.') => {
                            out.insert(s.clone());
                        }
                        ("enum", Value::Array(items)) => {
                            for s in items.iter().filter_map(Value::as_str) {
                                if s.contains('.') {
                                    out.insert(s.to_string());
                                }
                            }
                        }
                        _ => collect_dotted(v, out),
                    }
                }
            }
            Value::Array(items) => items.iter().for_each(|v| collect_dotted(v, out)),
            _ => {}
        }
    }

    #[test]
    fn catalog_covers_every_protocol_method() {
        let mut from_schema = BTreeSet::new();
        collect_dotted(&schema("Request").unwrap(), &mut from_schema);
        assert!(from_schema.contains("fences.create"), "{from_schema:?}");
        assert!(from_schema.len() >= 30, "{from_schema:?}");

        let mut from_catalog: BTreeSet<String> = COMMANDS
            .iter()
            .filter_map(|e| e.method.map(str::to_string))
            .collect();
        from_catalog.extend(EXTRA_METHODS.iter().map(|s| s.to_string()));
        assert_eq!(from_catalog, from_schema);
    }

    #[test]
    fn catalog_covers_every_error_code() {
        let mut from_schema = BTreeSet::new();
        fn collect_enum(value: &Value, out: &mut BTreeSet<String>) {
            match value {
                Value::Object(map) => {
                    // schemars emits documented variants as `const` and folds the undocumented
                    // ones into one `enum` array.
                    if let Some(Value::Array(items)) = map.get("enum") {
                        for s in items.iter().filter_map(Value::as_str) {
                            out.insert(s.to_string());
                        }
                    }
                    if let Some(Value::String(s)) = map.get("const") {
                        out.insert(s.clone());
                    }
                    map.values().for_each(|v| collect_enum(v, out));
                }
                Value::Array(items) => items.iter().for_each(|v| collect_enum(v, out)),
                _ => {}
            }
        }
        let response = schema("Response").unwrap();
        collect_enum(&response["$defs"]["ErrorCode"], &mut from_schema);
        assert!(from_schema.contains("not_running"), "{response}");
        let listed: BTreeSet<String> = ERROR_CODES
            .iter()
            .map(|(c, _)| {
                serde_json::to_value(c)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_string()
            })
            .collect();
        assert_eq!(listed, from_schema);
    }

    /// An example's command: all of it, or what follows `'<input>' | `.
    fn command_of(example: &str) -> &str {
        let at = example.find("pecofence-cli ").unwrap_or(0);
        assert!(at == 0 || example[..at].ends_with("' | "), "{example}");
        &example[at..]
    }

    #[test]
    fn every_command_has_a_distinct_example_starting_with_the_binary() {
        let mut seen = BTreeSet::new();
        for e in COMMANDS {
            assert!(
                command_of(e.example).starts_with("pecofence-cli "),
                "{}",
                e.command
            );
            assert!(
                e.example.contains(e.command),
                "{} vs {}",
                e.command,
                e.example
            );
            assert!(seen.insert(e.command), "duplicate {}", e.command);
        }
    }

    #[test]
    fn pretty_catalog_is_valid_json_and_compact_in_height() {
        let cat = catalog();
        let text = render_pretty(&cat);
        assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), cat);
        let lines = text.lines().count();
        assert!(lines < 120, "{lines} lines");
        assert!(cat["schemas"].as_array().unwrap().len() == SCHEMA_NAMES.len());
    }

    #[test]
    fn unknown_schema_is_a_usage_error_and_names_are_case_insensitive() {
        let err = run(Some("Nope")).unwrap_err();
        assert_eq!(err.code, ErrorCode::Usage);
        assert_eq!(err.code.exit_code(), 2);
        assert_eq!(err.details.unwrap()["allowed"], json!(SCHEMA_NAMES));
        let canonical = run(Some("Settings")).unwrap();
        assert!(canonical.is_object());
        assert_eq!(run(Some("settings")).unwrap(), canonical);
        assert_eq!(run(Some("SETTINGS")).unwrap(), canonical);
        assert_eq!(
            run(Some(" fencedto ")).unwrap(),
            run(Some("FenceDto")).unwrap()
        );
    }

    /// Minimal shell-words: whitespace separates, double or single quotes group (and are
    /// dropped). Enough for the examples, which never nest quotes.
    fn shell_words(line: &str) -> Vec<String> {
        let mut words = Vec::new();
        let mut cur = String::new();
        let mut quote: Option<char> = None;
        let mut in_word = false;
        for c in line.chars() {
            match (quote, c) {
                (Some(q), c) if c == q => quote = None,
                (Some(_), c) => cur.push(c),
                (None, '"' | '\'') => {
                    quote = Some(c);
                    in_word = true;
                }
                (None, c) if c.is_whitespace() => {
                    if in_word {
                        words.push(std::mem::take(&mut cur));
                        in_word = false;
                    }
                }
                (None, c) => {
                    cur.push(c);
                    in_word = true;
                }
            }
        }
        assert!(quote.is_none(), "unbalanced quotes in {line:?}");
        if in_word {
            words.push(cur);
        }
        words
    }

    #[test]
    fn every_example_parses() {
        use clap::Parser;
        for e in COMMANDS {
            let words = shell_words(command_of(e.example));
            assert_eq!(words[0], "pecofence-cli", "{}", e.example);
            crate::cli::Cli::try_parse_from(&words)
                .unwrap_or_else(|err| panic!("{}: {err}", e.example));
        }
        assert_eq!(shell_words(r#"a "b c" 'd' e"#), vec!["a", "b c", "d", "e"]);
    }

    /// Leaves of the clap tree as space-joined paths (`fence set`, `peek start`, ...).
    fn clap_leaves(cmd: &clap::Command, prefix: &str, out: &mut BTreeSet<String>) {
        let subs: Vec<&clap::Command> = cmd.get_subcommands().collect();
        if subs.is_empty() {
            out.insert(prefix.to_string());
            return;
        }
        for sub in subs {
            let path = if prefix.is_empty() {
                sub.get_name().to_string()
            } else {
                format!("{prefix} {}", sub.get_name())
            };
            clap_leaves(sub, &path, out);
        }
    }

    #[test]
    fn catalog_lists_every_clap_leaf_and_nothing_else() {
        use clap::CommandFactory;
        let mut leaves = BTreeSet::new();
        clap_leaves(&crate::cli::Cli::command(), "", &mut leaves);
        let listed: BTreeSet<String> = COMMANDS.iter().map(|e| e.command.to_string()).collect();
        assert_eq!(listed, leaves);
    }

    #[test]
    fn catalog_methods_are_real_wire_names() {
        // Every method string in the catalog must be one the protocol enum serialises.
        let wire: BTreeSet<String> = {
            let mut set = BTreeSet::new();
            collect_dotted(&schema("Request").unwrap(), &mut set);
            set
        };
        for e in COMMANDS {
            if let Some(m) = e.method {
                assert!(wire.contains(m), "{m} is not a Method");
            }
        }
        assert_eq!(Method::FencesList.name(), "fences.list");
    }
}
