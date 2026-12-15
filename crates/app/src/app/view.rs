//! 插件的轻量层: what a plugin fence shows and what the user does in it. A plugin's view
//! (`pecofence_plugin_host::view`) becomes script fence rows (`ScriptRowView`), which the fence
//! draws as a script fence's. Clicks, double-clicks, check boxes, to-dos, sliders and typing go
//! back to the plugin as events (`App::plugin_event`): `click` and `dblclick` with `{ id }`,
//! `change` with `{ id, value }`, `text` with `{ id, text }`. The pointer onto and off a
//! `hover: "event"` row and the wheel over a `wheel: true` row or cell send `enter`, `leave`
//! and `wheel` (paced by the plugin host).
//!
//! A view with a note (`input: { type: "note" }`) makes the fence a note: its text is kept in
//! `Config::notes` and edited and ticked as a note fence's. A one-line box opens the name box
//! (`rename`) over it; a box of several lines (`type: "text"`) opens it with the note editor's
//! multi-line control and keys, and ends with `change` {id, text} (Ctrl+Enter also `submit`).
//! While any of them is open the plugin is neither restarted nor updated.

use super::*;
use crate::fence_window::{RowDrag, ScriptCellView, ScriptRowView, ScriptView};
use pecofence_plugin_host as host;

/// The restarts and stops held while a plugin fence's input is open: for each fence, the
/// plugin to start (its id and main.js) once it closes, or None to stop it. And the id of each
/// plugin fence's note, for its `text` events (also while a restarted plugin has no view yet).
/// And the text box open in a fence: its input's id, whether it has several lines, and the
/// limit its edit control was given (the rows may change while it is open).
#[derive(Default)]
pub(super) struct Held {
    starts: HashMap<FenceId, Option<(String, PathBuf)>>,
    notes: HashMap<FenceId, Option<String>>,
    lines: HashMap<(FenceId, usize), (Option<String>, bool, usize)>,
}

impl App {
    /// The rows fence `fence`'s plugin `view` turns into. A picture is a file in the plugin's
    /// data folder; a note makes the fence a note.
    pub(super) fn plugin_rows(&mut self, fence: FenceId, view: host::View) -> Vec<ScriptRowView> {
        let plugin = self.state.config.scripts.get(&fence);
        let data = plugin
            .and_then(|s| super::plugins::plugin_id(&s.path))
            .map(|id| self.plugins_data().join(id));
        let file =
            |name: Option<String>| Some(data.as_ref()?.join(name?).to_string_lossy().into_owned());
        let note = view
            .rows
            .iter()
            .filter_map(|r| r.input.as_ref())
            .find(|i| i.kind == "note")
            .map(|i| i.id.clone());
        match &note {
            Some(id) => self.held.notes.insert(fence, id.clone()),
            None => self.held.notes.remove(&fence),
        };
        let note = note.is_some();
        let picked: Vec<PathBuf> = (self.plugin_folders(fence).into_iter())
            .map(PathBuf::from)
            .collect();
        let manifest = self.light_manifest(fence);
        let drag = |row: Option<&String>, d: Option<host::view::Drag>| {
            let p = &manifest.as_ref()?.permissions;
            match row_drag(d?, data.as_deref(), &picked, p) {
                Ok(d) => Some(d),
                Err(why) => {
                    tracing::info!(%fence, ?row, why, "plugin row: its drag is refused");
                    None
                }
            }
        };
        let was = if note {
            !self.state.note_inputs.insert(fence)
        } else {
            self.state.note_inputs.remove(&fence)
        };
        if note != was {
            tracing::info!(%fence, note, "plugin fence: its view holds a note now, or no more");
        }
        // A view with a container (PecoFence 0.5.7) is shown only for a plugin that declares
        // 0.5.7: an older PecoFence then refuses the plugin, where it would show the view
        // without what is in its containers.
        let floor = manifest.as_ref().map(|m| m.min_pecofence.clone());
        let first = pecofence_core::plugins::CONTAINERS_RELEASE;
        let below =
            (floor.as_deref()).is_some_and(|min| pecofence_core::updates::is_newer(first, min));
        if below && view.rows.iter().any(|r| r.children.is_some()) {
            tracing::warn!(%fence, ?floor, "plugin view: it has a container and the plugin declares less than 0.5.7: not shown");
            let text = pecofence_core::i18n::text(
                "这个视图用了容器：plugin.json 的 minPecoFence 要写 0.5.7",
            );
            return ScriptRowView::failed(text, "");
        }
        // A container's rows follow it, each with its container's place. A container that is
        // not shown (a row in it carries what a container cannot hold yet) is one row that
        // says so.
        fn flatten(
            rows: Vec<host::view::Row>,
            parent: Option<usize>,
            out: &mut Vec<(host::view::Row, Option<usize>, bool)>,
        ) {
            for mut row in rows {
                let children = row.children.take().filter(|_| row.refused.is_none());
                let at = out.len();
                out.push((row, parent, children.is_some()));
                flatten(children.unwrap_or_default(), Some(at), out);
            }
        }
        let mut flat = Vec::with_capacity(view.rows.len());
        flatten(view.rows, None, &mut flat);
        flat.into_iter()
            .map(|(mut r, parent, container)| {
                if let Some(why) = r.refused.take() {
                    tracing::warn!(%fence, why, "plugin view: a container is not shown");
                    r = host::view::Row {
                        text: pecofence_core::i18n::format("这部分显示不了：{0}", &[why]),
                        color: Some("gray".into()),
                        ..host::view::Row::default()
                    };
                }
                let line = (r.input.as_ref()).is_some_and(|i| i.kind == "line" || i.kind == "text");
                let canvas = r.canvas.map(|mut c| {
                    for step in &mut c.draw {
                        step.image = file(step.image.take());
                    }
                    Rc::new(c)
                });
                let cells = r.cells.into_iter().map(|c| ScriptCellView {
                    text: c.icon.unwrap_or(c.text),
                    color: c.color,
                    tip: c.tip,
                    clickable: c.id.is_some(),
                    slider: c.slider,
                    width: c.width,
                    align: match c.align.as_deref() {
                        Some("center") => 0.5,
                        Some("right") => 1.0,
                        _ => 0.0,
                    },
                    checked: c.checked,
                    bold: c.bold,
                    gap: None,
                    // A button's second click is a click too (rapid clicks on Next count) and
                    // also sends `dblclick`; a check box and a slider take it as a press.
                    dbl: c.id.is_some() && c.check.is_none() && c.slider.is_none(),
                    checkbox: c.check,
                    image: file(c.image),
                    image_height: c.height.unwrap_or(96.0),
                    fill: c.fill,
                    under: c.under,
                    id: c.id,
                    blur: c.blur,
                    hover: c.hover,
                    wheel: c.wheel,
                });
                ScriptRowView {
                    drag: drag(r.id.as_ref(), r.drag),
                    clickable: r.id.is_some() || line,
                    dbl: r.id.is_some(),
                    text: r.text,
                    color: r.color,
                    size: r.size,
                    short: r.short,
                    bold: r.bold,
                    icon: r.icon,
                    tip: r.tip,
                    todo: r.todo,
                    separator: r.separator,
                    image: file(r.image),
                    image_height: r.height.unwrap_or(96.0),
                    pane: r.pane,
                    follow: r.follow,
                    cells: cells.collect(),
                    plugin: true,
                    id: r.id,
                    spans: r.spans,
                    blur: r.blur,
                    progress: r.progress,
                    chart: r.chart,
                    canvas,
                    input: r.input,
                    menu: r.menu,
                    hover: r.hover,
                    wheel: r.wheel,
                    parent,
                    container,
                    key: r.key,
                    style: r.style,
                    ..ScriptRowView::default()
                }
            })
            .collect()
    }

    /// A light plugin fence's view: its rows (正在运行… until the first), or why it stopped and
    /// a 重新启动 button.
    pub(super) fn light_view(&self, fence: FenceId) -> Option<ScriptView> {
        let stopped = self.light_stopped_rows(fence);
        let caption = match stopped {
            Some(_) => None,
            None => self.light.captions.get(&fence).cloned(),
        };
        let rows = stopped.or_else(|| self.light.running.get(&fence)?.0.clone());
        let quiet = rows.is_none() && self.light.running.contains_key(&fence);
        // A plugin that shows nothing shows nothing (no script's "printed no text" hint).
        let rows = rows.map(|mut rows| {
            if rows.is_empty() {
                rows.push(ScriptRowView {
                    plugin: true,
                    ..ScriptRowView::default()
                });
            }
            rows
        });
        (quiet || rows.is_some()).then(|| ScriptView {
            rows: rows.unwrap_or_default(),
            quiet,
            caption,
            ..ScriptView::default()
        })
    }

    /// A click on row `index` (cell `cell`) of plugin fence `fence`: what it means for the
    /// plugin, which then shows its new view. A check box, a to-do and a slider show their
    /// new state at once.
    pub(super) fn plugin_row_clicked(
        &mut self,
        fence: FenceId,
        index: usize,
        cell: usize,
        fraction: Option<f32>,
        dragging: bool,
        double: bool,
    ) {
        use serde_json::json;
        if self.light.stopped.contains_key(&fence) {
            // The 重新启动 button under why it stopped.
            tracing::info!(%fence, "plugin fence: 重新启动 clicked");
            return self.refresh_script(fence);
        }
        let Some(row) = self
            .light
            .running
            .get_mut(&fence)
            .and_then(|(rows, ..)| rows.as_mut()?.get_mut(index))
        else {
            return;
        };
        let target = row.cells.get_mut(cell);
        let (name, id, value) = match target {
            Some(c) => {
                let Some(id) = c.id.clone() else { return };
                if let Some(at) = fraction.filter(|_| c.slider.is_some()) {
                    c.slider = Some(at);
                    ("change", id, Some(json!(at)))
                } else if let Some(on) = c.checkbox {
                    c.checkbox = Some(!on);
                    ("change", id, Some(json!(!on)))
                } else {
                    ("click", id, None)
                }
            }
            None if (row.input.as_ref()).is_some_and(|i| i.kind == "line" || i.kind == "text")
                && !double =>
            {
                return self.open_plugin_line(fence, index);
            }
            None => {
                let Some(id) = row.id.clone() else { return };
                match row.todo {
                    Some(done) if !double => {
                        row.todo = Some(!done);
                        ("change", id, Some(json!(!done)))
                    }
                    _ if double => ("dblclick", id, None),
                    _ => ("click", id, None),
                }
            }
        };
        if !dragging {
            tracing::info!(%fence, index, cell, name, double, "plugin fence: row clicked");
        }
        if name == "change" {
            self.push_tool_view(self.state.host_of(fence));
        }
        match value {
            Some(value) => self.plugin_event(fence, name, json!({ "id": id, "value": value })),
            None => {
                self.plugin_event(fence, name, json!({ "id": id }));
                // The second click of a double-click on a button: a click, then `dblclick`.
                if double && name == "click" {
                    self.plugin_event(fence, "dblclick", json!({ "id": id }));
                }
            }
        }
    }

    /// The pointer went onto row `row` of plugin fence `fence`, which tells the plugin (None:
    /// off such a row): `enter` {row: its id} or `leave`, which the plugin host paces.
    pub(super) fn plugin_hover(&mut self, fence: FenceId, row: Option<usize>) {
        let rows = self.light.running.get(&fence).and_then(|r| r.0.as_ref());
        let on = row.and_then(|i| rows?.get(i));
        let on = on.filter(|r| r.hover.as_ref().is_some_and(|h| h.event));
        tracing::debug!(%fence, ?row, on = on.is_some(), "plugin fence: the pointer onto or off a row that tells");
        match on.map(|r| r.id.clone()) {
            Some(id) => self.plugin_event(fence, "enter", serde_json::json!({ "row": id })),
            None => self.plugin_event(fence, "leave", serde_json::Value::Null),
        }
    }

    /// Whole notches of the wheel over row `row`, cell `cell` of plugin fence `fence`: `wheel`
    /// {id, steps} when the row or cell takes the wheel.
    pub(super) fn plugin_wheel(&mut self, fence: FenceId, row: usize, cell: usize, steps: i32) {
        let rows = self.light.running.get(&fence).and_then(|r| r.0.as_ref());
        let Some(r) = rows.and_then(|rows| rows.get(row)) else {
            return;
        };
        let id = match r.cells.get(cell) {
            Some(c) if c.wheel => c.id.clone(),
            None if r.wheel => r.id.clone(),
            _ => {
                return tracing::debug!(%fence, row, cell, "plugin fence: wheel over a part that does not take it");
            }
        };
        tracing::debug!(%fence, row, cell, steps, "plugin fence: wheel");
        self.plugin_event(
            fence,
            "wheel",
            serde_json::json!({ "id": id, "steps": steps }),
        );
    }

    /// Opens the one-line box of row `index` of plugin fence `fence` over the row (the name
    /// box, which takes the input method as a title's does).
    fn open_plugin_line(&mut self, fence: FenceId, index: usize) {
        let Some(line) = self
            .light
            .running
            .get(&fence)
            .and_then(|(rows, ..)| rows.as_ref()?.get(index)?.input.clone())
        else {
            return;
        };
        let Some(w) = self.window_for(fence) else {
            return;
        };
        let Some(rect) = w.script_row_screen_rect(index, 0) else {
            return;
        };
        // The box's text is as big as the fence's 文字大小, as the row under it.
        let text_size = self.state.fence(fence).map_or(1, super::text_size_index);
        let font_dip = pecofence_render::fence_chrome::TOOL_TEXT_SIZES[usize::from(text_size)];
        // A box of several lines takes `max` UTF-16 units; a one-line box 4096 (the view's limit).
        let many = line.kind == "text";
        let lines = if many { line.lines } else { 1 };
        let max = line.max.unwrap_or(host::view::MAX_LINE);
        tracing::info!(%fence, index, id = ?line.id, chars = line.value.chars().count(), lines, max, font_dip, "plugin fence: its text box opens");
        let id = line.id.clone();
        crate::rename::begin_line_input(
            w.hwnd(),
            rect,
            (fence, index),
            (line.value, line.placeholder),
            (lines, max),
            self.queue.clone(),
            w.label_ink(self.theme_mode),
            font_dip,
        );
        // A box inside a container: its editor closes when the box may stand elsewhere.
        let rows = self.light.running.get(&fence).and_then(|r| r.0.as_ref());
        if rows
            .and_then(|r| r.get(index))
            .is_some_and(|r| r.parent.is_some())
        {
            w.note_line_opened(index);
        }
        self.held.lines.insert((fence, index), (id, many, max));
    }

    /// The open editor of the text box of row `row` of `fence`, a box inside a container,
    /// closes with its text: the content's width or the scale changed.
    pub(super) fn plugin_line_moved(&mut self, fence: FenceId, row: usize) {
        use crate::rename::RenameTarget;
        if matches!(crate::rename::active_target(), Some(RenameTarget::PluginLine(f, r)) if f == fence && r == row)
        {
            tracing::info!(%fence, row, "plugin fence: the fence's width or scale changed, the text box in a container closes with its text");
            crate::rename::end_active(true);
        }
    }

    /// `rows` is the new view of `fence`: the open editor of a text box inside a container
    /// closes with its text when the view has no text box with its id at its place any more.
    pub(super) fn plugin_line_gone(&mut self, fence: FenceId, rows: &[ScriptRowView]) {
        use crate::rename::RenameTarget;
        let Some(RenameTarget::PluginLine(f, index)) = crate::rename::active_target() else {
            return;
        };
        let Some((id, ..)) = self.held.lines.get(&(fence, index)).filter(|_| f == fence) else {
            return;
        };
        let shown = self.light.running.get(&fence).and_then(|r| r.0.as_ref());
        let inside = shown
            .and_then(|r| r.get(index))
            .is_some_and(|r| r.parent.is_some());
        let still = rows.get(index).is_some_and(|r| {
            let input = (r.input.as_ref()).filter(|i| i.kind == "line" || i.kind == "text");
            r.parent.is_some() && input.is_some_and(|i| i.id == *id)
        });
        if inside && !still {
            tracing::info!(%fence, index, ?id, "plugin fence: the new view has no such text box in its container, its editor closes with its text");
            crate::rename::end_active(true);
        }
    }

    /// The text box of row `index` closed: with Enter or a click elsewhere its text goes to
    /// the plugin (`text`; a box of several lines `change`, and `submit` after Ctrl+Enter) and
    /// shows in the row; Esc keeps the old one in a one-line box.
    pub(super) fn plugin_line_closed(
        &mut self,
        fence: FenceId,
        index: usize,
        text: Option<String>,
        submit: bool,
    ) {
        // The input the box opened for, by its id (the row at `index` may be another by now).
        let open = self.held.lines.remove(&(fence, index));
        if let (Some(mut text), Some((id, many, max))) = (text, open) {
            // As the edit control counted: nothing the user typed goes.
            host::view::cut_input(&mut text, max);
            let rows = self
                .light
                .running
                .get_mut(&fence)
                .and_then(|r| r.0.as_mut());
            let mut rows = rows.into_iter().flatten().enumerate();
            let row = rows.find(|(i, r)| {
                let input = r
                    .input
                    .as_ref()
                    .filter(|l| l.kind == "line" || l.kind == "text");
                input.is_some_and(|l| l.id == id && (id.is_some() || *i == index))
            });
            if let Some(line) = row.and_then(|(_, r)| r.input.as_mut()) {
                line.value = text.clone();
            }
            tracing::info!(%fence, index, ?id, many, submit, chars = text.chars().count(), "plugin fence: text box sends its text");
            self.push_tool_view(self.state.host_of(fence));
            // A restart held while the box was open first: the new runtime gets the text.
            self.release_held(fence);
            let (name, data) = match many {
                true => ("change", serde_json::json!({ "id": id, "text": text })),
                false => ("text", serde_json::json!({ "id": id, "text": text })),
            };
            self.plugin_event(fence, name, data);
            if many && submit {
                self.plugin_event(fence, "submit", serde_json::json!({ "id": id }));
            }
            return;
        }
        self.release_held(fence);
    }

    /// A note of a plugin fence changed (edited, ticked, a to-do moved): the plugin gets its
    /// new text (`text`, with the note's id). The editor that closed lets go of what it held.
    pub(super) fn plugin_note_changed(&mut self, fence: FenceId, before: Option<String>) {
        if !self.state.note_inputs.contains(&fence) {
            return;
        }
        // A restart held while the note was edited first: the new runtime gets the text.
        if crate::note_edit::open_for() != Some(fence) {
            self.release_held(fence);
        }
        let text = self.state.note_text(fence).map(str::to_string);
        if text != before
            && let Some(text) = text
        {
            let id = self.held.notes.get(&fence).cloned().flatten();
            tracing::info!(%fence, chars = text.chars().count(), "plugin fence: its note changed, the plugin is told");
            self.plugin_event(fence, "text", serde_json::json!({ "id": id, "text": text }));
        }
    }

    /// Whether plugin fence `fence` has an input open: its note in the editor, or its one-line
    /// box.
    fn plugin_input_open(&self, fence: FenceId) -> bool {
        crate::note_edit::open_for() == Some(fence)
            || matches!(crate::rename::active_target(), Some(crate::rename::RenameTarget::PluginLine(f, _)) if f == fence)
    }

    /// `start_light` and `stop_light` ask first: while the fence's input is open, the plugin
    /// is neither restarted (an update, 立即运行) nor stopped; what was asked last is done when
    /// it closes. `start` is the plugin to start, None a stop.
    pub(super) fn hold_light(&mut self, fence: FenceId, start: Option<(&str, &Path)>) -> bool {
        if !self.plugin_input_open(fence) {
            return false;
        }
        let start = start.map(|(id, main)| (id.to_string(), main.to_path_buf()));
        tracing::info!(%fence, start = start.is_some(), "plugin fence: restart or stop held while its input is open");
        self.held.starts.insert(fence, start);
        true
    }

    /// A take-down or an uninstall stops fence `fence`'s plugin at once: its open input closes
    /// first (its text kept, as when the user closes it), and a restart held for it is dropped.
    pub(super) fn close_plugin_input(&mut self, fence: FenceId) {
        let note = crate::note_edit::open_for() == Some(fence);
        let line = self.plugin_input_open(fence) && !note;
        if note {
            crate::note_edit::end_active(true);
        } else if line {
            crate::rename::end_active(true);
        }
        let held = self.held.starts.remove(&fence).is_some();
        if note || line || held {
            tracing::info!(%fence, note, line, held, "plugin fence: its input closes, the plugin stops now");
        }
    }

    fn release_held(&mut self, fence: FenceId) {
        match self.held.starts.remove(&fence) {
            Some(Some((id, main))) => {
                tracing::info!(%fence, id, "plugin fence: the held restart runs now");
                self.start_light(fence, &id, &main);
                self.push_tool_view(self.state.host_of(fence));
            }
            Some(None) => self.stop_light(fence),
            None => {}
        }
    }
}

/// What a drag of a plugin row may carry out (plan v6 change 2): a data file (.txt .md .json
/// .csv .log .ics .png .jpg .gif .webp) of the plugin's data folder (`data`) or, with
/// `permissions.folders`, of a folder the user picked (`picked`); a text; an http or https link
/// whose host is in `links` or `network` (the check of `pf.open`). Checked by the text alone at
/// every `pf.show`: the disk is read when the drag starts (`row_file`).
fn row_drag(
    d: host::view::Drag,
    data: Option<&Path>,
    picked: &[PathBuf],
    p: &pecofence_core::plugins::Permissions,
) -> std::result::Result<RowDrag, String> {
    if let Some(url) = d.url {
        if let Some(why) = host::refusal(p, "open", &serde_json::json!([url])) {
            return Err(why);
        }
        let address = pecofence_core::web_address::WebAddress::parse(&url);
        return Ok(RowDrag::Url(address.ok_or("no link")?.to_string()));
    }
    if let Some(text) = d.text {
        return Ok(RowDrag::Text(text));
    }
    let file = d.file.unwrap_or_default();
    let (path, root) = if pecofence_core::plugins::valid_plain_name(&file) {
        let data = data.ok_or("no data folder")?;
        (data.join(&file), data.to_path_buf())
    } else if p.folders.reads() {
        let root = super::light_host::inside_by_text(&file, picked)?;
        (PathBuf::from(&file), root)
    } else {
        return Err("a file of a picked folder needs permissions.folders".into());
    };
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if !pecofence_core::folder_write::is_data_file(&name) {
        return Err("a file of .txt .md .json .csv .log .ics .png .jpg .gif .webp".into());
    }
    Ok(RowDrag::File { path, root })
}

#[cfg(test)]
mod tests {
    use super::{RowDrag, host, row_drag};
    use crate::fence_window::row_file;
    use serde_json::json;

    #[test]
    fn a_row_drags_out_only_a_data_file_of_its_folders_a_text_or_a_listed_link() {
        let dir = std::env::temp_dir().join(format!("pf-row-drag-{}", std::process::id()));
        let (data, picked, outside) = (dir.join("data"), dir.join("picked"), dir.join("outside"));
        for d in [&data, &picked, &outside] {
            std::fs::create_dir_all(d).unwrap();
        }
        let files = [
            data.join("a.png"),
            data.join("run.hta"),
            picked.join("b.txt"),
            outside.join("c.txt"),
        ];
        for f in files {
            std::fs::write(f, "x").unwrap();
        }
        let p = serde_json::from_value(json!({ "links": ["example.com"], "folders": "read" }));
        let p = p.unwrap();
        let drag = |v: serde_json::Value, p: &pecofence_core::plugins::Permissions| {
            let d: host::view::Drag = serde_json::from_value(v).unwrap();
            row_drag(d, Some(&data), std::slice::from_ref(&picked), p)
        };
        let file = |path: std::path::PathBuf, root: &std::path::Path| {
            Ok(RowDrag::File {
                path,
                root: root.to_path_buf(),
            })
        };
        // By the text alone: a file not there yet passes until the drag starts.
        assert_eq!(
            drag(json!({ "file": "a.png" }), &p),
            file(data.join("a.png"), &data)
        );
        assert_eq!(
            drag(json!({ "file": "gone.png" }), &p),
            file(data.join("gone.png"), &data)
        );
        let b = picked.join("b.txt").to_string_lossy().into_owned();
        assert_eq!(
            drag(json!({ "file": b }), &p),
            file(picked.join("b.txt"), &picked)
        );
        assert_eq!(
            drag(json!({ "text": "t" }), &p),
            Ok(RowDrag::Text("t".into()))
        );
        let link = drag(json!({ "url": "https://example.com/a" }), &p);
        assert_eq!(link, Ok(RowDrag::Url("https://example.com/a".into())));
        // Another type, a file outside the folders, a way out by `..`, a link to another host or
        // of another kind, a picked folder's file without `folders` in the manifest: refused.
        let c = outside.join("c.txt").to_string_lossy().into_owned();
        let up = picked.join("..").join("outside").join("c.txt");
        for bad in [
            json!({ "file": "run.hta" }),
            json!({ "file": c }),
            json!({ "file": up.to_string_lossy() }),
            json!({ "url": "https://other.org/" }),
            json!({ "url": "file:///C:/Windows/win.ini" }),
        ] {
            assert!(drag(bad.clone(), &p).is_err(), "{bad}");
        }
        let none = serde_json::from_value(json!({ "links": ["example.com"] })).unwrap();
        assert!(drag(json!({ "file": b }), &none).is_err());
        // When the drag starts: the file must be there, of a data type, really in its folder.
        let real = crate::state::canonical_path;
        assert_eq!(
            row_file(&data.join("a.png"), &data),
            Some(real(data.join("a.png")))
        );
        assert_eq!(row_file(&data.join("gone.png"), &data), None);
        assert_eq!(row_file(&data.join("run.hta"), &data), None);
        let out = data.join("out");
        use std::os::windows::process::CommandExt;
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(&out)
            .arg(&outside)
            .creation_flags(crate::scripts::CREATE_NO_WINDOW)
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        assert_eq!(row_file(&out.join("c.txt"), &data), None);
        let _ = std::fs::remove_dir(&out);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
