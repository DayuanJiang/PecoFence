//! UI-thread half of the CLI IPC (`pecofence-cli`): drains the requests the pipe threads queued
//! (`ipc_server.rs`), runs each `Method` against the `App` exactly like a queued `Command`,
//! saves the configuration, and hands the reply back to the waiting connection thread.
//!
//! Every message this module emits is English (the CLI's contract); the localized `i18n`
//! strings are for the GUI only.

use super::*;
use crate::ipc_server::{Pending, Reply};
use fence_options::{layout_name, parse_fence_prop, sort_name};
use items::RenameError;
use pecofence_core::geometry;
use pecofence_core::rules::{self, Rule};
use pecofence_core::{AssignedBy, Fence, Item, ItemSourceSpec, Settings, Snapshot};
use pecofence_ipc::selector::{self, SelectorError};
use pecofence_ipc::{
    AdjustedDto, BIG_MOVE_SNAPSHOT_ITEMS, BackupDto, EVENT_HEARTBEAT_SECS, EVENT_NAMES, ErrorCode,
    EventDto, FenceDto, FitDto, IpcError, ItemDto, ItemMovePlanDto, MAX_SUBSCRIBERS, Method,
    MonitorDto, PROTOCOL_VERSION, PlannedMoveDto, PortalDto, Rect, Response, RuleEntry,
    RuleListDto, SnapshotDto, SnapshotFenceDto, StatusDto, VirtualDesktopDto, dotted_to_pointer,
    mutation,
};
use serde_json::{Value, json};
use std::sync::mpsc;
use uuid::Uuid;

/// Poll interval of the event stream while at least one `events.subscribe` client is connected.
const EVENT_TICK_MS: u32 = 500;
/// `FenceDto` fields left out of `fence.changed` detection: they follow the window during
/// animations and item events already report membership.
const EVENT_IGNORED_FENCE_FIELDS: &[&str] = &["windowRect", "itemCount", "fit"];

/// What a reply still needs from the disk, given the reply as the UI thread made it: run by
/// the connection's thread (`Reply::Later`). A handler leaves it in `App::ipc_disk`.
pub(super) type DiskPart = Box<dyn FnOnce(Response) -> Response + Send>;

/// One `events.subscribe` client: the connection thread's reply channel plus its filter.
pub(super) struct IpcSubscriber {
    reply: mpsc::Sender<Reply>,
    fence: Option<FenceId>,
    events: Option<Vec<String>>,
    seq: u64,
    /// When this stream last got an event or a heartbeat.
    last_sent: Instant,
}

/// What an item looked like at the last tick (cheap to rebuild; the full [`ItemDto`] is only
/// produced for the items an event is about).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ItemSig {
    fence: FenceId,
    fence_title: String,
    name: String,
    path: Option<String>,
    is_folder: bool,
    is_namespace: bool,
}

/// The fences and items as of the last tick; diffed against the present to produce events.
#[derive(Default)]
pub(super) struct EventState {
    fences: HashMap<FenceId, FenceDto>,
    items: HashMap<ItemId, ItemSig>,
}

/// Newest `auto-cli-*` snapshots kept; older ones go when a new one is taken.
const AUTO_SNAPSHOTS_KEPT: usize = 3;
pub(super) const AUTO_SNAPSHOT_PREFIX: &str = "auto-cli-";
/// Longest fence title, rule name or snapshot name accepted over IPC (chars).
pub(super) const MAX_NAME_CHARS: usize = 256;
/// Warning attached when the snapshot list is full of user snapshots.
const SNAPSHOT_LIMIT_WARNING: &str = "snapshot limit reached; no automatic snapshot taken";
/// Shortest request lifetime honoured by `drain_ipc` (a `--timeout 0` request still runs once).
pub(super) const MIN_EXPIRY_MS: u64 = 100;
/// Fence selector alias for the inbox fence, independent of the UI language.
pub(super) const INBOX_ALIAS: &str = "inbox";

type IpcResult = std::result::Result<Value, IpcError>;

/// A trimmed absolute path, or `invalid_value` (relative paths would resolve against the app's
/// working directory, not the caller's).
fn absolute_path(path: &str) -> std::result::Result<std::path::PathBuf, IpcError> {
    let p = std::path::PathBuf::from(path.trim());
    if path.trim().is_empty() || !p.is_absolute() {
        return Err(IpcError::new(
            ErrorCode::InvalidValue,
            format!("{path:?} is not an absolute path"),
        )
        .hint("Pass a full path such as C:\\Users\\<you>\\Desktop\\pecofence.json"));
    }
    Ok(p)
}

/// Trimmed `value` as a title / rule name / snapshot name: `invalid_value` when blank or over
/// [`MAX_NAME_CHARS`].
pub(super) fn checked_name(what: &str, value: &str) -> std::result::Result<String, IpcError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(IpcError::invalid_value(
            format!("{what} must not be empty"),
            &["<non-empty string>"],
        ));
    }
    let len = trimmed.chars().count();
    if len > MAX_NAME_CHARS {
        return Err(IpcError::invalid_value(
            format!("{what} is {len} characters long; at most {MAX_NAME_CHARS} are allowed"),
            &[&format!("<string of 1 to {MAX_NAME_CHARS} characters>")],
        )
        .details(json!({ "max": MAX_NAME_CHARS, "length": len })));
    }
    Ok(trimmed.to_string())
}

fn work_area_json(w: &geometry::WorkArea) -> Value {
    json!({
        "monitor": w.device_path,
        "x": w.left,
        "y": w.top,
        "w": w.right - w.left,
        "h": w.bottom - w.top,
        "dpi": w.dpi,
    })
}

/// Pure: checks a `fences.create` / `fences.setBounds` rectangle and returns the work area its
/// centre falls in. Rejects (`invalid_value`) non-positive or overflowing sizes, a centre that
/// is on no connected monitor's work area, and a width/height under the fence minimum or over
/// the maximum (DIP limits scaled by that monitor's DPI).
pub(super) fn validate_rect(
    rect: Rect,
    work_areas: &[geometry::WorkArea],
) -> std::result::Result<geometry::WorkArea, IpcError> {
    if rect.w <= 0 || rect.h <= 0 {
        return Err(IpcError::invalid_value(
            "rect width and height must be positive",
            &["w > 0", "h > 0"],
        ));
    }
    let (Some(right), Some(bottom)) = (rect.x.checked_add(rect.w), rect.y.checked_add(rect.h))
    else {
        return Err(IpcError::invalid_value(
            "rect coordinates overflow: x + w and y + h must fit in a 32-bit integer",
            &["x + w <= 2147483647", "y + h <= 2147483647"],
        ));
    };
    // Midpoint without overflow: both ends are valid i32 now.
    let cx = rect.x + (right - rect.x) / 2;
    let cy = rect.y + (bottom - rect.y) / 2;
    let Some(work) = work_areas
        .iter()
        .find(|w| cx >= w.left && cx < w.right && cy >= w.top && cy < w.bottom)
    else {
        let areas: Vec<Value> = work_areas.iter().map(work_area_json).collect();
        let ids: Vec<String> = work_areas
            .iter()
            .map(|w| format!("{}: {}", w.device_path, work_area_json(w)))
            .collect();
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        return Err(IpcError::invalid_value(
            "rect centre is outside every monitor's work area",
            &ids,
        )
        .hint("Run `pecofence-cli monitor list`; the rect is in physical pixels of the virtual screen")
        .details(json!({ "centre": { "x": cx, "y": cy }, "workAreas": areas })));
    };
    let scale = work.scale();
    let min_w = (geometry::MIN_W_DIP * scale).ceil() as i32;
    let min_h = (geometry::MIN_H_DIP * scale).ceil() as i32;
    let max = (geometry::MAX_DIP * scale).floor() as i32;
    if rect.w < min_w || rect.h < min_h || rect.w > max || rect.h > max {
        return Err(IpcError::invalid_value(
            format!(
                "rect size {}x{} is outside the allowed range on {} ({}x{} to {}x{} px at {} dpi)",
                rect.w, rect.h, work.device_path, min_w, min_h, max, max, work.dpi
            ),
            &[
                &format!("{min_w} <= w <= {max}"),
                &format!("{min_h} <= h <= {max}"),
            ],
        )
        .details(json!({
            "minW": min_w, "minH": min_h, "max": max, "dpi": work.dpi, "monitor": work.device_path
        })));
    }
    Ok(work.clone())
}

/// Pure: `rect` cut to the size of `work` and moved into it, the way the saved geometry is
/// placed (`geometry::denormalize`).
pub(super) fn clamp_to_work(rect: Rect, work: &geometry::WorkArea) -> Rect {
    let w = rect.w.min(work.right - work.left);
    let h = rect.h.min(work.bottom - work.top);
    Rect {
        x: rect.x.min(work.right - w).max(work.left),
        y: rect.y.min(work.bottom - h).max(work.top),
        w,
        h,
    }
}

/// File name with extension as the user spells it. The display name has the real spelling
/// minus the hidden extension, which the suffix puts back (the path of an item from an older
/// file is still the lower-cased key). Namespace items (no path) keep their display name.
fn item_file_name(it: &Item) -> String {
    let Some(path) = (!it.is_namespace()).then(|| it.path()).flatten() else {
        return it.display_name.clone();
    };
    let path_file_name = path.rsplit('\\').next().unwrap_or_default();
    format!(
        "{}{}",
        it.display_name,
        crate::rename::rename_hidden_suffix(&it.display_name, path_file_name, it.is_folder)
    )
}

fn to_json<T: serde::Serialize>(v: &T) -> IpcResult {
    serde_json::to_value(v).map_err(|e| IpcError::internal(format!("serialization failed: {e}")))
}

fn rect_of(r: RECT) -> Rect {
    Rect {
        x: r.left,
        y: r.top,
        w: r.right - r.left,
        h: r.bottom - r.top,
    }
}

fn rect_to_win(r: Rect) -> RECT {
    RECT {
        left: r.x,
        top: r.y,
        right: r.x + r.w,
        bottom: r.y + r.h,
    }
}

fn unsupported(message: impl Into<String>) -> IpcError {
    IpcError::new(ErrorCode::Unsupported, message)
}

/// 像桌面一样排列 places the inbox itself: it cannot be moved, resized, rolled, docked or merged.
fn desktop_arranged_error() -> IpcError {
    unsupported(
        "the inbox is arranged like the desktop (desktopLayout): it places itself and cannot be moved, resized, rolled, docked or merged",
    )
    .hint("fence set inbox desktopLayout false makes it a fence again")
}

/// `invalid_path` naming the keys that do exist at the deepest valid prefix of `path`.
fn invalid_path(root: &Value, path: &str) -> IpcError {
    let mut node = root;
    let mut valid = String::new();
    for seg in path.trim().trim_matches('.').split('.') {
        match node.get(seg) {
            Some(next) => {
                node = next;
                if !valid.is_empty() {
                    valid.push('.');
                }
                valid.push_str(seg);
            }
            None => break,
        }
    }
    let keys: Vec<&str> = node
        .as_object()
        .map(|o| o.keys().map(String::as_str).collect())
        .unwrap_or_default();
    let scope = if valid.is_empty() {
        "Top-level keys".to_string()
    } else {
        format!("Keys under {valid:?}")
    };
    IpcError::new(ErrorCode::InvalidPath, format!("no setting at {path:?}"))
        .hint(format!("{scope}: {}", keys.join(", ")))
        .details(json!({ "allowed": keys }))
}

/// Pure: `current` with the value at the dotted camelCase `path` replaced (`""` = the whole
/// object), re-validated as a `Settings`.
/// `settings get` / `settings.patch` output: the Settings JSON without
/// `pecofence_core::UNUSED_SETTINGS` (the file keeps them for older versions; nothing reads them).
pub(super) fn visible_settings_json(settings: &Settings) -> std::result::Result<Value, IpcError> {
    let mut root = to_json(settings)?;
    for path in pecofence_core::UNUSED_SETTINGS {
        let pointer = dotted_to_pointer(path);
        if let Some((parent, key)) = pointer.rsplit_once('/')
            && let Some(obj) = root.pointer_mut(parent).and_then(Value::as_object_mut)
        {
            obj.remove(key);
        }
    }
    Ok(root)
}

pub(super) fn patch_settings_path(
    current: &Settings,
    path: &str,
    value: Value,
) -> std::result::Result<Settings, IpcError> {
    let mut root = to_json(current)?;
    let pointer = dotted_to_pointer(path);
    // An unused setting is not a setting: same error as any unknown path, listing real keys.
    let visible = visible_settings_json(current)?;
    if !pointer.is_empty() && visible.pointer(&pointer).is_none() {
        return Err(invalid_path(&visible, path));
    }
    if pointer.is_empty() {
        if !value.is_object() {
            return Err(IpcError::new(
                ErrorCode::ValidationFailed,
                "the whole settings object must be a JSON object",
            )
            .hint("Run `pecofence-cli settings get` to see the shape"));
        }
        root = value;
    } else {
        let Some(slot) = root.pointer_mut(&pointer) else {
            return Err(invalid_path(&root, path));
        };
        *slot = value;
    }
    // The gap on its own: 0.5 is one screen pixel (`onePixelGap`, beside a `gapPx` of 1), and
    // any other number ends that.
    if pointer == "/snapping/gapPx" {
        let half = root.pointer(&pointer).and_then(Value::as_f64) == Some(0.5);
        if half {
            root["snapping"]["gapPx"] = json!(1);
        }
        root["snapping"]["onePixelGap"] = json!(half);
    }
    // A word or a number: serde's own error names neither.
    if pointer == "/fenceCorners" {
        use pecofence_core::FenceCorners;
        let corners = serde_json::from_value(root["fenceCorners"].clone());
        if !corners.is_ok_and(|c| !matches!(c, FenceCorners::Px(px) if px > FenceCorners::MAX_PX)) {
            let max = FenceCorners::MAX_PX;
            return Err(IpcError::new(
                ErrorCode::ValidationFailed,
                format!("fenceCorners is followTheme, square or a whole number from 0 to {max}"),
            )
            .details(json!({ "allowed": ["followTheme", "square"], "min": 0, "max": max })));
        }
    }
    // Checked before loading, which rounds a size into the range, and only when it changes,
    // like the ranges below: a size stored outside the range does not block other paths.
    if let Some(size) = root.get("iconSize").and_then(Value::as_u64)
        && size != u64::from(current.icon_size)
        && !crate::layout::is_icon_size(size)
    {
        use crate::layout::{ICON_SIZE_MAX, ICON_SIZE_MIN, ICON_SIZE_STEP};
        return Err(IpcError::new(
            ErrorCode::ValidationFailed,
            format!(
                "iconSize {size} is not between {ICON_SIZE_MIN} and {ICON_SIZE_MAX} in steps of \
                 {ICON_SIZE_STEP}"
            ),
        )
        .details(json!({
            "expected": { "min": ICON_SIZE_MIN, "max": ICON_SIZE_MAX, "step": ICON_SIZE_STEP }
        })));
    }
    // The idle opacity too: loading takes the nearest value in range.
    if let Some(opacity) = root.get("idleOpacity").and_then(Value::as_f64)
        && opacity as f32 != current.idle_opacity
        && !(pecofence_core::model::IDLE_OPACITY_MIN..=1.0).contains(&(opacity as f32))
    {
        let min = pecofence_core::model::IDLE_OPACITY_MIN;
        return Err(IpcError::new(
            ErrorCode::ValidationFailed,
            format!("idleOpacity {opacity} is not between {min} and 1"),
        )
        .hint("1 = fences never fade; 0.45 = a fence nobody uses fades to 45 %")
        .details(json!({ "expected": { "min": min, "max": 1 } })));
    }
    // And the roll speed: loading takes a word it does not know as the default.
    if let Some(speed) = root.pointer("/rollUp/rollSpeed")
        && let Err(e) = serde_json::from_value::<pecofence_core::RollSpeed>(speed.clone())
    {
        return Err(IpcError::new(
            ErrorCode::ValidationFailed,
            format!("settings rejected: rollUp.rollSpeed: {e}"),
        )
        .details(json!({ "expected": e.to_string() })));
    }
    let mut settings: Settings = serde_json::from_value(root).map_err(|e| {
        IpcError::new(
            ErrorCode::ValidationFailed,
            format!("settings rejected: {e}"),
        )
        .details(json!({ "expected": e.to_string() }))
    })?;
    if settings.peek.custom_hotkey != current.peek.custom_hotkey
        && let Some(text) = settings.peek.custom_hotkey.clone()
    {
        let h = pecofence_core::hotkey::Hotkey::parse(&text)
            .and_then(|h| h.check())
            .map_err(|problem| {
                IpcError::new(
                    ErrorCode::ValidationFailed,
                    format!("peek.customHotkey {text:?} cannot be used: {problem}"),
                )
                .hint("Examples: Ctrl+Shift+F, Win+Alt+Space, Ctrl+Alt+F9; null = use peek.hotkey")
            })?;
        // Written the way the settings page writes it (Ctrl+Alt+Space as peek.hotkey).
        settings.peek.set_hotkey(h);
    } else if pointer == "/peek/hotkey" || settings.peek.hotkey != current.peek.hotkey {
        // One of the 0.2.0 choices: a custom shortcut left in place would override it.
        settings.peek.custom_hotkey = None;
    }
    // A shortcut that is set replaces 「双击 Ctrl」, as on the settings page, unless the same
    // patch sets peek.doubleCtrl.
    let shortcut_set = matches!(pointer.as_str(), "/peek/hotkey" | "/peek/customHotkey")
        || settings.peek.chosen_hotkey() != current.peek.chosen_hotkey();
    if shortcut_set && settings.peek.double_ctrl == current.peek.double_ctrl {
        settings.peek.double_ctrl = false;
    }
    if settings.windows_desktop_hotkey != current.windows_desktop_hotkey
        && let Some(text) = settings.windows_desktop_hotkey.clone()
    {
        let h = pecofence_core::hotkey::Hotkey::parse(&text)
            .and_then(|h| h.check())
            .map_err(|problem| {
                IpcError::new(
                    ErrorCode::ValidationFailed,
                    format!("windowsDesktopHotkey {text:?} cannot be used: {problem}"),
                )
                .hint("Examples: Ctrl+Alt+D, Win+Alt+D, Ctrl+Alt+F9; null = no shortcut")
            })?;
        // Written the way the settings page writes it.
        settings.windows_desktop_hotkey = Some(h.to_string());
    }
    if pointer == "/newFences" && settings.new_fences.is_none() {
        // As 恢复默认 on the settings page: 默认图标大小 goes back with it.
        settings.new_fences = current.new_fences.clone();
        settings.drop_new_fences();
    }
    if settings.snapping.one_pixel_gap && !current.snapping.one_pixel_gap {
        // What a version without the option reads.
        settings.snapping.gap_px = 1;
    }
    // The ranges the app clamps these to; a value already stored outside them does not block
    // other paths.
    let gap = settings.snapping.gap_px;
    let max_gap = super::settings::MAX_SNAP_GAP_DIP;
    if gap != current.snapping.gap_px && !(0..=max_gap).contains(&gap) {
        return Err(IpcError::new(
            ErrorCode::ValidationFailed,
            format!("snapping.gapPx {gap} is not between 0 and {max_gap}"),
        )
        .details(json!({ "expected": { "min": 0, "max": max_gap } })));
    }
    let strength = settings.icons.tint_strength;
    if strength != current.icons.tint_strength && !(0.0..=1.0).contains(&strength) {
        return Err(IpcError::new(
            ErrorCode::ValidationFailed,
            format!("icons.tintStrength {strength} is not between 0 and 1"),
        )
        .details(json!({ "expected": { "min": 0, "max": 1 } })));
    }
    Ok(settings)
}

/// Keeps the newest `keep` `auto-cli-*` snapshots (the list is chronological); returns the ids
/// removed. `protect` is never evicted (the snapshot a restore is about to apply); the next
/// oldest goes in its place.
pub(super) fn prune_auto_snapshots(
    snapshots: &mut Vec<Snapshot>,
    keep: usize,
    protect: Option<Uuid>,
) -> Vec<Uuid> {
    let auto: Vec<Uuid> = snapshots
        .iter()
        .filter(|s| s.name.starts_with(AUTO_SNAPSHOT_PREFIX))
        .map(|s| s.id)
        .collect();
    let excess = auto.len().saturating_sub(keep);
    let evict: Vec<Uuid> = auto
        .into_iter()
        .filter(|id| Some(*id) != protect)
        .take(excess)
        .collect();
    if !evict.is_empty() {
        snapshots.retain(|s| !evict.contains(&s.id));
    }
    evict
}

fn auto_snapshot_name() -> String {
    format!(
        "{AUTO_SNAPSHOT_PREFIX}{}",
        pecofence_platform::fileinfo::format_local_timestamp(pecofence_core::now_unix())
    )
}

/// Pure half of [`App::auto_snapshot`]: prunes `auto-cli-*` entries down to
/// `AUTO_SNAPSHOTS_KEPT - 1` (making room for the one about to be taken) and reports whether
/// a slot under `MAX_SNAPSHOTS` is free. A list still full then loses its oldest automatic
/// snapshot (the page's 「…前」 ones count too), as on the settings page (`snapshot_room`).
/// `false` means the list is full of snapshots the user saved, which an automatic one must
/// never evict. `protect` survives the pruning (see [`prune_auto_snapshots`]).
pub(super) fn auto_snapshot_slot(snapshots: &mut Vec<Snapshot>, protect: Option<Uuid>) -> bool {
    prune_auto_snapshots(snapshots, AUTO_SNAPSHOTS_KEPT.saturating_sub(1), protect);
    super::settings::snapshot_room(snapshots, protect)
}

/// How long a queued request stays runnable: the client's timeout, but never under
/// [`MIN_EXPIRY_MS`] (`--timeout 0` must still run once; the pipe round trip alone takes a
/// few milliseconds).
pub(super) fn request_expiry(timeout_ms: u32) -> Duration {
    Duration::from_millis(u64::from(timeout_ms).max(MIN_EXPIRY_MS))
}

/// Whether a fence selector is the language-independent inbox alias.
pub(super) fn is_inbox_alias(sel: &str) -> bool {
    sel.trim().eq_ignore_ascii_case(INBOX_ALIAS)
}

/// `rules.add` needs at least one condition; an empty `allOf` would match everything.
pub(super) fn check_rule_conditions(
    all_of: &[pecofence_core::Cond],
) -> std::result::Result<(), IpcError> {
    if all_of.is_empty() {
        return Err(IpcError::invalid_value(
            "a rule needs at least one condition in allOf",
            &["allOf: [<condition>, ...]"],
        )
        .hint("Run `pecofence-cli describe --schema Cond` for the condition shapes"));
    }
    Ok(())
}

/// Response with `warning` appended (several are joined with `; `).
fn add_warning(mut response: Response, warning: &str) -> Response {
    response.warning = Some(match response.warning.take() {
        Some(existing) => format!("{existing}; {warning}"),
        None => warning.to_string(),
    });
    response
}

/// Top-level camelCase keys whose value in `applied` differs from `requested` (the settings
/// `apply_settings` kept at their old value).
pub(super) fn rolled_back_settings(requested: &Settings, applied: &Settings) -> Vec<String> {
    let (Ok(Value::Object(want)), Ok(Value::Object(got))) = (
        serde_json::to_value(requested),
        serde_json::to_value(applied),
    ) else {
        return Vec::new();
    };
    want.iter()
        .filter(|(k, v)| got.get(*k) != Some(v))
        .map(|(k, _)| k.clone())
        .collect()
}

/// `fenceCount` is the fences a restore would show: those of the layout shown last when the
/// snapshot was taken (every monitor set shows them), else (snapshots from 0.1.3 and earlier)
/// of the layout for the current monitors, else of the first.
pub(super) fn snapshot_dto(s: &Snapshot, monitors: &[geometry::WorkArea]) -> SnapshotDto {
    let current = pecofence_core::last_shown(&s.layouts)
        .or_else(|| pecofence_core::layout_for(&s.layouts, monitors).map(|m| m.index))
        .and_then(|i| s.layouts.get(i))
        .or_else(|| s.layouts.first());
    SnapshotDto {
        id: s.id,
        name: s.name.clone(),
        ts: s.ts,
        fence_count: current.map_or(0, |l| l.fences.len()),
    }
}

/// What restoring a snapshot changes: `before` (the fences shown now) against `after` (the ones
/// the restore would show), with each fence's saved rectangle from `rect`. Returns the fences
/// added, removed, moved (or resized) and updated otherwise (see `SnapshotFenceDto`).
pub(super) fn snapshot_changes(
    before: &[Fence],
    after: &[Fence],
    rect: impl Fn(&Fence) -> Rect,
) -> [Vec<SnapshotFenceDto>; 4] {
    let entry = |f: &Fence| SnapshotFenceDto {
        id: f.id,
        title: f.title.clone(),
        from: None,
        to: None,
        fields: Vec::new(),
    };
    let find = |list: &[Fence], id: FenceId| list.iter().position(|f| f.id == id);
    let added = after
        .iter()
        .filter(|f| find(before, f.id).is_none())
        .map(entry)
        .collect();
    let removed = before
        .iter()
        .filter(|f| find(after, f.id).is_none())
        .map(entry)
        .collect();
    let (mut moved, mut updated) = (Vec::new(), Vec::new());
    for a in after {
        let Some(b) = find(before, a.id).map(|i| &before[i]) else {
            continue;
        };
        let (from, to) = (rect(b), rect(a));
        if adjusted(from, to, "").is_some() {
            moved.push(SnapshotFenceDto {
                from: Some(from),
                to: Some(to),
                ..entry(a)
            });
        }
        let fields = fence_fields_changed(b, a);
        if !fields.is_empty() {
            updated.push(SnapshotFenceDto { fields, ..entry(a) });
        }
    }
    [added, removed, moved, updated]
}

/// The saved fields (camelCase, as `config export` writes them) that differ between two
/// versions of a fence, its position and size aside.
fn fence_fields_changed(before: &Fence, after: &Fence) -> Vec<String> {
    let (Ok(Value::Object(b)), Ok(Value::Object(a))) =
        (serde_json::to_value(before), serde_json::to_value(after))
    else {
        return Vec::new();
    };
    let mut keys: Vec<&String> = a.keys().chain(b.keys()).collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .filter(|k| !matches!(k.as_str(), "geometry" | "expandedH") && a.get(*k) != b.get(*k))
        .cloned()
        .collect()
}

/// `AdjustedDto` when the app's final rect differs from `requested` by more than the 1 px the
/// DIP round trip of the saved geometry can introduce at fractional scale factors.
pub(super) fn adjusted(requested: Rect, applied: Rect, reason: &str) -> Option<AdjustedDto> {
    let off = |a: i32, b: i32| (a - b).abs() > 1;
    let differs = off(requested.x, applied.x)
        || off(requested.y, applied.y)
        || off(requested.w, applied.w)
        || off(requested.h, applied.h);
    differs.then(|| AdjustedDto {
        requested,
        applied,
        reason: reason.to_string(),
    })
}

/// `extra` with `adjusted` added when there is one.
fn with_adjusted(mut extra: Value, adj: Option<AdjustedDto>) -> IpcResult {
    if let (Some(adj), Value::Object(map)) = (adj, &mut extra) {
        map.insert("adjusted".into(), to_json(&adj)?);
    }
    Ok(extra)
}

/// What `App::item_dto` left to the disk, for each of `items`: a shortcut's target and
/// arguments (the `.lnk` is loaded, the `.url` read), the kind, which follows from them, and
/// the file's creation time. Runs on the thread of the client's connection (`Reply::Later`),
/// in an apartment of its own for the shortcut reader; never on the UI thread, where a busy
/// disk, a share or a sleeping drive made every fence wait for each file.
pub(crate) fn item_disk_facts(items: &mut [ItemDto]) {
    let _apartment = pecofence_platform::com::StaGuard::init();
    for dto in items {
        let path = dto.path.as_deref().map(Path::new);
        let (target, arguments) = match (path, dto.ext.as_str()) {
            (Some(p), ".lnk") => {
                shell::shortcut_info(p).map_or((None, None), |(t, a)| (Some(t), a))
            }
            (Some(p), ".url") => (shell::url_shortcut_target(p), None),
            _ => (None, None),
        };
        // Empty: a file or folder (`item_dto` names the namespace items itself).
        if dto.kind.is_empty() {
            let facts = pecofence_core::ItemFacts {
                file_name: dto.file_name.clone(),
                is_folder: dto.is_folder,
                size_bytes: dto.size,
                shortcut_target: target.clone(),
                shortcut_target_ext: match dto.ext.as_str() {
                    ".lnk" => target.as_deref().map(rules::target_ext),
                    ".url" => Some(".url".into()),
                    _ => None,
                },
                ..Default::default()
            };
            dto.kind = rules::classify(&facts)
                .map(rules::category_name)
                .unwrap_or("other")
                .to_string();
        }
        dto.created = path
            .and_then(|p| std::fs::metadata(p).ok())
            .and_then(|m| m.created().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64);
        dto.shortcut_target = target;
        dto.shortcut_arguments = arguments;
    }
}

impl App {
    /// Runs every queued CLI request (called from the command pump). A request older than the
    /// client's own timeout is dropped unexecuted so an agent's retry never runs twice; the
    /// check happens only before execution.
    pub(super) fn drain_ipc(&mut self) {
        let batch: Vec<Pending> = self
            .ipc_pending
            .lock()
            .map(|mut q| q.drain(..).collect())
            .unwrap_or_default();
        for Pending {
            request,
            reply,
            arrived,
            plugin,
        } in batch
        {
            if let Some(call) = plugin {
                if call.active()
                    && let Method::PluginsCall {
                        plugin_id,
                        method,
                        fence,
                        args,
                    } = request.method
                    && let Err(e) =
                        self.start_method(&plugin_id, method.clone(), &fence, args, call.clone())
                {
                    super::plugin_methods::log_call(&plugin_id, &method, &fence, Some(&e));
                    call.respond(Err(e));
                }
                continue;
            }
            let method = request.method.name();
            if arrived.elapsed() > request_expiry(request.timeout_ms) {
                tracing::debug!(
                    target: "pecofence::ipc",
                    method,
                    waited_ms = arrived.elapsed().as_millis() as u64,
                    "request expired before it could run; dropped"
                );
                continue;
            }
            if let Some(note) = &request.second_start {
                // The version is another process's text: the shareable log keeps it only
                // when it is numbers (`share_log::safe_text`).
                tracing::info!(
                    target: "pecofence::ipc",
                    version = %note.version,
                    same_exe = ?note.same_exe,
                    "a second start of PecoFence handed over to this copy"
                );
            }
            let started = Instant::now();
            let response = match &request.method {
                // Streams need the connection's channel; every other method is stateless.
                Method::EventsSubscribe { fence, events } => {
                    self.ipc_warnings.clear();
                    self.ipc_subscribe(fence.as_deref(), events.as_deref(), reply.clone())
                        .into()
                }
                // The new fence of Windows' desktop menu.
                Method::FencesCreate { .. }
                    if request
                        .second_start
                        .as_ref()
                        .is_some_and(|n| n.desktop_menu) =>
                {
                    self.new_fence_from_desktop_menu();
                    Ok(json!({})).into()
                }
                other => self.handle_ipc(other),
            };
            let mut disk = self.ipc_disk.take().filter(|_| response.ok);
            if request.method.is_mutation() && response.ok {
                // Persist before replying so the caller can rely on the file; the deferred
                // save the mutation scheduled is redundant now. The configuration goes to the
                // saver thread here, and the connection's thread waits for the files. This
                // thread waited for them itself until 0.5.5: while 6 GB were copied to the
                // desktop, one `fence set` stopped every fence for 36 s.
                window::kill_timer(self.control.hwnd(), TIMER_SAVE);
                let saved = self.state.save_for_caller();
                let read = disk.take();
                disk = Some(Box::new(move |mut reply| {
                    if !saved.is_some_and(|files| files.wait_written()) {
                        reply = add_warning(reply, "applied but not saved: see the log");
                    }
                    match read {
                        Some(read) => read(reply),
                        None => reply,
                    }
                }));
                // Usage statistics: requests that change something. A script that asks for
                // the fences every few seconds would fill the day's list.
                pecofence_core::usage::event_named("cli", &method);
            }
            let spent = started.elapsed();
            // One by one from 50 ms, as for slow commands: a script listing items every few
            // seconds filled the feedback logs with 10 to 25 ms requests.
            if spent >= Duration::from_millis(50) {
                tracing::info!(
                    target: "pecofence::ipc",
                    ms = crate::share_log::millis(spent),
                    method,
                    "slow request"
                );
            } else if spent > Duration::from_millis(8) {
                tracing::debug!(
                    target: "pecofence::ipc",
                    ms = crate::share_log::millis(spent),
                    method,
                    "slow request"
                );
            }
            // What the reply needs from the disk is read by the thread that waits for it.
            let _ = reply.send(match disk {
                Some(read) => Reply::Later(Box::new(move || read(response))),
                None => Reply::Now(response),
            });
            if request.method.is_mutation() && !self.ipc_subscribers.is_empty() {
                // Push what this command changed right away instead of at the next tick.
                self.ipc_events_tick();
            }
        }
    }

    /// Runs one method; warnings the handler queued (`ipc_warnings`) ride along on success.
    pub(super) fn handle_ipc(&mut self, m: &Method) -> Response {
        self.ipc_warnings.clear();
        self.ipc_disk = None;
        let mut response: Response = self.ipc_dispatch(m).into();
        if response.ok {
            for w in std::mem::take(&mut self.ipc_warnings) {
                response = add_warning(response, &w);
            }
        }
        self.ipc_warnings.clear();
        response
    }

    fn ipc_dispatch(&mut self, m: &Method) -> IpcResult {
        match m {
            Method::StatusGet => to_json(&self.status_dto()),
            Method::PluginsList => Ok(self.installed_methods()),
            Method::PluginsDescribe { plugin_id } => self.describe_methods(plugin_id),
            Method::PluginsCall { .. } => {
                Err(IpcError::internal("plugin calls require a reply channel"))
            }
            Method::MonitorsList => to_json(&self.monitor_dtos()),
            Method::VirtualDesktopsList => {
                let list: Vec<VirtualDesktopDto> = self
                    .desktop_labels()
                    .into_iter()
                    .enumerate()
                    .map(|(i, (id, name, current))| VirtualDesktopDto {
                        id,
                        number: i + 1,
                        name,
                        current,
                    })
                    .collect();
                to_json(&list)
            }
            Method::FencesList => {
                let list: Vec<FenceDto> = self
                    .state
                    .fences()
                    .iter()
                    .map(|f| self.fence_dto(f))
                    .collect();
                to_json(&list)
            }
            Method::FencesGet { fence } => {
                let id = self.resolve_fence(fence)?;
                to_json(&self.fence_dto(self.fence_or_err(id)?))
            }
            Method::ItemsList { fence } => {
                let only = fence
                    .as_deref()
                    .map(|sel| self.resolve_fence(sel))
                    .transpose()?;
                // The list as the fences know it; the files are read on the client's thread.
                let mut items = self.item_dtos(only);
                self.ipc_disk = Some(Box::new(move |mut reply| {
                    item_disk_facts(&mut items);
                    match to_json(&items) {
                        Ok(list) => reply.result = Some(list),
                        Err(e) => reply = Response::err(e),
                    }
                    reply
                }));
                Ok(Value::Null)
            }
            Method::SettingsGet { path } => {
                let path = path.as_deref().unwrap_or("");
                // Store edition: Windows owns the startup switch, and a change there reaches the
                // settings only when the Settings window opens. Read it now for a reply about it.
                if matches!(path, "" | "autostart") {
                    self.follow_store_startup_now();
                }
                let root = visible_settings_json(&self.state.config.settings)?;
                let pointer = dotted_to_pointer(path);
                if pointer.is_empty() {
                    return Ok(root);
                }
                root.pointer(&pointer)
                    .cloned()
                    .ok_or_else(|| invalid_path(&root, path))
            }
            Method::RulesGet => to_json(&self.rule_list_dto()),
            Method::SnapshotsList => {
                let list: Vec<SnapshotDto> = self
                    .state
                    .config
                    .snapshots
                    .iter()
                    .map(|s| snapshot_dto(s, &self.state.work_areas))
                    .collect();
                to_json(&list)
            }

            Method::FencesCreate {
                title,
                rect,
                monitor,
                portal,
                tool,
                text,
                script,
                smart,
                smart_spec,
                smart_match,
            } => {
                if smart.is_some() || smart_spec.is_some() {
                    return self.ipc_create_smart(
                        title.as_deref(),
                        *rect,
                        smart.as_deref(),
                        smart_spec.as_deref().cloned(),
                        *smart_match,
                    );
                }
                if smart_match.is_some() {
                    return Err(IpcError::usage("smartMatch goes with a smart fence")
                        .hint("Give --smart TEMPLATE or --smart-folder, --ext and the like"));
                }
                let tool = match tool.as_deref() {
                    None => None,
                    Some(name) => {
                        Some(self.ipc_tool_spec(name, text.as_deref(), script.as_deref())?)
                    }
                };
                self.ipc_create_fence(
                    title.as_deref(),
                    *rect,
                    monitor.as_deref(),
                    portal.as_deref(),
                    tool,
                )
            }
            Method::FencesDelete { fence } => self.ipc_delete_fence(fence),
            Method::FencesRefresh { fence } => {
                let id = self.resolve_fence(fence)?;
                if self.state.smart_spec(id).is_some() {
                    self.run_smart(id, "cli");
                    return Ok(mutation(true, None, self.fence_extra(id)?));
                }
                if self
                    .state
                    .fence(id)
                    .is_none_or(|f| f.tool != Some(pecofence_core::FenceTool::Script))
                {
                    return Err(unsupported("only a script fence runs a script"));
                }
                self.refresh_script(id);
                Ok(mutation(true, None, self.fence_extra(id)?))
            }
            Method::FencesUp { fence } | Method::FencesForward { fence } => {
                let id = self.resolve_fence(fence)?;
                if self.state.portal_path(id).is_none() && !self.portal_forward.contains_key(&id) {
                    return Err(unsupported("the fence shows no folder").hint(
                        "fences.up works in a folder fence or in a fence showing a folder opened in it (fence open-folder)",
                    ));
                }
                let before = self.state.portal_path(id);
                if matches!(m, Method::FencesUp { .. }) {
                    self.portal_up(id);
                } else {
                    self.portal_forward(id);
                }
                let changed = self.state.portal_path(id) != before;
                tracing::info!(fence = %id, changed, up = matches!(m, Method::FencesUp { .. }), "folder navigation by the cli");
                Ok(mutation(changed, None, self.fence_extra(id)?))
            }
            Method::FencesOpenFolder { fence, folder } => {
                let id = self.resolve_fence(fence)?;
                let given = PathBuf::from(folder.trim());
                let dir = if given.is_absolute() {
                    given
                } else if let Some(base) = self.state.portal_path(id) {
                    base.join(given)
                } else {
                    return Err(IpcError::invalid_value(
                        format!("{folder:?} is relative, and the fence shows no folder"),
                        &[],
                    )
                    .hint("Give the full path of the folder"));
                };
                if !dir.is_dir() {
                    return Err(IpcError::invalid_value(
                        format!("no folder at {}", dir.display()),
                        &[],
                    ));
                }
                let before = self.state.portal_path(id);
                if !self.open_folder_in_fence(id, &dir) {
                    return Err(unsupported(
                        "the fence cannot show that folder: a folder fence opens folders inside its own folder, a tool fence none",
                    ));
                }
                let changed = self.state.portal_path(id) != before;
                tracing::info!(fence = %id, changed, "folder opened by the cli");
                Ok(mutation(changed, None, self.fence_extra(id)?))
            }
            Method::FencesRename { fence, title } => {
                let id = self.resolve_fence(fence)?;
                let prop = parse_fence_prop("title", &Value::String(title.clone()))?;
                let changed = self.apply_fence_prop(id, prop);
                self.push_settings_state();
                Ok(mutation(changed, None, self.fence_extra(id)?))
            }
            Method::FencesSetBounds { fence, .. }
            | Method::FencesFit { fence }
            | Method::FencesRoll { fence, .. }
            | Method::FencesDockTop { fence }
                if self.is_desktop_arranged(fence) =>
            {
                Err(desktop_arranged_error())
            }
            Method::FencesMerge { fence, into }
                if self.is_desktop_arranged(fence) || self.is_desktop_arranged(into) =>
            {
                Err(desktop_arranged_error())
            }
            Method::FencesSetBounds { fence, rect } => self.ipc_set_bounds(fence, *rect),
            Method::FencesMoveToMonitor { fence, monitor } => {
                self.ipc_move_to_monitor(fence, monitor)
            }
            Method::FencesSetOption { fence, prop, value } => {
                let id = self.resolve_fence(fence)?;
                let prop_name = prop.as_str();
                let prop = parse_fence_prop(prop, value)?;
                if let fence_options::FenceProp::VirtualDesktops(specs) = &prop {
                    if self.state.window_holds_inbox(id) {
                        return Err(unsupported(
                            "the inbox, and a window that holds it as a tab, shows on every virtual desktop: new desktop items land in it",
                        )
                        .hint("fence detach the inbox (or this fence) from the window first"));
                    }
                    let keys = self.resolve_desktop_specs(specs).map_err(|message| {
                        IpcError::invalid_value(
                            message,
                            &[
                                "all",
                                "current",
                                "<numbers, names or ids from virtual-desktop list>",
                            ],
                        )
                        .hint("Run `pecofence-cli virtual-desktop list`")
                    })?;
                    // From the CLI the reply says where it went: no notice on the desktop.
                    let changed = self.set_fence_desktops(id, keys, "CLI");
                    self.push_settings_state();
                    return Ok(mutation(changed, None, self.fence_extra(id)?));
                }
                if prop.is_about_icons() && self.fence_or_err(id)?.tool.is_some() {
                    return Err(unsupported(format!(
                        "{prop_name} is about icons, and a tool fence (note, clock, script) has none"
                    ))
                    .hint("Set it on a fence that shows items"));
                }
                if matches!(prop, super::fence_options::FenceProp::Smart(_))
                    && self.fence_or_err(id)?.smart.is_none()
                {
                    return Err(unsupported(format!("{prop_name} is for smart fences"))
                        .hint("fence list shows the smart fences (their `smart` field)"));
                }
                // The search as it would be after the change must be one a smart fence can run.
                if let super::fence_options::FenceProp::Smart(change) = &prop
                    && let Some(mut spec) = self.state.smart_spec(id).cloned()
                {
                    change.clone().apply(&mut spec);
                    if let Some(problem) = spec.problem() {
                        return Err(IpcError::invalid_value(problem, &[]).hint(
                            "Use smartMatch all, or leave out the Everything search or that condition",
                        ));
                    }
                    // Files only is one of the rows: with any, every file of the folders passes.
                    if spec.matching == pecofence_core::smart::SmartMatch::Any
                        && spec.rows() > 1
                        && spec
                            .all_of
                            .iter()
                            .any(|c| matches!(c, pecofence_core::Cond::FilesOnly))
                    {
                        self.ipc_warnings.push(
                            "with smartMatch any, the filesOnly condition lets every file of the folders in; \
                             leave it out of smartConditions to show only what the other conditions find"
                                .to_string(),
                        );
                    }
                }
                if let Some(tool) = prop.tool()
                    && self.fence_or_err(id)?.tool != Some(tool)
                {
                    return Err(unsupported(format!(
                        "this property is for {} fences",
                        match tool {
                            pecofence_core::FenceTool::Note => "note",
                            pecofence_core::FenceTool::Clock => "clock",
                            pecofence_core::FenceTool::Script => "script",
                        }
                    ))
                    .hint("fence list shows each fence's tool"));
                }
                if matches!(prop, fence_options::FenceProp::TextSize(_))
                    && !matches!(
                        self.fence_or_err(id)?.tool,
                        Some(pecofence_core::FenceTool::Note | pecofence_core::FenceTool::Script)
                    )
                {
                    return Err(unsupported(
                        "textSize is for note and script fences (a clock's text follows the fence size)",
                    )
                    .hint("fence list shows each fence's tool"));
                }
                // Icon size, spacing, layout and label lines snap the window to whole cells
                // (snapping.sizeToCells) or fit it to the content: report it instead of letting the caller find out from
                // a changed rect.
                // (A dock moves the fence because it was asked to.)
                let host = self.state.host_of(id);
                let docks = matches!(prop, fence_options::FenceProp::Dock(_));
                let before = self.expanded_rect(host).filter(|_| !docks);
                let changed = self.apply_fence_prop(id, prop);
                self.push_settings_state();
                let reason = if self.state.fence(host).is_some_and(|f| f.view.auto_height) {
                    "autoHeight"
                } else {
                    "cellSnap"
                };
                let adj = before
                    .zip(self.expanded_rect(host))
                    .and_then(|(b, a)| adjusted(b, a, reason));
                Ok(mutation(
                    changed,
                    None,
                    with_adjusted(self.fence_extra(id)?, adj)?,
                ))
            }
            Method::FencesFit { fence } => self.ipc_fit(fence),
            Method::FencesRoll { fence, rolled } => {
                let id = self.resolve_fence(fence)?;
                let host = self.state.host_of(id);
                let current = self.fence_or_err(host)?.rolled_up;
                let changed = current != *rolled;
                if changed {
                    self.set_roll(host, *rolled);
                    self.push_settings_state();
                }
                Ok(mutation(changed, None, self.fence_extra(id)?))
            }
            Method::FencesDockTop { fence } => {
                let id = self.resolve_fence(fence)?;
                let host = self.state.host_of(id);
                let before = self.fence_or_err(host)?.clone();
                self.dock_to_top(host);
                let changed = self.state.fence(host) != Some(&before);
                self.push_settings_state();
                Ok(mutation(changed, None, self.fence_extra(id)?))
            }
            Method::FencesMerge { fence, into } => self.ipc_merge(fence, into),
            Method::FencesDetach { tab } => self.ipc_detach(tab),
            Method::FencesSetVisible { visible } => {
                let Some(hidden) = self.fences_hidden() else {
                    return Err(unsupported(
                        "fences cannot be hidden or shown right now: the desktop anchor is not ready",
                    )
                    .hint("Retry in a moment"));
                };
                if hidden == *visible {
                    self.toggle_all_fences("pecofence-cli");
                }
                // Only what the anchor actually did counts.
                let changed = self.fences_hidden() != Some(hidden);
                Ok(mutation(changed, None, json!({ "visible": visible })))
            }
            Method::FencesOpenOptions { fence } => {
                let id = self.resolve_fence(fence)?;
                self.handle(Command::OpenOptionsForFence(id));
                Ok(json!({ "changed": true }))
            }

            Method::ItemsMove { items, to } => self.ipc_move_items(items, to),
            Method::ItemsPlanMove { items, to } => {
                let (to, plan) = self.plan_item_move(items, to)?;
                let moving: Vec<&ItemMovePlanDto> = plan
                    .iter()
                    .filter(|m| m.action == "membership" || m.action == "fileMove")
                    .collect();
                Ok(json!({
                    "changed": false,
                    "dryRun": true,
                    "to": to,
                    "moved": moving.len(),
                    "fileMove": moving.iter().any(|m| m.action == "fileMove"),
                    "moves": to_json(&plan)?,
                }))
            }
            Method::ItemsRename {
                item,
                name,
                keep_ext,
            } => self.ipc_rename_item(item, name, *keep_ext),
            Method::EventsSubscribe { .. } => Err(IpcError::internal(
                "events.subscribe must be handled by the request pump",
            )),

            Method::SettingsPatch { path, value } => {
                // No auto snapshot: snapshots hold layouts only and could not undo this.
                let before = self.state.config.settings.clone();
                let requested = patch_settings_path(&before, path, value.clone())?;
                // A new Peek shortcut must be free, as on the settings page.
                let h = requested.peek.chosen_hotkey();
                if h != before.peek.chosen_hotkey() {
                    if requested.windows_desktop_hotkey() == Some(h) {
                        return Err(IpcError::new(
                            ErrorCode::ValidationFailed,
                            format!("{h} is the windowsDesktopHotkey shortcut"),
                        )
                        .hint("Pick another shortcut for one of them"));
                    }
                    if !self.peek_hotkey_free(h) {
                        return Err(IpcError::new(
                            ErrorCode::ValidationFailed,
                            format!("{h} is already used by Windows or another program"),
                        )
                        .hint(
                            "Pick another shortcut; Windows keeps Win+Space and Win+Shift+Space",
                        ));
                    }
                }
                // The same for 「临时显示 Windows 桌面」.
                if let Some(h) = requested.windows_desktop_hotkey()
                    && Some(h) != before.windows_desktop_hotkey()
                    && let Some(problem) = self.windows_desktop_hotkey_cli_problem(h)
                {
                    return Err(IpcError::new(ErrorCode::ValidationFailed, problem)
                        .hint("Pick another shortcut, or null for none"));
                }
                self.apply_settings(requested.clone(), "cli");
                self.wait_store_startup_switch();
                let after = &self.state.config.settings;
                let changed = *after != before;
                // `apply_settings` keeps the old value when a side effect fails (e.g. Explorer
                // refused to hide the desktop icons); say so instead of silently not changing.
                let rolled_back = rolled_back_settings(&requested, after);
                if !rolled_back.is_empty() {
                    self.ipc_warnings.push(format!(
                        "PecoFence rolled back {}: the change could not be applied (see the log)",
                        rolled_back.join(", ")
                    ));
                }
                Ok(mutation(
                    changed,
                    None,
                    json!({ "settings": visible_settings_json(&self.state.config.settings)? }),
                ))
            }
            Method::RulesSet { rules } => {
                // No auto snapshot: snapshots hold layouts, not rules.
                let before = self.state.config.rules.clone();
                self.set_rules(rules.clone());
                let changed = self.state.config.rules != before;
                // Stored as given, but such a rule files nothing where it says.
                let astray = rules
                    .list
                    .iter()
                    .filter(|r| {
                        matches!(r.target, Target::Fence(id) if self.state.routable_fence(id).is_none())
                    })
                    .count();
                if astray > 0 {
                    self.ipc_warnings.push(format!(
                        "{astray} rule(s) target a fence that does not exist or holds no desktop items (a folder, tool or smart fence); their matches go to the inbox"
                    ));
                }
                self.push_settings_state();
                Ok(mutation(
                    changed,
                    None,
                    json!({ "rules": to_json(&self.rule_list_dto())? }),
                ))
            }
            Method::RulesAdd {
                name,
                target,
                all_of,
                index,
            } => self.ipc_add_rule(name, target, all_of, *index),
            Method::RulesRemove { rule } => {
                let at = self.resolve_rule(rule)?;
                let removed = self.state.config.rules.list.remove(at);
                self.rules_mutated();
                Ok(mutation(true, None, json!({ "removed": removed.id })))
            }
            Method::RulesEnable { rule, enabled } => {
                let at = self.resolve_rule(rule)?;
                let changed = self.state.config.rules.list[at].enabled != *enabled;
                if changed {
                    self.state.config.rules.list[at].enabled = *enabled;
                    self.rules_mutated();
                }
                let entry = self.rule_entry(at, &self.state.config.rules.list[at]);
                Ok(mutation(changed, None, json!({ "rule": to_json(&entry)? })))
            }
            Method::RulesMove { rule, to } => {
                let from = self.resolve_rule(rule)?;
                let list = &mut self.state.config.rules.list;
                let to = (*to).min(list.len().saturating_sub(1));
                let changed = from != to;
                if changed {
                    let rule = list.remove(from);
                    list.insert(to, rule);
                    self.rules_mutated();
                }
                Ok(mutation(
                    changed,
                    None,
                    json!({ "rules": to_json(&self.rule_list_dto())? }),
                ))
            }
            Method::RulesApply { dry_run } => {
                let entries = shell::enumerate_desktop();
                let plan = self.state.plan_rules(&entries, false);
                let moves: Vec<PlannedMoveDto> =
                    plan.iter().map(|m| self.planned_move_dto(m)).collect();
                if *dry_run {
                    return Ok(json!({
                        "changed": false,
                        "dryRun": true,
                        "moved": moves.len(),
                        "moves": to_json(&moves)?,
                    }));
                }
                // Re-filing every desktop item rewrites memberships: keep a way back, but only
                // when something is going to move.
                let snapshot = (!plan.is_empty()).then(|| self.auto_snapshot()).flatten();
                let moved = self.state.apply_rules_all(&entries).moved;
                self.refresh_all();
                self.schedule_save();
                self.push_settings_state();
                Ok(mutation(
                    moved > 0,
                    snapshot,
                    json!({ "dryRun": false, "moved": moved, "moves": to_json(&moves)? }),
                ))
            }

            Method::SnapshotsSave { name } => {
                let name = checked_name("snapshot name", name)?;
                // A full list drops its oldest automatic snapshot (the CLI's or the settings
                // page's) for this one; only a list of the user's own snapshots is refused.
                if !super::settings::snapshot_room(&mut self.state.config.snapshots, None) {
                    return Err(IpcError::new(
                        ErrorCode::LimitReached,
                        format!(
                            "{} snapshots you saved already exist (the maximum)",
                            pecofence_core::MAX_SNAPSHOTS
                        ),
                    )
                    .hint("Delete one with `pecofence-cli snapshot delete <id>` first"));
                }
                let id = self.state.save_snapshot(&name);
                self.schedule_save();
                self.push_settings_state();
                let snap = self
                    .state
                    .config
                    .snapshots
                    .iter()
                    .find(|s| s.id == id)
                    .map(|s| snapshot_dto(s, &self.state.work_areas))
                    .ok_or_else(|| IpcError::internal("snapshot vanished after saving"))?;
                Ok(mutation(true, None, json!({ "snapshot": to_json(&snap)? })))
            }
            Method::SnapshotsRestore { id } => {
                let target = self.resolve_snapshot(id)?;
                // The backup the existing mechanism takes is this call's auto snapshot; when
                // the list is full of the user's snapshots the layout is restored without one
                // (warned) rather than evicting theirs.
                let backup = if auto_snapshot_slot(&mut self.state.config.snapshots, Some(target)) {
                    Some(
                        self.state
                            .restore_snapshot_with_backup(target, &auto_snapshot_name())
                            .ok_or_else(|| self.snapshot_not_found(id))?,
                    )
                } else {
                    if !self.state.restore_snapshot(target) {
                        return Err(self.snapshot_not_found(id));
                    }
                    self.ipc_warnings.push(SNAPSHOT_LIMIT_WARNING.to_string());
                    None
                };
                self.end_peek_now();
                // Files that came to the desktop after the snapshot are in none of its
                // fences: they are filed now, not at the next change on the desktop.
                self.sync_desktop_if_available("snapshot restored");
                self.relayout_from_state_gliding();
                // Portals restored with the snapshot need enumerating; stale runtime state of
                // the replaced ones is pruned on the way.
                self.refresh_portals();
                // Scripts of an imported configuration that the snapshot brought back wait
                // for the 小工具 switch, as after the import.
                let held = self.hold_switch_for_held_scripts("snapshot restored by the CLI");
                self.migrate_after_restore(target);
                self.schedule_save();
                self.push_settings_state();
                let mut extra = json!({ "restored": target });
                if held > 0 {
                    extra["scriptsHeld"] = json!(held);
                }
                Ok(mutation(true, backup, extra))
            }
            Method::SnapshotsPlanRestore { id } => {
                let target = self.resolve_snapshot(id)?;
                let after = self
                    .state
                    .snapshot_preview(target)
                    .ok_or_else(|| self.snapshot_not_found(id))?;
                let [added, removed, moved, updated] =
                    snapshot_changes(self.state.fences(), &after, |f| {
                        Rect::from(self.state.fence_px_rect(f))
                    });
                let snapshot = self
                    .state
                    .config
                    .snapshots
                    .iter()
                    .find(|s| s.id == target)
                    .map(|s| snapshot_dto(s, &self.state.work_areas));
                Ok(json!({
                    "changed": false,
                    "dryRun": true,
                    "snapshot": to_json(&snapshot)?,
                    "added": to_json(&added)?,
                    "removed": to_json(&removed)?,
                    "moved": to_json(&moved)?,
                    "updated": to_json(&updated)?,
                }))
            }
            Method::SnapshotsDelete { id } => {
                let target = self.resolve_snapshot(id)?;
                let changed = self.state.delete_snapshot(target);
                if changed {
                    self.schedule_save();
                    self.push_settings_state();
                }
                Ok(mutation(changed, None, json!({ "deleted": target })))
            }

            Method::ConfigExport { path } => self.ipc_config_export(path),
            Method::ConfigImport { path } => self.ipc_config_import(path),
            Method::BackupsList => {
                let list: Vec<BackupDto> = self
                    .state
                    .backup_files()
                    .iter()
                    .map(|p| BackupDto {
                        path: p.to_string_lossy().into_owned(),
                        name: p
                            .file_stem()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                    })
                    .collect();
                to_json(&list)
            }
            Method::BackupsRestore { path } => self.ipc_backup_restore(path),

            Method::PeekStart => {
                let idle = self.peek.as_ref().is_none_or(|p| p.is_closing());
                if idle {
                    self.toggle_peek();
                }
                // toggle_peek declines without fence windows.
                let changed = idle && self.peek.as_ref().is_some_and(|p| !p.is_closing());
                Ok(mutation(changed, None, Value::Null))
            }
            Method::PeekSearch { text } => {
                let changed = self.peek_search_text(text);
                Ok(mutation(changed, None, Value::Null))
            }
            Method::PeekEnd => {
                let active = self.peek.as_ref().is_some_and(|p| !p.is_closing());
                if active {
                    self.end_peek("pecofence-cli");
                }
                Ok(mutation(active, None, Value::Null))
            }
            Method::WindowsDesktopStart | Method::WindowsDesktopEnd => {
                let on = matches!(m, Method::WindowsDesktopStart);
                let before = self.windows_desktop;
                self.set_windows_desktop(on, "pecofence-cli");
                // set_windows_desktop declines while the desktop anchor is not ready.
                Ok(mutation(self.windows_desktop != before, None, Value::Null))
            }
            Method::SettingsOpenUi => {
                self.handle(Command::OpenSettings);
                Ok(json!({ "changed": true }))
            }
        }
    }

    // ---- selectors -----------------------------------------------------------------------

    /// Fence selector; the alias `inbox` (any case) names the inbox fence whatever its
    /// localized title.
    pub(super) fn resolve_fence(&self, sel: &str) -> std::result::Result<FenceId, IpcError> {
        if is_inbox_alias(sel)
            && let Some(id) = self.state.inbox_id()
        {
            return Ok(id);
        }
        selector::resolve(
            self.state.fences().iter().map(|f| (f.id, f.title.as_str())),
            sel,
        )
        .map_err(|e| IpcError::fence(sel, e))
    }

    fn fence_or_err(&self, id: FenceId) -> std::result::Result<&Fence, IpcError> {
        self.state
            .fence(id)
            .ok_or_else(|| IpcError::internal(format!("fence {id} vanished")))
    }

    fn resolve_rule(&self, sel: &str) -> std::result::Result<usize, IpcError> {
        selector::resolve_indexed(
            self.state
                .config
                .rules
                .list
                .iter()
                .map(|r| (r.id, r.name.as_str())),
            sel,
        )
        .map_err(|e| match e {
            SelectorError::NotFound => {
                IpcError::new(ErrorCode::RuleNotFound, format!("no rule matches {sel:?}"))
                    .hint("Run `pecofence-cli rule list` and use the id, the index or the exact name")
            }
            SelectorError::Ambiguous(c) => IpcError::new(
                ErrorCode::RuleNotFound,
                format!("{} rules match {sel:?}", c.len()),
            )
            .hint("Use the rule id or its index")
            .details(json!({
                "candidates": c.iter().map(|(id, name)| json!({ "id": id, "name": name })).collect::<Vec<_>>()
            })),
        })
    }

    fn snapshot_not_found(&self, sel: &str) -> IpcError {
        IpcError::new(
            ErrorCode::SnapshotNotFound,
            format!("no snapshot matches {sel:?}"),
        )
        .hint("Run `pecofence-cli snapshot list` and use the id or the exact name")
    }

    /// `config.export`: the complete configuration as pretty JSON at an absolute path.
    /// While another program holds the configuration files open, the fences on show are a
    /// stand-in that is never saved: an import would be gone once the files are read, and an
    /// export would write the stand-in.
    fn config_unlocked(&self) -> std::result::Result<(), IpcError> {
        match &self.state.locked_config {
            Some(_) if self.state.folder_from == FolderFrom::None => Err(unsupported(
                "PecoFence found no configuration folder at its start (no APPDATA in its environment, and Windows named none); it shows a stand-in and saves nothing in this run",
            )
            .hint("Sign out and in again, then start PecoFence; its log has a line that starts with: no configuration folder")),
            Some(path) => Err(unsupported(format!(
                "{} is held open by another program; PecoFence shows a stand-in until it can read it",
                path.display()
            ))
            .hint("Try again once the tray notice says the configuration was read")),
            None => Ok(()),
        }
    }

    fn ipc_config_export(&mut self, path: &str) -> IpcResult {
        self.config_unlocked()?;
        let target = absolute_path(path)?;
        if target.is_dir() {
            return Err(IpcError::new(
                ErrorCode::InvalidValue,
                format!("{} is a directory; pass a file path", target.display()),
            ));
        }
        if !target.parent().is_some_and(|dir| dir.is_dir()) {
            return Err(IpcError::new(
                ErrorCode::InvalidValue,
                format!("the folder of {} does not exist", target.display()),
            ));
        }
        self.state.save_if_dirty();
        pecofence_core::ConfigStore::export_to(&self.state.config, &target).map_err(|e| {
            IpcError::internal(format!("could not write {}: {e}", target.display()))
        })?;
        let bytes = std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
        Ok(json!({ "path": target.to_string_lossy(), "bytes": bytes }))
    }

    /// `config.import`: replace the configuration with a file (same path as the GUI's import).
    fn ipc_config_import(&mut self, path: &str) -> IpcResult {
        let source = absolute_path(path)?;
        if !source.is_file() {
            return Err(IpcError::new(
                ErrorCode::InvalidValue,
                format!("{} is not a file", source.display()),
            ));
        }
        self.ipc_adopt_file(&source, "imported", super::settings::ConfigSource::Import)
    }

    /// `backups.restore`: only files the app itself wrote (the same guard as the settings page).
    fn ipc_backup_restore(&mut self, path: &str) -> IpcResult {
        let wanted = path.trim().to_lowercase();
        let backups = self.state.backup_files();
        let Some(source) = backups
            .iter()
            .find(|p| p.to_string_lossy().to_lowercase() == wanted)
            .cloned()
        else {
            return Err(IpcError::new(
                ErrorCode::InvalidValue,
                format!("{path:?} is not one of PecoFence's backups"),
            )
            .hint("Run `pecofence-cli backup list` and pass one of its paths verbatim")
            .details(json!({
                "allowed": backups.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>()
            })));
        };
        self.ipc_adopt_file(&source, "restored", super::settings::ConfigSource::Backup)
    }

    /// Shared tail of import and backup restore: validate the file, snapshot the current
    /// layout (never evicting a user snapshot), then adopt it exactly like the GUI does.
    fn ipc_adopt_file(
        &mut self,
        source: &std::path::Path,
        key: &str,
        origin: super::settings::ConfigSource,
    ) -> IpcResult {
        self.config_unlocked()?;
        let cfg = pecofence_core::ConfigStore::parse_file(source).map_err(|e| {
            IpcError::new(
                ErrorCode::ValidationFailed,
                format!(
                    "{} is not a usable PecoFence configuration: {e}",
                    source.display()
                ),
            )
        })?;
        let snapshot = self.auto_snapshot();
        if let Some(id) = snapshot {
            self.state.keep_tool_data_in(id);
        }
        let held = self.adopt_config(cfg, origin);
        let mut extra = json!({ key: source.to_string_lossy() });
        // An imported file's scripts wait for the 小工具 switch: the reply says how many, as the
        // settings page's notice does.
        if held > 0 {
            extra["scriptsHeld"] = json!(held);
        }
        Ok(mutation(true, snapshot, extra))
    }

    fn resolve_snapshot(&self, sel: &str) -> std::result::Result<Uuid, IpcError> {
        selector::resolve(
            self.state
                .config
                .snapshots
                .iter()
                .map(|s| (s.id, s.name.as_str())),
            sel,
        )
        .map_err(|e| match e {
            SelectorError::NotFound => self.snapshot_not_found(sel),
            SelectorError::Ambiguous(c) => IpcError::new(
                ErrorCode::SnapshotNotFound,
                format!("{} snapshots match {sel:?}", c.len()),
            )
            .hint("Use the snapshot id")
            .details(json!({
                "candidates": c.iter().map(|(id, name)| json!({ "id": id, "name": name })).collect::<Vec<_>>()
            })),
        })
    }

    /// Item by id, by full path (case-insensitive), or by a unique display / file name.
    fn resolve_item(&self, raw: &str) -> std::result::Result<ItemId, IpcError> {
        let sel = raw.trim();
        let mut all: Vec<(&Item, &Fence)> = Vec::new();
        for f in self.state.fences() {
            all.extend(self.state.held_items_of(f).into_iter().map(|it| (it, f)));
        }
        let not_found = || {
            IpcError::new(ErrorCode::ItemNotFound, format!("no item matches {sel:?}"))
                .hint("Run `pecofence-cli item list` and use the id or the full path")
        };
        if sel.is_empty() {
            return Err(not_found());
        }
        if let Ok(id) = Uuid::parse_str(sel) {
            return all
                .iter()
                .find(|(it, _)| it.id == id)
                .map(|(it, _)| it.id)
                .ok_or_else(not_found);
        }
        // A path as given first: a name may end in spaces (made outside Explorer).
        let (key, raw_key) = (ItemKey::from_path(sel), ItemKey::from_path(raw));
        if let Some((it, _)) = all
            .iter()
            .find(|(it, _)| it.key == raw_key)
            .or_else(|| all.iter().find(|(it, _)| it.key == key))
        {
            return Ok(it.id);
        }
        let lower = sel.to_lowercase();
        let hits: Vec<&(&Item, &Fence)> = all
            .iter()
            .filter(|(it, _)| {
                it.display_name.to_lowercase() == lower
                    || it
                        .key
                        .as_path()
                        .and_then(|p| p.rsplit('\\').next())
                        .is_some_and(|name| name == lower)
            })
            .collect();
        match hits.len() {
            0 => Err(not_found()),
            1 => Ok(hits[0].0.id),
            n => {
                let candidates: Vec<Value> = hits
                    .iter()
                    .map(|(it, f)| {
                        json!({
                            "id": it.id,
                            "name": it.display_name,
                            "path": it.path(),
                            "fence": f.id,
                            "fenceTitle": f.title,
                        })
                    })
                    .collect();
                Err(
                    IpcError::new(ErrorCode::AmbiguousItem, format!("{n} items match {sel:?}"))
                        .hint("Use the item id or its full path")
                        .details(json!({ "candidates": candidates })),
                )
            }
        }
    }

    // ---- DTOs ----------------------------------------------------------------------------

    fn status_dto(&self) -> StatusDto {
        let memory_mb = pecofence_platform::memstats::MemoryStats::current()
            .map(|m| m.private_working_set as f64 / (1024.0 * 1024.0))
            .unwrap_or(0.0);
        StatusDto {
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            protocol: PROTOCOL_VERSION,
            pid: std::process::id(),
            instance: self.instance.clone(),
            config_path: self
                .state
                .config_path_on_disk()
                .to_string_lossy()
                .into_owned(),
            fence_count: self.state.fences().len(),
            item_count: self.state.workspace_item_count(),
            memory_mb,
            theme_mode: if self.theme_mode == ThemeMode::Dark {
                "dark"
            } else {
                "light"
            }
            .to_string(),
            desktop_icons_hidden: pecofence_platform::shell_icons::desktop_icons_hidden(),
            live_wallpapers: self.live_wallpaper_dtos(),
        }
    }

    fn monitor_dtos(&self) -> Vec<MonitorDto> {
        let labels = self.monitor_labels();
        self.state
            .work_areas
            .iter()
            .map(|w| MonitorDto {
                id: w.device_path.clone(),
                label: labels
                    .iter()
                    .find(|(id, _)| *id == w.device_path)
                    .map(|(_, label)| label.clone())
                    .unwrap_or_else(|| w.device_path.clone()),
                rect: Rect {
                    x: w.mon_left,
                    y: w.mon_top,
                    w: w.mon_right - w.mon_left,
                    h: w.mon_bottom - w.mon_top,
                },
                work_area: Rect {
                    x: w.left,
                    y: w.top,
                    w: w.right - w.left,
                    h: w.bottom - w.top,
                },
                dpi: w.dpi,
                primary: w.mon_left == 0 && w.mon_top == 0,
            })
            .collect()
    }

    /// The CLI's view of a fence: the settings page's option strings plus geometry.
    pub(super) fn fence_dto(&self, f: &Fence) -> FenceDto {
        self.fence_dto_with(f, true)
    }

    /// [`Self::fence_dto`], leaving `fit` out unless `measure` (it lays the items out again,
    /// which the event tick has no use for).
    fn fence_dto_with(&self, f: &Fence, measure: bool) -> FenceDto {
        let host_id = self.state.host_of(f.id);
        let host = self.state.fence(host_id).unwrap_or(f);
        // A tab keeps its own geometry from before the merge; it is on screen where its host is.
        let connected = self
            .state
            .work_areas
            .iter()
            .any(|w| w.device_path == host.geometry.monitor);
        let opts = self.fence_options_json(f);
        let text = |key: &str| {
            opts.get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        let flag = |key: &str| opts.get(key).and_then(Value::as_bool).unwrap_or(false);
        let with_hash = |s: String| {
            if s.len() == 6 && s.chars().all(|c| c.is_ascii_hexdigit()) {
                format!("#{s}")
            } else {
                s
            }
        };
        let portal = (f.kind == FenceKind::FolderPortal).then(|| PortalDto {
            path: self
                .state
                .portal_root(f.id)
                .map(|p| p.to_string_lossy().into_owned())
                .or_else(|| match &f.source {
                    ItemSourceSpec::Folder { path, .. } => Some(path.clone()),
                    ItemSourceSpec::Desktop => None,
                })
                .unwrap_or_default(),
            current: self
                .state
                .portal_navigated(f.id)
                .then(|| self.state.portal_path(f.id))
                .flatten()
                .map(|p| p.to_string_lossy().into_owned()),
            navigate: f.portal_navigate,
            title_icon: !f.hide_title_icon,
        });
        FenceDto {
            id: f.id,
            title: f.title.clone(),
            kind: match f.kind {
                FenceKind::Inbox => "inbox",
                FenceKind::Virtual => "virtual",
                FenceKind::FolderPortal => "portal",
            }
            .to_string(),
            tool: f.tool.map(|t| match t {
                pecofence_core::FenceTool::Note => "note".to_string(),
                pecofence_core::FenceTool::Clock => "clock".to_string(),
                pecofence_core::FenceTool::Script => "script".to_string(),
            }),
            note_text: self.state.note_text(f.id).map(str::to_string),
            script: self.script_dto(f.id),
            smart: self.smart_dto(f.id),
            filter: self
                .fence_filters
                .get(&f.id)
                .map(|text| json!({ "text": text, "shown": self.item_views(f).len() })),
            // A tab is shown in its host's window, so that is where it is on screen.
            rect: connected.then(|| Rect::from(self.state.fence_px_rect(host))),
            // 「桌面」 arranged like the desktop is shown on a connected monitor even while the
            // monitor of its saved rect is gone.
            window_rect: f
                .tab_host
                .is_none()
                .then(|| self.fences.get(&f.id))
                .flatten()
                .filter(|w| connected || w.is_desktop_arranged())
                .map(|w| rect_of(w.rect())),
            monitor: host.geometry.monitor.clone(),
            monitor_connected: connected,
            geometry: f.geometry.clone(),
            rolled_up: host.rolled_up,
            locked: host.locked,
            expand_upward: host.expand_upward,
            raise_on_hover: host.raise_on_hover,
            keep_rolled_above_windows: host.keep_rolled_above_windows,
            dock: host.dock,
            bottom_anchored: host.bottom_anchored,
            item_count: self.state.unsorted_held_items_of(f).count(),
            tab_host: f.tab_host,
            tabs: if f.tab_host.is_none() {
                self.state
                    .tabs_of(f.id)
                    .into_iter()
                    .filter(|id| *id != f.id)
                    .collect()
            } else {
                Vec::new()
            },
            icon_size: f.view.icon_size,
            spacing: text("spacing"),
            spacing_px: f.view.spacing,
            icon_align: text("iconAlign"),
            auto_height: flag("autoHeight"),
            exclude_from_quick_hide: flag("excludeFromQuickHide"),
            hide_when_empty: flag("hideWhenEmpty"),
            desktop_layout: flag("desktopLayout"),
            free_placement: flag("freePlacement"),
            desktop_cells: f.desktop_cells.clone(),
            opacity: text("opacity"),
            tint: opts
                .get("tint")
                .and_then(Value::as_str)
                .map(|t| with_hash(t.to_string())),
            tint_title_only: flag("tintTitleOnly"),
            tab_color: opts
                .get("tabColor")
                .and_then(Value::as_str)
                .map(|t| with_hash(t.to_string())),
            title_color: with_hash(text("titleColor")),
            title_size: text("titleSize"),
            text_size: text("textSize"),
            title_on_hover: text("titleOnHover"),
            transparent_on_hover: flag("transparentOnHover"),
            layout: layout_name(f.view.layout).to_string(),
            sort: sort_name(self.state.shown_sort(f)).to_string(),
            reverse: f.view.reverse,
            group_by_date: f.view.group_by_date,
            folders_first: f.view.folders_first,
            blend_icons: f.view.blend_icons,
            label_lines: f.view.label_lines,
            open_folders_inside: f.open_folders_inside,
            opened_folder: (f.kind != FenceKind::FolderPortal)
                .then(|| self.state.portal_path(f.id))
                .flatten()
                .map(|p| p.to_string_lossy().into_owned()),
            virtual_desktops: host.virtual_desktops.clone(),
            on_current_desktop: self.on_current_desktop(f.id),
            portal,
            // Only the fence the window currently shows has a measured layout.
            fit: (connected && measure)
                .then(|| self.fences.get(&host_id))
                .flatten()
                .filter(|w| w.active_fence() == f.id)
                .and_then(|w| w.fit_report())
                .map(|r| FitDto {
                    columns: r.columns,
                    rows: r.rows,
                    fitting_height: r.fitting_height_px,
                    overflow: r.overflow,
                }),
        }
    }

    /// The fence's expanded rect as the state has it (`None` on a disconnected monitor).
    fn expanded_rect(&self, id: FenceId) -> Option<Rect> {
        let f = self.state.fence(id)?;
        self.state
            .work_areas
            .iter()
            .any(|w| w.device_path == f.geometry.monitor)
            .then(|| Rect::from(self.state.fence_px_rect(f)))
    }

    /// `{"fence": FenceDto}` for a mutation result.
    fn fence_extra(&self, id: FenceId) -> IpcResult {
        Ok(json!({ "fence": to_json(&self.fence_dto(self.fence_or_err(id)?))? }))
    }

    fn item_dtos(&self, only: Option<FenceId>) -> Vec<ItemDto> {
        let mut out = Vec::new();
        for f in self.state.fences() {
            if only.is_some_and(|id| id != f.id) {
                continue;
            }
            for it in self.state.held_items_of(f) {
                out.push(self.item_dto(f, it));
            }
        }
        out
    }

    /// `assignedBy` and the filing rule's name for an item of `f`.
    fn assignment_of(&self, f: &Fence, item: ItemId) -> (&'static str, Option<String>) {
        if f.kind == FenceKind::FolderPortal {
            return ("portal", None);
        }
        if f.smart.is_some() {
            return ("smart", None);
        }
        match f
            .items
            .iter()
            .find(|r| r.item_id == item)
            .map(|r| &r.assigned_by)
        {
            Some(AssignedBy::User) => ("user", None),
            Some(AssignedBy::Rule(id)) => (
                "rule",
                Some(
                    self.state
                        .config
                        .rules
                        .list
                        .iter()
                        .find(|r| r.id == *id)
                        .map(|r| r.name.clone())
                        .unwrap_or_else(|| id.to_string()),
                ),
            ),
            Some(AssignedBy::Migration) | None => ("migration", None),
        }
    }

    /// The CLI's view of one item as far as the fence knows it: identity, file name, size, the
    /// times it keeps and where it is filed. What is read from the file itself (a shortcut's
    /// target, the kind that follows from it, the creation time) stays empty here:
    /// [`item_disk_facts`] fills it in on the thread of the client's connection.
    pub(super) fn item_dto(&self, f: &Fence, it: &Item) -> ItemDto {
        let (assigned_by, rule) = self.assignment_of(f, it.id);
        let path = (!it.is_namespace())
            .then(|| it.path().map(str::to_string))
            .flatten();
        let file_name = item_file_name(it);
        let ext = if it.is_folder || it.is_namespace() {
            String::new()
        } else {
            rules::ext_of(&file_name)
        };
        ItemDto {
            id: it.id,
            name: it.display_name.clone(),
            file_name,
            path,
            is_folder: it.is_folder,
            kind: if it.is_namespace() {
                "namespace".into()
            } else {
                String::new()
            },
            ext,
            size: it.size,
            modified: (it.mtime > 0).then_some(it.mtime),
            created: None,
            open_count: it.open_count,
            last_opened: it.last_opened,
            shortcut_target: None,
            shortcut_arguments: None,
            cloud: shell::cloud_mark(it.attrs, it.is_folder)
                .map(|mark| format!("{mark:?}").to_lowercase()),
            fence: f.id,
            fence_title: f.title.clone(),
            assigned_by: assigned_by.to_string(),
            rule,
        }
    }

    /// `{"item": ItemDto}` for a mutation result; the item's file is read on the client's
    /// thread, which puts the whole item in that place of the reply.
    fn item_extra(&mut self, id: ItemId) -> IpcResult {
        let Some((f, it)) = self.locate_item(id) else {
            return Err(IpcError::internal(format!("item {id} vanished")));
        };
        let mut item = [self.item_dto(f, it)];
        let known = to_json(&item[0])?;
        self.ipc_disk = Some(Box::new(move |mut reply| {
            item_disk_facts(&mut item);
            if let Some(place) = reply.result.as_mut().and_then(|r| r.get_mut("item"))
                && let Ok(read) = to_json(&item[0])
            {
                *place = read;
            }
            reply
        }));
        Ok(json!({ "item": known }))
    }

    /// The fence an item is listed in, with the item.
    fn locate_item(&self, id: ItemId) -> Option<(&Fence, &Item)> {
        let it = self
            .state
            .item(id)
            .filter(|it| it.orphaned_since.is_none())?;
        let fence = if self.state.is_portal_item(id) {
            self.state.portal_of_item(id)
        } else {
            self.state.config.fence_of_item(self.state.layout, id)
        }?;
        self.state.fence(fence).map(|f| (f, it))
    }

    fn planned_move_dto(&self, m: &crate::state::PlannedRuleMove) -> PlannedMoveDto {
        let title = |id: FenceId| {
            self.state
                .fence(id)
                .map(|f| f.title.clone())
                .unwrap_or_default()
        };
        let item = self.state.item(m.item);
        let (rule, rule_name) = match m.by {
            AssignedBy::Rule(id) => (
                Some(id),
                self.state
                    .config
                    .rules
                    .list
                    .iter()
                    .find(|r| r.id == id)
                    .map(|r| r.name.clone()),
            ),
            _ => (None, None),
        };
        let from = m.from.or_else(|| self.state.inbox_id()).unwrap_or_default();
        PlannedMoveDto {
            item: m.item,
            name: item.map(|it| it.display_name.clone()).unwrap_or_default(),
            path: item.and_then(|it| {
                (!it.is_namespace())
                    .then(|| it.path().map(str::to_string))
                    .flatten()
            }),
            from,
            from_title: title(from),
            to: m.to,
            to_title: title(m.to),
            rule,
            rule_name,
        }
    }

    fn rule_entry(&self, index: usize, rule: &Rule) -> RuleEntry {
        RuleEntry {
            index,
            rule: rule.clone(),
            target_title: match rule.target {
                Target::Fence(id) => self.state.fence(id).map(|f| f.title.clone()),
                Target::Inbox => None,
            },
        }
    }

    fn rule_list_dto(&self) -> RuleListDto {
        let rules = &self.state.config.rules;
        RuleListDto {
            default_target: rules.default_target,
            keep_updated: rules.keep_updated,
            unmatched: rules.unmatched,
            list: rules
                .list
                .iter()
                .enumerate()
                .map(|(i, r)| self.rule_entry(i, r))
                .collect(),
        }
    }

    // ---- helpers -------------------------------------------------------------------------

    /// `auto-cli-<yyyy-mm-dd HH:MM:SS>` snapshot of the current layouts, keeping only the newest
    /// few. Older auto snapshots make room first; when the list is still full of the user's own
    /// snapshots none is taken (a warning is queued) rather than evicting one of theirs.
    fn auto_snapshot(&mut self) -> Option<Uuid> {
        if !auto_snapshot_slot(&mut self.state.config.snapshots, None) {
            self.ipc_warnings.push(SNAPSHOT_LIMIT_WARNING.to_string());
            return None;
        }
        // Room is guaranteed now, so `save_snapshot`'s eviction cannot trigger.
        Some(self.state.save_snapshot(&auto_snapshot_name()))
    }

    /// Quick-hide state; `None` before the desktop anchor exists.
    fn fences_hidden(&self) -> Option<bool> {
        self.anchor.borrow().as_ref().map(|a| a.fences_hidden())
    }

    fn rules_mutated(&mut self) {
        self.state.mark_dirty();
        self.schedule_save();
        self.push_settings_state();
    }

    fn tab_unsupported(&self, f: &Fence, host: FenceId) -> IpcError {
        let title = self
            .state
            .fence(host)
            .map(|h| h.title.clone())
            .unwrap_or_default();
        unsupported(format!(
            "{:?} is a tab inside {title:?} and has no window of its own",
            f.title
        ))
        .hint(format!("use the host fence {title:?}"))
    }

    // ---- fence mutations -----------------------------------------------------------------

    /// `fences.create`'s tool, text and script, checked: the tool and what it starts with.
    fn ipc_tool_spec(
        &self,
        name: &str,
        text: Option<&str>,
        script: Option<&str>,
    ) -> std::result::Result<super::tools::NewTool, IpcError> {
        use super::tools::NewTool;
        match name {
            "note" => Ok(NewTool::Note(text.unwrap_or_default().to_string())),
            // One clock is enough: the desktop shows a second one nowhere better.
            "clock" if self.has_clock() => Err(IpcError::new(
                ErrorCode::LimitReached,
                "the desktop has a clock already",
            )
            .hint("pecofence-cli fence list shows it (tool: clock)")),
            "clock" => Ok(NewTool::Clock),
            "script" => {
                let Some(path) = script.filter(|p| !p.trim().is_empty()) else {
                    return Err(IpcError::usage("a script fence needs --script <file>")
                        .hint("pecofence-cli fence create --script C:\\path\\weather.ps1"));
                };
                // `plugin:<id>`: an installed plugin's fence.
                let plugin = super::plugins::plugin_id(path).and_then(|id| self.plugin(id));
                if plugin.is_none() && !std::path::Path::new(path).is_file() {
                    return Err(IpcError::new(
                        ErrorCode::InvalidValue,
                        format!("no such script: {path}"),
                    )
                    .hint("Give the full path of an existing .ps1, .py, .cmd, .bat, .js or .exe"));
                }
                Ok(NewTool::Script(path.to_string()))
            }
            other => Err(IpcError::invalid_value(
                format!("unknown tool {other:?}"),
                &["note", "clock", "script"],
            )),
        }
    }

    /// `fences.create` with `smart` (a template) or `smartSpec` (a whole search), and
    /// `smartMatch` for either.
    fn ipc_create_smart(
        &mut self,
        title: Option<&str>,
        rect: Option<Rect>,
        template: Option<&str>,
        spec: Option<pecofence_core::smart::SmartSpec>,
        matching: Option<pecofence_core::smart::SmartMatch>,
    ) -> IpcResult {
        use pecofence_core::smart::Template;
        let title = title.map(|t| checked_name("title", t)).transpose()?;
        let (mut spec, default_title) = match (template, spec) {
            (_, Some(spec)) => (spec, None),
            (Some(key), None) => {
                let keys: Vec<&str> = Template::ALL.iter().map(|t| t.key()).collect();
                let t = Template::parse(key).ok_or_else(|| {
                    IpcError::invalid_value(format!("unknown smart fence template {key:?}"), &keys)
                })?;
                let spec = t.spec(&super::smart::known_folders()).ok_or_else(|| {
                    unsupported("the template's folder is unknown on this computer")
                })?;
                (spec, Some(t.title()))
            }
            (None, None) => return Err(unsupported("no search given")),
        };
        if let Some(m) = matching {
            spec.matching = m;
            // A template keeps to files with a row of its own: with any, that row would let
            // every file of its folders in (a written search leaves it out the same way).
            if template.is_some() && m == pecofence_core::smart::SmartMatch::Any {
                spec.all_of
                    .retain(|c| !matches!(c, pecofence_core::Cond::FilesOnly));
            }
        }
        if let Some(problem) = spec.problem() {
            return Err(IpcError::invalid_value(problem, &[]));
        }
        if let Some(folder) = spec.folders.iter().find(|f| !Path::new(f).is_dir()) {
            return Err(IpcError::invalid_value(
                format!("no folder at {folder}"),
                &[],
            ));
        }
        let rect = match rect {
            Some(r) => {
                validate_rect(r, &self.state.work_areas)?;
                Some(rect_to_win(r))
            }
            None => None,
        };
        let (cx, cy) = self
            .state
            .work_areas
            .first()
            .map(|a| ((a.left + a.right) / 2, (a.top + a.bottom) / 2))
            .ok_or_else(|| unsupported("no monitor is connected"))?;
        let id = self
            .create_smart_fence(spec, title.as_deref().or(default_title), rect, cx, cy)
            .ok_or_else(|| unsupported("no room for another fence"))?;
        self.push_settings_state();
        Ok(mutation(true, None, self.fence_extra(id)?))
    }

    fn ipc_create_fence(
        &mut self,
        title: Option<&str>,
        rect: Option<Rect>,
        monitor: Option<&str>,
        portal: Option<&str>,
        tool: Option<super::tools::NewTool>,
    ) -> IpcResult {
        let title = title.map(|t| checked_name("title", t)).transpose()?;
        let title = title.as_deref();
        // Centre to place the fence around when no rect was given.
        let (cx, cy) = match rect {
            Some(r) => {
                validate_rect(r, &self.state.work_areas)?;
                (r.x + r.w / 2, r.y + r.h / 2)
            }
            None => {
                let ids: Vec<&str> = self
                    .state
                    .work_areas
                    .iter()
                    .map(|w| w.device_path.as_str())
                    .collect();
                let area = match monitor {
                    Some(m) => self
                        .state
                        .work_areas
                        .iter()
                        .find(|w| w.device_path == m)
                        .ok_or_else(|| {
                            IpcError::invalid_value(format!("unknown monitor {m:?}"), &ids)
                                .hint("Run `pecofence-cli monitor list`")
                        })?,
                    None => self
                        .state
                        .work_areas
                        .first()
                        .ok_or_else(|| unsupported("no monitor is connected"))?,
                };
                ((area.left + area.right) / 2, (area.top + area.bottom) / 2)
            }
        };
        if let Some(folder) = portal {
            return self.ipc_create_portal(folder, title, rect, cx, cy);
        }
        if self.state.fences().len() >= pecofence_core::config_store::MAX_FENCES {
            return Err(IpcError::new(
                ErrorCode::LimitReached,
                format!(
                    "{} fences already exist (the maximum)",
                    pecofence_core::config_store::MAX_FENCES
                ),
            )
            .hint("Delete or merge a fence first"));
        }
        let requested = rect;
        if let Some(tool) = tool {
            if self.held_scripts_wait() {
                // A new tool fence turns 小工具 on, and the switch starts every script.
                let held = self.state.config.held_scripts();
                return Err(IpcError::new(
                    ErrorCode::Unsupported,
                    format!(
                        "小工具 is off and {} script(s) of an imported configuration wait for it: {}",
                        held.len(),
                        held.join(", ")
                    ),
                )
                .hint(
                    "Read the scripts; `pecofence-cli settings set tools.enabled true` starts them and allows new tool fences",
                ));
            }
            let rect = rect.map(rect_to_win);
            let id = self
                .create_tool_fence(tool, title, rect, cx, cy)
                .ok_or_else(|| unsupported("no monitor to place the fence on"))?;
            self.push_settings_state();
            return Ok(mutation(true, None, self.fence_extra(id)?));
        }
        let rect = match rect {
            Some(r) => rect_to_win(r),
            None => self.place_new_fence(3, 200.0, cx, cy, None),
        };
        let id = self
            .create_fence_at(rect, title)
            .ok_or_else(|| unsupported("no monitor to place the fence on"))?;
        self.push_settings_state();
        let adj = requested
            .zip(self.expanded_rect(id))
            .and_then(|(r, applied)| adjusted(r, applied, "clamped"));
        Ok(mutation(
            true,
            None,
            with_adjusted(self.fence_extra(id)?, adj)?,
        ))
    }

    fn ipc_create_portal(
        &mut self,
        folder: &str,
        title: Option<&str>,
        rect: Option<Rect>,
        cx: i32,
        cy: i32,
    ) -> IpcResult {
        let folder = PathBuf::from(folder.trim());
        if !folder.is_dir() {
            return Err(IpcError::new(
                ErrorCode::InvalidValue,
                format!("{} is not an existing folder", folder.display()),
            )
            .hint("Pass the full path of a folder for --portal"));
        }
        let canonical = super::portals::portal_folder(folder);
        let wanted = canonical.to_string_lossy().to_lowercase();
        let existing_portal = |app: &App| {
            app.state
                .fences()
                .iter()
                .find(|f| {
                    app.state
                        .portal_root(f.id)
                        .is_some_and(|p| p.to_string_lossy().to_lowercase() == wanted)
                })
                .map(|f| f.id)
        };
        if let Some(id) = existing_portal(self) {
            return Ok(mutation(false, None, self.fence_extra(id)?));
        }
        if self.state.fences().len() >= pecofence_core::config_store::MAX_FENCES {
            return Err(IpcError::new(
                ErrorCode::LimitReached,
                format!(
                    "{} fences already exist (the maximum)",
                    pecofence_core::config_store::MAX_FENCES
                ),
            )
            .hint("Delete or merge a fence first"));
        }
        // The folder was looked at above, on this thread: the reply names the fence.
        self.create_portal_found(Ok(canonical), cx, cy, None, None);
        let id = existing_portal(self)
            .ok_or_else(|| IpcError::internal("the portal fence was not created; see the log"))?;
        // setBounds reports what it had to change; keep that for this reply.
        let adj = match rect {
            Some(r) => self
                .ipc_set_bounds(&id.to_string(), r)?
                .get("adjusted")
                .cloned(),
            None => None,
        };
        if let Some(title) = title.map(str::trim).filter(|t| !t.is_empty()) {
            self.apply_fence_prop(id, fence_options::FenceProp::Title(title.to_string()));
        }
        self.push_settings_state();
        let mut extra = self.fence_extra(id)?;
        if let (Some(adj), Value::Object(map)) = (adj, &mut extra) {
            map.insert("adjusted".into(), adj);
        }
        Ok(mutation(true, None, extra))
    }

    fn ipc_delete_fence(&mut self, sel: &str) -> IpcResult {
        let id = self.resolve_fence(sel)?;
        let f = self.fence_or_err(id)?.clone();
        if f.kind == FenceKind::Inbox {
            return Err(unsupported(format!(
                "{:?} is the inbox fence (the desktop itself) and cannot be deleted; fence set inbox hideWhenEmpty true hides it while it is empty",
                f.title
            )));
        }
        // Memberships are about to move back to the inbox: keep a way back.
        let snapshot = (f.kind != FenceKind::FolderPortal && self.state.own_item_count(&f) > 0)
            .then(|| self.auto_snapshot())
            .flatten();
        self.delete_fence(id);
        if self.state.fence(id).is_some() {
            return Err(IpcError::internal(
                "the fence could not be deleted; see the log",
            ));
        }
        self.push_settings_state();
        Ok(mutation(true, snapshot, json!({ "deleted": id })))
    }

    /// `sel` names the fence 像桌面一样排列 arranges (unknown selectors are not).
    fn is_desktop_arranged(&self, sel: &str) -> bool {
        self.resolve_fence(sel).is_ok_and(|id| {
            self.fences
                .get(&self.state.host_of(id))
                .is_some_and(|w| w.is_desktop_arranged())
        })
    }

    fn ipc_set_bounds(&mut self, sel: &str, rect: Rect) -> IpcResult {
        self.set_bounds_from_cli(sel, rect, false)
    }

    /// `glide_height` (`fences.fit`): a change of the height alone on an open fence glides
    /// there, as 适应内容大小 in the fence menu does; anything else is placed at once.
    fn set_bounds_from_cli(&mut self, sel: &str, rect: Rect, glide_height: bool) -> IpcResult {
        let id = self.resolve_fence(sel)?;
        let before = self.fence_or_err(id)?.clone();
        if let Some(host) = before.tab_host {
            return Err(self.tab_unsupported(&before, host));
        }
        let work = validate_rect(rect, &self.state.work_areas)?;
        // The saved geometry keeps a fence inside its work area (`geometry::denormalize`), so
        // the window goes to that same rect, the one the reply's `adjusted` names.
        let mut placed = clamp_to_work(rect, &work);
        // (A docked fence is placed by its strip, and may be longer than the room below that.)
        if self.docked_at(id).is_some() {
            placed.y = rect.y.min(work.bottom - 1).max(work.top);
        }
        if placed != rect {
            tracing::info!(
                %id,
                requested = ?(rect.x, rect.y, rect.w, rect.h),
                placed = ?(placed.x, placed.y, placed.w, placed.h),
                "cli rect clamped onto the work area"
            );
        }
        // Same steps as a user move/resize (`FenceBoundsChanged`) and the cell snap: the
        // window first, then the state with the expanded height. Rolled up, only the title bar
        // shows; `h` becomes the height it unrolls to.
        let full = rect_to_win(placed);
        self.dock_for_place(id, full);
        let Some(w) = self.fences.get(&id) else {
            return Err(IpcError::internal("the fence has no window"));
        };
        // Rolled by the fence's state: a roll-up still in flight (`fence roll` just before)
        // has not set the window's flag yet, and taking that flag opened the fence again.
        let rolled = self
            .state
            .fence(id)
            .map_or_else(|| w.is_rolled(), |f| f.rolled_up || w.is_rolled());
        // An explicit place is where the fence rests, even at the top a push gave it.
        self.ctx.behavior.release_push(w.hwnd());
        // Rolled with 向上展开, the title row goes to the bottom of the rect, where it opens
        // upward into it (the rect is on the screen, so it fits above the row).
        if rolled && self.state.fence(id).is_some_and(|f| f.opens_upward()) {
            w.set_row_at_bottom(true);
        }
        let cur = w.rect();
        let top = if w.row_at_bottom() {
            cur.bottom - placed.h
        } else {
            cur.top
        };
        let height_only = !rolled
            && !w.is_rolled()
            && !w.rolling()
            && full.left == cur.left
            && full.right == cur.right
            && full.top == top;
        w.set_compact_align(self.state.fence_side(id, crate::state::px_rect(&full)));
        if glide_height && height_only {
            // The window snaps by itself when it cannot animate (hidden, animations off).
            tracing::debug!(
                %id,
                from_h = cur.bottom - cur.top,
                to_h = placed.h,
                "cli fit: the height glides"
            );
            w.apply_height(placed.h, true);
        } else {
            if glide_height {
                tracing::debug!(%id, rolled, rolling = w.rolling(), "cli fit: placed at once");
            }
            // Also ends a roll in flight, whose tween would otherwise put its own size back.
            w.restore_geometry(full, rolled, placed.h);
        }
        self.record_bounds(id, full, rolled, placed.h, "cli");
        self.arrange_strips();
        self.apply_auto_height(id);
        self.sync_light();
        self.schedule_save();
        let changed = self.state.fence(id) != Some(&before);
        self.push_settings_state();
        let reason = if before.view.auto_height {
            "autoHeight"
        } else {
            "clamped"
        };
        let adj = self
            .expanded_rect(id)
            .and_then(|applied| adjusted(rect, applied, reason));
        Ok(mutation(
            changed,
            None,
            with_adjusted(self.fence_extra(id)?, adj)?,
        ))
    }

    fn ipc_move_to_monitor(&mut self, sel: &str, monitor: &str) -> IpcResult {
        let id = self.resolve_fence(sel)?;
        let f = self.fence_or_err(id)?.clone();
        if let Some(host) = f.tab_host {
            return Err(self.tab_unsupported(&f, host));
        }
        let ids: Vec<&str> = self
            .state
            .work_areas
            .iter()
            .map(|w| w.device_path.as_str())
            .collect();
        let Some(work) = self
            .state
            .work_areas
            .iter()
            .find(|w| w.device_path == monitor)
            .cloned()
        else {
            return Err(
                IpcError::invalid_value(format!("unknown monitor {monitor:?}"), &ids)
                    .hint("Run `pecofence-cli monitor list`"),
            );
        };
        if f.geometry.monitor == monitor {
            return Ok(mutation(false, None, self.fence_extra(id)?));
        }
        // Like `swap_monitors`: map onto the other work area keeping the anchored gaps, then
        // store the geometry re-normalised there. The tabs this window hosts share its place
        // on screen, so their saved geometry travels too (they have no window of their own to
        // report a move).
        for member in self.state.tabs_of(id) {
            let Some(geo) = self
                .state
                .fence(member)
                .map(|m| geometry::normalize(geometry::denormalize(&m.geometry, &work), &work))
            else {
                continue;
            };
            if let Some(fm) = self.state.fence_mut(member) {
                fm.geometry = geo;
            }
        }
        self.state.mark_dirty();
        self.end_peek_now();
        self.relayout_from_state();
        self.schedule_save();
        Ok(mutation(true, None, self.fence_extra(id)?))
    }

    fn ipc_merge(&mut self, fence: &str, into: &str) -> IpcResult {
        let a = self.resolve_fence(fence)?;
        let host = self.state.host_of(self.resolve_fence(into)?);
        let extra = |app: &App| -> IpcResult {
            Ok(json!({ "host": to_json(&app.fence_dto(app.fence_or_err(host)?))? }))
        };
        if a == host || self.state.host_of(a) == host {
            return Ok(mutation(false, None, extra(self)?));
        }
        self.end_docking(host);
        let Some(w) = self.fences.get(&host) else {
            return Err(IpcError::internal("the target fence has no window"));
        };
        let hwnd = w.hwnd();
        // i32::MIN = no pointer position: append to the strip (see `merge_slot_at`).
        self.handle(Command::MergeFence {
            fence: a,
            into: hwnd,
            at: (i32::MIN, i32::MIN),
        });
        let changed = self.state.host_of(a) == host;
        self.push_settings_state();
        Ok(mutation(changed, None, extra(self)?))
    }

    fn ipc_detach(&mut self, tab: &str) -> IpcResult {
        let id = self.resolve_fence(tab)?;
        let f = self.fence_or_err(id)?.clone();
        let Some(host) = f.tab_host else {
            return Ok(mutation(false, None, self.fence_extra(id)?));
        };
        let (x, y) = self
            .fences
            .get(&host)
            .map(|w| {
                let r = w.rect();
                ((r.left + r.right) / 2, (r.top + r.bottom) / 2)
            })
            .or_else(|| {
                self.state
                    .work_areas
                    .first()
                    .map(|w| ((w.left + w.right) / 2, (w.top + w.bottom) / 2))
            })
            .unwrap_or((400, 300));
        self.detach_tab(id, x, y, false);
        let changed = self.state.fence(id).is_some_and(|f| f.tab_host.is_none());
        self.push_settings_state();
        Ok(mutation(changed, None, self.fence_extra(id)?))
    }

    /// What `items.move` would do with each requested item (resolved and de-duplicated, in
    /// request order); shared by `items.planMove` and `items.move` itself.
    fn plan_item_move(
        &self,
        items: &[String],
        to: &str,
    ) -> std::result::Result<(FenceId, Vec<ItemMovePlanDto>), IpcError> {
        let to = self.resolve_fence(to)?;
        if self.fence_or_err(to)?.tool.is_some() {
            return Err(
                unsupported("a tool fence (note, clock, script) holds no desktop items")
                    .hint("Move the items to a virtual fence or `inbox`"),
            );
        }
        if self.fence_or_err(to)?.smart.is_some() {
            return Err(
                unsupported("a smart fence shows a search and holds no desktop items")
                    .hint("Move the items to a virtual fence or `inbox`; `fence set` changes what a smart fence finds"),
            );
        }
        let mut ids: Vec<ItemId> = Vec::new();
        for sel in items {
            let id = self.resolve_item(sel)?;
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        let into_portal = self.state.move_target_folder(to);
        let desktop = shell::user_desktop();
        let mut plan = Vec::with_capacity(ids.len());
        for id in ids {
            let Some((from, it)) = self.locate_item(id) else {
                return Err(IpcError::internal(format!("item {id} vanished")));
            };
            let path = (!it.is_namespace())
                .then(|| it.path().map(str::to_string))
                .flatten();
            // Into a portal only real files go (the Recycle Bin and friends are not files);
            // into a virtual fence, desktop items change membership and portal items are moved
            // out to the desktop folder as files.
            let file_dest = match (&into_portal, &path) {
                _ if from.id == to => None,
                (Some(dir), Some(_)) => Some(dir.clone()),
                (None, Some(_)) if self.state.is_portal_item(id) => desktop.clone(),
                _ => None,
            };
            let destination =
                file_dest.map(|dir| dir.join(item_file_name(it)).to_string_lossy().into_owned());
            let (action, reason) = if from.id == to {
                ("none", None)
            } else if into_portal.is_some() && path.is_none() {
                ("skip", Some("notAFile"))
            } else if into_portal.is_none()
                && !self.state.is_portal_item(id)
                && !self.state.config.items.contains_key(&id)
            {
                ("skip", Some("unsupported"))
            } else if into_portal.is_none()
                && self.state.is_portal_item(id)
                && destination.is_none()
            {
                // Out of a portal means onto the desktop folder, which could not be resolved.
                ("skip", Some("unsupported"))
            } else if let Some(dest) = &destination {
                // The shell would stop and ask "replace or skip?" on the user's screen.
                if Path::new(dest).exists() {
                    ("skip", Some("exists"))
                } else {
                    ("fileMove", None)
                }
            } else {
                ("membership", None)
            };
            plan.push(ItemMovePlanDto {
                item: id,
                name: it.display_name.clone(),
                path,
                from: from.id,
                from_title: from.title.clone(),
                action: action.to_string(),
                destination: (action == "fileMove" || reason == Some("exists"))
                    .then_some(destination)
                    .flatten(),
                reason: reason.map(str::to_string),
            });
        }
        Ok((to, plan))
    }

    fn ipc_move_items(&mut self, items: &[String], to: &str) -> IpcResult {
        let (to, plan) = self.plan_item_move(items, to)?;
        let accepted: Vec<ItemId> = plan
            .iter()
            .filter(|m| m.action == "membership" || m.action == "fileMove")
            .map(|m| m.item)
            .collect();
        let file_move = plan.iter().any(|m| m.action == "fileMove");
        let skipped: Vec<&ItemMovePlanDto> = plan.iter().filter(|m| m.action == "skip").collect();
        if !skipped.is_empty() {
            let names: Vec<String> = skipped
                .iter()
                .map(|m| match m.reason.as_deref() {
                    Some("exists") => format!("{} (a file of that name is already there)", m.name),
                    _ => format!("{} (cannot go into a folder)", m.name),
                })
                .collect();
            self.ipc_warnings.push(format!(
                "{} item(s) stayed where they are: {}",
                skipped.len(),
                names.join(", ")
            ));
        }
        let skipped = to_json(&skipped)?;
        if accepted.is_empty() {
            return Ok(mutation(
                false,
                None,
                json!({ "moved": 0, "to": to, "fileMove": false, "skipped": skipped }),
            ));
        }
        // A large re-filing of desktop items is a layout change worth a way back. Real file
        // moves (a portal on either side) are not: a snapshot could not undo them.
        let snapshot = (!file_move && accepted.len() >= BIG_MOVE_SNAPSHOT_ITEMS)
            .then(|| self.auto_snapshot())
            .flatten();
        // Portal sources / targets move real files on a worker thread; the fences update when
        // the shell reports back. Membership moves are no step of Ctrl+Z in the fences (that
        // undoes the user's); a real file move is one, noted when it has finished: its record
        // is in Windows' undo list, which Ctrl+Z in a fence hands file steps to.
        self.move_items_unrecorded(&accepted, to);
        self.push_settings_state();
        Ok(mutation(
            true,
            snapshot,
            json!({
                "moved": accepted.len(),
                "to": to,
                "fileMove": file_move,
                "skipped": skipped,
            }),
        ))
    }

    /// `fences.fit`: height to `fit.fittingHeight`. A tab resizes its host.
    fn ipc_fit(&mut self, sel: &str) -> IpcResult {
        let id = self.resolve_fence(sel)?;
        let f = self.fence_or_err(id)?.clone();
        if f.tool.is_some() {
            return Err(unsupported(
                "a tool fence (note, clock, script) has no icons to fit; resize its window with fence resize",
            ));
        }
        let host = self.state.host_of(id);
        self.end_docking(host);
        let Some(w) = self.fences.get(&host) else {
            return Err(unsupported(format!(
                "{:?} has no window to measure (its monitor is disconnected)",
                f.title
            )));
        };
        if w.active_fence() != id {
            return Err(unsupported(format!(
                "{:?} is a tab that is not shown right now, so it cannot be measured",
                f.title
            ))
            .hint(
                "Click its tab in the host window, or `pecofence-cli fence detach` it, then retry",
            ));
        }
        let Some(mut rect) = self.expanded_rect(host) else {
            return Err(unsupported(format!(
                "{:?} has no on-screen geometry (its monitor is disconnected)",
                f.title
            )));
        };
        // Measured at the fence's own size, never at a zoom's (`fence_window/zoom.rs`).
        w.end_zoom();
        let report = w
            .fit_report()
            .ok_or_else(|| IpcError::internal("the fence window has no view"))?;
        // One whose title row is at its bottom (a 向上展开 fence that opened upward) keeps that
        // edge.
        if self.state.fence(host).is_some_and(|h| h.bottom_anchored) {
            rect.y += rect.h - report.fitting_height_px;
        }
        rect.h = report.fitting_height_px;
        let result = self.set_bounds_from_cli(&host.to_string(), rect, true)?;
        let changed = result
            .get("changed")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let mut extra = self.fence_extra(id)?;
        if let (Some(adj), Value::Object(map)) = (result.get("adjusted").cloned(), &mut extra) {
            map.insert("adjusted".into(), adj);
        }
        Ok(mutation(changed, None, extra))
    }

    /// `items.rename`: a real rename inside the item's folder (see [`App::rename_item_to`]).
    fn ipc_rename_item(&mut self, sel: &str, name: &str, keep_ext: bool) -> IpcResult {
        let id = self.resolve_item(sel)?;
        let Some((_, it)) = self.locate_item(id) else {
            return Err(IpcError::internal(format!("item {id} vanished")));
        };
        if it.is_namespace() {
            return Err(unsupported(format!(
                "{:?} is a shell namespace item (This PC, Recycle Bin, …) and has no file to rename",
                it.display_name
            )));
        }
        let Some(old_path) = it.path() else {
            return Err(unsupported(format!("{:?} has no path", it.display_name)));
        };
        let old_file_name = old_path.rsplit('\\').next().unwrap_or(old_path).to_string();
        let is_folder = it.is_folder;
        let name = name.trim();
        let target = if is_folder || !keep_ext {
            name.to_string()
        } else {
            let old_ext = rules::ext_of(&old_file_name);
            if old_ext.is_empty() || rules::ext_of(name) == old_ext {
                name.to_string()
            } else {
                // `ext_of` lower-cases; the file keeps its own spelling (`.PDF`).
                let disk_ext = old_file_name.rfind('.').map_or("", |i| &old_file_name[i..]);
                format!("{name}{disk_ext}")
            }
        };
        if target == item_file_name(it) {
            return Ok(mutation(false, None, self.item_extra(id)?));
        }
        // On the UI thread by choice (2026-12-18, with feedback #351): the caller gets the
        // outcome in this answer. The name box and Ctrl+Z rename on a thread
        // (`rename_item_on_thread`).
        let new_path = self.rename_item_to(id, &target).map_err(|e| match e {
            RenameError::Unsupported => unsupported(format!("{sel:?} cannot be renamed")),
            RenameError::InvalidName => IpcError::invalid_value(
                format!("{target:?} is not a valid file name"),
                &["a non-empty name without \\ / : * ? \" < > |"],
            ),
            RenameError::Exists => IpcError::new(
                ErrorCode::InvalidValue,
                format!("{target:?} already exists in that folder"),
            )
            .hint("Pick another name, or move the existing item first"),
            RenameError::Denied(msg) | RenameError::Io(msg) => {
                IpcError::internal(format!("rename failed: {msg}"))
            }
        })?;
        // Portal ids are path hashes and change with the name; desktop ids are stable.
        let new_id = if self.state.item(id).is_some() {
            id
        } else {
            crate::state::portal_item_id(&new_path.to_string_lossy())
        };
        self.push_settings_state();
        Ok(mutation(
            true,
            None,
            json!({
                "item": self.item_extra(new_id).ok().and_then(|v| v.get("item").cloned()).unwrap_or(Value::Null),
                "path": new_path.to_string_lossy(),
            }),
        ))
    }

    // ---- event stream --------------------------------------------------------------------

    /// `events.subscribe`: registers the connection as a stream. The first tick's baseline is
    /// taken now, so the client sees only what changes after it subscribed.
    fn ipc_subscribe(
        &mut self,
        fence: Option<&str>,
        events: Option<&[String]>,
        reply: mpsc::Sender<Reply>,
    ) -> IpcResult {
        if self.ipc_subscribers.len() >= MAX_SUBSCRIBERS {
            return Err(IpcError::new(
                ErrorCode::LimitReached,
                format!("{MAX_SUBSCRIBERS} event streams are already open"),
            )
            .hint("Stop one of the running `pecofence-cli watch` processes"));
        }
        let fence_id = fence.map(|sel| self.resolve_fence(sel)).transpose()?;
        let events: Option<Vec<String>> = match events {
            None => None,
            Some(list) => {
                let mut names = Vec::new();
                for name in list {
                    let name = name.trim().to_ascii_lowercase();
                    if !EVENT_NAMES.contains(&name.as_str()) {
                        return Err(IpcError::invalid_value(
                            format!("unknown event {name:?}"),
                            EVENT_NAMES,
                        ));
                    }
                    if !names.contains(&name) {
                        names.push(name);
                    }
                }
                (!names.is_empty()).then_some(names)
            }
        };
        if self.ipc_subscribers.is_empty() {
            self.ipc_event_state = Some(self.event_state());
            window::set_timer(self.control.hwnd(), TIMER_IPC_EVENTS, EVENT_TICK_MS);
        }
        self.ipc_subscribers.push(IpcSubscriber {
            reply,
            fence: fence_id,
            events: events.clone(),
            seq: 0,
            last_sent: Instant::now(),
        });
        tracing::info!(target: "pecofence::ipc", subscribers = self.ipc_subscribers.len(), "event stream opened");
        Ok(json!({
            "subscribed": true,
            "fence": fence_id,
            "events": events.unwrap_or_else(|| EVENT_NAMES.iter().map(|s| s.to_string()).collect()),
            "heartbeatSecs": EVENT_HEARTBEAT_SECS,
        }))
    }

    /// The present fences and items in the shape the diff needs.
    fn event_state(&self) -> EventState {
        let mut state = EventState::default();
        for f in self.state.fences() {
            state.fences.insert(f.id, self.fence_dto_with(f, false));
            for it in self.state.unsorted_held_items_of(f) {
                state.items.insert(
                    it.id,
                    ItemSig {
                        fence: f.id,
                        fence_title: f.title.clone(),
                        name: it.display_name.clone(),
                        path: (!it.is_namespace())
                            .then(|| it.path().map(str::to_string))
                            .flatten(),
                        is_folder: it.is_folder,
                        is_namespace: it.is_namespace(),
                    },
                );
            }
        }
        state
    }

    /// An `ItemDto` for an item that is gone: what the last tick knew, no file metadata.
    fn removed_item_dto(id: ItemId, sig: &ItemSig) -> ItemDto {
        let file_name = sig
            .path
            .as_deref()
            .and_then(|p| p.rsplit('\\').next())
            .map(str::to_string)
            .unwrap_or_else(|| sig.name.clone());
        let ext = if sig.is_folder || sig.is_namespace {
            String::new()
        } else {
            rules::ext_of(&file_name)
        };
        ItemDto {
            id,
            name: sig.name.clone(),
            file_name,
            path: sig.path.clone(),
            is_folder: sig.is_folder,
            kind: if sig.is_namespace {
                "namespace".into()
            } else if sig.is_folder {
                "folders".into()
            } else {
                "other".into()
            },
            ext,
            size: 0,
            modified: None,
            created: None,
            open_count: 0,
            last_opened: None,
            shortcut_target: None,
            shortcut_arguments: None,
            cloud: None,
            fence: sig.fence,
            fence_title: sig.fence_title.clone(),
            assigned_by: "removed".into(),
            rule: None,
        }
    }

    /// `FenceDto` fields (camelCase) whose value differs, ignoring the animated ones.
    fn fence_changed_fields(old: &FenceDto, new: &FenceDto) -> Vec<String> {
        let (Ok(Value::Object(a)), Ok(Value::Object(b))) =
            (serde_json::to_value(old), serde_json::to_value(new))
        else {
            return Vec::new();
        };
        a.iter()
            .filter(|(k, v)| {
                !EVENT_IGNORED_FENCE_FIELDS.contains(&k.as_str()) && b.get(*k) != Some(v)
            })
            .map(|(k, _)| k.clone())
            .collect()
    }

    /// Diffs the present against the last tick, sends the resulting events to every subscriber
    /// whose filter admits them, and drops subscribers whose connection has gone. A quiet
    /// subscription gets a `heartbeat` every [`EVENT_HEARTBEAT_SECS`] so a vanished client is
    /// noticed within that time. Runs from the tick timer and right after CLI mutations.
    pub(super) fn ipc_events_tick(&mut self) {
        if self.ipc_subscribers.is_empty() {
            window::kill_timer(self.control.hwnd(), TIMER_IPC_EVENTS);
            self.ipc_event_state = None;
            return;
        }
        let now_state = self.event_state();
        let Some(prev) = self.ipc_event_state.take() else {
            self.ipc_event_state = Some(now_state);
            return;
        };
        let ts = pecofence_core::now_unix();
        let blank = |event: &str| EventDto {
            seq: 0,
            ts,
            event: event.to_string(),
            item: None,
            from: None,
            from_title: None,
            fence: None,
            changed: Vec::new(),
        };
        let mut events: Vec<EventDto> = Vec::new();
        for (id, cur) in &now_state.fences {
            match prev.fences.get(id) {
                None => events.push(EventDto {
                    fence: Some(cur.clone()),
                    ..blank("fence.created")
                }),
                Some(old) => {
                    let changed = Self::fence_changed_fields(old, cur);
                    if !changed.is_empty() {
                        events.push(EventDto {
                            fence: Some(cur.clone()),
                            changed,
                            ..blank("fence.changed")
                        });
                    }
                }
            }
        }
        for (id, old) in &prev.fences {
            if !now_state.fences.contains_key(id) {
                events.push(EventDto {
                    fence: Some(old.clone()),
                    ..blank("fence.deleted")
                });
            }
        }
        for (id, sig) in &now_state.items {
            let dto = || {
                self.locate_item(*id)
                    .map(|(f, it)| self.item_dto(f, it))
                    .unwrap_or_else(|| Self::removed_item_dto(*id, sig))
            };
            match prev.items.get(id) {
                None => events.push(EventDto {
                    item: Some(dto()),
                    ..blank("item.added")
                }),
                // Renamed on disk: the item keeps its record, and the stream shows the old file
                // removed and the new one added (also when it changed fence in the same tick:
                // the added event names the new fence).
                Some(old) if old.path != sig.path => {
                    events.push(EventDto {
                        item: Some(Self::removed_item_dto(*id, old)),
                        ..blank("item.removed")
                    });
                    events.push(EventDto {
                        item: Some(dto()),
                        ..blank("item.added")
                    });
                }
                Some(old) if old.fence != sig.fence => events.push(EventDto {
                    item: Some(dto()),
                    from: Some(old.fence),
                    from_title: Some(old.fence_title.clone()),
                    ..blank("item.moved")
                }),
                Some(_) => {}
            }
        }
        for (id, old) in &prev.items {
            if !now_state.items.contains_key(id) {
                events.push(EventDto {
                    item: Some(Self::removed_item_dto(*id, old)),
                    ..blank("item.removed")
                });
            }
        }
        self.ipc_event_state = Some(now_state);
        // Per stream: one whose filter admits none of the events still needs its heartbeat,
        // or a client that went away keeps its slot while other events flow.
        let heartbeat = [blank("heartbeat")];
        let mut gone = Vec::new();
        for (i, sub) in self.ipc_subscribers.iter_mut().enumerate() {
            let mut batch: &[EventDto] = &events;
            if !events.iter().any(|ev| Self::event_admitted(sub, ev)) {
                if sub.last_sent.elapsed() < Duration::from_secs(EVENT_HEARTBEAT_SECS) {
                    continue;
                }
                batch = &heartbeat;
            }
            sub.last_sent = Instant::now();
            for ev in batch {
                if !Self::event_admitted(sub, ev) {
                    continue;
                }
                sub.seq += 1;
                let mut ev = ev.clone();
                ev.seq = sub.seq;
                // An item that came or moved: its file is read on the stream's own thread,
                // which writes the events in the order they were sent.
                let reads = matches!(ev.event.as_str(), "item.added" | "item.moved");
                let line = move |mut ev: EventDto| {
                    if reads && let Some(item) = ev.item.as_mut() {
                        item_disk_facts(std::slice::from_mut(item));
                    }
                    match serde_json::to_value(&ev) {
                        Ok(v) => Response::ok(v),
                        Err(e) => Response::err(IpcError::internal(format!("event: {e}"))),
                    }
                };
                let line = if reads {
                    Reply::Later(Box::new(move || line(ev)))
                } else {
                    Reply::Now(line(ev))
                };
                if sub.reply.send(line).is_err() {
                    gone.push(i);
                    break;
                }
            }
        }
        for i in gone.into_iter().rev() {
            self.ipc_subscribers.remove(i);
            tracing::info!(target: "pecofence::ipc", subscribers = self.ipc_subscribers.len(), "event stream closed");
        }
        if self.ipc_subscribers.is_empty() {
            window::kill_timer(self.control.hwnd(), TIMER_IPC_EVENTS);
            self.ipc_event_state = None;
        }
    }

    /// Whether `ev` passes a subscriber's `fence` / `events` filter (heartbeats always do).
    fn event_admitted(sub: &IpcSubscriber, ev: &EventDto) -> bool {
        if ev.event == "heartbeat" {
            return true;
        }
        if let Some(list) = &sub.events
            && !list.contains(&ev.event)
        {
            return false;
        }
        match sub.fence {
            None => true,
            Some(f) => {
                ev.fence.as_ref().is_some_and(|d| d.id == f)
                    || ev.item.as_ref().is_some_and(|i| i.fence == f)
                    || ev.from == Some(f)
            }
        }
    }

    fn ipc_add_rule(
        &mut self,
        name: &str,
        target: &str,
        all_of: &[pecofence_core::Cond],
        index: Option<usize>,
    ) -> IpcResult {
        let name = checked_name("rule name", name)?;
        check_rule_conditions(all_of)?;
        let target = if is_inbox_alias(target) {
            Target::Inbox
        } else {
            let id = self.resolve_fence(target)?;
            let f = self.fence_or_err(id)?;
            if f.kind == FenceKind::FolderPortal {
                return Err(unsupported(
                    "a folder portal cannot be a rule target (it shows a folder, not desktop items)",
                )
                .hint("Target a virtual fence or `inbox`"));
            }
            if f.tool.is_some() {
                return Err(unsupported(
                    "a tool fence (note, clock, script) cannot be a rule target (it holds no desktop items)",
                )
                .hint("Target a virtual fence or `inbox`"));
            }
            if f.smart.is_some() {
                return Err(unsupported(
                    "a smart fence cannot be a rule target (it shows its search, not desktop items)",
                )
                .hint("Target a virtual fence or `inbox`"));
            }
            Target::Fence(id)
        };
        let rule = Rule::new(&name, target, all_of.to_vec());
        let list = &mut self.state.config.rules.list;
        let at = index.map_or(list.len(), |i| i.min(list.len()));
        list.insert(at, rule.clone());
        self.rules_mutated();
        let entry = self.rule_entry(at, &rule);
        Ok(mutation(true, None, json!({ "rule": to_json(&entry)? })))
    }
}

#[cfg(test)]
mod disk_part_tests {
    use super::*;

    /// The item as `App::item_dto` leaves it: nothing read from the file yet.
    fn known(path: Option<&Path>, file_name: &str, is_folder: bool, kind: &str) -> ItemDto {
        ItemDto {
            id: Uuid::nil(),
            name: file_name.into(),
            file_name: file_name.into(),
            path: path.map(|p| p.to_string_lossy().into_owned()),
            is_folder,
            kind: kind.into(),
            ext: if is_folder || path.is_none() {
                String::new()
            } else {
                rules::ext_of(file_name)
            },
            size: 0,
            modified: None,
            created: None,
            open_count: 0,
            last_opened: None,
            shortcut_target: None,
            shortcut_arguments: None,
            cloud: None,
            fence: Uuid::nil(),
            fence_title: "t".into(),
            assigned_by: "user".into(),
            rule: None,
        }
    }

    /// What the reply's thread reads: an Internet shortcut's target, the kind and the creation
    /// time; a namespace item and a file that is gone stay as the fence knew them.
    #[test]
    fn the_disk_part_fills_target_kind_and_creation_time() {
        let dir = std::env::temp_dir().join(format!("pf-item-disk-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let url = dir.join("site.url");
        std::fs::write(&url, "[InternetShortcut]\r\nURL=https://example.com/\r\n").unwrap();
        let mut items = [
            known(Some(&url), "site.url", false, ""),
            known(Some(&dir.join("sub")), "sub", true, ""),
            known(Some(&dir.join("gone.txt")), "gone.txt", false, ""),
            known(None, "Recycle Bin", false, "namespace"),
        ];
        item_disk_facts(&mut items);
        let [url, folder, gone, bin] = &items;
        assert_eq!(url.shortcut_target.as_deref(), Some("https://example.com/"));
        assert!(url.created.is_some() && !url.kind.is_empty(), "{url:?}");
        assert_eq!(folder.kind, "folders");
        assert!(folder.created.is_some());
        assert!(gone.created.is_none() && !gone.kind.is_empty(), "{gone:?}");
        assert_eq!((bin.kind.as_str(), bin.created), ("namespace", None));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
