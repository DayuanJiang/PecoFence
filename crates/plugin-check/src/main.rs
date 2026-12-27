//! `pecofence-plugin-check <plugin dir> [--seconds 60] [--fixture answers.json] [--lang en]
//! [--settings '{"key": value}'] [--json result.json]`
//!
//! Runs a plugin's `main.js` for a while in PecoFence's own plugin host (`crates/plugin-host`)
//! with fake host functions, on any system: `pf.http` answers come from the fixture or say
//! "offline", the clipboard and the computer's state are fixed values, nothing reaches Windows or
//! the network. It drives the fence through what a user does (resize, hide and show, settings, a
//! time change, a click on every row and cell with an id, each menu entry and command, a dropped
//! file, a drag out of each row with one) and calls each of its methods (plugin.json's
//! `methods`) once with arguments that fit, then leaves it at rest, and reports every pf call, every refused permission, the hosts
//! the plugin tried, how often it showed a view, its memory and its slowest call. The plugin
//! repository's checks run it on every pull request. Ends with `RESULT: PASS` or `RESULT: FAIL`
//! (exit code 0 or 1); WARN lines are the soft rules of the repository's AGENTS.md, and what
//! PecoFence left out of a view (`left_out.rs`: a key it does not know, a field of the wrong
//! type, a style property or value it does not read), each with its place and the name meant.
//!
//! The plugin of a file manager (`permissions.fileManager`) has no fence: its main.js reads the
//! answers in README.md instead (a code block ```json answers, see [`check_file_manager`]).

use pecofence_core::FenceId;
use pecofence_core::folder_write;
use pecofence_core::plugins::{
    DEVICES, Permissions, device_host, fence_settings, local_class, parse_manifest,
};
use pecofence_core::web_address::WebAddress;
use pecofence_plugin_host::{self as host, Command, Host, Note, Output, Start, Stopped};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

mod left_out;

/// The folder the user picks (`pf.folder.pick`) in the checker.
const PICKED: &str = r"C:\Users\me\Documents\Picked";

const OFFLINE: &str =
    "offline (pecofence-plugin-check has no network; give answers with --fixture)";

/// What the plugin did, as the host saw it.
#[derive(Default)]
struct Log {
    calls: BTreeMap<String, u64>,
    refused: Vec<String>,
    /// Requests by host (`host:port` for one to permissions.local): all of them, and those at
    /// rest.
    hosts: BTreeMap<String, (u64, u64)>,
    last_view: Value,
    /// `pf.show` calls whose view had a container, and why PecoFence would not show a container
    /// of a view, with how often.
    containers: usize,
    not_shown: BTreeMap<String, usize>,
    /// The ids two rows, two cells or two text boxes of one view shared, and in how many views.
    repeated: BTreeMap<String, usize>,
    /// The `d` of canvas paths that do not read (their start), and in how many views.
    unread_paths: BTreeMap<String, usize>,
    /// A canvas of a view had more groups that clip or fade than get a layer.
    layers_over: bool,
    /// What PecoFence left out of the views, by kind of place (its path without the numbers):
    /// the first place with what is wrong there, and how often it came.
    left_out: BTreeMap<String, (String, usize)>,
    rest_show_calls: usize,
    js_ms: f64,
    rest_js_ms: f64,
    slowest: (f64, String),
    memory: usize,
    data: BTreeMap<String, String>,
    /// What the plugin wrote into the picked folder [`PICKED`]: a file's text, or None for a
    /// folder it made.
    folder: BTreeMap<String, Option<String>>,
    /// Errors that escaped a handler, a timer or a Promise ("<run>: <message> <stack line>"),
    /// and how often each came.
    errors: BTreeMap<String, usize>,
}

struct Fake {
    /// Address prefixes and their answers ({status, headers, body}).
    fixture: Vec<(String, Value)>,
    rest: AtomicBool,
    log: Mutex<Log>,
    /// The first program of `apps`: it runs all along, and is in front until the first
    /// `pf.apps.front` answers (the `apps` event later says it is not).
    app: Option<String>,
    front_asked: AtomicBool,
    /// The device addresses of the fence's `device` settings (`--settings`): a `lan` request
    /// goes only to one of them, as in the app.
    devices: Vec<String>,
    permissions: Permissions,
}

impl Fake {
    fn log(&self) -> MutexGuard<'_, Log> {
        self.log.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn url_host(url: &str) -> String {
    let rest = url.split_once("://").map_or("", |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit('@').next().unwrap_or_default();
    host.split(':')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
}

/// At most 160 characters of a JSON value, for the report.
fn short(v: &Value) -> String {
    let s = v.to_string();
    match s.char_indices().nth(160) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s,
    }
}

impl Host for Fake {
    fn call(&self, _: FenceId, name: &str, args: Value) -> Result<Value, String> {
        // The plugin host checked the call against the manifest already (`host::refusal`, and
        // again at each redirect); refused calls come to `note`.
        let arg = |i: usize| args.get(i).and_then(Value::as_str).unwrap_or_default();
        let mut log = self.log();
        match name {
            "http.get" | "http.post" | "http.save" => {
                let url = arg(0);
                if args[1]["local"] == "lan" && !self.devices.contains(&url_host(url)) {
                    return Err(format!(
                        "{} is not the address of a device typed in this fence's settings: refused",
                        url_host(url)
                    ));
                }
                let answer = self
                    .fixture
                    .iter()
                    .filter(|(p, _)| url.starts_with(p.as_str()));
                let (_, a) = answer.max_by_key(|(p, _)| p.len()).ok_or(OFFLINE)?;
                let field = |k: &str, or: Value| a.get(k).cloned().unwrap_or(or);
                // A save puts a picture into the data as the app does (a 200 answer only) and
                // answers with no body.
                if let Some(file) = args[1]["save"].as_str().filter(|_| name == "http.save") {
                    let status = field("status", json!(200));
                    if status == 200 {
                        log.data.insert(file.to_string(), "(picture)".into());
                    }
                    return Ok(
                        json!({ "status": status, "headers": field("headers", json!({})), "body": "" }),
                    );
                }
                Ok(json!({
                    "status": field("status", json!(200)),
                    "headers": field("headers", json!({})),
                    "body": field("body", json!("")),
                }))
            }
            "data.read" => Ok(log.data.get(arg(0)).map_or(Value::Null, |t| json!(t))),
            "data.write" => {
                let text = args.get(1).map_or(String::new(), |v| match v {
                    Value::String(s) => s.clone(),
                    v => v.to_string(),
                });
                log.data.insert(arg(0).to_string(), text);
                Ok(Value::Null)
            }
            // Bytes are kept as the base64 they came in.
            "data.writeBytes" => {
                folder_write::decode_base64(arg(1)).ok_or_else(|| format!("{name}: not base64"))?;
                log.data.insert(arg(0).to_string(), arg(1).to_string());
                Ok(Value::Null)
            }
            "data.readBytes" => {
                let kept = log.data.get(arg(0));
                Ok(json!(
                    kept.filter(|t| folder_write::decode_base64(t).is_some())
                ))
            }
            "data.reveal" | "folder.reveal" => Ok(Value::Null),
            "data.list" => Ok(json!(log.data.keys().collect::<Vec<_>>())),
            "data.remove" => Ok(log
                .data
                .remove(arg(0))
                .map_or(json!(false), |_| json!(true))),
            // The shapes of the app's answers (crates/app/src/app/light_host.rs).
            "clipboard.text" => Ok(json!({ "text": "text on the clipboard", "truncated": false })),
            "clipboard.files" => Ok(json!([r"C:\Users\me\Desktop\notes.txt"])),
            "sys.cpu" => Ok(json!(12)),
            "sys.memory" => Ok(json!(38)),
            "sys.drives" => Ok(json!([
                { "letter": "C", "free": 200_000_000_000u64, "size": 500_000_000_000u64 }
            ])),
            "sys.ip" => Ok(json!("192.168.1.20")),
            "sys.network" => Ok(json!([{
                "up": true, "gateway": true, "physical": true, "addresses": ["192.168.1.20"],
                "bytesReceived": 4_800_000_000u64, "bytesSent": 320_000_000u64
            }])),
            "sys.battery" => Ok(json!({ "percent": 80, "plugged": true })),
            "sys.gpu" => Ok(json!([
                { "name": "NVIDIA GeForce RTX 3060", "load": 23, "temperature": 56 }
            ])),
            "run" => Ok(json!({ "code": 0, "output": "" })),
            // The picked folder, empty at first, and what the plugin writes there, with the
            // app's checks of the path (crates/app/src/app/light_host.rs).
            "folder.pick" => Ok(json!(PICKED)),
            "folder.list" => {
                let dir = format!("{}\\", arg(0).trim_end_matches('\\'));
                let entry = |(p, f): (&String, &Option<String>)| {
                    let name = p.strip_prefix(&dir).filter(|n| !n.contains('\\'))?;
                    let size = f.as_ref().map_or(0, String::len);
                    Some(
                        json!({ "name": name, "path": p, "folder": f.is_none(), "size": size, "modified": 0 }),
                    )
                };
                let items: Vec<_> = log.folder.iter().filter_map(entry).collect();
                Ok(json!({ "items": items, "cut": false }))
            }
            "folder.read" => Ok(json!(
                log.folder
                    .get(arg(0))
                    .cloned()
                    .flatten()
                    .unwrap_or_default()
            )),
            "folder.write" | "folder.writeBytes" | "folder.mkdir" | "folder.trash" => {
                let path = arg(0).to_string();
                let inside = path
                    .to_lowercase()
                    .starts_with(&format!("{}\\", PICKED.to_lowercase()));
                if !inside {
                    return Err(format!(
                        "{name}: {path} is not inside a folder the user picked"
                    ));
                }
                if let Some(why) = folder_write::name_refusal(&path) {
                    return Err(format!("{name}: {why}"));
                }
                let any = self.permissions.folders.any_kind();
                match name {
                    "folder.write" if !any && !folder_write::is_data_file(&path) => Err(format!(
                        "{name}: only these kinds of files: {} (permissions.folders any writes any kind)",
                        folder_write::DATA_TYPES.join(" ")
                    )),
                    "folder.writeBytes" => {
                        let bytes = folder_write::decode_base64(arg(1))
                            .ok_or_else(|| format!("{name}: not base64"))?;
                        let text = String::from_utf8_lossy(&bytes).into_owned();
                        log.folder.insert(path, Some(text));
                        Ok(Value::Null)
                    }
                    "folder.write" => {
                        let text = args.get(1).map_or(String::new(), |v| match v {
                            Value::String(s) => s.clone(),
                            v => v.to_string(),
                        });
                        log.folder.insert(path, Some(text));
                        Ok(Value::Null)
                    }
                    "folder.mkdir" => {
                        log.folder.entry(path).or_insert(None);
                        Ok(Value::Null)
                    }
                    _ => {
                        let below = format!("{path}\\");
                        let before = log.folder.len();
                        log.folder
                            .retain(|p, _| *p != path && !p.starts_with(&below));
                        Ok(json!(log.folder.len() < before))
                    }
                }
            }
            // One launcher item; a drop's files become items (crates/app/src/app/launch.rs).
            "launch.list" => Ok(json!([{ "id": "1", "name": "notes.txt", "icon": null }])),
            "launch.add" => {
                let n = args[0].as_array().map_or(0, Vec::len);
                let item =
                    |i| json!({ "id": format!("d{i}"), "name": "dropped.txt", "icon": null });
                Ok(json!((0..n).map(item).collect::<Vec<_>>()))
            }
            "launch.remove" | "media.control" => Ok(json!(true)),
            "media.current" => Ok(json!({
                "app": null, "title": "A song", "artist": "An artist", "album": "", "playing": true,
                "position": 30.0, "duration": 180.0, "cover": null
            })),
            "apps.running" => Ok(json!(self.app.iter().collect::<Vec<_>>())),
            "apps.front" if !self.front_asked.swap(true, Ordering::Relaxed) => Ok(json!(self.app)),
            "apps.front" => Ok(Value::Null),
            // The pointer in the middle of one 1920 x 1080 monitor; the focus a text box in
            // Notepad with its caret.
            "pointer" => Ok(json!({
                "x": 960, "y": 540, "monitor": { "x": 0, "y": 0, "width": 1920, "height": 1080 }
            })),
            "focus" => Ok(json!({ "x": 100, "y": 120, "width": 800, "height": 500 })),
            "caret" => Ok(json!({ "x": 180, "y": 160, "width": 2, "height": 20 })),
            // The dropped file notes.txt (the drop's file 0): its text, its bytes in base64; a
            // save puts it into the data as the app does.
            n if n.starts_with("drop.") && args[0] != 0 => {
                Err("pf.drop: the drop has 1 files".into())
            }
            "drop.text" => Ok(json!("dropped notes")),
            "drop.read" => Ok(json!("ZHJvcHBlZCBub3Rlcw==")),
            "drop.save" => {
                log.data.insert(arg(1).to_string(), "dropped notes".into());
                Ok(Value::Null)
            }
            // Nothing on the clipboard as a picture, the user cancels the file dialog, and opening, notices and clipboard writes only happen.
            "clipboard.image" | "launch.pick" | "launch.open" | "openSystem" | "open"
            | "notify" => Ok(Value::Null),
            n if n.starts_with("clipboard.set") => Ok(Value::Null),
            _ => Err(format!("{name} is not a pf function")),
        }
    }

    fn note(&self, _: FenceId, note: Note) {
        let rest = self.rest.load(Ordering::Relaxed);
        let mut log = self.log();
        match note {
            Note::Call {
                name,
                args,
                refused,
            } => {
                *log.calls.entry(name.clone()).or_default() += 1;
                if name.starts_with("http.") {
                    let url = args.get(0).and_then(Value::as_str).unwrap_or_default();
                    let local = (WebAddress::parse(url))
                        .filter(|a| local_class(&self.permissions, a).is_some());
                    let host = match local {
                        Some(a) => format!(
                            "{}:{}",
                            a.host,
                            a.port.unwrap_or(if a.secure { 443 } else { 80 })
                        ),
                        None => url_host(url),
                    };
                    let n = log.hosts.entry(host).or_default();
                    n.0 += 1;
                    n.1 += u64::from(rest);
                }
                if name == "show" {
                    log.last_view = args.get(0).cloned().unwrap_or_default();
                    log.rest_show_calls += usize::from(rest);
                    // Every call, as it is made: a view shown for a moment counts too.
                    let (any, why) = containers(&log.last_view);
                    log.containers += usize::from(any);
                    for w in why {
                        *log.not_shown.entry(w).or_default() += 1;
                    }
                    for id in repeated_ids(&log.last_view) {
                        *log.repeated.entry(id).or_default() += 1;
                    }
                    for d in unread_paths(&log.last_view) {
                        *log.unread_paths.entry(d).or_default() += 1;
                    }
                    log.layers_over |= layers_over(&log.last_view);
                    for (at, what) in left_out::left_out(&log.last_view) {
                        let kind = at.replace(|c: char| c.is_ascii_digit(), "") + &what;
                        let first = (format!("{at} {what}"), 0);
                        log.left_out.entry(kind).or_insert(first).1 += 1;
                    }
                }
                if let Some(why) = refused {
                    log.refused.push(format!("{name} {}: {why}", short(&args)));
                }
            }
            Note::Ran { what, ms, memory } => {
                log.js_ms += ms;
                if rest {
                    log.rest_js_ms += ms;
                }
                if ms > log.slowest.0 {
                    log.slowest = (ms, what);
                }
                log.memory = log.memory.max(memory);
            }
            Note::Error { what, message, at } => {
                *log.errors
                    .entry(format!("{what}: {message} {at}"))
                    .or_default() += 1;
            }
        }
    }
}

/// `pf.time.format` in UTC, in the shapes Windows' formats have.
fn format(ms: i64, kind: &str) -> String {
    let secs = ms.div_euclid(1000);
    let (days, day_secs) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let (h, m, s) = (day_secs / 3600, day_secs / 60 % 60, day_secs % 60);
    // Days since 1970 to a calendar date (Howard Hinnant's civil_from_days).
    let z = days + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(mo <= 2);
    let week = [
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
    ];
    match kind {
        "seconds" => format!("{h}:{m:02}:{s:02}"),
        "date" => format!("{y}-{mo:02}-{d:02}"),
        "short" => format!("{mo}/{d}"),
        "weekday" => week[days.rem_euclid(7) as usize].to_string(),
        _ => format!("{h}:{m:02}"),
    }
}

/// Whether a view (what `pf.show` was given) has a container, read as PecoFence reads it, and
/// why PecoFence would not show a container of it.
fn containers(view: &Value) -> (bool, Vec<String>) {
    let Ok(view) = host::view::parse(&view.to_string()) else {
        return (false, Vec::new());
    };
    let any = view.rows.iter().any(|r| r.children.is_some());
    (
        any,
        (view.rows.iter())
            .filter_map(|r| r.refused.clone())
            .collect(),
    )
}

/// The ids that two rows, two cells or two text boxes of a view share (`cell "1"`): PecoFence
/// finds what was pressed by its kind and id when the view changes under the pointer.
fn repeated_ids(view: &Value) -> Vec<String> {
    fn walk(rows: &[host::view::Row], seen: &mut BTreeMap<(&'static str, String), usize>) {
        for r in rows {
            let input = r.input.as_ref().and_then(|i| i.id.clone());
            let cells = r.cells.iter().filter_map(|c| c.id.clone());
            let ids = (r.id.clone().map(|id| ("row", id)).into_iter())
                .chain(cells.map(|id| ("cell", id)))
                .chain(input.map(|id| ("text box", id)));
            for id in ids {
                *seen.entry(id).or_default() += 1;
            }
            walk(r.children.as_deref().unwrap_or_default(), seen);
        }
    }
    let Ok(view) = host::view::parse(&view.to_string()) else {
        return Vec::new();
    };
    let mut seen = BTreeMap::new();
    walk(&view.rows, &mut seen);
    let twice = seen.into_iter().filter(|(_, n)| *n > 1);
    twice
        .map(|((kind, id), _)| format!("{kind} {id:?}"))
        .collect()
}

/// The `d` of the canvas paths of a view that PecoFence cannot read (the first 40 characters
/// of each): such a step draws nothing. Read as PecoFence reads it, by kurbo's SVG path reader.
fn unread_paths(view: &Value) -> Vec<String> {
    fn walk(rows: &[host::view::Row], out: &mut Vec<String>) {
        for r in rows {
            let steps = r.canvas.iter().flat_map(|c| &c.draw);
            let bad = steps
                .filter_map(|s| s.path.as_deref())
                .filter(|d| kurbo::BezPath::from_svg(d).is_err());
            out.extend(bad.map(|d| d.chars().take(40).collect::<String>()));
            walk(r.children.as_deref().unwrap_or_default(), out);
        }
    }
    let Ok(view) = host::view::parse(&view.to_string()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    walk(&view.rows, &mut out);
    out
}

/// A canvas of the view has more groups with a `clipPath` or an `opacity` than PecoFence
/// gives a layer (`MAX_LAYERS`), as its reader says.
fn layers_over(view: &Value) -> bool {
    let read = host::view::read(&view.to_string());
    read.is_ok_and(|(_, dropped)| {
        dropped
            .iter()
            .any(|d| d.contains("groups that clip or fade"))
    })
}

/// The first 20 rows of a view, each followed by what its container holds: 100 in all.
fn nodes(view: &Value) -> Vec<Value> {
    fn walk(row: &Value, out: &mut Vec<Value>) {
        if out.len() < 100 {
            out.push(row.clone());
            let children = row.get("children").and_then(Value::as_array);
            children.into_iter().flatten().for_each(|c| walk(c, out));
        }
    }
    let mut out = Vec::new();
    let rows = view.get("rows").and_then(Value::as_array);
    (rows.into_iter().flatten().take(20)).for_each(|r| walk(r, &mut out));
    out
}

/// A click on the thing with this id, as the DOM tells it: the button down, up, the click, each
/// with where the pointer is on the thing and the keys held.
fn press(out: &mut Vec<(&'static str, Value)>, id: &Value) {
    for name in ["pointerdown", "pointerup", "click"] {
        let data = json!({ "id": id, "offsetX": 4, "offsetY": 4, "button": 0,
            "ctrlKey": false, "shiftKey": false, "altKey": false });
        out.push((name, data));
    }
}

/// The events a user's clicks send for the view's rows and cells with an id (the rows inside
/// containers too), and for a row's own menu, a row's input (a button is clicked; a box is typed
/// in unless it is `readOnly`), a row that hears of the pointer and the wheel.
fn clicks(view: &Value) -> Vec<(&'static str, Value)> {
    let mut out = Vec::new();
    let mut moved = false;
    for row in &nodes(view) {
        let cells = row.get("cells").and_then(Value::as_array).cloned();
        let row_id = row.get("id").cloned().unwrap_or_default();
        let menu = row.get("menu").and_then(Value::as_array).cloned();
        // The menu opens on a row that has one: the DOM's `contextmenu`.
        if row.get("menu").is_some() {
            out.push(("contextmenu", json!({ "id": row_id })));
        }
        // Each entry of the row's menu is chosen, the entries of its submenus too.
        let menu = menu.unwrap_or_default();
        let under = |m: &Value| m.get("submenu").and_then(Value::as_array).cloned();
        let entries = menu
            .iter()
            .flat_map(|m| under(m).unwrap_or_else(|| vec![m.clone()]));
        for m in entries
            .collect::<Vec<_>>()
            .iter()
            .filter_map(|m| m.get("id"))
        {
            out.push(("command", json!({ "id": m, "via": "menu", "row": row_id })));
        }
        // The first row that can be dragged goes to the end of its siblings.
        if row.get("draggable").and_then(Value::as_bool) == Some(true) && !moved {
            moved = true;
            out.push(("reorder", json!({ "id": row_id, "before": null })));
        }
        if row.get("hover").and_then(Value::as_str) == Some("event") {
            out.push(("enter", json!({ "row": row_id })));
            out.push(("leave", json!({ "row": row_id })));
        }
        for item in std::iter::once(row).chain(cells.unwrap_or_default().iter()) {
            if item.get("wheel").and_then(Value::as_bool) == Some(true) {
                let id = item.get("id").cloned().unwrap_or_default();
                out.push(("wheel", json!({ "id": id, "steps": 1 })));
            }
            let Some(id) = item.get("id").cloned() else {
                continue;
            };
            press(&mut out, &id);
            out.push(("dblclick", json!({ "id": id })));
            if item.get("check").is_some() || item.get("todo").is_some() {
                out.push(("change", json!({ "id": id, "value": true })));
            }
            if item.get("slider").is_some() {
                out.push(("change", json!({ "id": id, "value": 0.5 })));
            }
        }
        // A piece of text and a step of a drawing with an id are clicked, the steps in a
        // drawing's groups too.
        let spans = row.get("spans").and_then(Value::as_array);
        let mut steps = Vec::new();
        let draw = row.get("canvas").and_then(|c| c.get("draw")?.as_array());
        let mut groups: Vec<&Value> = draw.into_iter().flatten().collect();
        while let Some(step) = groups.pop() {
            steps.push(step);
            groups.extend(
                step.get("g")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten(),
            );
        }
        let parts = spans.into_iter().flatten().chain(steps);
        for id in parts.filter_map(|s| s.get("id")) {
            press(&mut out, id);
        }
        if let Some(input) = row.get("input") {
            let id = input.get("id").or(row.get("id")).cloned();
            let kind = input.get("type").and_then(Value::as_str);
            // HTML's `button` and `submit`: a click with the input's id, as on a cell that is
            // a button. (A button without an id of its own has the row's, and the row was
            // clicked above.)
            if matches!(kind, Some("button" | "submit")) {
                let own = input.get("id").filter(|own| row.get("id") != Some(*own));
                if let Some(own) = own {
                    press(&mut out, own);
                    out.push(("dblclick", json!({ "id": own })));
                }
                continue;
            }
            // A box, a drop-down or a date with `readOnly` does not open: nothing is typed
            // or chosen in it.
            let fixed = (["readOnly", "readonly"].iter())
                .any(|name| input.get(*name).and_then(Value::as_bool) == Some(true));
            let field = matches!(
                kind,
                Some("line" | "text" | "number" | "select" | "date" | "time")
            );
            if fixed && field {
                continue;
            }
            if kind == Some("select") {
                // The second choice, else the first.
                let options = input.get("options").and_then(Value::as_array);
                let pick = options.and_then(|o| o.get(1).or(o.first()));
                if let Some(value) = pick.and_then(|o| o.get("value")) {
                    out.push(("change", json!({ "id": id, "value": value })));
                }
                continue;
            }
            // HTML's inputs: a check box is turned over, a slider set to its middle, a radio
            // button chosen (the last of each name is the one that stays), a colour answered.
            let number = |name: &str| match input.get(name) {
                Some(Value::String(text)) => text.trim().parse().ok(),
                Some(n) => n.as_f64(),
                None => None,
            };
            match kind {
                Some("checkbox") => {
                    // (A switch that is disabled takes no click.)
                    let set = |name: &str| input.get(name).and_then(Value::as_bool) == Some(true);
                    if !(set("switch") && set("disabled")) {
                        out.push(("change", json!({ "id": id, "checked": !set("checked") })));
                    }
                    continue;
                }
                Some("range") => {
                    let (min, max) = (number("min").unwrap_or(0.0), number("max").unwrap_or(100.0));
                    let middle = min + ((max - min) / 2.0).round();
                    let data = json!({ "id": id, "value": host::view::number_text(middle), "valueAsNumber": middle });
                    out.push(("input", data.clone()));
                    out.push(("change", data));
                    continue;
                }
                Some("radio") => {
                    let own = input.get("id").cloned().unwrap_or_default();
                    let data = json!({ "name": input.get("name"), "value": input.get("value"), "id": own });
                    out.push(("change", data));
                    continue;
                }
                Some("color") => {
                    out.push(("change", json!({ "id": id, "value": "#336699" })));
                    continue;
                }
                // A date and a time: tomorrow and noon are picked.
                Some("date" | "time") => {
                    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
                    let tomorrow = now.map_or(0, |d| d.as_millis() as i64) + 86_400_000;
                    let value = match kind {
                        Some("date") => format(tomorrow, "date"),
                        _ => "12:00".to_string(),
                    };
                    out.push(("change", json!({ "id": id, "value": value, "text": value })));
                    continue;
                }
                // A number box: 7 is typed, then the box is left.
                Some("number") => {
                    let seven = json!({ "id": id, "value": "7", "text": "7", "valueAsNumber": 7.0,
                        "valid": number("min").is_none_or(|m| m <= 7.0) && number("max").is_none_or(|m| m >= 7.0) });
                    out.push(("input", seven.clone()));
                    out.push(("text", seven));
                    continue;
                }
                _ => {}
            }
            // A box: typed key by key (a note has no box), then left.
            let typed: &[&str] = match kind {
                Some("line" | "text") => &["t", "ty", "typed by the checker"],
                _ => &[],
            };
            for text in typed {
                out.push(("input", json!({ "id": id, "value": text, "text": text })));
            }
            if kind == Some("text") {
                let text = "typed by\nthe checker";
                out.push(("change", json!({ "id": id, "text": text, "value": text })));
                out.push(("submit", json!({ "id": id })));
            } else {
                let text = "typed by the checker";
                out.push(("text", json!({ "id": id, "text": text, "value": text })));
            }
        }
    }
    out
}

struct Args {
    dir: PathBuf,
    seconds: f64,
    fixture: Option<PathBuf>,
    lang: String,
    /// The fence's saved settings (the manifest's defaults for the rest).
    settings: serde_json::Map<String, Value>,
    json: Option<PathBuf>,
}

fn args() -> Result<Args, String> {
    let mut a = Args {
        dir: PathBuf::new(),
        seconds: 60.0,
        fixture: None,
        lang: "en".into(),
        settings: serde_json::Map::new(),
        json: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = || it.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--seconds" => a.seconds = value()?.parse().map_err(|_| "--seconds takes a number")?,
            "--fixture" => a.fixture = Some(value()?.into()),
            "--lang" => a.lang = value()?,
            "--settings" => {
                let v = serde_json::from_str(&value()?).map_err(|e| format!("--settings: {e}"))?;
                a.settings = v;
            }
            "--json" => a.json = Some(value()?.into()),
            _ if !arg.starts_with('-') && a.dir.as_os_str().is_empty() => a.dir = arg.into(),
            _ => return Err(format!("unknown argument {arg}")),
        }
    }
    if a.dir.as_os_str().is_empty() || a.seconds < 5.0 {
        return Err(
            "usage: pecofence-plugin-check <plugin dir> [--seconds 60 (at least 5)] \
                    [--fixture answers.json] [--lang en] [--settings JSON] [--json result.json]"
                .into(),
        );
    }
    Ok(a)
}

fn read_json(path: &Path) -> Result<Value, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    serde_json::from_slice(bytes).map_err(|e| format!("{}: {e}", path.display()))
}

fn main() {
    std::process::exit(match args().and_then(check) {
        Ok(passed) => i32::from(!passed),
        Err(e) => {
            println!("FAIL: {e}\nRESULT: FAIL");
            1
        }
    })
}

/// README.md of a file manager's plugin shows real answers of the program in a code block
/// ```json answers: a list of {"answer": text, "window": number (left out: 1), "folder": path or
/// null}. main.js has to read each as it says, as PecoFence runs it.
fn check_file_manager(code: &str, readme: &str) -> Result<String, String> {
    use pecofence_core::file_manager::answered;
    const HOW: &str = "README.md needs a code block ```json answers with real answers of the file manager: [{\"answer\": \"...\", \"folder\": \"C:\\\\...\"}]";
    let block = readme
        .split_once("```json answers")
        .and_then(|(_, rest)| rest.split_once("```"));
    let list: Vec<Value> =
        serde_json::from_str(block.ok_or(HOW)?.0).map_err(|e| format!("{HOW} ({e})"))?;
    let mut folders = 0;
    for (n, a) in (1..).zip(&list) {
        let answer = a["answer"].as_str().ok_or(HOW)?;
        let window = a["window"].as_i64().unwrap_or(1);
        let until = Instant::now() + Duration::from_secs(1);
        let say = |level: String, text: String| println!("INFO: console.{level}: {text}");
        let read = host::file_manager::folder(code, answer, window, until, say)
            .map_err(|e| format!("answer {n}: {e}"))?;
        if read.as_deref() != a["folder"].as_str() {
            let should = &a["folder"];
            return Err(format!(
                "answer {n}: main.js read {read:?}, README.md says {should}"
            ));
        }
        if let Some(path) = &read {
            folders += 1;
            if !answered(answer, path) {
                return Err(format!("answer {n}: {path} is no full path of the answer"));
            }
        }
    }
    match folders {
        0 => Err(format!("{HOW}; at least one with a folder")),
        _ => Ok(format!(
            "main.js read {} answers, {folders} with a folder",
            list.len()
        )),
    }
}

/// Runs the plugin and prints the report; whether it passed.
fn check(a: Args) -> Result<bool, String> {
    // PecoFence's own check first: what it would refuse to install does not pass here either.
    let path = a.dir.join("plugin.json");
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let manifest = parse_manifest(&bytes).map_err(|e| format!("plugin.json: {e}"))?;
    let main = a.dir.join("main.js");
    if !main.exists() && manifest.layer == "web" {
        println!(
            "PASS: {} is a web plugin without main.js: nothing to run\nRESULT: PASS",
            manifest.id
        );
        return Ok(true);
    }
    let code = std::fs::read_to_string(&main).map_err(|e| format!("main.js: {e}"))?;
    if manifest.permissions.file_manager.is_some() {
        let readme = std::fs::read_to_string(a.dir.join("README.md"));
        let checked = check_file_manager(&code, &readme.map_err(|e| format!("README.md: {e}"))?)?;
        println!("PASS: {}: {checked}\nRESULT: PASS", manifest.id);
        return Ok(true);
    }
    let fixture = match &a.fixture {
        Some(path) => match read_json(path)? {
            Value::Object(m) => m.into_iter().collect(),
            _ => return Err("the fixture is an object of addresses and answers".into()),
        },
        None => Vec::new(),
    };
    // A device address given with --settings is what a user typed: the app keeps it under
    // __devices (without one, the plugin sees null, as after an install).
    let mut saved = a.settings.clone();
    let mut devices = serde_json::Map::new();
    for s in manifest.settings.iter().filter(|s| s.kind == "device") {
        let typed = saved.remove(&s.key);
        if let Some(host) = typed.as_ref().and_then(Value::as_str).and_then(device_host) {
            devices.insert(s.key.clone(), host.into());
        }
    }
    saved.insert(DEVICES.into(), devices.clone().into());
    let fake = Arc::new(Fake {
        fixture,
        rest: AtomicBool::new(false),
        log: Mutex::default(),
        app: manifest.permissions.apps.first().cloned(),
        front_asked: AtomicBool::new(false),
        devices: devices
            .values()
            .filter_map(|d| d.as_str().map(str::to_string))
            .collect(),
        permissions: manifest.permissions.clone(),
    });
    let (out_tx, out_rx) = std::sync::mpsc::channel();
    let send_out = move |o: Output| _ = out_tx.send((Instant::now(), o));
    let (tx, thread) = host::spawn(fake.clone(), format, send_out).map_err(|e| e.to_string())?;
    let fence = FenceId::new_v4();
    let mut settings = fence_settings(&manifest, &saved);
    // A secret given with --settings is what the app decrypts for the plugin.
    for s in manifest.settings.iter().filter(|s| s.kind == "secret") {
        if let Some(v) = a.settings.get(&s.key).filter(|v| v.is_string()) {
            settings[&s.key] = v.clone();
        }
    }
    let begun = Instant::now();
    let send = |c: Command| _ = tx.send(c);
    send(Command::Start(Box::new(Start {
        fence,
        id: manifest.id.clone(),
        version: manifest.version.clone(),
        permissions: manifest.permissions.clone(),
        code,
        init: json!({
            "lang": a.lang, "theme": "dark", "settings": settings,
            "fence": { "id": fence.to_string(), "width": 320.0, "height": 240.0 },
        }),
        shown: true,
        cache: None,
        number: 1,
    })));
    let wait = |part: f64| {
        let at = begun + Duration::from_secs_f64(a.seconds * part);
        std::thread::sleep(at.saturating_duration_since(Instant::now()));
    };
    // What a user does in the first half; the second half is the plugin at rest.
    wait(0.1);
    send(Command::Event(
        fence,
        "resize",
        json!({ "width": 480.0, "height": 300.0 }),
    ));
    wait(0.15);
    send(Command::Shown(fence, false));
    wait(0.25);
    send(Command::Shown(fence, true));
    wait(0.3);
    send(Command::Event(fence, "settings", settings));
    wait(0.35);
    send(Command::Event(fence, "timechange", Value::Null));
    send(Command::Event(fence, "lang", json!(a.lang)));
    wait(0.4);
    let view = fake.log().last_view.clone();
    let mut clicks = clicks(&view);
    // Its menu entries and its commands' shortcuts, then a file dropped on it.
    let p = &manifest.permissions;
    let menu = view.get("menu").and_then(Value::as_array).cloned();
    for id in (menu.unwrap_or_default().iter()).filter_map(|m| m.get("id").cloned()) {
        clicks.push(("command", json!({ "id": id, "via": "menu" })));
    }
    for c in &p.commands {
        clicks.push(("command", json!({ "id": c.id, "via": "key" })));
    }
    // One drop with what it takes of a file, a text and a link.
    let takes = |kind: &str| p.drop.iter().any(|d| d == kind);
    if !p.drop.is_empty() {
        let file = json!({ "name": "notes.txt", "size": 120, "folder": false });
        let files = if takes("files") {
            json!([file])
        } else {
            json!([])
        };
        let text = takes("text").then_some("a dropped text");
        let url = takes("links").then_some("https://example.com/");
        let drop = json!({ "files": files, "text": text, "url": url, "row": null, "drop": 1 });
        clicks.push(("drop", drop));
    }
    // Three keys for a plugin that hears them (the DOM's `keydown`).
    for key in ["ArrowDown", "Enter", "a"] {
        let data = json!({ "key": key, "ctrlKey": false, "shiftKey": false, "altKey": false, "repeat": false });
        clicks.push(("keydown", data));
    }
    // A drag out of each row with one, and the drags PecoFence would refuse.
    let mut drag_refused = Vec::new();
    for row in &nodes(&view) {
        // The address of a piece of text: a click opens it by `pf.open`'s rule.
        let spans = row.get("spans").and_then(Value::as_array);
        for href in (spans.into_iter().flatten()).filter_map(|s| s.get("href")?.as_str()) {
            let why = pecofence_plugin_host::link_address(p, href).err();
            drag_refused.extend(why.map(|w| format!("a piece's href: {w}")));
        }
        let Some(d) = row.get("drag") else { continue };
        let (url, file) = (d.get("url"), d.get("file").and_then(Value::as_str));
        let why = match (url, file) {
            (Some(u), _) => pecofence_plugin_host::refusal(p, "open", &json!([u])),
            (_, Some(f)) if !pecofence_core::folder_write::is_data_file(f) => Some(format!(
                "drag of {f} (.txt .md .json .csv .log .ics .png .jpg .gif .webp only)"
            )),
            _ => None,
        };
        drag_refused.extend(why.map(|w| format!("a row's drag: {w}")));
        let id = row.get("id").cloned().unwrap_or_default();
        clicks.push(("dragend", json!({ "row": id, "dropped": true })));
    }
    if p.media.reads() {
        clicks.push(("media", Value::Null));
    }
    if !p.apps.is_empty() {
        clicks.push(("apps", json!({ "running": [&p.apps[0]], "front": null })));
    }
    let buttons = manifest.settings.iter().filter(|s| s.kind == "action");
    clicks.extend(buttons.map(|s| ("settingsAction", json!({ "key": s.key }))));
    let clicked = clicks.len();
    for (name, data) in clicks {
        send(Command::Event(fence, name, data));
        std::thread::sleep(Duration::from_millis(50));
    }
    if manifest.permissions.clipboard.reads() {
        send(Command::Event(fence, "clipboard", Value::Null));
    }
    // A web plugin's methods are handled by its page, which is not here.
    let light = manifest.layer == "light";
    let called: Vec<_> = manifest.methods.iter().filter(|_| light).collect();
    let live = Arc::new(());
    for method in &called {
        send(Command::Method {
            fence,
            generation: 1,
            id: method.name.clone(),
            name: method.name.clone(),
            args: method.input_schema.sample(),
            deadline: begun + Duration::from_secs_f64(a.seconds),
            live: Arc::downgrade(&live),
        });
    }
    wait(0.5);
    let rest = Instant::now();
    fake.rest.store(true, Ordering::Relaxed);
    wait(1.0);
    let rest_secs = rest.elapsed().as_secs_f64();
    send(Command::Quit);
    thread.join().map_err(|_| "the plugin thread panicked")?;

    let (mut shows, mut stops) = (Vec::new(), Vec::new());
    let mut answers = BTreeMap::new();
    let mut listens = Vec::new();
    for (at, o) in out_rx.try_iter() {
        match o {
            Output::MethodReply(_, _, id, answer) => _ = answers.insert(id, answer),
            Output::Show(..) => shows.push(at),
            Output::Stopped(_, _, Stopped::TooLong) => stops.push("a run took over 50 ms".into()),
            Output::Stopped(_, _, Stopped::TooBusy) => {
                stops.push("over 200 ms of JavaScript in one second".into())
            }
            Output::Stopped(_, _, Stopped::TooMuchMemory) => stops.push("it used over 8 MB".into()),
            Output::Stopped(_, _, Stopped::Error(e)) => stops.push(format!("an error: {e}")),
            Output::Listens(_, _, names) => listens = names,
            // A web plugin's main.js posting to its page, and an error the notes have already.
            Output::Post(..) | Output::Errored(..) => {}
        }
    }
    let log = fake.log();
    let m = &manifest;
    let (mut fails, mut warns, mut info) = (drag_refused, Vec::new(), Vec::new());
    for method in called {
        let args = method.input_schema.sample();
        let said = answers.get(&method.name).map(|a| (a["status"].as_str(), a));
        let name = format!("method {} called with {args}", method.name);
        match said {
            Some((Some("ok"), a)) => match method.output_schema.validate(&a["result"]) {
                Ok(()) => info.push(format!("{name}: {}", short(&a["result"]))),
                Err(e) => fails.push(format!(
                    "{name}: its result does not fit outputSchema: expected {} at {:?}",
                    e.expected, e.path
                )),
            },
            Some((Some("error"), a)) => info.push(format!(
                "{name}: refused with {} ({})",
                a["code"], a["message"]
            )),
            Some((Some("not_ready"), _)) => fails.push(format!(
                "{name}: main.js has no handler for it (pf.methods.handle)"
            )),
            Some(_) => fails.push(format!("{name}: its result is no JSON value")),
            None => fails.push(format!("{name}: no answer")),
        }
    }
    let calls: Vec<String> = log.calls.iter().map(|(k, v)| format!("{k} {v}")).collect();
    let calls = if calls.is_empty() {
        "none".into()
    } else {
        calls.join(", ")
    };
    info.push(format!("pf calls: {calls}"));
    info.push(format!(
        "{clicked} clicks on rows and cells with an id, menu entries, commands and drops"
    ));
    info.push(format!("last view: {}", short(&log.last_view)));
    for (host, (all, at_rest)) in &log.hosts {
        let declared = m
            .permissions
            .network
            .iter()
            .any(|h| pecofence_core::plugins::network_host_is(h, host));
        let state = if host.contains(':') {
            "a port of permissions.local"
        } else if declared {
            "declared"
        } else {
            "NOT DECLARED, refused"
        };
        info.push(format!(
            "host {host}: {all} request(s), {at_rest} at rest ({state})"
        ));
        if declared && rest_secs >= 30.0 && *at_rest as f64 * 60.0 / rest_secs > 1.0 {
            warns.push(format!("more than one request a minute to {host} at rest"));
        }
    }
    let per_second = |n: usize| n as f64 / rest_secs;
    let rest_views = per_second(shows.iter().filter(|t| **t >= rest).count());
    let rest_calls = per_second(log.rest_show_calls);
    let rest_ms = log.rest_js_ms / rest_secs;
    info.push(format!(
        "views shown: {} in all; at rest {rest_views:.2} a second ({rest_calls:.2} pf.show calls)",
        shows.len()
    ));
    info.push(format!(
        "JavaScript: {:.1} ms in all, {rest_ms:.2} ms a second at rest, slowest run {:.2} ms ({}); \
         memory of the engine at most {} KB",
        log.js_ms,
        log.slowest.0,
        log.slowest.1,
        log.memory / 1024
    ));
    match shows.first().map(|t| (*t - begun).as_secs_f64()) {
        // A web plugin's page is its view: its main.js need not show one.
        None if manifest.layer == "web" => {}
        None => fails.push("the plugin never showed a view (pf.show)".to_string()),
        Some(s) if s > 1.0 => {
            warns.push(format!("the first view came after {s:.1} s (at most 1 s)"))
        }
        Some(_) => {}
    }
    let soft = [
        (
            more_than_one_a_second(log.rest_show_calls, rest_secs),
            "more than one pf.show a second at rest".to_string(),
        ),
        (
            rest_ms > 10.0,
            "more than 10 ms of JavaScript a second at rest".into(),
        ),
        (
            log.slowest.0 > 20.0,
            format!(
                "a run of {:.1} ms ({}): keep each under 20 ms",
                log.slowest.0, log.slowest.1
            ),
        ),
        (
            log.memory > 4 << 20,
            "the engine used more than 4 MB".into(),
        ),
    ];
    warns.extend(soft.into_iter().filter(|(over, _)| *over).map(|(_, w)| w));
    if !log.repeated.is_empty() {
        let ids: Vec<&str> = log.repeated.keys().map(String::as_str).collect();
        warns.push(format!(
            "an id is used twice in one view ({}): a press finds its row, cell or text box by \
             its id when the view changes under the pointer, so give each its own",
            ids.join(", ")
        ));
    }
    if !log.unread_paths.is_empty() {
        let paths: Vec<String> = (log.unread_paths.keys().map(|d| format!("{d:?}"))).collect();
        warns.push(format!(
            "a canvas path's d is not read ({}): the step draws nothing; d takes the commands \
             of SVG's path",
            paths.join(", ")
        ));
    }
    if log.layers_over {
        warns.push(format!(
            "a canvas has more than {} groups with a clipPath or an opacity: each is a layer, \
             and the groups past them are drawn without their clip and their fade",
            host::view::MAX_LAYERS
        ));
    }
    let left_out: BTreeMap<&String, usize> = log.left_out.values().map(|(l, n)| (l, *n)).collect();
    warns.extend(left_out.iter().map(|(line, n)| match n {
        1 => format!("left out of a view: {line}"),
        n => format!("left out of a view: {line} ({n} times)"),
    }));
    let mut refused: BTreeMap<&String, usize> = BTreeMap::new();
    for r in &log.refused {
        *refused.entry(r).or_default() += 1;
    }
    fails.extend(refused.iter().map(|(r, n)| match n {
        1 => format!("refused: {r}"),
        n => format!("refused {n} times: {r}"),
    }));
    fails.extend(
        stops
            .iter()
            .map(|s| format!("PecoFence stopped the plugin: {s}")),
    );
    // Buttons in the settings, and the calls that came with them.
    if light
        && m.settings.iter().any(|s| s.kind == "action")
        && !listens.iter().any(|n| n == "settingsAction")
    {
        fails.push(
            "plugin.json has a button in the settings (type action), but main.js has no handler \
             for it (pf.on(\"settingsAction\"))"
                .into(),
        );
    }
    let newer = [
        "data.readBytes",
        "data.writeBytes",
        "data.reveal",
        "folder.reveal",
    ];
    if !m.supports_data()
        && let Some(name) = newer.iter().find(|n| log.calls.contains_key(**n))
    {
        fails.push(format!(
            "pf.{name} is there from PecoFence {0} on: plugin.json must say api 3 and minPecoFence {0}",
            pecofence_core::plugins::DATA_RELEASE
        ));
    }
    // Containers: an older PecoFence would show the view without what is in them, so the plugin
    // must be refused there; and a container PecoFence does not show is a hole in the view.
    let first = pecofence_core::plugins::CONTAINERS_RELEASE;
    if log.containers > 0 {
        info.push(format!("views with a container: {}", log.containers));
        if pecofence_core::updates::is_newer(first, &m.min_pecofence) {
            fails.push(format!(
                "a view has a container (children, or a style on a row), which PecoFence shows \
                 from {first} on: plugin.json's minPecoFence must say {first} (it says {})",
                m.min_pecofence
            ));
        }
    }
    fails.extend(log.not_shown.iter().map(|(why, n)| match n {
        1 => format!("a container is not shown: {why}"),
        n => format!("a container is not shown ({n} views): {why}"),
    }));
    fails.extend(log.errors.iter().map(|(e, n)| match n {
        1 => format!("an error escaped {e}"),
        n => format!("an error escaped {n} times {e}"),
    }));
    let v = env!("CARGO_PKG_VERSION");
    println!(
        "PASS: ran {} {} ({} layer) for {:.0} s in PecoFence {v}'s plugin host",
        m.id, m.version, m.layer, a.seconds
    );
    let lines = [("INFO", &info), ("WARN", &warns), ("FAIL", &fails)];
    for (kind, list) in lines {
        list.iter().for_each(|l| println!("{kind}: {l}"));
    }
    if let Some(path) = &a.json {
        let result = json!({
            "plugin": m.id, "version": m.version, "seconds": a.seconds, "calls": log.calls,
            "refused": log.refused, "hosts": log.hosts, "views": shows.len(),
            "viewsPerSecondAtRest": rest_views, "showCallsPerSecondAtRest": rest_calls,
            "jsMs": log.js_ms, "jsMsPerSecondAtRest": rest_ms, "slowestMs": log.slowest.0,
            "slowest": log.slowest.1, "memoryBytes": log.memory, "stopped": stops,
            "errors": log.errors, "viewsWithContainer": log.containers,
            "containersNotShown": log.not_shown, "repeatedIds": log.repeated,
            "unreadPaths": log.unread_paths, "leftOut": left_out,
            "warnings": warns, "failures": fails, "lastView": log.last_view,
        });
        let text = serde_json::to_string_pretty(&result).unwrap_or_default();
        std::fs::write(path, text).map_err(|e| e.to_string())?;
    }
    println!("RESULT: {}", if fails.is_empty() { "PASS" } else { "FAIL" });
    Ok(fails.is_empty())
}

/// Whether `calls` in `secs` seconds at rest are more than one a second. A timer of one second
/// has one tick more than whole seconds in a span that begins just before a tick (55 ticks in
/// 54.99 s), so one call is allowed on top: a plugin that shows once a second never warns.
fn more_than_one_a_second(calls: usize, secs: f64) -> bool {
    calls as f64 > secs + 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs the checker for five seconds (its shortest run) on a plugin with this
    /// `minPecoFence` and `main.js`: whether it passed, and its run.json.
    fn run(case: &str, min: &str, main: &str) -> (bool, Value) {
        run_with(case, min, main, |_| {})
    }

    fn run_with(
        case: &str,
        min: &str,
        main: &str,
        configure: impl FnOnce(&mut Value),
    ) -> (bool, Value) {
        let dir = std::env::temp_dir().join(format!("pf-check-{}-{case}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut manifest = json!({
            "id": "probe", "version": "1.0.0", "api": 1, "layer": "light", "name": { "en": "Probe" },
            "description": { "en": "A test." }, "author": "someone", "minPecoFence": min,
            "permissions": {},
        });
        configure(&mut manifest);
        std::fs::write(dir.join("plugin.json"), manifest.to_string()).unwrap();
        std::fs::write(dir.join("main.js"), main).unwrap();
        let json = dir.join("run.json");
        let passed = check(Args {
            dir: dir.clone(),
            seconds: 5.0,
            fixture: None,
            lang: "en".into(),
            settings: serde_json::Map::new(),
            json: Some(json.clone()),
        });
        let result = std::fs::read_to_string(&json).unwrap_or_default();
        std::fs::remove_dir_all(&dir).unwrap();
        (
            passed.unwrap(),
            serde_json::from_str(&result).unwrap_or_default(),
        )
    }

    const CARD: &str = "{ id: 'card', style: { flexDirection: 'column', padding: 8 }, \
                        children: [{ text: 'in the card' }, { text: 'a button', id: 'inner' }] }";

    #[test]
    fn a_settings_button_is_pressed_and_needs_a_handler() {
        let with_button = |m: &mut Value| {
            m["api"] = json!(3);
            m["settings"] = json!([{ "type": "action", "key": "save", "label": { "en": "Save" } }]);
        };
        let first = pecofence_core::plugins::DATA_RELEASE;
        let show = "pf.on('start', () => pf.show({ rows: [{ text: 'ready' }] }));";
        let main = format!(
            "{show} pf.on('settingsAction', async (e) => {{
                 await pf.data.writeBytes(e.key + '.png', 'iVBORw==');
                 pf.show({{ rows: [{{ text: await pf.data.readBytes(e.key + '.png') }}] }});
                 }});"
        );
        let (passed, json) = run_with("button", first, &main, with_button);
        assert!(
            passed && json["lastView"].to_string().contains("iVBORw=="),
            "{json}"
        );
        let (passed, json) = run_with("no-handler", first, show, with_button);
        let fails = json["failures"].to_string();
        assert!(!passed && fails.contains("no handler for it"), "{fails}");
        let old = format!("{show} pf.on('start', () => pf.data.readBytes('a.png'));");
        let (passed, json) = run("old", "0.5.7", &old);
        let fails = json["failures"].to_string();
        assert!(
            !passed && fails.contains("api 3 and minPecoFence"),
            "{fails}"
        );
    }

    #[test]
    fn a_container_shown_for_a_moment_under_the_floor_fails() {
        // The plain view comes at once after it: only the calls as they are made tell.
        let main = format!(
            "pf.on('start', () => {{ pf.show({{ rows: [{CARD}] }}); pf.show({{ rows: [{{ text: 'plain' }}] }}); }});"
        );
        let (passed, json) = run("floor", "0.5.6", &main);
        let fails = json["failures"].to_string();
        assert!(
            !passed && fails.contains("minPecoFence must say 0.5.7 (it says 0.5.6)"),
            "{fails}"
        );
        assert_eq!(json["viewsWithContainer"], 1, "{json}");
    }

    #[test]
    fn a_container_at_the_floor_passes_and_the_rows_inside_it_are_clicked() {
        let main = format!(
            "let last = 'none';
             const view = () => pf.show({{ rows: [{{ text: last }}, {CARD}] }});
             pf.on('start', view);
             pf.on('click', (e) => {{ if (e.id === 'inner') {{ last = 'clicked inner'; view(); }} }});"
        );
        let (passed, json) = run("clicks", "0.5.7", &main);
        assert!(passed, "{json}");
        assert_eq!(
            json["lastView"]["rows"][0]["text"], "clicked inner",
            "{json}"
        );
        assert_eq!(json["containersNotShown"], json!({}), "{json}");
        assert!(json["viewsWithContainer"].as_u64() >= Some(1), "{json}");
    }

    #[test]
    fn a_container_that_pecofence_would_not_show_fails() {
        let main = "pf.on('start', () => pf.show({ rows: [{ style: { gap: 4 }, children: [
                        { input: { type: 'note', id: 'n' } }] }] }));";
        let (passed, json) = run("refused", "0.5.7", main);
        let fails = json["failures"].to_string();
        assert!(
            !passed && fails.contains("a container is not shown: a note inside a container"),
            "{fails}"
        );
    }

    #[test]
    fn a_row_of_cells_inside_a_container_is_shown_and_its_cells_are_clicked() {
        let main = "let last = 'none';
            const draw = () => pf.show({ rows: [{ text: last }, { style: { gap: 4 }, children: [
                { cells: [{ text: 'a', id: 'a' }] }] }] });
            pf.on('start', draw);
            pf.on('click', (e) => { last = 'clicked ' + e.id; draw(); });";
        let (passed, json) = run("cells", "0.5.7", main);
        assert!(passed, "{json}");
        assert_eq!(json["containersNotShown"], json!({}), "{json}");
        assert_eq!(json["lastView"]["rows"][0]["text"], "clicked a", "{json}");
    }

    #[test]
    fn an_id_used_twice_within_a_kind_is_a_warning() {
        // The Launcher's shape: a row and its two cells with one id (one row, two cells: only
        // the cells repeat), and two rows with one id, one of them inside a container.
        let main = "pf.on('start', () => pf.show({ rows: [\
            { id: '1', cells: [{ icon: 'x', id: '1' }, { id: '1', text: 'notes.txt' }] },\
            { id: 'a', text: 'one' }, { children: [{ id: 'a', text: 'two' }] },\
            { id: 'b', text: 'alone' }] }));";
        let (passed, json) = run("ids", "0.5.7", main);
        assert!(passed, "{json}");
        assert_eq!(
            json["repeatedIds"],
            json!({ "cell \"1\"": 1, "row \"a\"": 1 }),
            "{json}"
        );
        let warned = json["warnings"].as_array().is_some_and(|w| {
            w.iter().any(|w| {
                w.as_str()
                    .is_some_and(|w| w.contains("cell \"1\", row \"a\""))
            })
        });
        assert!(warned, "{json}");
    }

    #[test]
    fn what_is_left_out_of_a_view_is_a_warning_and_no_failure() {
        // The same mistake in two rows is one line with its first place.
        let main = "pf.on('start', () => pf.show({ rows: [\
            { text: 'a', onClick: 'x' }, { text: 'b', onClick: 'y', bold: 'yes' },\
            { style: { colour: 'red' }, children: [] }] }));";
        let (passed, json) = run("left", "0.5.7", main);
        assert!(passed, "{json}");
        let click = "rows[0].onClick is not a name PecoFence knows: did you mean \"id\", with \
                     pf.on(\"click\", ...)?";
        let colour = "rows[2].style.colour is not a property PecoFence reads: did you mean \
                      \"color\"?";
        let all = json!({ click: 2, "rows[1].bold is of the wrong type": 1, colour: 1 });
        assert_eq!(json["leftOut"], all, "{json}");
        let line = json!(format!("left out of a view: {click} (2 times)"));
        let warned = json["warnings"]
            .as_array()
            .is_some_and(|w| w.contains(&line));
        assert!(warned, "{json}");
    }

    #[test]
    fn a_canvas_path_that_does_not_read_is_a_warning() {
        // One path that reads (every kind of command), one whose d is no path, one cut short.
        let main = "pf.on('start', () => pf.show({ rows: [{ canvas: { height: 40, draw: [\
            { path: 'M2 2 L20 2 A9 9 0 0 1 20 20 Q10 30 2 20 Z', fill: 'red' },\
            { path: 'circle at 10 10' }, { path: 'M2 2 L' }] } },\
            { children: [{ canvas: { height: 20, draw: [{ path: 'M0 0 X 5' }] }, style: { width: 40 } }] }] }));";
        let (passed, json) = run("paths", "0.5.7", main);
        assert!(passed, "{json}");
        assert_eq!(
            json["unreadPaths"],
            json!({ "circle at 10 10": 1, "M2 2 L": 1, "M0 0 X 5": 1 }),
            "{json}"
        );
        let warned = json["warnings"]
            .to_string()
            .contains("a canvas path's d is not read");
        assert!(warned, "{json}");
        // A view whose paths all read: no warning.
        let fine = "pf.on('start', () => pf.show({ rows: [{ canvas: { height: 40, draw: [\
            { path: 'M2 2 h10 v10 z' }, { rect: [0, 0, 5, 5] }] } }] }));";
        let (passed, json) = run("paths-fine", "0.5.7", fine);
        assert!(passed, "{json}");
        assert_eq!(json["unreadPaths"], json!({}), "{json}");
    }

    #[test]
    fn more_groups_that_clip_or_fade_than_get_a_layer_is_a_warning() {
        let view = |groups: usize| {
            let g = "{ g: [{ rect: [0, 0, 5, 5] }], opacity: 0.5 }, ".repeat(groups);
            format!(
                "pf.on('start', () => pf.show({{ rows: [{{ canvas: {{ height: 40, draw: [{g}] }} }}] }}));"
            )
        };
        let warned = |json: &Value| json["warnings"].to_string().contains("more than 8 groups");
        let (passed, json) = run("layers-9", "0.5.7", &view(9));
        assert!(passed && warned(&json), "{json}");
        let (passed, json) = run("layers-8", "0.5.7", &view(8));
        assert!(passed && !warned(&json), "{json}");
    }

    #[test]
    fn a_drop_down_is_given_its_second_choice() {
        let main = "let to = 'en';
            const draw = () => pf.show({ rows: [{ text: 'chosen ' + to }, { input: { type: 'select', id: 'to',
                value: to, options: [{ value: 'en', label: 'English' }, { value: 'ja', label: 'Japanese' }] } }] });
            pf.on('start', draw);
            pf.on('change', (e) => { if (e.id === 'to') to = e.value; draw(); });";
        let (passed, json) = run("select", "0.5.7", main);
        assert!(passed, "{json}");
        assert_eq!(json["lastView"]["rows"][0]["text"], "chosen ja", "{json}");
    }

    #[test]
    fn a_piece_with_an_id_is_clicked_and_an_address_that_is_not_declared_fails() {
        let main = "let asked = 0;
            const draw = () => pf.show({ rows: [{ text: 'asked ' + asked }, { spans: [{ text: 'Read ' },
                { text: 'the manual', href: 'https://example.com/' }, { text: ' or ask', id: 'ask' }] }] });
            pf.on('start', draw);
            pf.on('click', (e) => { if (e.id === 'ask') asked += 1; draw(); });";
        let (passed, json) = run("piece", "0.5.7", main);
        assert!(!passed, "{json}");
        assert_eq!(json["lastView"]["rows"][0]["text"], "asked 1", "{json}");
        let main = "pf.on('start', () => pf.show({ rows: [{ spans: [{ text: 'plain', style: { fontStyle: 'italic' } }] }] }));";
        assert!(run("piece-style", "0.5.7", main).0);
    }

    #[test]
    fn the_inputs_of_html_are_turned_over_set_chosen_typed_and_answered() {
        let main = "let s = { wifi: false, vol: '40', unit: 'c', min: '25', ink: '#0078d4' };
            const draw = () => pf.show({ rows: [{ text: JSON.stringify(s) },
                { input: { type: 'checkbox', id: 'wifi', checked: s.wifi }, text: 'Wi-Fi' },
                { input: { type: 'range', id: 'vol', min: 0, max: 100, step: 5, value: s.vol } },
                { input: { type: 'radio', name: 'unit', value: 'c', checked: s.unit === 'c' }, text: 'Celsius' },
                { input: { type: 'radio', name: 'unit', value: 'f', checked: s.unit === 'f' }, text: 'Fahrenheit' },
                { input: { type: 'number', id: 'min', value: 25, min: 5, max: 120, step: 5 } },
                { input: { type: 'color', id: 'ink', value: s.ink } }] });
            pf.on('start', draw);
            pf.on('change', (e) => { if (e.id === 'wifi') s.wifi = e.checked; if (e.id === 'vol') s.vol = e.value;
                if (e.name === 'unit') s.unit = e.value; if (e.id === 'ink') s.ink = e.value; draw(); });
            pf.on('text', (e) => { if (e.id === 'min') s.min = e.value + (e.valid ? '' : '!'); draw(); });";
        let (passed, json) = run("inputs", "0.5.7", main);
        assert!(passed, "{json}");
        let shown = json["lastView"]["rows"][0]["text"]
            .as_str()
            .unwrap_or_default();
        let state: Value = serde_json::from_str(shown).unwrap_or_default();
        assert_eq!(
            state,
            json!({ "wifi": true, "vol": "50", "unit": "f", "min": "7", "ink": "#336699" }),
            "{json}"
        );
    }

    #[test]
    fn a_button_and_a_submit_button_are_clicked_and_a_read_only_box_is_left_alone() {
        // Two buttons with an id of their own, one with its row's id, three fields that
        // cannot be typed in or chosen from, and a box that can.
        let main = "let got = [];
            const draw = () => pf.show({ rows: [{ text: got.join(' ') },
                { input: { type: 'button', id: 'no', value: 'Cancel' } },
                { input: { type: 'submit', id: 'go', value: 'Save' }, tip: 'Saves it' },
                { input: { type: 'button', value: 'Row' }, id: 'row' },
                { input: { type: 'line', id: 'shown', value: 'kept', readOnly: true } },
                { input: { type: 'text', id: 'notes', value: 'kept', readOnly: true } },
                { input: { type: 'select', id: 'unit', value: 'c', readOnly: true,
                    options: [{ value: 'c' }, { value: 'f' }] } },
                { input: { type: 'line', id: 'name', value: '' } }] });
            pf.on('start', draw);
            for (const name of ['pointerdown', 'pointerup', 'click', 'dblclick', 'input', 'text', 'change', 'submit'])
                pf.on(name, (e) => { got.push(name + ':' + e.id + (e.offsetX === undefined ? '' : '@' + e.offsetX)); draw(); });";
        let (passed, json) = run("buttons", "0.5.7", main);
        assert!(passed, "{json}");
        let shown = json["lastView"]["rows"][0]["text"]
            .as_str()
            .unwrap_or_default();
        let heard = |what: &str| shown.split(' ').filter(|h| *h == what).count();
        // Each button: the press, the release and the click where the pointer is, then the
        // double-click; a submit button sends `click`, as a button does.
        for id in ["no", "go"] {
            for name in ["pointerdown", "pointerup", "click"] {
                assert_eq!(
                    heard(&format!("{name}:{id}@4")),
                    1,
                    "{name} {id} in {shown}"
                );
            }
            assert_eq!(heard(&format!("dblclick:{id}")), 1, "{id} in {shown}");
        }
        assert_eq!(heard("submit:go"), 0, "{shown}");
        // The button with its row's id is clicked once, with the row.
        assert_eq!(heard("click:row@4"), 1, "{shown}");
        // Nothing reaches the three that are read-only; the plain box is typed in.
        for id in ["shown", "notes", "unit"] {
            assert!(!shown.contains(&format!(":{id}")), "{id} in {shown}");
        }
        assert_eq!((heard("input:name"), heard("text:name")), (3, 1), "{shown}");
    }

    #[test]
    fn a_click_tells_where_it_fell_and_a_drawn_shape_is_clicked() {
        let main = "let got = [];
            const draw = () => pf.show({ rows: [{ text: got.join(' ') },
                { text: 'a row', id: 'row', menu: [{ id: 'm', title: 'M' }] },
                { canvas: { height: 40, draw: [{ circle: [20, 20, 10], fill: 'red', id: 'dot', tip: 'a dot' }] } }] });
            pf.on('start', draw);
            for (const name of ['pointerdown', 'pointerup', 'click', 'contextmenu'])
                pf.on(name, (e) => { got.push(name + ':' + e.id + (e.offsetX === undefined ? '' : '@' + e.offsetX)); draw(); });";
        let (passed, json) = run("pointer", "0.5.7", main);
        assert!(passed, "{json}");
        let shown = json["lastView"]["rows"][0]["text"]
            .as_str()
            .unwrap_or_default();
        for heard in [
            "contextmenu:row",
            "pointerdown:row@4",
            "pointerup:row@4",
            "click:row@4",
            "click:dot@4",
        ] {
            assert!(shown.contains(heard), "{heard} in {shown}");
        }
    }

    #[test]
    fn the_first_row_that_can_be_dragged_is_moved_to_the_end() {
        let main = "let order = ['a', 'b', 'c'];
            const draw = () => pf.show({ rows: [{ text: order.join('') },
                ...order.map((id) => ({ text: id, id, draggable: true }))] });
            pf.on('start', draw);
            pf.on('reorder', (e) => { order = order.filter((id) => id !== e.id); order.push(e.id); draw(); });";
        let (passed, json) = run("reorder", "0.5.7", main);
        assert!(passed, "{json}");
        assert_eq!(json["lastView"]["rows"][0]["text"], "bca", "{json}");
    }

    #[test]
    fn a_view_once_a_second_at_rest_is_not_more_than_one_a_second() {
        // The span at rest is a little under whole seconds, and a timer's tick falls on its
        // first moment as often as not: the Clipboard history plugin, which shows once a
        // second, was warned in 7 of 10 runs (55 calls in 54.99 s is 1.0002 a second).
        assert!(!more_than_one_a_second(55, 54.99));
        assert!(!more_than_one_a_second(55, 55.0));
        assert!(!more_than_one_a_second(54, 54.99));
        assert!(more_than_one_a_second(57, 54.99));
        assert!(more_than_one_a_second(110, 55.0));
        // In the host: a view at every tick of a one-second timer, then two at every tick.
        let once = "let n = 0; pf.on('start', () => { pf.show({ rows: [{ text: 'n 0' }] }); \
            pf.every(1, () => pf.show({ rows: [{ text: 'n ' + (++n) }] })); });";
        let warned = |json: &Value| json["warnings"].to_string().contains("pf.show a second");
        let (passed, json) = run("once", "0.5.0", once);
        assert!(passed && !warned(&json), "{json}");
        assert!(
            json["showCallsPerSecondAtRest"].as_f64() > Some(0.5),
            "{json}"
        );
        let twice = "let n = 0; pf.on('start', () => { pf.show({ rows: [{ text: 'n 0' }] }); \
            pf.every(1, () => { pf.show({ rows: [{ text: 'a ' + (++n) }] }); \
            pf.show({ rows: [{ text: 'b ' + n }] }); pf.show({ rows: [{ text: 'c ' + n }] }); }); });";
        let (passed, json) = run("twice", "0.5.0", twice);
        assert!(passed && warned(&json), "{json}");
    }

    #[test]
    fn a_file_managers_main_js_reads_the_answers_of_its_readme() {
        let code = "pf.fileManager.folder((a) => JSON.parse(a).path);";
        let with =
            |list: &str| check_file_manager(code, &format!("# X\n```json answers\n{list}\n```\n"));
        let good = r#"[{ "answer": "{\"path\":\"C:\\\\Data\"}", "folder": "C:\\Data" },
            { "answer": "{\"path\":null}", "window": 7, "folder": null }]"#;
        assert_eq!(
            with(good).unwrap(),
            "main.js read 2 answers, 1 with a folder"
        );
        assert!(with("[]").is_err());
        assert!(with(r#"[{ "answer": "{\"path\":null}", "folder": null }]"#).is_err());
        assert!(with(r#"[{ "answer": "{\"path\":\"C:\\\\Data\"}", "folder": "D:\\" }]"#).is_err());
        assert!(with(r#"[{ "answer": "{\"path\":\"Data\"}", "folder": "Data" }]"#).is_err());
        assert!(with(r#"[{ "answer": "no JSON", "folder": null }]"#).is_err());
        assert!(check_file_manager(code, "# X").is_err());
    }

    #[test]
    fn a_plain_view_under_the_floor_passes_as_before() {
        let main = "pf.on('start', () => pf.show({ rows: [{ text: 'plain', id: 'a' }] }));";
        let (passed, json) = run("plain", "0.5.0", main);
        assert!(passed && json["viewsWithContainer"] == 0, "{json}");
        assert!(
            !json["failures"].to_string().contains("container"),
            "{json}"
        );
    }
}
