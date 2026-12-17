//! A light plugin's text box that the fence itself types in (the setting tools.ownEditor):
//! the fence has the keyboard, the text and its selection live in `TextEdit`, the row goes on
//! being drawn by the fence with a caret, and the input method composes in the row's text.
//! This first part holds a one-line box: characters, the basic keys, a press, the input
//! method, and the one way a box closes with its text.
//!
//! After Microsoft's samples in microsoft/Windows-classic-samples (MIT): PadWrite
//! (Samples/Win7Samples/multimedia/DirectWrite/PadWrite/TextEditor.cpp: WindowProc,
//! OnKeyPress, OnKeyCharacter, SetSelectionFromPoint, UpdateSystemCaret) and ImmPad level 3
//! (Samples/Win7Samples/winui/input/tsf/tsfapps/immpad-level3-step3/TextInputCtrl.cpp:
//! s_WndProc; TextEditor.cpp: SetCompositionForm, SetCandidateForm, QueryCharPosition,
//! OnDocumentFeed).

use super::handler::HandlerCtx;
use super::*;
use pecofence_core::text_edit::{Kind, TextEdit};
use pecofence_platform::ime;
use pecofence_render::fence_chrome::{EditDraw, EditPlaced};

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
    caret_on: bool,
    /// When the box last changed: the caret blinks for Windows' caret timeout after it, then
    /// stays (`blinks`: the blink's timer runs).
    changed: Instant,
    blinks: bool,
    /// How far the line is moved to the left (DIPs).
    scroll: f32,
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
        let marks = EditDraw {
            selection: (s.selection.0 as u32, s.selection.1 as u32),
            composition: s.composition.map(|c| (c.0 as u32, c.1 as u32)),
            caret: b.caret_on.then_some(s.caret as u32),
            scroll: b.scroll,
        };
        Some((b.shown.as_str(), marks))
    }

    /// Where the box's text was drawn last.
    fn box_placed(&self) -> Option<EditPlaced> {
        let row = self.box_row()?;
        self.chrome.edit_placed().filter(|p| p.row == row)
    }

    fn box_px(&self, dip: f32) -> i32 {
        (dip * self.scale()).round() as i32
    }

    /// Place `at` of what is shown, in client px: its left, its top, the line's height.
    fn box_point(&self, placed: &EditPlaced, at: usize) -> (i32, i32, i32) {
        let r = placed.layout.caret_bounds(at as u32, false);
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

    /// The place in what is shown nearest to client point (`x`, `y`): the trailing half of a
    /// character puts the caret after it (PadWrite SetSelectionFromPoint).
    fn box_hit(&self, placed: &EditPlaced, x: i32, y: i32) -> usize {
        let scale = self.scale();
        let point = pecofence_render::Vector2::new(
            (x - self.content_x) as f32 / scale - placed.origin.0,
            (y - self.content_y) as f32 / scale - placed.origin.1,
        );
        let hit = placed.layout.hit_test_point(point);
        hit.text_position as usize + usize::from(hit.is_trailing_hit)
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
            let at = self.box_point(&p, s.caret);
            let on = window::client_to_screen(hwnd, pecofence_platform::POINT { x: at.0, y: at.1 });
            format!("{},{},{}", on.x, on.y, at.2)
        });
        format!(
            " box={row} box_text={} box_sel={}..{} box_comp={comp} box_caret={caret}",
            if units.is_empty() {
                "-".to_string()
            } else {
                units.join(",")
            },
            s.selection.0,
            s.selection.1,
        )
    }

    /// After a drawing: when the caret of the box that is typed in stands elsewhere on the
    /// window than where the input method and the system caret were told last (a new view of
    /// the plugin moved the row), the fence posts itself a note to tell them again.
    pub(super) fn box_follow(&self) {
        if let (Some(b), Some(placed)) = (self.box_edit.as_ref(), self.box_placed()) {
            let now = self.box_point(&placed, b.text.shown().caret);
            if b.told.is_some_and(|told| told != now) {
                window::post_message(self.hwnd, WM_BOX_PLACE, 0, 0);
            }
        }
    }

    /// The box is closed: the fence's input method is on again only where the plugin does
    /// not hear the keys (`set_script` keeps it on while a box is open).
    fn box_ime_back(&self) {
        let keys = self.script.as_ref().is_some_and(|s| s.keys);
        ime::set_enabled(self.hwnd, !keys);
    }

    /// Draws the box again; when the caret then stands outside the text's room the line is
    /// moved under it and drawn once more.
    fn box_redraw(&mut self) {
        let _ = self.redraw_content();
        let Some(placed) = self.box_placed() else {
            return;
        };
        let Some(b) = self.box_edit.as_mut() else {
            return;
        };
        let x = placed
            .layout
            .caret_bounds(b.text.shown().caret as u32, false)
            .left;
        let room = placed.room.width();
        let scroll = if x - b.scroll < 0.0 {
            x
        } else if x - b.scroll > room - 1.0 {
            x - room + 1.0
        } else {
            b.scroll
        };
        if (scroll - b.scroll).abs() > 0.01 {
            b.scroll = scroll.max(0.0);
            let _ = self.redraw_content();
        }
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
    let caret = v.box_point(&placed, s.caret);
    // The rectangle the candidate list keeps free: the composition (ImmPad SetCandidateForm).
    let (from, to) = s.composition.unwrap_or((s.caret, s.caret));
    let (a, z) = (v.box_point(&placed, from), v.box_point(&placed, to));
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
/// composition string as it stood is the text. `replay`: the press that closed the box,
/// which acts when the box is closed.
pub(super) fn close(
    h: &Ctx<'_>,
    hwnd: HWND,
    why: &'static str,
    replay: Option<(u32, usize, isize)>,
) {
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
        // The context's own string: a composition whose message has not come yet counts.
        let backup = ime::composition_string(hwnd, ime::GCS_COMP_STR).unwrap_or_default();
        let composing = !backup.is_empty();
        b.closing = Some(Closing {
            why,
            backup,
            result: false,
            ended: false,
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
        v.box_ime_back();
        let _ = v.redraw_content();
        (b, c, kept)
    };
    let (b, c, kept) = done;
    window::kill_timer(hwnd, TIMER_BOX_CARET);
    ime::drop_system_caret(hwnd);
    let text = b.text.text();
    tracing::info!(fence = %b.fence, why = c.why, how, kept_composition = kept, result = c.result, ended = c.ended, units = b.text.len(), "plugin box: closed with its text");
    if kept && b.live {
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
        submit: false,
    });
    window::post_message(hwnd, WM_BOX_RESET, 0, 0);
    if let Some((message, wparam, lparam)) = c.replay {
        window::post_message(hwnd, message, wparam, lparam);
    }
}

/// Esc: the box closes and its row keeps the text it had.
fn cancel(h: &Ctx<'_>, hwnd: HWND) {
    let gone = (h.view.try_borrow_mut().ok()).and_then(|mut g| {
        let v = g.as_mut()?;
        let b = v.box_edit.take()?;
        v.box_ime_back();
        let _ = v.redraw_content();
        Some(b)
    });
    if let Some(b) = gone {
        window::kill_timer(hwnd, TIMER_BOX_CARET);
        ime::drop_system_caret(hwnd);
        window::post_message(hwnd, WM_BOX_RESET, 0, 0);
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
        if open {
            ime::set_enabled(hwnd, true);
        } else if let Ok(g) = h.view.try_borrow()
            && let Some(v) = g.as_ref()
        {
            v.box_ime_back();
        }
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
                    let asked = ime::asked_char(lparam)? as usize;
                    let (from, to) = s.composition.unwrap_or((s.caret, s.caret));
                    let at = v.box_point(&placed, (from + asked).min(to));
                    let room = v.box_room(&placed);
                    let (p, first) = (corner(at.0, at.1), corner(room.left, room.top));
                    let document = RECT {
                        left: first.x,
                        top: first.y,
                        right: first.x + room.right - room.left,
                        bottom: first.y + room.bottom - room.top,
                    };
                    ime::answer_char(lparam, p, at.2 as u32, document);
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
                close(h, hwnd, "Alt+F4", None);
                return Some(0);
            }
            Some(window::def_window_proc(hwnd, message, wparam, lparam))
        }
        msg::WM_KEYDOWN => {
            on_key(h, hwnd, wparam as u32);
            Some(0)
        }
        WM_SETFOCUS => {
            place(h, hwnd, 1);
            None
        }
        msg::WM_KILLFOCUS => {
            close(h, hwnd, "the keyboard left the fence", None);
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
        msg::WM_LBUTTONDOWN | msg::WM_LBUTTONDBLCLK => on_press(h, hwnd, message, wparam, lparam),
        _ => None,
    }
}

/// A key of the open box (PadWrite OnKeyPress). A key the input method took (VK_PROCESSKEY)
/// is the input method's.
fn on_key(h: &Ctx<'_>, hwnd: HWND, vk: u32) {
    const VK_TAB: u32 = 0x09;
    const VK_BACK: u32 = 0x08;
    const VK_END: u32 = 0x23;
    const VK_HOME: u32 = 0x24;
    const VK_LEFT: u32 = 0x25;
    const VK_RIGHT: u32 = 0x27;
    const VK_A: u32 = 0x41;
    let shift = window::key_down(msg::VK_SHIFT);
    let ctrl = window::key_down(msg::VK_CONTROL) && !window::key_down(msg::VK_MENU);
    let changed = std::cell::Cell::new(false);
    match vk {
        ime::VK_PROCESSKEY => return,
        k if k == msg::VK_RETURN => return close(h, hwnd, "Enter", None),
        VK_TAB => return close(h, hwnd, "Tab", None),
        k if k == msg::VK_ESCAPE => {
            // As a plain key while a word is composed: the word goes, the box stays.
            if ime::composing(hwnd) {
                ime::end_composition(hwnd, false);
                return;
            }
            return cancel(h, hwnd);
        }
        VK_BACK => change(h, &|b| changed.set(b.text.delete(true))),
        k if k == msg::VK_DELETE => change(h, &|b| changed.set(b.text.delete(false))),
        VK_LEFT => change(h, &|b| b.text.step(false, shift)),
        VK_RIGHT => change(h, &|b| b.text.step(true, shift)),
        VK_HOME => change(h, &|b| b.text.move_to(0, shift)),
        VK_END => change(h, &|b| b.text.move_to(usize::MAX, shift)),
        VK_A if ctrl => change(h, &|b| b.text.select_all()),
        _ => return,
    }
    if changed.get() {
        tell(h);
    }
    place(h, hwnd, 1);
}

/// A press in the fence while a box is open: in the box it places the caret (with Shift it
/// selects up to there); anywhere else it closes the box with its text and then acts.
fn on_press(h: &Ctx<'_>, hwnd: HWND, message: u32, wparam: usize, lparam: isize) -> Option<isize> {
    let (x, y) = (msg::lo_i16(lparam), msg::hi_i16(lparam));
    let hit = {
        let guard = h.view.try_borrow().ok()?;
        let v = guard.as_ref()?;
        let (b, placed) = (v.box_edit.as_ref()?, v.box_placed()?);
        let room = v.box_room(&placed);
        let inside = x >= room.left && x < room.right && y >= room.top && y < room.bottom;
        inside.then(|| (v.box_hit(&placed, x, y), b.text.shown().composition))
    };
    let Some((at, composition)) = hit else {
        close(
            h,
            hwnd,
            "a press elsewhere in the fence",
            Some((message, wparam, lparam)),
        );
        return Some(0);
    };
    if let Some((from, to)) = composition {
        if at >= from && at <= to {
            // Inside the word being composed: nothing changes.
            return Some(0);
        }
        // Outside it: the word is completed where it stands, then the caret goes.
        ime::end_composition(hwnd, true);
    }
    let shift = window::key_down(msg::VK_SHIFT);
    change(h, &|b| {
        // The place was measured in what was shown; the word that became text since was as
        // long as it was shown, or the place is held to the text's end.
        b.text.move_to(at, shift);
    });
    place(h, hwnd, 1);
    Some(0)
}

impl FenceWindow {
    /// The box `target` of plugin fence `fence` is typed in on the fence itself from now, its
    /// whole text selected, as the popup opens. False: the fence did not get the keyboard, and
    /// the row stays as it is.
    pub fn box_open(
        &self,
        fence: FenceId,
        target: ScriptTarget,
        text: &str,
        max: usize,
        live: bool,
    ) -> bool {
        let hwnd = self.hwnd();
        handler::focus_session(&self.view, hwnd);
        if desktop::foreground_window() != hwnd {
            window::claim_foreground(hwnd);
        }
        window::set_focus(hwnd);
        let state = ime::focus_state(hwnd);
        let (profile, layout) = (ime::active_profile(), ime::layout_property());
        tracing::info!(%fence, row = target.row, units = text.encode_utf16().count(), max, live, has_focus = state.0, in_front = state.1, profile = ?profile.map(|p| p.0), layout = layout.1 & 0xFFFF, property = layout.0, "plugin box: typed in on the fence itself, when the fence got the keyboard");
        if state != (true, true) {
            return false;
        }
        let mut edit = TextEdit::new(text, Kind::Line, max);
        edit.select_all();
        self.with_view(|v| {
            v.box_swallow = false;
            let mut b = BoxEdit {
                fence,
                target,
                text: edit.clone(),
                shown: String::new(),
                live,
                caret_on: true,
                changed: Instant::now(),
                blinks: false,
                scroll: 0.0,
                told: None,
                half: None,
                closing: None,
            };
            b.sync();
            v.box_edit = Some(b);
            v.box_redraw();
        });
        // The fence's input method is on while a box is open, also where the plugin hears keys.
        ime::set_enabled(hwnd, true);
        if let Some(ms) = pecofence_platform::edit::caret_blink_ms() {
            window::set_timer(hwnd, TIMER_BOX_CARET, ms);
            self.with_view(|v| {
                if let Some(b) = v.box_edit.as_mut() {
                    b.blinks = true;
                }
            });
        }
        if let Some(queue) = self
            .view
            .try_borrow()
            .ok()
            .and_then(|g| g.as_ref().map(|v| v.queue.clone()))
        {
            place(
                &Ctx {
                    view: &self.view,
                    queue: &queue,
                },
                hwnd,
                1,
            );
        }
        true
    }

    /// The box of this fence that is typed in closes with its text (the plugin is stopped, the
    /// fence is hidden, its row is gone): the one closing function, with no wait at a quit.
    pub fn box_close(&self, why: &'static str) {
        let queue = self
            .view
            .try_borrow()
            .ok()
            .and_then(|g| g.as_ref().map(|v| v.queue.clone()));
        if let Some(queue) = queue {
            close(
                &Ctx {
                    view: &self.view,
                    queue: &queue,
                },
                self.hwnd(),
                why,
                None,
            );
        }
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

    /// The box of this fence that is typed in, if one is.
    pub fn box_target(&self) -> Option<ScriptTarget> {
        self.view
            .try_borrow()
            .ok()?
            .as_ref()?
            .box_edit
            .as_ref()
            .map(|b| b.target)
    }
}
