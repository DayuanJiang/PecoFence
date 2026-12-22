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
use crate::fence_window::{
    Control, RowDrag, ScriptCellView, ScriptRowView, ScriptTarget, ScriptView, TargetKind,
    resolve_target,
};
use pecofence_plugin_host as host;
use pecofence_render::fence_chrome::CellShape;

/// The restarts and stops held while a plugin fence's input is open: for each fence, the
/// plugin to start (its id and main.js) once it closes, or None to stop it. And the id of each
/// plugin fence's note, for its `text` events (also while a restarted plugin has no view yet).
/// And the text box open in a fence: its input's id, whether it has several lines, and the
/// limit its edit control was given (the rows may change while it is open).
#[derive(Default)]
pub(super) struct Held {
    starts: HashMap<FenceId, Option<(String, PathBuf)>>,
    notes: HashMap<FenceId, Option<String>>,
    lines: HashMap<(FenceId, ScriptTarget), (Option<String>, bool, usize)>,
    /// What the last release on a plugin's row, cell, piece or shape told (where, the keys):
    /// the click that follows it carries the same fields.
    pointer: Option<(FenceId, ScriptTarget, serde_json::Value)>,
    /// The popup of a plugin's input that the control window runs next, with the App free.
    popup: Option<PluginPopup>,
    /// The popup whose loop runs now (a drop-down's list, a date's or a time's flyout): its
    /// fence, its input, the input's kind and, for a flyout, its id. It counts as the
    /// fence's open input.
    popup_open: Option<(FenceId, ScriptTarget, String, Option<String>)>,
    /// The text box open in a script fence.
    script_lines: HashMap<(FenceId, ScriptTarget), ScriptBox>,
}

/// A script's text box that is open: its action, the text it opened with, and the script that
/// gets what is typed (the fence may have another one by the time the box closes).
struct ScriptBox {
    action: String,
    was: String,
    script: String,
}

/// A popup of a plugin's input: Windows' own message loop runs while it is open, so it runs
/// with no borrow of the App, and the plugin's new views are shown meanwhile. When it closes,
/// its input is looked up again in the view of that moment ([`App::finish_plugin_popup`]).
pub(super) struct PluginPopup {
    fence: FenceId,
    target: ScriptTarget,
    owner: HWND,
    /// Where it opens, on the screen: under its field's left end.
    at: (i32, i32),
    /// The field's width (px): a drop-down's menu is at least as wide. And the size of the
    /// field's text (px): the list's text is as large.
    width: i32,
    text_px: i32,
    /// A drop-down's choices (value, label, whether it can be chosen) and the chosen value.
    options: Vec<(String, String, bool)>,
    value: String,
    /// A `color` input: Windows' colour dialog opens on this colour, with this accent.
    color: Option<([u8; 3], [u8; 3])>,
    /// A drop-down's list as a window of PecoFence's own: where it opens and its pictures
    /// (None: Windows' menu shows the choices, under a high-contrast theme).
    list: Option<((i32, i32), pecofence_platform::listpopup::ListPictures)>,
    /// A date's or a time's flyout, and the id of its input.
    pick: Option<(super::pick::PickFlyout, String)>,
}

impl PluginPopup {
    /// Shows the choices as a menu, the chosen one ticked, and waits for the user: the value
    /// chosen, None when the menu was closed without a choice.
    pub(super) fn run(&mut self) -> Option<String> {
        if let Some((pick, _)) = self.pick.as_mut() {
            return pick.run(self.owner);
        }
        if let Some((initial, accent)) = self.color {
            let owner = Some(self.owner);
            // Beside the fence: the field that was clicked stays in sight.
            let fence = pecofence_platform::window::window_rect(self.owner);
            let [r, g, b] = pecofence_platform::colordialog::pick_beside(
                owner,
                Some(initial),
                accent,
                Some(fence),
            )?;
            return Some(format!("#{r:02x}{g:02x}{b:02x}"));
        }
        if let Some((at, pictures)) = &self.list {
            let labels: Vec<String> = self.options.iter().map(|o| o.1.clone()).collect();
            let enabled: Vec<bool> = self.options.iter().map(|o| o.2).collect();
            let now = self.options.iter().position(|o| o.0 == self.value);
            let row = pecofence_platform::listpopup::run(*at, pictures, &labels, &enabled, now)?;
            return self.options.get(row).map(|o| o.0.clone());
        }
        let menu = pecofence_platform::tray::PopupMenu::new();
        for (i, (value, label, enabled)) in self.options.iter().enumerate() {
            menu.item(i as u32 + 1, label, *value == self.value, !enabled);
        }
        menu.drop_down(self.width, self.text_px);
        let chosen = menu.show_context(self.owner, self.at.0, self.at.1);
        let index = (chosen as usize).checked_sub(1)?;
        self.options.get(index).map(|o| o.0.clone())
    }
}

/// The id a turn of the wheel over `target` is told with: its cell's or its row's as the
/// rows of run `run` have it now. None: it is gone from them, or takes no wheel there.
fn wheel_id(run: u32, rows: &[ScriptRowView], target: &ScriptTarget) -> Option<Option<String>> {
    let (row, cell) = resolve_target(run, rows, target)?;
    let r = rows.get(row)?;
    match r.cells.get(cell) {
        Some(c) if c.wheel => Some(c.id.clone()),
        None if r.wheel => Some(r.id.clone()),
        _ => None,
    }
}

/// The id of the row `target` that the pointer went onto, as the rows of run `run` have it
/// now. None: it is gone from them, or does not tell its plugin there (`hover: "event"`).
fn hover_id(run: u32, rows: &[ScriptRowView], target: &ScriptTarget) -> Option<Option<String>> {
    let (row, _) = resolve_target(run, rows, target)?;
    let r = rows.get(row)?;
    (r.hover.as_ref().is_some_and(|h| h.event)).then(|| r.id.clone())
}

/// The radio button at `at` (row, cell) of `rows` is chosen: the others of its `name` are not.
/// One without a name is a group of its own.
/// A date or a time field shows its value as Windows' region writes it.
fn set_region(input: &mut host::view::Input) {
    use pecofence_platform::datepick::region_text;
    input.region =
        match input.kind.as_str() {
            "date" => (host::view::date_of(&input.value))
                .map(|[y, m, d]| region_text([y, m, d, 0, 0], false)),
            "time" => (host::view::time_of(&input.value))
                .map(|[h, m]| region_text([2000, 1, 1, h, m], true)),
            _ => None,
        };
}

fn choose_radio(rows: &mut [ScriptRowView], name: &Option<String>, at: (usize, usize)) {
    for (r, row) in rows.iter_mut().enumerate() {
        for (c, cell) in row.cells.iter_mut().enumerate() {
            let same = matches!(&cell.control, Some(Control::Radio { name: n, .. }) if name.is_some() && n == name);
            if (r, c) == at || same {
                cell.checkbox = Some((r, c) == at);
            }
        }
    }
}

/// What a click means for a plugin: the event, the id of what was clicked and its new value.
type Clicked = (&'static str, String, Option<serde_json::Value>);

/// The shape of a plugin's cell that takes a click and has no look of its own. One glyph or
/// sign gets a small square under the pointer. A command that stands for itself gets a quiet
/// button's plate at rest: one line of at most 8 Han characters or 16 letters, without a
/// colour of its own, that does not fill its row, in a row that is not clickable itself and
/// holds another cell. A list's entry, a cell of a clickable row, a styled cell and a cell
/// that says `appearance: "none"` (CSS's name for it) stay as they were.
fn cell_shape(c: &host::view::Cell, row_clicks: bool, cells: usize) -> CellShape {
    let text = c.icon.as_deref().unwrap_or(&c.text).trim();
    let own = c.check.is_some() || c.slider.is_some() || c.image.is_some();
    let own = own || c.blur || c.hover.is_some() || c.appearance.as_deref() == Some("none");
    if c.id.is_none() || own || text.is_empty() {
        return CellShape::Plain;
    }
    // (An emoji may carry a variation selector.)
    let signs = text.chars().filter(|ch| *ch != '\u{FE0F}').count();
    if signs == 1 {
        return CellShape::Glyph;
    }
    let han = |ch: char| matches!(ch, '\u{2E80}'..='\u{9FFF}' | '\u{AC00}'..='\u{D7AF}' | '\u{F900}'..='\u{FAFF}');
    let short = signs <= if text.chars().any(han) { 8 } else { 16 };
    let stands = !row_clicks && cells > 1 && !c.fill && c.color.is_none();
    match short && stands && !text.contains('\n') {
        true => CellShape::Command,
        false => CellShape::Plain,
    }
}

impl App {
    /// A script's text box closed: a new text (Enter, a click elsewhere) shows in the box and
    /// goes to the script as `action:"text"`; the text it had already, or Esc, sends nothing.
    fn script_line_closed(&mut self, fence: FenceId, open: ScriptBox, text: Option<String>) {
        let same_script =
            (self.state.config.scripts.get(&fence)).is_some_and(|s| s.path == open.script);
        let sends = same_script && text.as_ref().is_some_and(|t| *t != open.was);
        let chars = text.as_ref().map(|t| t.chars().count());
        tracing::info!(%fence, ?chars, same_script, sends, "script fence: its text box closed (chars: none after Esc; sends: the script gets the new text)");
        if let Some(text) = text.filter(|_| sends) {
            self.script_text_typed(fence, open.action, text);
        }
    }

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
        let mut rows: Vec<ScriptRowView> = flat
            .into_iter()
            .map(|(mut r, parent, container)| {
                if let Some(why) = r.refused.take() {
                    tracing::warn!(%fence, why, "plugin view: a container is not shown");
                    r = host::view::Row {
                        text: pecofence_core::i18n::format("这部分显示不了：{0}", &[why]),
                        color: Some("gray".into()),
                        ..host::view::Row::default()
                    };
                }
                let line = (r.input.as_ref()).is_some_and(|i| i.is_field() && !i.read_only);
                if r.draggable && r.drag.is_some() {
                    tracing::info!(%fence, row = ?r.id, "plugin row: it has drag and draggable, draggable is left out");
                }
                let canvas = r.canvas.map(|mut c| {
                    for step in &mut c.draw {
                        step.image = file(step.image.take());
                    }
                    Rc::new(c)
                });
                let (row_clicks, count) = (r.id.is_some(), r.cells.len());
                let cells = r.cells.into_iter().map(|c| ScriptCellView {
                    shape: cell_shape(&c, row_clicks, count),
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
                    control: None,
                    button: None,
                    line: 0.0,
                    radius: None,
                    glyph: 0.0,
                });
                // A check box, a slider, a radio button and a colour are drawn as a cell with
                // the row's text beside it.
                let control = r.input.as_ref().filter(|i| i.is_control()).map(|i| {
                    let (min, max, step) = i.span();
                    let at = i.number_of(&i.value).0.unwrap_or(min).clamp(min, max);
                    let range = i.kind == "range";
                    let own = i.id.clone().or(r.id.clone());
                    let (control, id) = match i.kind.as_str() {
                        "checkbox" if i.switch => (Control::Switch, own),
                        "checkbox" => (Control::Checkbox, own),
                        "range" => (Control::Range { min, max, step }, own),
                        "color" => (Control::Color(i.value.clone()), own),
                        // A radio button without an id is known by its name and value.
                        _ => {
                            let (name, value) = (i.name.clone(), i.value.clone());
                            let known = format!("{}={value}", name.as_deref().unwrap_or(""));
                            let id = i.id.clone();
                            (Control::Radio { name, value, id }, own.or(Some(known)))
                        }
                    };
                    ScriptCellView {
                        text: r.text.clone(),
                        tip: r.tip.clone(),
                        // (A switch that is disabled takes no click.)
                        clickable: !(i.switch && i.disabled),
                        slider: range.then(|| ((at - min) / (max - min).max(1e-9)) as f32),
                        checkbox: (!range).then_some(i.checked),
                        id,
                        control: Some(control),
                        ..ScriptCellView::default()
                    }
                });
                // HTML's button: a cell drawn as a button with the input's `value` on it; a
                // click on it is a `click` with its id. `submit` is the accent button; a
                // style with `backgroundColor: "transparent"` makes a quiet one (no plate at
                // rest); a width and a height in px in the style are the button's own.
                let button = r.input.as_ref().filter(|i| i.is_button()).map(|i| {
                    use pecofence_render::fence_chrome::ButtonKind;
                    let id = i.id.clone().or(r.id.clone());
                    let style = r.style.as_ref();
                    let clear = |c: &str| c.trim().eq_ignore_ascii_case("transparent");
                    let quiet = style.is_some_and(|s| s.background.as_deref().is_some_and(clear));
                    let px = |l: host::view::Len| match l {
                        host::view::Len::Px(v) => Some(v),
                        _ => None,
                    };
                    ScriptCellView {
                        width: style.and_then(|s| px(s.width)),
                        line: style.and_then(|s| px(s.height)).unwrap_or(0.0),
                        radius: style.map(|s| s.radius).filter(|r| *r > 0.0),
                        glyph: style.and_then(|s| px(s.font_size)).unwrap_or(0.0),
                        text: if i.value.is_empty() { r.text.clone() } else { i.value.clone() },
                        tip: r.tip.clone(),
                        clickable: id.is_some(),
                        dbl: id.is_some(),
                        align: 0.5,
                        id,
                        button: Some(match (i.kind.as_str(), quiet) {
                            ("submit", _) => ButtonKind::Accent,
                            (_, true) => ButtonKind::Quiet,
                            _ => ButtonKind::Standard,
                        }),
                        ..ScriptCellView::default()
                    }
                });
                let control = control.or(button);
                ScriptRowView {
                    // A row that is dragged out is not also dragged among its siblings.
                    draggable: r.draggable && r.id.is_some() && r.drag.is_none(),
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
                    cells: control.map_or_else(|| cells.collect(), |c| vec![c]),
                    plugin: true,
                    id: r.id,
                    spans: r.spans,
                    blur: r.blur,
                    progress: r.progress,
                    chart: r.chart,
                    canvas,
                    input: r.input.map(|mut input| {
                        set_region(&mut input);
                        input
                    }),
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
            .collect();
        // A row that is followed inside a region that scrolls by itself keeps that region at
        // its end; the fence's own scrolling follows a top-level row only.
        for at in 0..rows.len() {
            if rows[at].follow.is_some() && rows[at].parent.is_some() {
                rows[at].follow = None;
                let up = |i: &usize| rows[*i].parent.filter(|p| p < i);
                let region = std::iter::successors(rows[at].parent, up)
                    .find(|p| rows[*p].style.as_ref().is_some_and(|s| s.scroll));
                if let Some(region) = region {
                    rows[region].sticks = true;
                }
            }
        }
        // Of the radio buttons of one name that the view checks, the last one counts, as in
        // HTML.
        for at in 0..rows.len() {
            if let Some(ScriptCellView {
                control: Some(Control::Radio { name, .. }),
                checkbox: Some(true),
                ..
            }) = rows[at].cells.first().cloned()
            {
                choose_radio(&mut rows, &name, (at, 0));
            }
        }
        rows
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
            run: self.light.running.get(&fence).map_or(0, |r| r.3),
            old_sizes: self.light_old_sizes(fence),
            keys: self.light_listens(fence, "keydown"),
            dblclick: self.light_listens(fence, "dblclick"),
            ..ScriptView::default()
        })
    }

    /// A click on `target` of plugin fence `fence` (a row, a cell or a text box, as the window
    /// had it): it is looked up in the newest rows, and what the click means goes to the plugin,
    /// which then shows its new view. A check box, a to-do and a slider show their new state at
    /// once. The newest view has no such thing any more: the press is cancelled.
    pub(super) fn plugin_row_clicked(
        &mut self,
        fence: FenceId,
        target: ScriptTarget,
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
        // A click on the view while one of its text boxes is open (a button in the box's
        // corner, which the editor leaves free): the box closes with its text first and the
        // click comes again after it, so that the plugin has the text before it hears of
        // the click.
        use crate::rename::RenameTarget::PluginLine;
        if !dragging
            && matches!(crate::rename::active_target(), Some(PluginLine(f, _)) if f == fence)
        {
            tracing::info!(%fence, "plugin fence: a click on the view closes its open text box with its text first");
            crate::rename::end_active(true);
            self.queue.push(Command::ScriptRowClicked {
                fence,
                target,
                fraction,
                dragging,
                double,
            });
            return;
        }
        let running = self.light.running.get(&fence);
        let at = running.and_then(|r| resolve_target(r.3, r.0.as_deref()?, &target));
        let Some((index, cell)) = at else {
            return self.plugin_press_cancelled(fence);
        };
        if target.kind == TargetKind::Cell {
            let now = ScriptTarget {
                row: index,
                cell,
                ..target
            };
            if self.plugin_control_clicked(fence, now, fraction, dragging) {
                return;
            }
        }
        let event = match target.kind {
            TargetKind::Cell => self.plugin_cell_clicked(fence, index, cell, fraction),
            // A piece acts once per double-click, as a plain row.
            TargetKind::Piece if double => return,
            TargetKind::Piece => self.plugin_piece_clicked(fence, index, cell),
            // A step of the row's drawing with an id: a click with that id.
            TargetKind::Shape => {
                let rows = self.light.running.get(&fence).and_then(|r| r.0.as_ref());
                let step = rows.and_then(|rows| {
                    let row = rows.get(index)?;
                    let at = cell.checked_sub(row.cells.len() + row.spans.len() + 1)?;
                    row.canvas.as_ref()?.draw.get(at)?.id.clone()
                });
                step.map(|id| ("click", id, None))
            }
            TargetKind::Input if !double => {
                // The box as it stands now.
                let now = ScriptTarget {
                    row: index,
                    cell,
                    ..target
                };
                return self.open_plugin_line(fence, now);
            }
            _ => self.plugin_plain_row_clicked(fence, index, double),
        };
        let Some((name, id, value)) = event else {
            return;
        };
        if !dragging {
            let was = (target.row, target.cell);
            tracing::info!(%fence, index, cell, ?was, name, double, "plugin fence: row clicked");
        }
        if name == "change" {
            self.push_tool_view(self.state.host_of(fence));
        }
        match value {
            Some(value) => self.plugin_event(fence, name, json!({ "id": id, "value": value })),
            None => {
                // Where the click fell and the keys held, as its release told them.
                let mut data = json!({ "id": id });
                if let Some((f, t, at)) = self.held.pointer.take()
                    && (f, t) == (fence, target)
                    && let (Some(data), Some(at)) = (data.as_object_mut(), at.as_object())
                {
                    data.extend(at.clone());
                }
                self.plugin_event(fence, name, data.clone());
                // The second click of a double-click on a button: a click, then `dblclick`.
                if double && name == "click" {
                    self.plugin_event(fence, "dblclick", data);
                }
            }
        }
    }

    /// The button went down on `target` of plugin fence `fence`, or came up after a press on
    /// it: a plugin that listens gets the DOM's `pointerdown` or `pointerup` with the id of
    /// the row, cell, piece or drawn shape, where the pointer is from its top left (`offsetX`,
    /// `offsetY`, in DIPs), `button` 0 and the modifier keys. A thing without an id tells
    /// nothing.
    pub(super) fn plugin_pointer(
        &mut self,
        fence: FenceId,
        target: ScriptTarget,
        up: bool,
        at: (f32, f32),
        keys: [bool; 3],
    ) {
        let tenth = |v: f32| f64::from((v * 10.0).round()) / 10.0;
        let mut data = serde_json::json!({ "offsetX": tenth(at.0), "offsetY": tenth(at.1), "button": 0,
            "ctrlKey": keys[0], "shiftKey": keys[1], "altKey": keys[2] });
        self.held.pointer = up.then(|| (fence, target, data.clone()));
        let name = if up { "pointerup" } else { "pointerdown" };
        if !self.light_listens(fence, name) {
            return;
        }
        let rows = self.light.running.get(&fence);
        let id = rows.and_then(|r| {
            let rows = r.0.as_deref()?;
            let (row, cell) = resolve_target(r.3, rows, &target)?;
            let row = rows.get(row)?;
            let after = cell.checked_sub(row.cells.len() + 1);
            match (row.cells.get(cell), after) {
                (Some(c), _) => c.id.clone(),
                (None, None) => row.id.clone(),
                (None, Some(p)) => match row.spans.get(p) {
                    Some(piece) => piece.id.clone(),
                    None => (row.canvas.as_ref()?.draw)
                        .get(p - row.spans.len())?
                        .id
                        .clone(),
                },
            }
        });
        if let Some(id) = id {
            data["id"] = id.into();
            self.plugin_event(fence, name, data);
        }
    }

    /// A click on the cell at `target` (or a move of its slider to `fraction`) when the cell
    /// stands for one of HTML's inputs: its new state shows at once and the plugin gets the
    /// DOM's events. A check box: `change` {id, checked}. A slider: `input` while it moves
    /// (for a plugin that listens) and `change` at the release, {id, value, valueAsNumber}. A
    /// radio button: `change` {name, value, id}, and the others of its name are let go. A
    /// colour: Windows' dialog opens. False: the cell is no such input.
    fn plugin_control_clicked(
        &mut self,
        fence: FenceId,
        target: ScriptTarget,
        fraction: Option<f32>,
        dragging: bool,
    ) -> bool {
        use serde_json::json;
        let at = (target.row, target.cell);
        let Some(rows) = self
            .light
            .running
            .get_mut(&fence)
            .and_then(|r| r.0.as_mut())
        else {
            return false;
        };
        let Some(c) = rows.get_mut(at.0).and_then(|r| r.cells.get_mut(at.1)) else {
            return false;
        };
        let id = c.id.clone();
        let (name, data) = match c.control.clone() {
            None => return false,
            Some(Control::Checkbox | Control::Switch) => {
                if !c.clickable {
                    return true;
                }
                let on = c.checkbox != Some(true);
                c.checkbox = Some(on);
                ("change", json!({ "id": id, "checked": on }))
            }
            Some(Control::Range { min, max, step }) => {
                let Some(to) = fraction else {
                    return true;
                };
                let steps = (f64::from(to) * (max - min) / step).round();
                let value = (min + steps * step).clamp(min, max);
                c.slider = Some(((value - min) / (max - min).max(1e-9)) as f32);
                let text = host::view::number_text(value);
                let data = json!({ "id": id, "value": text, "valueAsNumber": value });
                (if dragging { "input" } else { "change" }, data)
            }
            Some(Control::Radio {
                name,
                value,
                id: own,
            }) => {
                if c.checkbox == Some(true) {
                    return true;
                }
                choose_radio(rows, &name, at);
                ("change", json!({ "name": name, "value": value, "id": own }))
            }
            Some(Control::Color(value)) => {
                // The dialog runs with the App free, as a drop-down's menu.
                let initial = super::fence_options::parse_hex(&value).unwrap_or([0; 3]);
                let accent = (self.accent.as_ref())
                    .map_or_else(|| self.ctx.theme.borrow().accent_rgb8(), |p| p.accent);
                if let Some(w) = self.window_for(fence) {
                    tracing::info!(%fence, ?id, "plugin fence: its colour dialog opens");
                    self.held.popup = Some(PluginPopup {
                        fence,
                        target,
                        owner: w.hwnd(),
                        at: (0, 0),
                        width: 0,
                        text_px: 0,
                        options: Vec::new(),
                        value,
                        color: Some((initial, accent)),
                        list: None,
                        pick: None,
                    });
                }
                return true;
            }
        };
        tracing::info!(%fence, ?id, name, "plugin fence: an input's cell clicked");
        self.push_tool_view(self.state.host_of(fence));
        if name != "input" || self.light_listens(fence, "input") {
            self.plugin_event(fence, name, data);
        }
        true
    }

    /// A click on a piece of row `index`'s text (`cell`: its place after the row's cells and the
    /// row itself). A piece with `href` opens the address in the browser when the plugin's
    /// manifest names its host (`network` or `links`, the gate of `pf.open`); one with an `id`
    /// is a `click` for the plugin.
    fn plugin_piece_clicked(
        &mut self,
        fence: FenceId,
        index: usize,
        cell: usize,
    ) -> Option<Clicked> {
        let rows = self.light.running.get(&fence)?.0.as_ref()?;
        let row = rows.get(index)?;
        let piece = row
            .spans
            .get(cell.checked_sub(row.cells.len() + 1)?)?
            .clone();
        if let Some(href) = &piece.href {
            let permissions = self
                .light_host()
                .manifest(fence)
                .map(|m| m.permissions.clone());
            match permissions.map(|p| host::link_address(&p, href)) {
                Some(Ok(address)) => {
                    let owner = self.window_for(fence).map(|w| w.hwnd());
                    super::items::open_detached(address, owner, "plugin link", move |opened| {
                        tracing::info!(%fence, index, ok = opened.is_ok(), "plugin fence: a piece's address opened in the browser");
                    });
                }
                refused => {
                    tracing::warn!(%fence, index, why = ?refused.and_then(|r| r.err()), "plugin fence: a piece's address is not opened");
                }
            }
        }
        Some(("click", piece.id?, None))
    }

    /// A click on cell `cell` of row `index`: the event, the cell's id and the new value. A slider
    /// goes where it was pressed or dragged to, a check box turns over, a button is clicked.
    fn plugin_cell_clicked(
        &mut self,
        fence: FenceId,
        index: usize,
        cell: usize,
        fraction: Option<f32>,
    ) -> Option<Clicked> {
        use serde_json::json;
        let rows = self.light.running.get_mut(&fence)?.0.as_mut()?;
        let c = rows.get_mut(index)?.cells.get_mut(cell)?;
        let id = c.id.clone()?;
        Some(if let Some(at) = fraction.filter(|_| c.slider.is_some()) {
            c.slider = Some(at);
            ("change", id, Some(json!(at)))
        } else if let Some(on) = c.checkbox {
            c.checkbox = Some(!on);
            ("change", id, Some(json!(!on)))
        } else {
            ("click", id, None)
        })
    }

    /// A click on row `index` itself: the event, the row's id and the new value. A to-do turns
    /// over; any other row is clicked, or double-clicked at the second click of a double-click.
    fn plugin_plain_row_clicked(
        &mut self,
        fence: FenceId,
        index: usize,
        double: bool,
    ) -> Option<Clicked> {
        use serde_json::json;
        let rows = self.light.running.get_mut(&fence)?.0.as_mut()?;
        let row = rows.get_mut(index)?;
        let id = row.id.clone()?;
        Some(match row.todo {
            Some(done) if !double => {
                row.todo = Some(!done);
                ("change", id, Some(json!(!done)))
            }
            _ if double => ("dblclick", id, None),
            _ => ("click", id, None),
        })
    }

    /// The row of `rows`, the new view of `fence`, whose box to type in has `autofocus` and
    /// comes into the view with it: the view shown before has no box of its id with
    /// `autofocus`. None while an input of the fence is open.
    pub(super) fn autofocus_row(&self, fence: FenceId, rows: &[ScriptRowView]) -> Option<usize> {
        let wants = |r: &ScriptRowView| {
            let input = r
                .input
                .as_ref()
                .filter(|i| i.kind == "line" || i.kind == "text");
            input.filter(|i| i.autofocus).map(|i| i.id.clone())
        };
        let shown = self.light.running.get(&fence).and_then(|r| r.0.as_deref());
        let before: Vec<Option<String>> =
            shown.unwrap_or_default().iter().filter_map(wants).collect();
        let row = rows
            .iter()
            .position(|r| wants(r).is_some_and(|id| !before.contains(&id)))?;
        (!self.plugin_input_open(fence)).then_some(row)
    }

    /// Opens the box of row `row` of fence `fence`'s view, which is drawn by now (`autofocus`).
    pub(super) fn open_autofocus(&mut self, fence: FenceId, row: usize) {
        let Some((Some(rows), _, _, run, _)) = self.light.running.get(&fence) else {
            return;
        };
        let cell = rows.get(row).map_or(0, |r| r.cells.len());
        let target = crate::fence_window::script_target(*run, rows, row, cell);
        tracing::info!(%fence, row, "plugin fence: a box with autofocus came into a view the user's action made, it opens");
        self.open_plugin_line(fence, target);
    }

    /// The user dragged the `draggable` row `target` of fence `fence` to stand before row
    /// `before` (None: at the end of its siblings): the plugin gets `reorder` {id, before} with
    /// the two rows' ids and shows the new order itself.
    pub(super) fn plugin_reordered(
        &mut self,
        fence: FenceId,
        target: ScriptTarget,
        before: Option<ScriptTarget>,
    ) {
        let Some((Some(rows), _, _, run, _)) = self.light.running.get(&fence) else {
            return;
        };
        let id_of = |t: &ScriptTarget| {
            let (row, _) = resolve_target(*run, rows, t)?;
            rows.get(row)?.id.clone()
        };
        let (Some(id), before_id) = (id_of(&target), before.as_ref().map(id_of)) else {
            return self.plugin_press_cancelled(fence);
        };
        // The row it was to stand before is gone: nothing is moved.
        let Some(before_id) = before_id.map_or(Some(None), |b| b.map(Some)) else {
            return self.plugin_press_cancelled(fence);
        };
        tracing::info!(%fence, id, before = ?before_id, "plugin fence: a row dragged to another place");
        self.plugin_event(
            fence,
            "reorder",
            serde_json::json!({ "id": id, "before": before_id }),
        );
    }

    /// The popup that a click just asked for, for the control window to run with the App free.
    pub(super) fn take_plugin_popup(&mut self) -> Option<PluginPopup> {
        let job = self.held.popup.take()?;
        // A list or a flyout is the fence's open input while its loop runs (Windows' colour
        // dialog is a window of its own that the App cannot close).
        if job.color.is_none() {
            let (kind, id) = match &job.pick {
                Some((_, id)) => (job.value.clone(), Some(id.clone())),
                None => ("select".into(), None),
            };
            self.held.popup_open = Some((job.fence, job.target, kind, id));
        }
        Some(job)
    }

    /// `rows` is the new view of `fence`: its open list or flyout closes without a value
    /// when the view has no input of its kind (a flyout: and of its id) at its target any
    /// more.
    pub(super) fn plugin_popup_gone(&mut self, fence: FenceId, rows: &[ScriptRowView]) {
        let Some((_, target, kind, id)) = self.held.popup_open.as_ref().filter(|p| p.0 == fence)
        else {
            return;
        };
        let still = resolve_target(target.run, rows, target)
            .and_then(|(row, _)| rows.get(row)?.input.as_ref())
            .is_some_and(|i| i.kind == *kind && (id.is_none() || i.id == *id));
        if !still {
            let closed = pecofence_platform::flyout::close_active();
            tracing::info!(%fence, closed, "plugin fence: the new view has no such input, its open list or flyout closes without a value");
        }
    }

    /// A drop-down closed with `chosen` (None: without a choice). Its input is looked up again
    /// by the plugin's start, its kind and its id in the newest view: the choice shows at once
    /// and goes to the plugin (`change` {id, value}). An input that is gone, or that has no
    /// such choice any more, takes nothing.
    pub(super) fn finish_plugin_popup(&mut self, job: PluginPopup, chosen: Option<String>) {
        let fence = job.fence;
        let open = self.held.popup_open.take().is_some();
        let event = self.apply_plugin_popup(job, chosen);
        // A restart or a stop held while the popup was open runs now: the new run gets the
        // value.
        if open {
            self.release_held(fence);
        }
        if let Some(data) = event {
            self.plugin_event(fence, "change", data);
        }
    }

    /// The value of a closed popup goes into its input as it stands now and shows at once:
    /// what the plugin is told (`change`), None when nothing changed.
    fn apply_plugin_popup(
        &mut self,
        job: PluginPopup,
        chosen: Option<String>,
    ) -> Option<serde_json::Value> {
        let fence = job.fence;
        if let Some((_, id)) = &job.pick {
            return self.apply_picked(fence, job.target, (&job.value, id), chosen?);
        }
        let Some(value) = chosen else {
            match job.color {
                Some(_) => {
                    tracing::info!(%fence, "plugin fence: its colour dialog closed without a colour")
                }
                None => {
                    tracing::info!(%fence, "plugin fence: its drop-down closed without a choice")
                }
            };
            return None;
        };
        if job.color.is_some() {
            // The colour's input as it stands now: its swatch shows the colour at once.
            let cell = self.light.running.get_mut(&fence).and_then(|r| {
                let run = r.3;
                let rows = r.0.as_mut()?;
                let (row, cell) = resolve_target(run, rows, &job.target)?;
                rows.get_mut(row)?.cells.get_mut(cell)
            });
            let Some(cell) = cell.filter(|c| matches!(c.control, Some(Control::Color(_)))) else {
                tracing::info!(%fence, "plugin fence: the colour's input is not in the newest view, nothing is chosen");
                return None;
            };
            let id = cell.id.clone();
            cell.control = Some(Control::Color(value.clone()));
            tracing::info!(%fence, ?id, "plugin fence: a colour chosen in the dialog");
            self.push_tool_view(self.state.host_of(fence));
            return Some(serde_json::json!({ "id": id, "value": value }));
        }
        let input = self.light.running.get_mut(&fence).and_then(|r| {
            let run = r.3;
            let rows = r.0.as_mut()?;
            let (row, _) = resolve_target(run, rows, &job.target)?;
            rows.get_mut(row)?.input.as_mut()
        });
        let can = |i: &host::view::Input| {
            i.kind == "select" && i.options.iter().any(|o| o.value == value && !o.disabled)
        };
        let Some(input) = input.filter(|i| can(i)) else {
            tracing::info!(%fence, value, "plugin fence: the drop-down or its choice is not in the newest view, nothing is chosen");
            return None;
        };
        let id = input.id.clone();
        input.value = value.clone();
        tracing::info!(%fence, ?id, value, "plugin fence: a choice of its drop-down");
        self.push_tool_view(self.state.host_of(fence));
        Some(serde_json::json!({ "id": id, "value": value }))
    }

    /// A date's or a time's flyout closed with `value` (the empty text: no date) for the
    /// input `id` of kind `kind` at `target`. It is taken by the input of this very id and
    /// kind in the view of the same run as it stands now (never by the input at its old
    /// place), when that can still be changed and a day lies inside its `min` and `max` of
    /// now; `change` is told, as HTML's, when the value is another one than it has now.
    fn apply_picked(
        &mut self,
        fence: FenceId,
        target: ScriptTarget,
        (kind, id): (&str, &str),
        value: String,
    ) -> Option<serde_json::Value> {
        let input = self.light.running.get_mut(&fence).and_then(|r| {
            let (row, _) = resolve_target(r.3, r.0.as_ref()?, &target)?;
            r.0.as_mut()?.get_mut(row)?.input.as_mut()
        });
        let found = input.filter(|i| i.kind == kind && i.id.as_deref() == Some(id) && !i.read_only);
        let day = host::view::date_of(&value)
            .map(|[y, m, d]| f64::from(u32::from(y) * 10_000 + u32::from(m) * 100 + u32::from(d)));
        let inside = |i: &host::view::Input| {
            day.is_none_or(|d| {
                i.min.is_none_or(|min| d >= min) && i.greatest.is_none_or(|max| d <= max)
            })
        };
        let (there, legal, same) = (
            found.is_some(),
            found.as_deref().is_some_and(inside),
            found.as_deref().is_some_and(|i| i.value == value),
        );
        tracing::info!(%fence, id, there, legal, same, cleared = value.is_empty(), "plugin fence: a value of its date or time flyout (its input is in the newest view, the value is inside min and max, it is the value the input has)");
        let input = found.filter(|_| legal && !same)?;
        input.value = value.clone();
        set_region(input);
        self.push_tool_view(self.state.host_of(fence));
        Some(serde_json::json!({ "id": id, "text": value, "value": value }))
    }

    /// A press on a row or cell of plugin fence `fence` ended on nothing: the view that came
    /// meanwhile has no such row or cell. The plugin hears `pointercancel` with the id the
    /// pressed thing had (the DOM's event names its target too); a thing without one: `{}`.
    pub(super) fn plugin_press_cancelled(&mut self, fence: FenceId) {
        let id = (self.window_for(fence)).and_then(FenceWindow::pressed_script_id);
        tracing::info!(%fence, ?id, "plugin fence: the pressed row or cell is not in the newest view, the press is cancelled");
        let data = match id {
            Some(id) => serde_json::json!({ "id": id }),
            None => serde_json::json!({}),
        };
        self.plugin_event(fence, "pointercancel", data);
    }

    /// The pointer went onto row `row` of plugin fence `fence`, which tells the plugin (None:
    /// off such a row): `enter` {row: its id} or `leave`, which the plugin host paces.
    pub(super) fn plugin_hover(&mut self, fence: FenceId, row: Option<ScriptTarget>) {
        let running = self.light.running.get(&fence);
        let rows = running.and_then(|r| Some((r.3, r.0.as_deref()?)));
        let on = row.and_then(|t| hover_id(rows?.0, rows?.1, &t));
        tracing::debug!(%fence, was = ?row.map(|t| t.row), on = on.is_some(), "plugin fence: the pointer onto or off a row that tells");
        match on {
            Some(id) => self.plugin_event(fence, "enter", serde_json::json!({ "row": id })),
            None => self.plugin_event(fence, "leave", serde_json::Value::Null),
        }
    }

    /// Whole notches of the wheel over the row or cell `target` of plugin fence `fence`:
    /// `wheel` {id, steps} when it is in the newest view and takes the wheel there.
    pub(super) fn plugin_wheel(&mut self, fence: FenceId, target: ScriptTarget, steps: i32) {
        let running = self.light.running.get(&fence);
        let rows = running.and_then(|r| Some((r.3, r.0.as_deref()?)));
        let (row, cell) = (target.row, target.cell);
        let Some(id) = rows.and_then(|(run, rows)| wheel_id(run, rows, &target)) else {
            return tracing::debug!(%fence, row, cell, "plugin fence: wheel over a part that is gone or does not take it");
        };
        tracing::debug!(%fence, row, cell, steps, "plugin fence: wheel");
        self.plugin_event(
            fence,
            "wheel",
            serde_json::json!({ "id": id, "steps": steps }),
        );
    }

    /// Opens the text box `target` of plugin or script fence `fence` over its row (the name box,
    /// which takes the input method as a title's does).
    pub(super) fn open_plugin_line(&mut self, fence: FenceId, target: ScriptTarget) {
        let index = target.row;
        let rows = self.shown_rows(fence);
        let Some(line) = rows.and_then(|rows| rows.get(index)?.input.clone()) else {
            return;
        };
        // Only over the fence's own rows: while the fence is a hidden tab, row `index` on
        // screen is a row of the tab shown (an `autofocus` box of a view that came after the
        // tab was switched away).
        let Some(w) = self.window_for(fence).filter(|w| w.active_fence() == fence) else {
            tracing::debug!(%fence, row = index, "plugin fence: its text box is not opened, the fence has no window or is a hidden tab");
            return;
        };
        if line.kind == "select" {
            // A drop-down: its choices as a menu under the field.
            let Some(rect) = w.script_row_screen_rect(index, target.cell) else {
                return;
            };
            let option = |o: &host::view::SelectOption| {
                (o.value.clone(), o.label().to_string(), !o.disabled)
            };
            tracing::info!(%fence, index, id = ?line.id, options = line.options.len(), "plugin fence: its drop-down opens");
            // The list's text is the field's: the fence's 文字大小 at the window's scale.
            let size = self.state.fence(fence).map_or(1, super::text_size_index);
            let font_dip = pecofence_render::fence_chrome::TOOL_TEXT_SIZES[usize::from(size)];
            let dpi = pecofence_platform::monitors::dpi_for_window(w.hwnd()).max(96);
            // The list is a window of PecoFence's own, drawn as the fence draws; under a
            // high-contrast theme the colours are Windows' to choose: its menu.
            let rows: Vec<(String, bool)> = (line.options.iter())
                .map(|o| (o.label().to_string(), !o.disabled))
                .collect();
            let now = line.options.iter().position(|o| o.value == line.value);
            let contrast = pecofence_platform::menu_w11::forced_classic() == Some("highContrast");
            let list = match contrast {
                true => None,
                false => w.list_pictures(size, &rows, now, rect),
            };
            tracing::info!(%fence, index, own_window = list.is_some(), high_contrast = contrast, "plugin fence: its drop-down's list is PecoFence's own window, or Windows' menu");
            self.held.popup = Some(PluginPopup {
                fence,
                target,
                owner: w.hwnd(),
                at: (rect.left, rect.bottom),
                width: rect.right - rect.left,
                text_px: (font_dip * dpi as f32 / 96.0).round() as i32,
                options: line.options.iter().map(option).collect(),
                value: line.value,
                color: None,
                list,
                pick: None,
            });
            return;
        }
        // A date or a time: PecoFence's flyout. With a screen reader or a high-contrast
        // theme, and for an input without an id (its value could not be given back to it for
        // sure), Windows' own picker opens over the field, as below.
        let flyout = !pecofence_platform::datepick::windows_picker_wanted();
        if let (true, true, Some(id)) = (line.picked(), flyout, line.id.clone()) {
            let Some(rect) = w.script_row_screen_rect(index, target.cell) else {
                return;
            };
            let size = self.state.fence(fence).map_or(1, super::text_size_index);
            let pick = (w.flyout_look())
                .and_then(|look| super::pick::PickFlyout::open(look, size, rect, &line));
            tracing::info!(%fence, index, id, made = pick.is_some(), "plugin fence: its date or time field opens PecoFence's flyout");
            if let Some(pick) = pick {
                self.held.popup = Some(PluginPopup {
                    fence,
                    target,
                    owner: w.hwnd(),
                    at: (rect.left, rect.bottom),
                    width: rect.right - rect.left,
                    text_px: 0,
                    options: Vec::new(),
                    value: line.kind,
                    color: None,
                    list: None,
                    pick: Some((pick, id)),
                });
            }
            return;
        }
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
        // The box is typed in on the fence itself (the setting tools.ownEditor, on by
        // default). The popup opens where its edit control is what a tool of Windows
        // reads or marks: in a Peek (a fence has no keyboard of its own there), while a screen
        // reader runs, and while Windows' text cursor indicator is on; and for a date or a
        // time that did not get PecoFence's flyout above (Windows' picker is a control).
        if self.state.config.settings.tools.own_editor {
            let why = [
                (w.in_peek(), "a Peek"),
                (
                    pecofence_platform::sysparams::screen_reader(),
                    "a screen reader runs",
                ),
                (
                    pecofence_platform::sysparams::text_cursor_indicator(),
                    "the text cursor indicator is on",
                ),
                (line.picked(), "a date or a time"),
            ];
            let popup = why.iter().find(|(is, _)| *is).map(|(_, why)| *why);
            tracing::info!(%fence, index, popup = ?popup, "plugin fence: its text box is typed in on the fence itself, or the popup opens for the reason named");
            if popup.is_none() {
                let kind = match line.kind.as_str() {
                    "text" => pecofence_core::text_edit::Kind::Lines,
                    "number" => pecofence_core::text_edit::Kind::Number,
                    _ => pecofence_core::text_edit::Kind::Line,
                };
                let live = self.light_listens(fence, "input");
                let number = (line.kind == "number").then(|| line.span());
                if w.box_open(fence, target, (&line.value, kind, max), live, number) {
                    self.box_opened(fence, target, (line.id, line.value), many, max);
                } else {
                    tracing::info!(%fence, index, "plugin fence: the fence did not get the keyboard: no box opens, the row stays as it is, the next press tries again");
                }
                return;
            }
        }
        let opened = (line.id.clone(), line.value.clone());
        let number = (line.kind == "number").then(|| line.span());
        // A date or a time: Windows' picker over the field, with the value and, for a date,
        // the days `min` and `max` allow (the last one to its end).
        let day = |n: Option<f64>, (h, m): (u16, u16)| {
            let [y, mo, d] = host::view::day_of(n?)?;
            Some([y, mo, d, h, m])
        };
        let pick = line.picked().then(|| match line.kind.as_str() {
            "time" => crate::rename::Pick {
                time: true,
                at: host::view::time_of(&line.value).map(|[h, m]| [2000, 1, 1, h, m]),
                min: None,
                max: None,
            },
            _ => crate::rename::Pick {
                time: false,
                at: host::view::date_of(&line.value).map(|[y, m, d]| [y, m, d, 0, 0]),
                min: day(line.min, (0, 0)),
                max: day(line.greatest, (23, 59)),
            },
        });
        crate::rename::begin_line_input(
            w.hwnd(),
            rect,
            (fence, target),
            (line.value, line.placeholder),
            (lines, max, self.light_old_sizes(fence)),
            self.queue.clone(),
            w.label_ink(self.theme_mode),
            font_dip,
            (self.light_listens(fence, "input"), number, pick),
            w.script_box_extras(index),
        );
        // A box inside a container: its editor closes when the box may stand elsewhere.
        let rows = self.shown_rows(fence);
        let inside = |r: &[ScriptRowView]| r.get(index).is_some_and(|r| r.parent.is_some());
        if rows.is_some_and(|r| inside(&r)) {
            w.note_line_opened(index);
        }
        self.box_opened(fence, target, opened, many, max);
    }

    /// The text box `target` of fence `fence` is typed in from now, with its id and the text it
    /// opened with: what its closing needs.
    fn box_opened(
        &mut self,
        fence: FenceId,
        target: ScriptTarget,
        (id, was): (Option<String>, String),
        many: bool,
        max: usize,
    ) {
        if self.light_runs(fence) {
            self.held.lines.insert((fence, target), (id, many, max));
            return;
        }
        let script = self
            .state
            .config
            .scripts
            .get(&fence)
            .map(|s| s.path.clone());
        if let (Some(action), Some(script)) = (id, script) {
            tracing::info!(%fence, row = target.row, chars = was.chars().count(), "script fence: its text box opens");
            let open = ScriptBox {
                action,
                was,
                script,
            };
            self.held.script_lines.insert((fence, target), open);
        }
    }

    /// The rows fence `fence` shows: its light plugin's view, or what its script printed.
    fn shown_rows(&self, fence: FenceId) -> Option<std::borrow::Cow<'_, [ScriptRowView]>> {
        match self.light.running.get(&fence) {
            Some((rows, ..)) => rows.as_deref().map(std::borrow::Cow::Borrowed),
            None => self.script_rows(fence).map(std::borrow::Cow::Owned),
        }
    }

    /// The menu of the box of `fence` that is typed in on the fence, at screen point `at`:
    /// 撤销, 剪切, 复制, 粘贴 and 全选, grey where they cannot act. The box keeps the keyboard.
    pub(super) fn plugin_box_menu(&mut self, fence: FenceId, at: (i32, i32)) {
        use crate::fence_window::BoxDo;
        use pecofence_core::i18n::text;
        let Some(w) = self.window_for(fence) else {
            return;
        };
        let Some((undo, selected)) = w.box_can() else {
            return;
        };
        let paste = pecofence_platform::clipboard::text_units().is_some_and(|t| !t.is_empty());
        let rows = [
            (BoxDo::Undo, text("撤销"), undo),
            (BoxDo::Cut, text("剪切"), selected),
            (BoxDo::Copy, text("复制"), selected),
            (BoxDo::Paste, text("粘贴"), paste),
            (BoxDo::All, text("全选"), true),
        ];
        let menu = pecofence_platform::tray::PopupMenu::new();
        for (i, (what, label, can)) in rows.iter().enumerate() {
            if matches!(what, BoxDo::Cut | BoxDo::All) {
                menu.separator();
            }
            menu.item(i as u32 + 1, label, false, !can);
        }
        let chosen = menu.show_context(w.hwnd(), at.0, at.1);
        tracing::info!(%fence, undo, selected, paste, chosen, "plugin fence: the menu of its text box");
        if let Some((what, ..)) = rows.get((chosen as usize).wrapping_sub(1)) {
            w.box_do(*what);
        }
    }

    /// The open editor of the text box of row `row` of `fence`, a box inside a container,
    /// closes with its text: the content's width, the scale or the place of its region changed.
    pub(super) fn plugin_line_moved(&mut self, fence: FenceId, row: usize) {
        use crate::rename::RenameTarget;
        if matches!(crate::rename::active_target(), Some(RenameTarget::PluginLine(f, t)) if f == fence && t.row == row)
        {
            tracing::info!(%fence, row, "plugin fence: the text box in a container moved and closes with its text (the fence's width, the scale or the place of its region changed)");
            crate::rename::end_active(true);
        }
    }

    /// `rows` is the new view of `fence`: the open editor of a text box inside a container
    /// closes with its text when the view has no text box with its id at its place any more.
    pub(super) fn plugin_line_gone(&mut self, fence: FenceId, rows: &[ScriptRowView]) {
        use crate::rename::RenameTarget;
        let Some(RenameTarget::PluginLine(f, target)) = crate::rename::active_target() else {
            return;
        };
        if f != fence {
            return;
        }
        let index = target.row;
        let inside = (self.shown_rows(fence))
            .is_some_and(|shown| (shown.get(index)).is_some_and(|r| r.parent.is_some()));
        let still = resolve_target(target.run, rows, &target) == Some((index, target.cell))
            && rows.get(index).is_some_and(|r| r.parent.is_some());
        if inside && !still {
            tracing::info!(%fence, index, "plugin fence: the new view has no such text box in its container, its editor closes with its text");
            crate::rename::end_active(true);
        }
    }

    /// The text box `target` closed: with Enter or a click elsewhere its text goes to
    /// the plugin (`text`; a box of several lines `change`, and `submit` after Ctrl+Enter) and
    /// shows in the row; Esc keeps the old one in a one-line box.
    pub(super) fn plugin_line_closed(
        &mut self,
        fence: FenceId,
        target: ScriptTarget,
        text: Option<String>,
        submit: bool,
    ) {
        if let Some(open) = self.held.script_lines.remove(&(fence, target)) {
            return self.script_line_closed(fence, open, text);
        }
        // The input the box opened for, by its id (the row at its place may be another by now).
        let open = self.held.lines.remove(&(fence, target));
        let index = target.row;
        if let (Some(mut text), Some((id, many, max))) = (text, open) {
            // As the edit control counted: nothing the user typed goes.
            host::view::cut_input(&mut text, max);
            let rows = self
                .light
                .running
                .get_mut(&fence)
                .and_then(|r| r.0.as_mut());
            let line = rows.and_then(|rows| {
                let (row, _) = resolve_target(target.run, rows, &target)?;
                rows.get_mut(row)?.input.as_mut()
            });
            // A number box says what its text is as a number, and whether that is one its
            // `min`, `max` and `step` allow, as HTML reports validity.
            // A date or a time tells `change`, as HTML does, when the picker changed it.
            let (mut number, mut picked, mut same) = (None, false, false);
            if let Some(line) = line {
                number = (line.kind == "number").then(|| line.number_of(&text));
                (picked, same) = (line.picked(), line.picked() && line.value == text);
                line.value = text.clone();
                set_region(line);
            }
            tracing::info!(%fence, index, ?id, many, submit, chars = text.chars().count(), "plugin fence: text box sends its text");
            self.push_tool_view(self.state.host_of(fence));
            // A restart held while the box was open first: the new runtime gets the text.
            self.release_held(fence);
            // `value` as the DOM names it, beside `text`.
            let mut data = serde_json::json!({ "id": id, "text": text, "value": text });
            if let Some((n, valid)) = number {
                (data["valueAsNumber"], data["valid"]) = (n.into(), valid.into());
            }
            let name = if many || picked { "change" } else { "text" };
            if !same {
                self.plugin_event(fence, name, data);
            }
            if many && submit {
                self.plugin_event(fence, "submit", serde_json::json!({ "id": id }));
            }
            return;
        }
        self.release_held(fence);
    }

    /// The open text box `target` of plugin fence `fence` holds `text` now: a plugin that
    /// listens gets `input` {id, value, text}, as its `text` or `change` gets the text when
    /// the box closes. The plugin host lets the last text through when they come faster than
    /// the plugin runs.
    pub(super) fn plugin_line_typed(
        &mut self,
        fence: FenceId,
        target: ScriptTarget,
        mut text: String,
    ) {
        let Some((id, many, max)) = self.held.lines.get(&(fence, target)).cloned() else {
            return;
        };
        text = match many {
            true => text.replace("\r\n", "\n"),
            false => text.replace(['\r', '\n'], " "),
        };
        host::view::cut_input(&mut text, max);
        tracing::debug!(%fence, ?id, chars = text.chars().count(), "plugin fence: typed in its text box");
        let mut data = serde_json::json!({ "id": id, "value": text, "text": text });
        let rows = self.light.running.get(&fence).and_then(|r| r.0.as_ref());
        let line = rows.and_then(|rows| {
            let (row, _) = resolve_target(target.run, rows, &target)?;
            rows.get(row)?.input.as_ref()
        });
        if let Some((n, valid)) = line
            .filter(|l| l.kind == "number")
            .map(|l| l.number_of(&text))
        {
            (data["valueAsNumber"], data["valid"]) = (n.into(), valid.into());
        }
        self.plugin_event(fence, "input", data);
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
    /// box. The box the window is typed in counts only when it is this fence's: the box of
    /// another plugin tab of the same window held this one's update for good.
    fn plugin_input_open(&self, fence: FenceId) -> bool {
        self.held.popup_open.as_ref().is_some_and(|p| p.0 == fence)
            || self
                .window_for(fence)
                .is_some_and(|w| w.box_fence() == Some(fence))
            || crate::note_edit::open_for() == Some(fence)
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
        let popup = self.held.popup_open.as_ref().is_some_and(|p| p.0 == fence);
        let line = self.plugin_input_open(fence) && !note && !popup;
        if note {
            crate::note_edit::end_active(true);
        } else if popup {
            // Its loop ends and its value, if any, finds no input of this run any more.
            pecofence_platform::flyout::close_active();
        } else if line {
            crate::rename::end_active(true);
            let boxed = self.window_for(fence);
            if let Some(w) = boxed.filter(|w| w.box_fence() == Some(fence)) {
                w.box_close("the plugin stops");
            }
        }
        let held = self.held.starts.remove(&fence).is_some();
        if note || line || popup || held {
            tracing::info!(%fence, note, line, popup, held, "plugin fence: its input closes, the plugin stops now");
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
    use super::{RowDrag, host, hover_id, row_drag, wheel_id};
    use crate::fence_window::{
        ScriptCellView, ScriptRowView, TargetKind, resolve_target, row_file, script_target,
    };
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

    /// The rows of a view as far as a target reads them: the ids of rows and cells, the text
    /// boxes.
    fn rows_of(json: &str) -> Vec<ScriptRowView> {
        let view = host::view::parse(json).unwrap();
        let row = |r: host::view::Row| ScriptRowView {
            clickable: r.id.is_some(),
            id: r.id,
            input: r.input,
            cells: (r.cells.into_iter())
                .map(|c| ScriptCellView {
                    clickable: c.id.is_some(),
                    id: c.id,
                    ..ScriptCellView::default()
                })
                .collect(),
            plugin: true,
            ..ScriptRowView::default()
        };
        view.rows.into_iter().map(row).collect()
    }

    /// The rule of the quiet shape over rows as the store's plugins show them: the commands
    /// that stand for themselves get the plate, a glyph its square, and a list's entry, a
    /// cell of a clickable row, a coloured word, a cell that fills its row and a row's only
    /// cell stay as they were.
    #[test]
    fn a_plugins_commands_get_the_quiet_shape_and_entries_and_styled_cells_stay() {
        use super::{CellShape, cell_shape};
        use CellShape::{Command, Glyph, Plain};
        let shapes = |row: &str| -> Vec<CellShape> {
            let view = host::view::parse(&format!(r#"{{"rows":[{row}]}}"#)).unwrap();
            let (clicks, n) = (view.rows[0].id.is_some(), view.rows[0].cells.len());
            (view.rows[0].cells.iter())
                .map(|c| cell_shape(c, clicks, n))
                .collect()
        };
        // The pomodoro's three commands (the first one is on: its plate stays the accent's).
        let row = r#"{"cells":[{"id":"toggle","text":"暂停","checked":true},{"id":"skip","text":"跳过"},{"id":"reset","text":"重置"}]}"#;
        assert_eq!(shapes(row), [Command, Command, Command]);
        // Clipboard history: a check box and a command; an entry beside its two glyphs.
        let row = r#"{"cells":[{"id":"show","check":true,"text":"显示条目"},{"id":"clear","text":"全部删除"}]}"#;
        assert_eq!(shapes(row), [Plain, Command]);
        let row = r#"{"cells":[{"id":"e1","text":"hello","fill":true},{"id":"pin","icon":"▲"},{"id":"del","icon":"✕","under":true}]}"#;
        assert_eq!(shapes(row), [Plain, Glyph, Glyph]);
        // The tally's signs and the launcher's name stand in a row that is clickable itself.
        let row = r#"{"id":"c1","cells":[{"text":"喝水","fill":true},{"id":"m","text":"−","width":28},{"text":"0","width":64},{"id":"p","text":"+","width":28}]}"#;
        assert_eq!(shapes(row), [Plain, Glyph, Plain, Glyph]);
        let row = r#"{"id":"1","cells":[{"id":"1","icon":"▣"},{"id":"1","text":"notes.txt","fill":true}]}"#;
        assert_eq!(shapes(row), [Glyph, Plain]);
        // The translator: the command that fills its row stays, Copy and Clear get the plate.
        let row = r#"{"cells":[{"id":"go","text":"Translate","bold":true,"fill":true},{"id":"copy","text":"Copy"},{"id":"clear","text":"Clear"}]}"#;
        assert_eq!(shapes(row), [Plain, Command, Command]);
        let row = r#"{"cells":[{"text":"Engine: MyMemory","fill":true},{"text":"|","width":12,"color":"gray"},{"id":"switch","text":"Switch engine"}]}"#;
        assert_eq!(shapes(row), [Plain, Plain, Command]);
        // The recipes' two blue words in a sentence; a long text; the author's switch; a
        // text without an id; a row's only cell.
        let row = r#"{"cells":[{"text":"来自","color":"gray"},{"id":"source","text":"TheMealDB，","color":"blue"},{"id":"other","text":"换一个来源","color":"blue"}]}"#;
        assert_eq!(shapes(row), [Plain, Plain, Plain]);
        let row = r#"{"cells":[{"id":"a","text":"a text of more than sixteen letters"},{"id":"b","text":"这是一句超过八个汉字的话"},{"id":"c","text":"Go","appearance":"none"},{"text":"x"}]}"#;
        assert_eq!(shapes(row), [Plain, Plain, Plain, Plain]);
        assert_eq!(
            shapes(r#"{"cells":[{"id":"only","text":"Reload"}]}"#),
            [Plain]
        );
    }

    /// The Launcher's recorded view: one row with the id "1" whose two cells have the id "1" too.
    const LAUNCHER: &str =
        include_str!("../../../../scripts/wintest/assets/legacy-views/views/launcher-en-1.json");

    #[test]
    fn a_press_finds_its_row_or_cell_by_kind_and_id_in_a_new_view() {
        let rows = rows_of(LAUNCHER);
        assert_eq!((rows.len(), rows[0].cells.len()), (1, 2));
        let (icon, name, row) = (
            script_target(7, &rows, 0, 0),
            script_target(7, &rows, 0, 1),
            script_target(7, &rows, 0, 2),
        );
        assert_eq!(
            (icon.kind, name.kind, row.kind),
            (TargetKind::Cell, TargetKind::Cell, TargetKind::Row)
        );
        assert!(icon.id.is_some() && icon.id == name.id && name.id == row.id);
        // The same view: each of the two cells with one id is the one at its place, and the row
        // is the row, not a cell.
        assert_eq!(resolve_target(7, &rows, &icon), Some((0, 0)));
        assert_eq!(resolve_target(7, &rows, &name), Some((0, 1)));
        assert_eq!(resolve_target(7, &rows, &row), Some((0, 2)));
        // Another entry came in above it: no cell with its id at its place, so the first one
        // with its id; the row is found one further down.
        let mut view: serde_json::Value = serde_json::from_str(LAUNCHER).unwrap();
        let entry = |id: &str| json!({ "id": id, "cells": [{ "icon": "x", "id": id }, { "id": id, "text": id }] });
        view["rows"] = json!([entry("2"), entry("1")]);
        let moved = rows_of(&view.to_string());
        assert_eq!(resolve_target(7, &moved, &name), Some((1, 0)));
        assert_eq!(resolve_target(7, &moved, &row), Some((1, 2)));
        // Its entry is gone: the press is cancelled, it does not go to the entry at its place.
        view["rows"] = json!([entry("2")]);
        let gone = rows_of(&view.to_string());
        assert_eq!(resolve_target(7, &gone, &name), None);
        assert_eq!(resolve_target(7, &gone, &row), None);
        // The plugin was started again: nothing of the earlier start's view is found.
        assert_eq!(resolve_target(8, &rows, &name), None);
    }

    /// What a cancelled press is told with: the id the pressed thing had in the view that
    /// was pressed (the newer view no longer has the thing).
    #[test]
    fn a_pressed_thing_is_named_by_its_cells_or_its_rows_id() {
        use crate::fence_window::target_id;
        let view = json!({ "rows": [
            { "text": "plain" },
            { "id": "row", "cells": [{ "id": "a", "text": "a" }, { "text": "no id" }] },
            { "id": "qrow", "input": { "type": "line", "id": "q", "value": "" } },
        ] });
        let rows = rows_of(&view.to_string());
        assert_eq!(target_id(&rows, 0, 0), None);
        assert_eq!(target_id(&rows, 1, 0), Some("a".to_string()));
        assert_eq!(target_id(&rows, 1, 1), None);
        // The row itself stands after its last cell; a row with a box is named by the row's id,
        // as `pointerdown` names it.
        assert_eq!(target_id(&rows, 1, 2), Some("row".to_string()));
        assert_eq!(target_id(&rows, 2, 0), Some("qrow".to_string()));
        assert_eq!(target_id(&rows, 9, 0), None);
    }

    /// The wheel and the pointer's coming onto a row name their row as the window had it: a
    /// view that moved the rows before the app's turn gives the same row's id, where the place
    /// alone gave the id of the row that stands there now.
    #[test]
    fn the_wheel_and_the_hover_find_their_row_in_a_view_that_moved_it() {
        let view = |extra: bool| {
            let mut rows = vec![json!({ "text": "head" })];
            if extra {
                rows.push(json!({ "text": "new", "id": "new" }));
            }
            rows.push(json!({ "text": "list", "id": "list" }));
            rows.push(json!({ "id": "knobs", "cells": [{ "id": "vol", "text": "vol" }, { "id": "mute", "text": "mute" }] }));
            let mut rows = rows_of(&json!({ "rows": rows }).to_string());
            for r in &mut rows {
                // Every row with an id takes the wheel and tells of the pointer; "vol" takes
                // the wheel as a cell.
                r.wheel = r.id.is_some() && r.cells.is_empty();
                r.hover = r.id.as_ref().map(|_| host::view::Hover {
                    event: true,
                    ..Default::default()
                });
                if let Some(c) = r.cells.first_mut() {
                    c.wheel = true;
                }
            }
            rows
        };
        let (before, after) = (view(false), view(true));
        // As the window had them: "list" is row 1, the cell "vol" is row 2, cell 0.
        let list = script_target(5, &before, 1, before[1].cells.len());
        let vol = script_target(5, &before, 2, 0);
        let mute = script_target(5, &before, 2, 1);
        let id = |s: &str| Some(Some(s.to_string()));
        assert_eq!(wheel_id(5, &before, &list), id("list"));
        assert_eq!(hover_id(5, &before, &list), id("list"));
        // The view that came before the app's turn has "new" at row 1.
        assert_eq!(after[1].id.as_deref(), Some("new"));
        assert_eq!(wheel_id(5, &after, &list), id("list"));
        assert_eq!(hover_id(5, &after, &list), id("list"));
        assert_eq!(wheel_id(5, &after, &vol), id("vol"));
        // A cell that takes no wheel, a row that is gone, a plugin started again: nothing.
        assert_eq!(wheel_id(5, &after, &mute), None);
        let gone = rows_of(&json!({ "rows": [{ "text": "head" }] }).to_string());
        assert_eq!(wheel_id(5, &gone, &list), None);
        assert_eq!(hover_id(5, &gone, &list), None);
        assert_eq!(wheel_id(6, &after, &list), None);
    }

    #[test]
    fn a_thing_without_an_id_is_the_one_at_its_place_when_that_is_of_its_kind() {
        let view = |rows: serde_json::Value| rows_of(&json!({ "rows": rows }).to_string());
        let line = json!({ "input": { "type": "line", "value": "a" } });
        let rows = view(json!([{ "text": "t" }, line]));
        let t = script_target(1, &rows, 1, 0);
        assert_eq!((t.kind, t.id), (TargetKind::Input, None));
        // A new view of the same shape: the box at its place.
        assert_eq!(
            resolve_target(1, &view(json!([{ "text": "u" }, line])), &t),
            Some((1, 0))
        );
        // Another kind at its place, or a box that has an id: not it.
        let button = json!({ "text": "go", "id": "go" });
        assert_eq!(
            resolve_target(1, &view(json!([{ "text": "u" }, button])), &t),
            None
        );
        let named = json!({ "input": { "type": "line", "id": "q", "value": "a" } });
        assert_eq!(
            resolve_target(1, &view(json!([{ "text": "u" }, named])), &t),
            None
        );
        assert_eq!(resolve_target(1, &view(json!([{ "text": "u" }])), &t), None);
        // A box with an id whose view lost the id: the box at its place, as before ids.
        let q = script_target(1, &view(json!([{ "text": "t" }, named])), 1, 0);
        assert_eq!(resolve_target(1, &rows, &q), Some((1, 0)));
    }

    #[test]
    fn a_click_reaches_its_button_while_the_view_changes_under_it() {
        // A plugin that shows a new view ten times a second: a count that changes, and a
        // button that stands under one row or under two by turns.
        let view = |n: usize| {
            let mut rows = vec![json!({ "text": format!("count {n}") })];
            if n % 2 == 1 {
                rows.push(json!({ "text": "odd" }));
            }
            rows.push(json!({ "text": "go", "id": "go" }));
            rows.push(json!({ "text": "stop", "id": "stop" }));
            rows_of(&json!({ "rows": rows }).to_string())
        };
        for n in 0..10 {
            // Pressed in view n; let go and looked up when view n + 1, then n + 2, is there (a
            // new view between the release and the click's turn in the app).
            let pressed = view(n);
            let at = pressed
                .iter()
                .position(|r| r.id.as_deref() == Some("go"))
                .unwrap();
            let t = script_target(3, &pressed, at, 0);
            for later in [n + 1, n + 2] {
                let rows = view(later);
                let found = resolve_target(3, &rows, &t).map(|(row, _)| rows[row].id.clone());
                assert_eq!(found, Some(Some("go".to_string())), "view {n} then {later}");
            }
        }
    }

    #[test]
    fn a_dragged_row_goes_to_the_gap_nearest_the_pointer_among_its_siblings() {
        use crate::fence_window::{ReorderGap, reorder_gap};
        // A header without an id, four rows of 20 DIPs from 20 down, and a card with two rows.
        let view = json!({ "rows": [
            { "text": "header" },
            { "text": "a", "id": "a" }, { "text": "b", "id": "b" }, { "text": "c", "id": "c" }, { "text": "d", "id": "d" },
            { "id": "card", "children": [{ "text": "x", "id": "x" }, { "text": "y", "id": "y" }] },
        ] });
        // The rows a container holds follow it: the card is row 5, x and y are rows 6 and 7.
        let mut rows = rows_of(&view.to_string());
        rows.push(ScriptRowView {
            id: Some("x".into()),
            parent: Some(5),
            ..ScriptRowView::default()
        });
        rows.push(ScriptRowView {
            id: Some("y".into()),
            parent: Some(5),
            ..ScriptRowView::default()
        });
        let area = |i: usize| match i {
            1..=5 => Some((i as f32 * 20.0, i as f32 * 20.0 + 20.0)),
            6 | 7 => Some((104.0 + (i - 6) as f32 * 8.0, 112.0 + (i - 6) as f32 * 8.0)),
            _ => None,
        };
        let gap = |dragged: usize, y: f32| reorder_gap(&rows, area, dragged, y);
        let above = |row: usize| {
            Some(ReorderGap {
                row,
                below: false,
                before: Some(row),
            })
        };
        // b (row 2, from 40 to 60): above a; where it stands (above itself, above c) nothing;
        // above d; under the card, the last of its siblings.
        assert_eq!(gap(2, 25.0), above(1));
        assert_eq!(
            (gap(2, 35.0), gap(2, 45.0), gap(2, 65.0)),
            (None, None, None)
        );
        assert_eq!(gap(2, 75.0), above(4));
        assert_eq!(gap(2, 95.0), above(5));
        assert_eq!(
            gap(2, 500.0),
            Some(ReorderGap {
                row: 5,
                below: true,
                before: None
            })
        );
        // The first and the last where they stand; the header has no place among them.
        assert_eq!(
            (gap(1, 0.0), gap(5, 500.0), gap(0, 50.0)),
            (None, None, None)
        );
        // Inside the card only its own two rows count.
        assert_eq!(
            gap(6, 300.0),
            Some(ReorderGap {
                row: 7,
                below: true,
                before: None
            })
        );
        assert_eq!((gap(7, 0.0), gap(7, 115.0)), (above(6), None));
    }

    #[test]
    fn a_plugins_row_and_cell_take_a_colour_with_alpha_and_a_scripts_do_not() {
        use crate::fence_window::script_color;
        let color = |plugin: bool, c: &str| script_color(plugin, &Some(c.to_string()), true);
        let half = color(true, "#ff000080").expect("a plugin's colour with alpha");
        assert!(
            (half.a - 128.0 / 255.0).abs() < 0.001 && half.r == 1.0,
            "{half:?}"
        );
        assert_eq!(color(true, "#ff0000").map(|c| c.a), Some(1.0));
        assert_eq!(color(true, "red"), color(false, "red"));
        assert_eq!(color(true, "#fff"), None);
        // A script's output: as before.
        assert_eq!(color(false, "#ff0000").map(|c| c.a), Some(1.0));
        assert_eq!(color(false, "#ff000080"), None);
        assert_eq!(script_color(true, &None, true), None);
    }
}
