//! A light plugin's text box that the fence itself types in (the setting tools.ownEditor):
//! the fence has the keyboard, the text and its selection live in `TextEdit`, the row goes on
//! being drawn by the fence with a caret, and the input method composes in the row's text.
//! A one-line box, a box of several lines and a number box: characters, the keys, the
//! clipboard, undo, the pointer, the input method, and the one way a box closes with its text.
//!
//! After Microsoft's samples in microsoft/Windows-classic-samples (MIT): PadWrite
//! (Samples/Win7Samples/multimedia/DirectWrite/PadWrite/TextEditor.cpp: WindowProc,
//! OnKeyPress, OnKeyCharacter, SetSelectionFromPoint, UpdateSystemCaret) and ImmPad level 3
//! (Samples/Win7Samples/winui/input/tsf/tsfapps/immpad-level3-step3/TextInputCtrl.cpp:
//! s_WndProc; TextEditor.cpp: SetCompositionForm, SetCandidateForm, QueryCharPosition,
//! OnDocumentFeed).

use super::handler::HandlerCtx;
use super::*;
use pecofence_core::text_edit::{Kind, TextEdit, combining};
use pecofence_platform::{clipboard, ime};
use pecofence_render::Vector2;
use pecofence_render::fence_chrome::{EditDraw, EditPlaced, caret_rect};
use std::sync::atomic::{AtomicBool, Ordering};

const WM_SETFOCUS: u32 = 0x0007;
const WM_INPUTLANGCHANGE: u32 = 0x0051;
const WM_SYSKEYUP: u32 = 0x0105;
const WM_SYSCHAR: u32 = 0x0106;
const WM_IME_STARTCOMPOSITION: u32 = 0x010D;
const WM_IME_ENDCOMPOSITION: u32 = 0x010E;
const WM_IME_COMPOSITION: u32 = 0x010F;
const WM_IME_SETCONTEXT: u32 = 0x0281;
const WM_IME_NOTIFY: u32 = 0x0282;
const WM_IME_CHAR: u32 = 0x0286;
const WM_IME_REQUEST: u32 = 0x0288;
const ISC_SHOWUICOMPOSITIONWINDOW: isize = 0x8000_0000;
const IMN_CHANGECANDIDATE: usize = 3;
const IMN_OPENCANDIDATE: usize = 5;
/// The fence's note to itself, posted when a close asks the input method to finish: the
/// latest moment the close waits for.
const WM_BOX_CLOSE: u32 = msg::WM_APP + 0x71;
/// The fence's note to itself after a drawing that moved the box's caret on the window (the
/// plugin's new view moved the row): the input method and the system caret are told again.
const WM_BOX_PLACE: u32 = msg::WM_APP + 0x72;
/// Posted by every close, before the press that closed the box acts: the input context is
/// taken from the window and given back where it belongs. The boxes of one fence share the
/// window's input context, and an input method that keeps the typed letters to itself until
/// a word is chosen (Sogou Pinyin sends no composition before that) learns only from a
/// change of the context that the text it typed into is gone: without this the letters
/// typed in the closed box went into the box opened next (measured, plan section 3b).
const WM_BOX_RESET: u32 = msg::WM_APP + 0x73;
/// The caret's blink.
const TIMER_BOX_CARET: usize = 0x7B01;
/// A drag that selects holds the pointer past the box's edge: the text goes on scrolling.
const TIMER_BOX_DRAG: usize = 0x7B02;
const WM_CAPTURECHANGED: u32 = 0x0215;

/// A box of some fence is typed in: Explorer's single-click setting takes no keyboard for
/// the fence under a resting pointer then, and a press in a fence that takes no keyboard
/// closes the box (as with the open note editor).
static OPEN: AtomicBool = AtomicBool::new(false);

pub(in crate::fence_window) fn any_open() -> bool {
    OPEN.load(Ordering::Relaxed)
}

/// What the keys and the box's menu do with the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxDo {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    All,
}

/// Where a key moves the caret by the lines as they are drawn.
#[derive(Clone, Copy)]
enum Go {
    Lines(i32),
    Home,
    End,
}

/// What the box's functions need of the fence: its view and the app's queue.
pub(super) struct Ctx<'a> {
    pub view: &'a ViewCell,
    pub queue: &'a CommandQueue,
}

pub(super) struct BoxEdit {
    fence: FenceId,
    target: ScriptTarget,
    text: TextEdit,
    /// What the row shows (the text with the composition), kept for the drawing.
    shown: String,
    /// The plugin hears `input`.
    live: bool,
    /// A number box: its least and greatest value and its step, for the arrows.
    number: Option<(f64, f64, f64)>,
    caret_on: bool,
    /// When the box last changed: the caret blinks for Windows' caret timeout after it, then
    /// stays (`blinks`: the blink's timer runs).
    changed: Instant,
    blinks: bool,
    /// How far the text is moved to the left and up (DIPs).
    scroll: (f32, f32),
    /// The caret stands at the end of the wrapped line before its place.
    after: bool,
    /// The x a run of Up and Down keeps (DIPs of the layout).
    keep_x: Option<f32>,
    /// A drag selects: the fence has the capture.
    drag: bool,
    /// The last double click, when and where: a press right after it takes the line.
    twice: Option<(Instant, (i32, i32))>,
    /// Where the caret stood (client px) when the input method and the system caret were told
    /// last.
    told: Option<(i32, i32, i32)>,
    /// The first half of a character that arrives as two WM_CHAR.
    half: Option<u16>,
    /// A close that waits for the input method.
    closing: Option<Closing>,
}

struct Closing {
    why: &'static str,
    /// The composition string when the close began: the text if no result comes.
    backup: Vec<u16>,
    result: bool,
    ended: bool,
    /// The result string changed the text: the plugin hears its last `input` at the close.
    changed: bool,
    /// Ctrl+Enter in a box of several lines: the plugin hears `submit` after `change`.
    submit: bool,
    /// A press that closed the box and acts when the box is closed.
    replay: Option<(u32, usize, isize)>,
}

impl BoxEdit {
    fn sync(&mut self) {
        self.shown = String::from_utf16_lossy(&self.text.shown().units);
        self.caret_on = true;
        self.changed = Instant::now();
    }
}

impl FenceViewState {
    /// The row of the box that is typed in, in the view shown now.
    pub(super) fn box_row(&self) -> Option<usize> {
        let b = self.box_edit.as_ref()?;
        self.script_resolve(&b.target).map(|(row, _)| row)
    }

    /// What row `row` shows when it is the box that is typed in: its text and its marks.
    pub(super) fn box_draw(&self, row: usize) -> Option<(&str, EditDraw)> {
        let b = self
            .box_edit
            .as_ref()
            .filter(|_| self.box_row() == Some(row))?;
        let s = b.text.shown();
        // The clause that is being converted: the units with ATTR_TARGET_CONVERTED (1) or
        // ATTR_TARGET_NOTCONVERTED (3).
        let clause = b.text.composition().and_then(|c| {
            let target = |a: &u8| matches!(*a, 1 | 3);
            let first = c.attrs.iter().position(target)?;
            let last = c.attrs.iter().rposition(target)?;
            Some(((c.range.0 + first) as u32, (c.range.0 + last + 1) as u32))
        });
        let marks = EditDraw {
            selection: (s.selection.0 as u32, s.selection.1 as u32),
            composition: s.composition.map(|c| (c.0 as u32, c.1 as u32)),
            clause,
            caret: b.caret_on.then_some(s.caret as u32),
            caret_after: b.after,
            caret_px: pecofence_platform::sysparams::caret_width_px(),
            scroll: b.scroll,
        };
        Some((b.shown.as_str(), marks))
    }

    /// Where the box's text was drawn last.
    fn box_placed(&self) -> Option<EditPlaced> {
        let row = self.box_row()?;
        self.box_drawn.0.clone().filter(|p| p.row == row)
    }

    fn box_px(&self, dip: f32) -> i32 {
        (dip * self.scale()).round() as i32
    }

    /// Place `at` of what is shown, in client px: its left, its top, the line's height
    /// (`after`: at the end of the wrapped line before it).
    fn box_point(&self, placed: &EditPlaced, at: usize, after: bool) -> (i32, i32, i32) {
        let r = caret_rect(&placed.layout, at as u32, after);
        (
            self.content_x + self.box_px(placed.origin.0 + r.left),
            self.content_y + self.box_px(placed.origin.1 + r.top),
            self.box_px(r.height()),
        )
    }

    /// The room of the box's text in client px.
    fn box_room(&self, placed: &EditPlaced) -> RECT {
        RECT {
            left: self.content_x + self.box_px(placed.room.left),
            top: self.content_y + self.box_px(placed.room.top),
            right: self.content_x + self.box_px(placed.room.right),
            bottom: self.content_y + self.box_px(placed.room.bottom),
        }
    }

    /// The place in what is shown (`units`) nearest to client point (`x`, `y`), and whether
    /// it is the end of a wrapped line.
    fn box_hit(&self, placed: &EditPlaced, units: &[u16], x: i32, y: i32) -> (usize, bool) {
        let scale = self.scale();
        let point = Vector2::new(
            (x - self.content_x) as f32 / scale - placed.origin.0,
            (y - self.content_y) as f32 / scale - placed.origin.1,
        );
        box_at(placed, units, point)
    }

    /// Whether the fence's input method is on: while a box is typed in (a number box has
    /// none), else where the plugin does not hear the keys (`keys`).
    /// A part of the view that is painted over the box of `row` (a button in its corner)
    /// lies at client point (x, y): a press there is that part's, as with today's popup,
    /// whose window leaves such parts free.
    fn box_covered(&self, row: usize, x: i32, y: i32) -> bool {
        let scale = self.scale();
        let (x, y) = (
            (x - self.content_x) as f32 / scale,
            (y - self.content_y) as f32 / scale,
        );
        let records = &self.script_painted;
        let own = (records.items.iter()).position(|p| self.script_pair(p) == (row, 0));
        own.is_some_and(|own| {
            (own + 1..records.items.len())
                .filter(|i| self.script_pair(&records.items[*i]).0 != row)
                .filter_map(|i| records.shown(i))
                .any(|r| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
        })
    }

    pub(super) fn box_ime(&self, keys: bool) -> bool {
        match &self.box_edit {
            Some(b) => b.number.is_none(),
            None => !keys,
        }
    }

    /// For the debug dump: the box that is typed in, as " box=<row> box_text=<code units>
    /// box_sel=<from>..<to> box_comp=<from>..<to> box_caret=<x>,<y>,<height>" (the caret in
    /// screen px); nothing when no box is.
    pub(super) fn box_dump(&self, hwnd: HWND) -> String {
        let (Some(b), Some(row)) = (self.box_edit.as_ref(), self.box_row()) else {
            return String::new();
        };
        let s = b.text.shown();
        let units: Vec<String> = s.units.iter().map(|u| format!("{u:x}")).collect();
        let comp = s
            .composition
            .map_or("-".to_string(), |c| format!("{}..{}", c.0, c.1));
        let caret = self.box_placed().map_or("-".to_string(), |p| {
            let at = self.box_point(&p, s.caret, b.after);
            let on = window::client_to_screen(hwnd, pecofence_platform::POINT { x: at.0, y: at.1 });
            format!("{},{},{}", on.x, on.y, at.2)
        });
        format!(
            " box={row} box_text={} box_sel={}..{} box_comp={comp} box_caret={caret} box_scroll={:.0},{:.0} box_steps={},{}",
            if units.is_empty() {
                "-".to_string()
            } else {
                units.join(",")
            },
            s.selection.0,
            s.selection.1,
            b.scroll.0,
            b.scroll.1,
            b.text.steps().0,
            b.text.steps().1,
        )
    }

    /// After a drawing: when the caret of the box that is typed in stands elsewhere on the
    /// window than where the input method and the system caret were told last (a new view of
    /// the plugin moved the row), the fence posts itself a note to tell them again.
    pub(super) fn box_follow(&self) {
        if let (Some(b), Some(placed)) = (self.box_edit.as_ref(), self.box_placed()) {
            let now = self.box_point(&placed, b.text.shown().caret, b.after);
            if b.told.is_some_and(|told| told != now) {
                window::post_message(self.hwnd, WM_BOX_PLACE, 0, 0);
            }
        }
    }

    /// The input method of the fence as it belongs now: on while a box is typed in, else
    /// where the plugin does not hear the keys. The window and the state, for [`ime_back`].
    fn box_ime_want(&self) -> (HWND, bool) {
        let keys = self.script.as_ref().is_some_and(|s| s.keys);
        (self.hwnd, self.box_ime(keys))
    }

    /// Draws the box again; when the caret then stands outside the text's room the text is
    /// moved under it (a line sideways, several lines up or down) and drawn once more.
    fn box_redraw(&mut self) {
        let _ = self.redraw_content();
        let Some(placed) = self.box_placed() else {
            return;
        };
        let Some(b) = self.box_edit.as_mut() else {
            return;
        };
        let r = caret_rect(&placed.layout, b.text.shown().caret as u32, b.after);
        let (w, h) = (placed.room.width(), placed.room.height());
        let m = placed.layout.metrics();
        // Into view, and no further than the text's end.
        let fit = |at: f32, lo: f32, hi: f32, room: f32, all: f32| {
            let to = if lo - at < 0.0 {
                lo
            } else if hi - at > room {
                hi - room
            } else {
                at
            };
            to.min((all - room).max(0.0)).max(0.0)
        };
        let to = match b.text.kind() {
            Kind::Lines => (0.0, fit(b.scroll.1, r.top, r.bottom, h, m.height)),
            _ => {
                let all = m.width_including_trailing_whitespace + 1.0;
                (fit(b.scroll.0, r.left, r.left + 1.0, w, all), 0.0)
            }
        };
        if (to.0 - b.scroll.0).abs() > 0.01 || (to.1 - b.scroll.1).abs() > 0.01 {
            b.scroll = to;
            let _ = self.redraw_content();
        }
        self.box_into_view();
    }

    /// The box that is typed in comes back into view when it is typed in or its caret is
    /// moved, as a web page and a WinUI scroll viewer bring the focused box back: each region
    /// it stands in is scrolled as little as shows the box in it, the innermost first, then
    /// the fence's own rows. (The wheel moves a box with its row and leaves it open: out of
    /// its region's view it keeps the keyboard.) A box taller than the room: its top.
    pub(super) fn box_into_view(&mut self) {
        // How far a room from `lo` to `hi` must move to show `a`..`z`.
        let shift = |a: f32, z: f32, lo: f32, hi: f32| match (a < lo, z > hi) {
            (true, _) => a - lo,
            (false, true) => (z - hi).min(a - lo),
            _ => 0.0,
        };
        for _ in 0..8 {
            let Some((row, rect)) = self.box_drawn.1.filter(|r| Some(r.0) == self.box_row()) else {
                return;
            };
            let Some(script) = self.script.as_ref() else {
                return;
            };
            let up = |i: &usize| script.rows.get(*i).and_then(|r| r.parent).filter(|p| p < i);
            let chain: Vec<usize> = std::iter::successors(Some(row), up).collect();
            let pinned = (script.rows.iter().position(|r| r.pane.is_some())).unwrap_or(0);
            let in_band = chain.last().is_some_and(|top| *top >= pinned);
            let region = (0..self.script_regions.len()).rev().find_map(|at| {
                let r = self.script_regions[at];
                let d = [
                    shift(rect.left, rect.right, r.view.left, r.view.right),
                    shift(rect.top, rect.bottom, r.view.top, r.view.bottom),
                ];
                let axis = if d[1].abs() >= 0.5 { 1 } else { 0 };
                (chain[1..].contains(&r.row) && d[axis].abs() >= 0.5 && r.max[axis] > 0.0)
                    .then_some((at, axis, r.offset[axis] + d[axis]))
            });
            if let Some((at, axis, to)) = region
                && self.region_scroll_to(at, axis, to)
            {
                tracing::debug!(fence = %self.active, row, axis, to, "plugin box: its region is scrolled to show the box that is typed in");
                continue;
            }
            let s = &self.script_scroll;
            let d = shift(rect.top, rect.bottom, s.band_top, s.band_top + s.band_h);
            let to = (self.scroll_y + d).clamp(0.0, (s.content_h - s.band_h).max(0.0));
            if !in_band || (to - self.scroll_y).abs() < 0.5 {
                return;
            }
            tracing::debug!(fence = %self.active, row, from = self.scroll_y, to, "plugin box: the fence's rows are scrolled to show the box that is typed in");
            self.scroll_anim = None;
            self.scroll_y = to;
            let _ = self.redraw_content();
        }
    }
}

/// The place of `units` nearest to `point` of the layout, and whether it is the end of a
/// wrapped line: the trailing half of a character puts the caret after it (PadWrite
/// SetSelectionFromPoint), but not after a line break, where the next line starts.
fn box_at(placed: &EditPlaced, units: &[u16], point: Vector2) -> (usize, bool) {
    let hit = placed.layout.hit_test_point(point);
    let first = (hit.text_position as usize).min(units.len());
    if !hit.is_trailing_hit {
        return (first, false);
    }
    let at = (first + placed.layout.cluster_at(hit.text_position).1 as usize).min(units.len());
    if at > 0 && units[at - 1] == 0x0A {
        return (at - 1, false);
    }
    let wrapped =
        at < units.len() && placed.layout.caret_bounds(at as u32, false).top > hit.bounds.top + 0.5;
    (at, wrapped)
}

/// Where `go` puts the caret of box `b`: the place, whether it is a wrapped line's end, and
/// the x a run of Up and Down keeps. None: a line up from the first line, down from the last.
fn box_go(placed: &EditPlaced, b: &BoxEdit, go: Go) -> Option<(usize, bool, Option<f32>)> {
    let s = b.text.shown();
    let r = caret_rect(&placed.layout, s.caret as u32, b.after);
    let mid = r.top + r.height() / 2.0;
    let at = |x: f32, y: f32| box_at(placed, &s.units, Vector2::new(x, y));
    match go {
        Go::Home => Some((at(-1.0, mid).0, false, None)),
        Go::End => {
            let (to, after) = at(1.0e6, mid);
            Some((to, after, None))
        }
        Go::Lines(n) => {
            let x = b.keep_x.unwrap_or(r.left);
            let all = placed.layout.metrics().height;
            let y = mid + n as f32 * r.height();
            // A page stops at the first and the last line.
            let y = match n.abs() {
                1 => Some(y).filter(|y| *y >= 0.0 && *y <= all)?,
                _ => y.clamp(r.height() / 2.0, (all - r.height() / 2.0).max(0.0)),
            };
            let (to, after) = at(x, y);
            Some((to, after, Some(x)))
        }
    }
}

/// Sets the fence's input method as it belongs now, with no borrow of the view held. An
/// input method may run the program's own messages inside this call: WeChat's did on
/// Windows 11, the app's queue ran in it, wanted the view that was still borrowed, and
/// PecoFence ended with "RefCell already borrowed" (the real client pass of 2026-12-18).
pub(super) fn ime_back(view: &ViewCell) {
    let want = (view.try_borrow().ok()).and_then(|g| g.as_ref().map(|v| v.box_ime_want()));
    if let Some((hwnd, on)) = want {
        ime::set_enabled(hwnd, on);
    }
}

/// Tells the input method and the system caret where the caret is, for the candidate lists
/// in `lists` (a bit a list). The system caret is never shown: Magnifier and input methods
/// read its place (PadWrite UpdateSystemCaret).
fn place(h: &Ctx<'_>, hwnd: HWND, lists: u32) {
    let Ok(guard) = h.view.try_borrow() else {
        return;
    };
    let Some(v) = guard.as_ref() else { return };
    let (Some(b), Some(placed)) = (v.box_edit.as_ref(), v.box_placed()) else {
        return;
    };
    let s = b.text.shown();
    let caret = v.box_point(&placed, s.caret, b.after);
    // The rectangle the candidate list keeps free: the composition (ImmPad SetCandidateForm).
    let (from, to) = s.composition.unwrap_or((s.caret, s.caret));
    let (a, z) = (
        v.box_point(&placed, from, false),
        v.box_point(&placed, to, false),
    );
    let free = RECT {
        left: a.0.min(z.0),
        top: a.1,
        right: a.0.max(z.0).max(caret.0 + 1),
        bottom: a.1 + a.2,
    };
    drop(guard);
    if let Ok(mut guard) = h.view.try_borrow_mut()
        && let Some(b) = guard.as_mut().and_then(|v| v.box_edit.as_mut())
    {
        b.told = Some(caret);
    }
    for index in (0..4u32).filter(|i| lists & (1 << i) != 0) {
        ime::place_at_caret(hwnd, index, caret, free);
    }
    // After the input method's calls: the caret is where the fence draws it.
    ime::system_caret(hwnd, caret.0, caret.1, caret.2);
    tracing::trace!(
        x = caret.0,
        y = caret.1,
        height = caret.2,
        lists,
        "plugin box: the caret's place told to the input method and to the system caret (client px)"
    );
}

/// Changes the open box and draws it again.
fn change(h: &Ctx<'_>, f: &dyn Fn(&mut BoxEdit)) {
    if let Ok(mut guard) = h.view.try_borrow_mut()
        && let Some(v) = guard.as_mut()
    {
        let hwnd = v.hwnd;
        if let Some(b) = v.box_edit.as_mut() {
            (b.after, b.keep_x) = (false, None);
            f(b);
            b.sync();
            if !b.blinks
                && let Some(ms) = pecofence_platform::edit::caret_blink_ms()
            {
                b.blinks = true;
                window::set_timer(hwnd, TIMER_BOX_CARET, ms);
            }
        }
        v.box_redraw();
    }
}

/// The plugin hears the box's text (`input`), when it listens.
fn tell(h: &Ctx<'_>) {
    if let Ok(guard) = h.view.try_borrow()
        && let Some(b) = guard.as_ref().and_then(|v| v.box_edit.as_ref())
        && b.live
    {
        h.queue.push(Command::PluginLineTyped {
            fence: b.fence,
            target: b.target,
            text: b.text.text(),
        });
    }
}

fn closing(h: &Ctx<'_>) -> bool {
    let guard = h.view.try_borrow().ok();
    guard
        .as_ref()
        .and_then(|g| Some(g.as_ref()?.box_edit.as_ref()?.closing.is_some()))
        .unwrap_or(false)
}

/// The one way a box closes with its text. What is composed is kept: the input method is
/// asked to finish, and the close waits for its result string, for the end of the
/// composition or for one posted message, whichever is first; with no result by then the
/// composition string as it stood is the text. `submit`: Ctrl+Enter in a box of several
/// lines. `replay`: the press that closed the box, which acts when the box is closed.
pub(super) fn close(
    h: &Ctx<'_>,
    hwnd: HWND,
    why: &'static str,
    submit: bool,
    replay: Option<(u32, usize, isize)>,
) {
    // The context's own string: a composition whose message has not come yet counts. (Read
    // before the view is borrowed, as every call into the input method.)
    let backup = ime::composition_string(hwnd, ime::GCS_COMP_STR).unwrap_or_default();
    let composing = {
        let Ok(mut guard) = h.view.try_borrow_mut() else {
            return;
        };
        let Some(b) = guard.as_mut().and_then(|v| v.box_edit.as_mut()) else {
            return;
        };
        if b.closing.is_some() {
            return;
        }
        let composing = !backup.is_empty();
        b.closing = Some(Closing {
            why,
            backup,
            result: false,
            ended: false,
            changed: false,
            submit,
            replay,
        });
        composing
    };
    if !composing {
        return finish(h, hwnd, "nothing composed");
    }
    window::post_message(hwnd, WM_BOX_CLOSE, 0, 0);
    let took = ime::end_composition(hwnd, true);
    // The result string and the end message may have come inside the call.
    let state = h.view.try_borrow().ok().and_then(|g| {
        let c = g.as_ref()?.box_edit.as_ref()?.closing.as_ref()?;
        Some((c.result, c.ended))
    });
    tracing::debug!(
        why,
        took,
        ?state,
        "plugin box: the close asked the input method to finish (it took the request; the result, the end came inside the call)"
    );
    match state {
        Some((true, _)) => finish(h, hwnd, "result inside the call"),
        Some((false, true)) => finish(h, hwnd, "end without a result inside the call"),
        _ => {}
    }
}

/// The close's second half: the text is settled, the plugin hears its last `input` and the
/// box's one close event, and the press that closed the box acts.
fn finish(h: &Ctx<'_>, hwnd: HWND, how: &'static str) {
    let done = {
        let Ok(mut guard) = h.view.try_borrow_mut() else {
            return;
        };
        let Some(v) = guard.as_mut() else { return };
        let Some(mut b) = v.box_edit.take() else {
            return;
        };
        let Some(c) = b.closing.take() else {
            v.box_edit = Some(b);
            return;
        };
        // No result came: what was composed, as it stood, is the text. Blanks alone are a
        // placeholder and no text: Rime draws the letters in its own window and keeps one
        // blank as the composition on the window (measured, plan section 3b).
        let kept = !c.result && c.backup.iter().any(|u| !matches!(*u, 0x20 | 0x3000)) && {
            b.text.compose_result(&c.backup);
            true
        };
        b.text.compose_end();
        // What still comes of this composition is not for the fence or for the next box.
        v.box_swallow = !c.backup.is_empty();
        let _ = v.redraw_content();
        (b, c, kept)
    };
    let (b, c, kept) = done;
    ime_back(h.view);
    ended(hwnd, &b);
    let text = b.text.text();
    tracing::info!(fence = %b.fence, why = c.why, how, kept_composition = kept, result = c.result, ended = c.ended, units = b.text.len(), "plugin box: closed with its text");
    if (kept || c.changed) && b.live {
        h.queue.push(Command::PluginLineTyped {
            fence: b.fence,
            target: b.target,
            text: text.clone(),
        });
    }
    h.queue.push(Command::PluginLineClosed {
        fence: b.fence,
        target: b.target,
        text: Some(text),
        submit: c.submit,
    });
    // The press acts now, on the rows as they were seen when it was made: the plugin hears
    // `text` only after this message, and its next view may have the rows elsewhere.
    if let Some((message, wparam, lparam)) = c.replay {
        window::send_message(hwnd, message, wparam, lparam);
    }
}

/// The box is gone from the view: its timers, the capture of a drag and the system caret
/// go, and the input context is taken from the window and given back (WM_BOX_RESET).
fn ended(hwnd: HWND, b: &BoxEdit) {
    OPEN.store(false, Ordering::Relaxed);
    window::kill_timer(hwnd, TIMER_BOX_CARET);
    window::kill_timer(hwnd, TIMER_BOX_DRAG);
    if b.drag {
        window::release_capture();
    }
    ime::drop_system_caret(hwnd);
    window::post_message(hwnd, WM_BOX_RESET, 0, 0);
}

/// Esc in a one-line box: the box closes and its row keeps the text it had.
fn cancel(h: &Ctx<'_>, hwnd: HWND) {
    let gone = (h.view.try_borrow_mut().ok()).and_then(|mut g| {
        let v = g.as_mut()?;
        let b = v.box_edit.take()?;
        let _ = v.redraw_content();
        Some(b)
    });
    if let Some(b) = gone {
        ime_back(h.view);
        ended(hwnd, &b);
        tracing::info!(fence = %b.fence, "plugin box: closed by Esc, its row keeps the text it had");
        h.queue.push(Command::PluginLineClosed {
            fence: b.fence,
            target: b.target,
            text: None,
            submit: false,
        });
    }
}

/// The messages of a fence whose box is typed in. None: the fence's own handling goes on.
pub(super) fn on_message(
    h: &HandlerCtx,
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> Option<isize> {
    let h = &Ctx {
        view: &h.view,
        queue: &h.queue,
    };
    let (open, swallow) = (h.view.try_borrow().ok())
        .and_then(|g| g.as_ref().map(|v| (v.box_edit.is_some(), v.box_swallow)))
        .unwrap_or((false, false));
    if message == WM_BOX_RESET {
        ime::set_enabled(hwnd, false);
        ime_back(h.view);
        tracing::debug!(
            open,
            "plugin box: after a close the input context was taken from the window and given back"
        );
        return Some(0);
    }
    if !open {
        if !swallow {
            return None;
        }
        // After a close: what the input method still sends of the closed box's composition.
        return match message {
            WM_BOX_CLOSE => {
                if let Ok(mut g) = h.view.try_borrow_mut()
                    && let Some(v) = g.as_mut()
                {
                    v.box_swallow = false;
                }
                Some(0)
            }
            WM_IME_COMPOSITION
            | WM_IME_ENDCOMPOSITION
            | WM_IME_STARTCOMPOSITION
            | WM_IME_CHAR
            | msg::WM_CHAR => {
                tracing::info!(
                    message,
                    "plugin box: a message of the closed box's composition came after the close and is dropped"
                );
                Some(0)
            }
            _ => None,
        };
    }
    match message {
        // The input method's own composition window is off: the fence draws the word.
        WM_IME_SETCONTEXT => Some(window::def_window_proc(
            hwnd,
            message,
            wparam,
            lparam & !ISC_SHOWUICOMPOSITIONWINDOW,
        )),
        WM_INPUTLANGCHANGE => {
            let (clsid, layout) = (ime::active_profile(), ime::layout_property());
            tracing::info!(profile = ?clsid.map(|p| p.0), layout = layout.1 & 0xFFFF, property = layout.0, "plugin box: the input language or method changed while a box is open");
            None
        }
        WM_IME_STARTCOMPOSITION => {
            let (clsid, layout) = (ime::active_profile(), ime::layout_property());
            tracing::info!(profile = ?clsid.map(|p| p.0), layout = layout.1 & 0xFFFF, property = layout.0, "plugin box: a composition starts");
            change(h, &|b| b.text.compose_start());
            place(h, hwnd, 1);
            Some(0)
        }
        WM_IME_COMPOSITION => {
            let flags = lparam as u32;
            let result = (flags & ime::GCS_RESULT_STR != 0)
                .then(|| ime::composition_string(hwnd, ime::GCS_RESULT_STR))
                .flatten();
            let comp = ime::composition_string(hwnd, ime::GCS_COMP_STR).unwrap_or_default();
            let (cursor, attrs) = ime::composition_marks(hwnd);
            let changed = std::cell::Cell::new(false);
            change(h, &|b| {
                if let Some(r) = &result {
                    changed.set(b.text.compose_result(r));
                    if let Some(c) = b.closing.as_mut() {
                        c.result = true;
                        c.changed |= changed.get();
                    }
                }
                if !comp.is_empty() || b.text.composition().is_some() {
                    b.text.compose(&comp, cursor, &attrs);
                }
            });
            tracing::debug!(
                flags,
                result = result.as_ref().map(Vec::len),
                composed = comp.len(),
                cursor,
                "plugin box: WM_IME_COMPOSITION (lengths in units)"
            );
            // The word arrives once and whole: one `input`. A close that asked for it tells
            // when it has settled the text.
            if changed.get() && !closing(h) {
                tell(h);
            }
            place(h, hwnd, 1);
            Some(0)
        }
        WM_IME_ENDCOMPOSITION => {
            change(h, &|b| {
                b.text.compose_end();
                if let Some(c) = b.closing.as_mut() {
                    c.ended = true;
                }
            });
            Some(0)
        }
        WM_BOX_PLACE => {
            place(h, hwnd, 1);
            Some(0)
        }
        WM_BOX_CLOSE => {
            if closing(h) {
                finish(h, hwnd, "the posted message came first");
            }
            if let Ok(mut g) = h.view.try_borrow_mut()
                && let Some(v) = g.as_mut()
            {
                v.box_swallow = false;
            }
            Some(0)
        }
        WM_IME_NOTIFY => {
            if wparam == IMN_OPENCANDIDATE || wparam == IMN_CHANGECANDIDATE {
                place(h, hwnd, lparam as u32);
            }
            None
        }
        WM_IME_REQUEST => {
            let guard = h.view.try_borrow().ok()?;
            let v = guard.as_ref()?;
            let (b, placed) = (v.box_edit.as_ref()?, v.box_placed()?);
            let s = b.text.shown();
            let corner =
                |x: i32, y: i32| window::client_to_screen(hwnd, pecofence_platform::POINT { x, y });
            match wparam {
                ime::IMR_QUERYCHARPOSITION => {
                    // Whichever character of the word is asked about, the answer is the
                    // word's first: Microsoft Pinyin and WeChat's input method ask about
                    // the caret's and put their list there, where it moved with every
                    // letter; under today's edit control the list stands at the word's
                    // start (measured both ways).
                    let asked = ime::asked_char(lparam)?;
                    let from = s.composition.map_or(s.caret, |c| c.0);
                    let at = v.box_point(&placed, from, false);
                    let room = v.box_room(&placed);
                    let (p, first) = (corner(at.0, at.1), corner(room.left, room.top));
                    let document = RECT {
                        left: first.x,
                        top: first.y,
                        right: first.x + room.right - room.left,
                        bottom: first.y + room.bottom - room.top,
                    };
                    ime::answer_char(lparam, p, at.2 as u32, document);
                    tracing::trace!(
                        asked,
                        x = p.x,
                        y = p.y,
                        "plugin box: the input method asked where a character of the word stands (screen px)"
                    );
                    Some(1)
                }
                ime::IMR_DOCUMENTFEED => {
                    // The text around the caret, 20 units each way, with the composition
                    // marked in it (ImmPad OnDocumentFeed).
                    let (from, to) = s.composition.unwrap_or((s.caret, s.caret));
                    let first = from.saturating_sub(20);
                    let last = (to + 20).min(s.units.len());
                    Some(ime::answer_reconvert(
                        lparam,
                        &s.units[first..last],
                        from - first,
                        to - from,
                    ))
                }
                _ => None,
            }
        }
        // The result string was taken: its characters are not typed a second time.
        WM_IME_CHAR => Some(0),
        msg::WM_CHAR => {
            let unit = wparam as u32;
            if closing(h) || unit < 0x20 || unit == 0x7F || unit > 0xFFFF {
                return Some(0);
            }
            let unit = unit as u16;
            let changed = std::cell::Cell::new(false);
            change(h, &|b| {
                // A character outside the basic plane comes as two messages.
                let text = match (b.half.take(), unit) {
                    (_, 0xD800..=0xDBFF) => {
                        b.half = Some(unit);
                        return;
                    }
                    (Some(first), 0xDC00..=0xDFFF) => vec![first, unit],
                    (_, 0xDC00..=0xDFFF) => return,
                    _ => vec![unit],
                };
                changed.set(b.text.insert(&text));
            });
            if changed.get() {
                tell(h);
            }
            place(h, hwnd, 1);
            Some(0)
        }
        // With a box open the fence's own Alt keys do nothing; Windows' own stay.
        msg::WM_SYSKEYDOWN | WM_SYSKEYUP | WM_SYSCHAR => {
            // Alt+F4 closes the box with its text, as it closed the popup.
            if message == msg::WM_SYSKEYDOWN && wparam == 0x73 {
                close(h, hwnd, "Alt+F4", false, None);
                return Some(0);
            }
            Some(window::def_window_proc(hwnd, message, wparam, lparam))
        }
        msg::WM_KEYDOWN => {
            on_key(h, hwnd, wparam as u32);
            Some(0)
        }
        // The menu key and Shift+F10 (Windows makes this message of them): the box's menu at
        // the caret.
        msg::WM_CONTEXTMENU => {
            let at = read(h, |v, b, p| {
                let c = v.box_point(p, b.text.shown().caret, b.after);
                let at = pecofence_platform::POINT {
                    x: c.0,
                    y: c.1 + c.2,
                };
                let on = window::client_to_screen(hwnd, at);
                (b.fence, (on.x, on.y))
            });
            if let Some((fence, at)) = at {
                h.queue.push(Command::PluginBoxMenu { fence, at });
            }
            Some(0)
        }
        WM_SETFOCUS => {
            place(h, hwnd, 1);
            None
        }
        msg::WM_KILLFOCUS => {
            close(h, hwnd, "the keyboard left the fence", false, None);
            None
        }
        msg::WM_TIMER if wparam == TIMER_BOX_CARET => {
            if let Ok(mut g) = h.view.try_borrow_mut()
                && let Some(v) = g.as_mut()
            {
                if let Some(b) = v.box_edit.as_mut() {
                    // After Windows' caret timeout without a change the caret stays.
                    let rests = b.changed.elapsed().as_millis()
                        >= u128::from(pecofence_platform::sysparams::caret_timeout_ms());
                    b.caret_on = rests || !b.caret_on;
                    if rests {
                        b.blinks = false;
                        window::kill_timer(hwnd, TIMER_BOX_CARET);
                    }
                }
                let _ = v.redraw_content();
            }
            Some(0)
        }
        msg::WM_TIMER if wparam == TIMER_BOX_DRAG => {
            let at = window::screen_to_client(hwnd, window::cursor_pos());
            drag_to(h, hwnd, at.x, at.y);
            Some(0)
        }
        _ => on_pointer(h, hwnd, message, wparam, lparam),
    }
}

/// Reads the open box with where its text was drawn.
fn read<T>(h: &Ctx<'_>, f: impl FnOnce(&FenceViewState, &BoxEdit, &EditPlaced) -> T) -> Option<T> {
    let guard = h.view.try_borrow().ok()?;
    let v = guard.as_ref()?;
    Some(f(v, v.box_edit.as_ref()?, &v.box_placed()?))
}

/// A key of the open box (PadWrite OnKeyPress). A key the input method took (VK_PROCESSKEY)
/// is the input method's.
fn on_key(h: &Ctx<'_>, hwnd: HWND, vk: u32) {
    const VK_BACK: u32 = 0x08;
    const VK_TAB: u32 = 0x09;
    const VK_PRIOR: u32 = 0x21;
    const VK_NEXT: u32 = 0x22;
    const VK_END: u32 = 0x23;
    const VK_HOME: u32 = 0x24;
    const VK_LEFT: u32 = 0x25;
    const VK_UP: u32 = 0x26;
    const VK_RIGHT: u32 = 0x27;
    const VK_DOWN: u32 = 0x28;
    const VK_INSERT: u32 = 0x2D;
    let shift = window::key_down(msg::VK_SHIFT);
    let ctrl = window::key_down(msg::VK_CONTROL) && !window::key_down(msg::VK_MENU);
    // A key of the box brings it back into view first (the wheel may have moved its row out
    // of its region or of the fence): the caret's keys go by the text as it is laid out.
    if !matches!(vk, 0x10..=0x12 | 0x5B | 0x5C | ime::VK_PROCESSKEY)
        && let Ok(mut g) = h.view.try_borrow_mut()
        && let Some(v) = g.as_mut()
    {
        v.box_into_view();
    }
    let Some(kind) = read(h, |_, b, _| b.text.kind()) else {
        return;
    };
    let lines = kind == Kind::Lines;
    let type_in = |unit: u16| {
        let changed = std::cell::Cell::new(false);
        change(h, &|b| changed.set(b.text.insert(&[unit])));
        if changed.get() {
            tell(h);
        }
    };
    match (vk, ctrl) {
        (ime::VK_PROCESSKEY, _) => return,
        // A box of several lines takes a line break and a tab; Ctrl+Enter closes it.
        (k, false) if k == msg::VK_RETURN && lines => type_in(0x0A),
        (k, _) if k == msg::VK_RETURN => return close(h, hwnd, "Enter", lines, None),
        (VK_TAB, _) if lines => type_in(0x09),
        (VK_TAB, _) => return close(h, hwnd, "Tab", false, None),
        (k, _) if k == msg::VK_ESCAPE => {
            // As a plain key while a word is composed: the word goes, the box stays.
            if ime::composing(hwnd) {
                ime::end_composition(hwnd, false);
                return;
            }
            // A box of several lines closes with its text, a line keeps the text it had.
            return match lines {
                true => close(h, hwnd, "Esc", false, None),
                false => cancel(h, hwnd),
            };
        }
        (k, _) if k == msg::VK_DELETE && shift => return act(h, hwnd, BoxDo::Cut),
        (VK_BACK, _) => erase(h, true, ctrl),
        (k, _) if k == msg::VK_DELETE => erase(h, false, ctrl),
        (VK_LEFT | VK_RIGHT, _) => arrow(h, vk == VK_RIGHT, ctrl, shift),
        (VK_UP | VK_DOWN, _) => match kind {
            Kind::Lines => go(h, Go::Lines(if vk == VK_UP { -1 } else { 1 }), shift),
            Kind::Number => step(h, vk == VK_UP),
            // As today's box: a character to the left, to the right.
            Kind::Line => arrow(h, vk == VK_DOWN, false, shift),
        },
        (VK_PRIOR | VK_NEXT, _) if lines => {
            let page = read(h, |_, b, p| {
                let line = caret_rect(&p.layout, b.text.shown().caret as u32, b.after).height();
                (p.room.height() / line.max(1.0)).floor().max(2.0) as i32
            });
            let page = page.unwrap_or(2);
            go(
                h,
                Go::Lines(if vk == VK_PRIOR { -page } else { page }),
                shift,
            );
        }
        (VK_HOME | VK_END, true) => change(h, &|b| {
            b.text
                .move_to(if vk == VK_HOME { 0 } else { usize::MAX }, shift)
        }),
        (VK_HOME, false) => go(h, Go::Home, shift),
        (VK_END, false) => go(h, Go::End, shift),
        (0x41, true) => return act(h, hwnd, BoxDo::All),
        (0x43 | VK_INSERT, true) => return act(h, hwnd, BoxDo::Copy),
        (0x58, true) => return act(h, hwnd, BoxDo::Cut),
        (0x56, true) => return act(h, hwnd, BoxDo::Paste),
        (VK_INSERT, false) if shift => return act(h, hwnd, BoxDo::Paste),
        (0x5A, true) if !shift => return act(h, hwnd, BoxDo::Undo),
        (0x59 | 0x5A, true) => return act(h, hwnd, BoxDo::Redo),
        _ => return,
    }
    place(h, hwnd, 1);
}

/// Undo and redo, the clipboard and "select all", from the keys and from the box's menu.
/// Nothing while a word is composed.
fn act(h: &Ctx<'_>, hwnd: HWND, what: BoxDo) {
    if ime::composing(hwnd) {
        return;
    }
    let changed = std::cell::Cell::new(false);
    match what {
        BoxDo::Undo | BoxDo::Redo => {
            change(h, &|b| changed.set(b.text.undo(what == BoxDo::Undo)));
        }
        BoxDo::All => change(h, &|b| b.text.select_all()),
        BoxDo::Copy | BoxDo::Cut => {
            // Nothing without a selection; a cut takes the text only when the copy
            // succeeded.
            let text = read(h, |_, b, _| b.text.selected()).unwrap_or_default();
            let copied = !text.is_empty() && clipboard::set_text(hwnd, &text);
            tracing::debug!(
                units = text.encode_utf16().count(),
                copied,
                cut = what == BoxDo::Cut,
                "plugin box: the selection goes to the clipboard"
            );
            if copied && what == BoxDo::Cut {
                change(h, &|b| changed.set(b.text.insert(&[])));
            }
        }
        BoxDo::Paste => {
            let Some(units) = clipboard::text_units() else {
                return;
            };
            change(h, &|b| changed.set(b.text.insert(&units)));
        }
    }
    if changed.get() {
        tell(h);
    }
    place(h, hwnd, 1);
}

/// Backspace (`back`) or Delete: the selection, or with a bare caret the cluster beside it
/// (a flag, a family emoji as one; a mark on a letter is taken off alone), with Ctrl the
/// word. Ctrl+Backspace in a box of several lines does nothing, as in today's box.
fn erase(h: &Ctx<'_>, back: bool, word: bool) {
    let range = read(h, |_, b, p| {
        let s = b.text.shown();
        let (at, len) = (s.caret, s.units.len());
        if s.selection.0 != s.selection.1 || s.composition.is_some() {
            return None;
        }
        if word {
            let stop = b.text.word_stop(!back);
            return Some((at.min(stop), at.max(stop)));
        }
        if back && at > 0 {
            let first = p.layout.cluster_at(at as u32 - 1).0 as usize;
            let mark = at - 1 > first && combining(s.units[at - 1]);
            return Some((if mark { at - 1 } else { first }, at));
        }
        (!back && at < len).then(|| {
            let (first, n) = p.layout.cluster_at(at as u32);
            (at, ((first + n) as usize).min(len))
        })
    });
    let lines = read(h, |_, b, _| b.text.kind() == Kind::Lines).unwrap_or(false);
    if word && back && lines {
        return;
    }
    let changed = std::cell::Cell::new(false);
    change(h, &|b| {
        changed.set(match range.flatten() {
            Some((from, to)) => b.text.remove(from, to),
            None => b.text.delete(back),
        });
    });
    if changed.get() {
        tell(h);
    }
}

/// Left and Right: a cluster (a letter with its marks, an emoji sequence), with Ctrl a
/// word. Without Shift a selection collapses to its end on that side.
fn arrow(h: &Ctx<'_>, forward: bool, word: bool, shift: bool) {
    let stop = read(h, |_, b, p| {
        let s = b.text.shown();
        let (at, len) = (s.caret, s.units.len());
        match (word, forward) {
            (true, _) => b.text.word_stop(forward),
            (false, true) if at < len => {
                let (first, n) = p.layout.cluster_at(at as u32);
                ((first + n) as usize).min(len)
            }
            (false, false) if at > 0 => p.layout.cluster_at(at as u32 - 1).0 as usize,
            _ => at,
        }
    });
    let Some(stop) = stop else { return };
    change(h, &|b| {
        let (from, to) = b.text.selection();
        match !shift && !word && from != to {
            true => b.text.move_to(if forward { to } else { from }, false),
            false => b.text.move_to(stop, shift),
        }
    });
}

/// Up, Down, the page keys, Home and End by the lines as the fence draws them.
fn go(h: &Ctx<'_>, to: Go, shift: bool) {
    let Some(Some((at, after, x))) = read(h, |_, b, p| box_go(p, b, to)) else {
        return;
    };
    change(h, &|b| {
        b.text.move_to(at, shift);
        (b.after, b.keep_x) = (after, x);
    });
}

/// The arrows of a number box: its value goes to the next step that way inside its least
/// and greatest value, as a browser's arrows and today's box (`rename::step_number`).
fn step(h: &Ctx<'_>, up: bool) {
    let changed = std::cell::Cell::new(false);
    change(h, &|b| {
        let Some((min, max, step)) = b.number else {
            return;
        };
        // An empty box, or one that holds no number, starts from 0 (inside the two ends).
        let base = if min == f64::MIN { 0.0 } else { min };
        let typed: Option<f64> = b.text.text().trim().parse().ok();
        let now = (typed.filter(|n| n.is_finite()).unwrap_or(0.0)).clamp(min, max);
        let steps = (now - base) / step;
        let next = match up {
            true => (steps + 1e-9).floor() + 1.0,
            false => (steps - 1e-9).ceil() - 1.0,
        };
        let value = (base + next * step).clamp(min, max);
        changed.set(b.text.set_all(&host_view::number_text(value)));
    });
    if changed.get() {
        tell(h);
    }
}

/// While the button is held the selection's end follows the pointer; past the room's edge
/// the text goes on scrolling by a timer, the faster the further out the pointer is.
fn drag_to(h: &Ctx<'_>, hwnd: HWND, x: i32, y: i32) {
    let hit = read(h, |v, b, p| {
        let room = v.box_room(p);
        let outside = x < room.left || x >= room.right || y < room.top || y >= room.bottom;
        (v.box_hit(p, &b.text.shown().units, x, y), outside)
    });
    let Some(((at, after), outside)) = hit else {
        return;
    };
    match outside {
        true => window::set_timer(hwnd, TIMER_BOX_DRAG, 50),
        false => window::kill_timer(hwnd, TIMER_BOX_DRAG),
    }
    change(h, &|b| {
        b.text.move_to(at, true);
        b.after = after;
    });
    place(h, hwnd, 1);
}

/// The pointer while a box is open. A press in the box places the caret (with Shift it
/// selects up to there), a double click takes the word and a third press the line, a drag
/// selects; a press anywhere else in the fence closes the box with its text and then acts.
/// The right button opens the box's menu.
fn on_pointer(
    h: &Ctx<'_>,
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> Option<isize> {
    let (x, y) = (msg::lo_i16(lparam), msg::hi_i16(lparam));
    let inside = |x: i32, y: i32, field: bool| {
        read(h, |v, _, p| {
            let scale = v.scale();
            let px = |d: f32| (d * scale).round() as i32;
            let r = if field { p.field } else { p.room };
            x >= v.content_x + px(r.left)
                && x < v.content_x + px(r.right)
                && y >= v.content_y + px(r.top)
                && y < v.content_y + px(r.bottom)
                && !v.box_covered(p.row, x, y)
        })
        .unwrap_or(false)
    };
    match message {
        msg::WM_LBUTTONDOWN | msg::WM_LBUTTONDBLCLK | msg::WM_RBUTTONDOWN => {
            if !inside(x, y, true) {
                close(
                    h,
                    hwnd,
                    "a press elsewhere in the fence",
                    false,
                    Some((message, wparam, lparam)),
                );
                return Some(0);
            }
            if message == msg::WM_RBUTTONDOWN {
                return Some(0);
            }
            let (at, after, composition) = read(h, |v, b, p| {
                let s = b.text.shown();
                let (at, after) = v.box_hit(p, &s.units, x, y);
                (at, after, s.composition)
            })?;
            if let Some((from, to)) = composition {
                if at >= from && at <= to {
                    // Inside the word being composed: nothing changes.
                    return Some(0);
                }
                // Outside it: the word is completed where it stands, then the caret goes.
                ime::end_composition(hwnd, true);
            }
            let shift = window::key_down(msg::VK_SHIFT);
            let twice = message == msg::WM_LBUTTONDBLCLK;
            window::set_capture(hwnd);
            change(h, &|b| {
                // A press right after a double click, at its place: the line.
                let slop = pecofence_platform::rawinput::double_click_slop_px();
                let ms = u128::from(pecofence_platform::sysparams::double_click_time_ms());
                let thrice = !twice
                    && b.twice.take().is_some_and(|(when, p)| {
                        when.elapsed().as_millis() <= ms
                            && (p.0 - x).abs() <= slop.0
                            && (p.1 - y).abs() <= slop.1
                    });
                b.twice = twice.then(|| (Instant::now(), (x, y)));
                b.drag = !twice && !thrice;
                if twice || thrice {
                    let (from, to) = b.text.span_at(at, thrice);
                    b.text.select(from, to);
                } else {
                    // (The place was measured in what was shown; a word that became text
                    // since was as long as it was shown.)
                    b.text.move_to(at, shift);
                    b.after = after;
                }
            });
            place(h, hwnd, 1);
            Some(0)
        }
        msg::WM_RBUTTONUP if inside(x, y, true) => {
            let on = window::client_to_screen(hwnd, pecofence_platform::POINT { x, y });
            if let Some(fence) = read(h, |_, b, _| b.fence) {
                h.queue.push(Command::PluginBoxMenu {
                    fence,
                    at: (on.x, on.y),
                });
            }
            Some(0)
        }
        msg::WM_MOUSEMOVE if read(h, |_, b, _| b.drag) == Some(true) => {
            drag_to(h, hwnd, x, y);
            Some(0)
        }
        msg::WM_LBUTTONUP | WM_CAPTURECHANGED => {
            let was = std::cell::Cell::new(false);
            if let Ok(mut g) = h.view.try_borrow_mut()
                && let Some(b) = g.as_mut().and_then(|v| v.box_edit.as_mut())
            {
                was.set(std::mem::take(&mut b.drag));
            }
            if !was.get() {
                return None;
            }
            window::kill_timer(hwnd, TIMER_BOX_DRAG);
            if message == msg::WM_LBUTTONUP {
                window::release_capture();
            }
            Some(0)
        }
        // The I-beam over the text of the open box.
        msg::WM_SETCURSOR => {
            let at = window::screen_to_client(hwnd, window::cursor_pos());
            inside(at.x, at.y, false).then(|| {
                window::set_standard_cursor(StandardCursor::IBeam);
                1
            })
        }
        // The wheel over a box of several lines that holds more than it shows scrolls it by
        // Windows' lines a notch; anywhere else the fence scrolls.
        msg::WM_MOUSEWHEEL => {
            let at = window::screen_to_client(hwnd, pecofence_platform::POINT { x, y });
            if !inside(at.x, at.y, true) {
                return None;
            }
            let notches = msg::hi_i16(wparam as isize) as f32 / 120.0;
            let lines = pecofence_platform::sysparams::wheel_scroll_lines().min(100) as f32;
            let moved = (h.view.try_borrow_mut().ok()).and_then(|mut g| {
                let v = g.as_mut()?;
                let placed = v.box_placed()?;
                let b = v
                    .box_edit
                    .as_mut()
                    .filter(|b| b.text.kind() == Kind::Lines)?;
                let line = caret_rect(&placed.layout, 0, false).height();
                let most = (placed.layout.metrics().height - placed.room.height()).max(0.0);
                let to = (b.scroll.1 - notches * lines * line).clamp(0.0, most);
                let moved = most > 0.0;
                b.scroll.1 = to;
                let _ = v.redraw_content();
                Some(moved)
            });
            moved.filter(|m| *m).map(|_| 0)
        }
        _ => None,
    }
}

impl FenceWindow {
    /// The box `target` of plugin fence `fence` is typed in on the fence itself from now: a
    /// one-line or number box with its whole text selected, a box of several lines with the
    /// caret at its end, as the popup opens. `number`: a number box's least and greatest
    /// value and its step. False: the fence did not get the keyboard, and the row stays as
    /// it is.
    pub fn box_open(
        &self,
        fence: FenceId,
        target: ScriptTarget,
        (text, kind, max): (&str, Kind, usize),
        live: bool,
        number: Option<(f64, f64, f64)>,
    ) -> bool {
        let hwnd = self.hwnd();
        handler::focus_session(&self.view, hwnd);
        if desktop::foreground_window() != hwnd {
            window::claim_foreground(hwnd);
        }
        window::set_focus(hwnd);
        let state = ime::focus_state(hwnd);
        // The input method that is active, for a report's log: its text service's class id.
        let (profile, layout) = (ime::active_profile(), ime::layout_property());
        tracing::info!(%fence, row = target.row, ?kind, units = text.encode_utf16().count(), max, live, has_focus = state.0, in_front = state.1, profile = ?profile.map(|p| p.0), layout = layout.1 & 0xFFFF, property = layout.0, "plugin box: typed in on the fence itself, when the fence got the keyboard");
        if state != (true, true) {
            return false;
        }
        let mut edit = TextEdit::new(text, kind, max);
        if kind != Kind::Lines {
            edit.select_all();
        }
        self.with_view(|v| {
            v.box_swallow = false;
            let mut b = BoxEdit {
                fence,
                target,
                text: edit,
                shown: String::new(),
                live,
                number,
                caret_on: true,
                changed: Instant::now(),
                blinks: false,
                scroll: (0.0, 0.0),
                after: false,
                keep_x: None,
                drag: false,
                twice: None,
                told: None,
                half: None,
                closing: None,
            };
            b.sync();
            v.box_edit = Some(b);
            v.box_redraw();
        });
        // The fence's input method is on while a box is open, also where the plugin hears
        // keys; a number box has none.
        ime_back(&self.view);
        OPEN.store(true, Ordering::Relaxed);
        if let Some(ms) = pecofence_platform::edit::caret_blink_ms() {
            window::set_timer(hwnd, TIMER_BOX_CARET, ms);
            self.with_view(|v| {
                if let Some(b) = v.box_edit.as_mut() {
                    b.blinks = true;
                }
            });
        }
        self.box_with(|h| place(h, hwnd, 1));
        true
    }

    /// `f` with what the box's functions need of this fence.
    fn box_with(&self, f: impl FnOnce(&Ctx<'_>)) {
        let queue = (self.view.try_borrow().ok()).and_then(|g| g.as_ref().map(|v| v.queue.clone()));
        if let Some(queue) = queue {
            f(&Ctx {
                view: &self.view,
                queue: &queue,
            });
        }
    }

    /// The box's menu chose `what`.
    pub fn box_do(&self, what: BoxDo) {
        self.box_with(|h| act(h, self.hwnd(), what));
    }

    /// For the box's menu: whether there is a step to undo, and a selection.
    pub fn box_can(&self) -> Option<(bool, bool)> {
        let guard = self.view.try_borrow().ok()?;
        let b = guard.as_ref()?.box_edit.as_ref()?;
        let (from, to) = b.text.selection();
        Some((b.text.steps().0 > 0, from != to))
    }

    /// The box of this fence that is typed in closes with its text (the plugin is stopped, the
    /// fence is hidden, its row is gone): the one closing function, with no wait at a quit.
    pub fn box_close(&self, why: &'static str) {
        self.box_with(|h| close(h, self.hwnd(), why, false, None));
    }

    /// The fence floats in a Peek: the dimmer has the keyboard there, and a box opens as the
    /// popup.
    pub fn in_peek(&self) -> bool {
        let guard = self.view.try_borrow().ok();
        guard
            .as_ref()
            .and_then(|g| g.as_ref().map(|v| v.behavior.floating.get()))
            .unwrap_or(false)
    }

    /// The fence whose box is typed in on this window, if one is: in a window with tabs it is
    /// one of the tabs, and a box of plugin Q says nothing about plugin P beside it.
    pub fn box_fence(&self) -> Option<FenceId> {
        let guard = self.view.try_borrow().ok()?;
        let b = guard.as_ref()?.box_edit.as_ref()?;
        Some(b.fence)
    }
}
