//! The filter box of an icon fence (筛选): a small activatable popup hosting an EDIT control in
//! the fence's title row, over all of it, as the inline rename does. A magnifier at the left,
//! the grey hint 筛选“<name>”, then at the right how many files show ("4 / 31") and × to clear
//! the text. In Liquid Glass it has round ends, else the corners of Windows' text boxes with the
//! accent line of a focused one; the corners are drawn here, on a copy of the screen under
//! the box, so that they are smooth on every PC. Every change filters the fence at once; Enter or a click elsewhere closes
//! the box and keeps the filter, Esc clears it. For direct typing Enter opens the match.
//!
//! A type as Finder takes it: a text that names one (pdf, 图片) offers 「类型：PDF」 at the right,
//! Tab makes it a chip before the text (`kind:` or `类型:` words become one too), Backspace in
//! an empty box takes the last chip back. The fence is filtered by `kind:<type>` words in
//! front of the text.

use crate::commands::{BACKSPACE, Command, CommandQueue, KEY_CTRL, KEY_SHIFT};
use crate::rename::BoxLook;
use pecofence_core::FenceId;
use pecofence_core::type_filter::{self, TypeToken};
use pecofence_platform::window::{
    self, ClassOptions, MessageHandler, Window, WindowBuilder, WindowClass, style,
};
use pecofence_platform::{HWND, RECT, edit, fonts, monitors, msg, paint};
use std::cell::{Cell, RefCell};

pub const FILTER_CLASS: &str = "PecoFence.Filter";

// Layout in DIPs.
const BOX_H: f32 = 28.0;
/// Between the box and the fence's left and right edges.
const BOX_SIDE: f32 = 6.0;
/// How much of the box's field is its own colour; the rest is what the fence shows there.
const FIELD: f32 = 0.82;
const GLYPH_W: f32 = 30.0;
const COUNT_W: f32 = 56.0;
const CLEAR_W: f32 = 28.0;
const EDIT_H: f32 = 20.0;
const SUGGEST_W: f32 = 140.0;

const VK_BACK: u32 = 0x08;
const VK_TAB: u32 = 0x09;
const VK_PRIOR: u32 = 0x21;
const VK_NEXT: u32 = 0x22;
const VK_UP: u32 = 0x26;
const VK_DOWN: u32 = 0x28;
const VK_C: u32 = 0x43;
const VK_F: u32 = 0x46;
const VK_X: u32 = 0x58;
const ALT_ENTER: u32 = edit::KEY_ALT | msg::VK_RETURN;

thread_local! {
    static ACTIVE: RefCell<Option<FilterSession>> = const { RefCell::new(None) };
    static CLASS: RefCell<Option<WindowClass>> = const { RefCell::new(None) };
}

struct FilterSession {
    /// Opened by a letter typed in the fence, without Ctrl+F: Enter opens the selected match
    /// (`App::typed_filter`).
    quick: bool,
    /// An icon is selected in the fence: the keys that act on one go there (`key_for_icons`).
    picked: bool,
    window: Window,
    edit: edit::EditControl,
    fence: FenceId,
    /// The row of the fence it stands in the middle of (`follow`).
    row: RECT,
    queue: CommandQueue,
    dpi: u32,
    /// How many files show, at the right ("4 / 31", or all of them while the text is empty).
    count: String,
    glyph_font: paint::Font,
    count_font: paint::Font,
    clear_font: paint::Font,
    /// The type chips before the text, the type the text names (Tab takes it), and the text
    /// box's left edge and width as last placed.
    tokens: Vec<TypeToken>,
    suggest: Option<TypeToken>,
    edit_at: Cell<(i32, i32)>,
    dark: bool,
    /// The box without its texts, drawn once over what the screen showed there.
    frame: Option<paint::ScreenCopy>,
    /// It is on the screen (`reveal`).
    shown: Cell<bool>,
}

impl FilterSession {
    fn px(&self, dip: f32) -> i32 {
        (dip * self.dpi as f32 / 96.0).round() as i32
    }

    /// What the fence is filtered by: the chips as `kind:` words, then the text.
    fn combined(&self) -> String {
        let mut words: Vec<String> = self.tokens.iter().map(type_filter::word).collect();
        words.push(self.edit.text());
        words.join(" ").trim().to_string()
    }
}

/// The finished `kind:` / `类型:` words of `text` (a space after them; the last word may still
/// grow, kind:doc into kind:docx) and the text without them.
fn finished_types(text: &str) -> (Vec<TypeToken>, String) {
    let all_done = text.ends_with(char::is_whitespace);
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut found = Vec::new();
    let mut rest = Vec::new();
    for (i, w) in words.iter().enumerate() {
        match type_filter::parse_word(w).filter(|_| all_done || i + 1 < words.len()) {
            Some(t) => found.push(t),
            None => rest.push(*w),
        }
    }
    (found, rest.join(" "))
}

/// The text changed: finished `kind:` / `类型:` words become chips, a text that names a type
/// offers it (Tab takes either).
fn type_change() {
    let rest = ACTIVE.with(|a| {
        let mut a = a.try_borrow_mut().ok()?;
        let s = a.as_mut()?;
        let (found, rest) = finished_types(&s.edit.text());
        for t in found.iter().cloned() {
            if !s.tokens.contains(&t) {
                tracing::info!(fence = %s.fence, token = %type_filter::word(&t), "filter box: a typed type word became a chip");
                s.tokens.push(t);
            }
        }
        let suggest = type_filter::suggest(rest.trim()).filter(|t| !s.tokens.contains(t));
        if suggest != s.suggest {
            tracing::info!(fence = %s.fence, offered = ?suggest.as_ref().map(type_filter::word), "filter box: the text names a type");
            s.suggest = suggest;
        }
        paint::invalidate(s.window.hwnd());
        (!found.is_empty()).then_some(rest)
    });
    // The words leave the text once the borrow is over: that change pushes the filter again.
    if let Some(rest) = rest {
        ACTIVE.with(|a| {
            if let Some(s) = a.borrow().as_ref() {
                s.edit.set_text(&rest);
                s.edit.focus_at_end();
            }
        });
    }
}

/// Opens (or moves) the filter box over the title row `row` (on the screen) of `fence_hwnd`
/// with `current` in it; `cue` is the grey hint while it is empty. It has the keyboard, and
/// shows with `reveal`. `plain`: the screen shows something else there still (icons that move
/// away, a focus mark, no open fence yet); the fence's plate shows at these two points.
pub fn open(
    fence_hwnd: HWND,
    (row, plain): (RECT, Option<[(i32, i32); 2]>),
    fence: FenceId,
    current: &str,
    cue: &str,
    queue: CommandQueue,
    look: BoxLook,
) {
    close();
    let (dark, text_color) = (look.dark, crate::rename::box_text(&look));
    tracing::debug!(%fence, dark_field = dark, text = format_args!("{text_color:06x}"), "filter box colours");
    let dpi = monitors::dpi_for_window(fence_hwnd).max(96);
    let px = |dip: f32| (dip * dpi as f32 / 96.0).round() as i32;
    let left = row.left + px(BOX_SIDE);
    let right = (row.right - px(BOX_SIDE)).max(left + px(120.0));
    let h = px(BOX_H);
    let top = row.top + (row.bottom - row.top - h) / 2;
    let w = right - left;
    let place = RECT {
        left,
        top,
        right,
        bottom: top + h,
    };
    let frame = match plain {
        Some([left, right]) => paint::ScreenCopy::take_plain(place, left, right),
        None => paint::ScreenCopy::take(place),
    };
    // The field: the colour of a text box, with a little of what lies under it.
    let field = edit::back_color(dark);
    let columns: Vec<i32> = (1..16).map(|i| w * i / 16).collect();
    let back = (frame.as_ref().and_then(|f| f.mean(&columns, 2)))
        .map_or(field, |under| paint::mix(under, field, FIELD));
    let edge = paint::mix(back, if dark { 0x00FF_FFFF } else { 0 }, 0.16);
    let corner = look.corner.map_or(h / 2, px);
    // (Along large round corners the line would be a cut piece.)
    let line = (corner <= px(4.0)).then(|| (px(2.0), accent(dark)));
    let rows = (frame.as_ref()).map(|f| f.draw_box(corner, back, edge, line));
    CLASS.with(|c| {
        if c.borrow().is_none() {
            *c.borrow_mut() = WindowClass::register(FILTER_CLASS, ClassOptions::default()).ok();
        }
    });
    let handler: MessageHandler = Box::new(
        move |hwnd: HWND, message: u32, wparam: usize, lparam: isize| -> Option<isize> {
            match message {
                msg::WM_COMMAND if msg::hi_u16(wparam) == edit::EN_CHANGE => {
                    type_change();
                    ACTIVE.with(|a| {
                        if let Some(s) = a.try_borrow().ok().as_ref().and_then(|a| a.as_ref()) {
                            s.queue.push(Command::FenceFilterText {
                                fence: s.fence,
                                text: s.combined(),
                            });
                        }
                    });
                    Some(0)
                }
                msg::WM_COMMAND if msg::hi_u16(wparam) == edit::EN_KILLFOCUS => {
                    close();
                    Some(0)
                }
                edit::WM_CTLCOLOREDIT_MSG => {
                    ACTIVE.with(|a| a.borrow().as_ref().map(|s| s.edit.ctl_color(wparam)))
                }
                msg::WM_ERASEBKGND => Some(1),
                msg::WM_PAINT => {
                    paint_box(hwnd);
                    Some(0)
                }
                // × clears the text; the box stays open.
                msg::WM_LBUTTONDOWN => {
                    let (w, _) = window::window_rect_size(hwnd);
                    // × clears the text and the chips; the box stays open.
                    let cleared = ACTIVE.with(|a| {
                        let mut a = a.try_borrow_mut().ok()?;
                        let s = a.as_mut()?;
                        if msg::lo_i16(lparam) < w - s.px(CLEAR_W + 2.0) {
                            return None;
                        }
                        tracing::info!(fence = %s.fence, chips = s.tokens.len(), "filter box: × clears the text");
                        s.tokens.clear();
                        s.suggest = None;
                        s.queue.push(Command::FenceFilterText {
                            fence: s.fence,
                            text: String::new(),
                        });
                        paint::invalidate(s.window.hwnd());
                        Some(())
                    });
                    if cleared.is_some() {
                        ACTIVE.with(|a| {
                            if let Some(s) = a.borrow().as_ref() {
                                s.edit.set_text("");
                                s.edit.focus_at_end();
                            }
                        });
                    }
                    Some(0)
                }
                msg::WM_DESTROY => Some(0),
                _ => None,
            }
        },
    );
    let created = CLASS.with(|c| {
        let c = c.borrow();
        let class = c.as_ref()?;
        // Topmost for the same reason as the rename popup (#99): during Peek and Win+D the
        // fences float in the topmost band.
        WindowBuilder::new(class)
            .title("filter")
            .style(style::POPUP | style::CLIPCHILDREN)
            .ex_style(style::EX_TOOLWINDOW | style::EX_TOPMOST | style::EX_LAYERED)
            .bounds(left, top, w, h)
            .create(handler)
            .ok()
    });
    let Some(window) = created else { return };
    crate::desktop_peek::window_made(window.hwnd());
    // Out of sight until it is drawn whole (`reveal`): it came up as a bar without its ends.
    window::set_layered_alpha(window.hwnd(), 0);
    window::set_window_region(window.hwnd(), rows.as_deref());
    let edit_x = px(GLYPH_W);
    let edit_w = (w - edit_x - px(COUNT_W + CLEAR_W + 4.0)).max(px(40.0));
    // A type in the current filter comes back as its chip.
    let (tokens, typed) = type_filter::split(current);
    let Ok(mut ctl) = edit::EditControl::create(
        window.hwnd(),
        edit_w,
        px(EDIT_H),
        dpi,
        14.0,
        &typed,
        dark,
        on_key,
    ) else {
        return;
    };
    ctl.set_text_color(text_color);
    ctl.set_back_color(back);
    ctl.set_bounds(edit_x, (h - px(EDIT_H)) / 2, edit_w, px(EDIT_H));
    // Drawn by us: Windows' own hint stays beside the letters an input method composes.
    ctl.set_hint(cue, dim_ink(dark));
    window::show_normal(window.hwnd());
    window::bring_to_front(window.hwnd());
    ctl.focus_at_end();
    ACTIVE.with(|a| {
        *a.borrow_mut() = Some(FilterSession {
            quick: false,
            picked: false,
            window,
            edit: ctl,
            fence,
            row,
            queue,
            dpi,
            count: String::new(),
            glyph_font: paint::Font::new(fonts::icon_face(), 13.0, dpi),
            count_font: paint::Font::new(fonts::text_face(), 12.0, dpi),
            clear_font: paint::Font::new(fonts::icon_face(), 10.0, dpi),
            tokens,
            suggest: None,
            edit_at: Cell::new((edit_x, edit_w)),
            dark,
            frame,
            shown: Cell::new(false),
        })
    });
}

/// Shows the box that `open` made, drawn whole, with its count and the letter typed.
pub fn reveal() {
    let windows = ACTIVE.with(|a| {
        let a = a.borrow();
        let s = a.as_ref().filter(|s| !s.shown.replace(true))?;
        Some((s.window.hwnd(), s.edit.window()))
    });
    if let Some((hwnd, edit)) = windows {
        window::paint_now(hwnd);
        window::paint_now(edit);
        window::set_layered_alpha(hwnd, 255);
    }
}

/// The accent as a focused text box has it along its bottom (COLORREF).
fn accent(dark: bool) -> u32 {
    pecofence_platform::theme::accent_palette().map_or(0x00B8_5F00, |c| {
        let rgb = if dark { c.light2 } else { c.dark1 };
        u32::from_le_bytes([rgb[0], rgb[1], rgb[2], 0])
    })
}

/// The grey of the hint, the count and the glyphs.
fn dim_ink(dark: bool) -> u32 {
    if dark { 0x00C5_C5C5 } else { 0x005F_5F5F }
}

/// The box around the text: its frame, magnifier, count and ×.
fn paint_box(hwnd: HWND) {
    let p = paint::Paint::begin_buffered(hwnd);
    ACTIVE.with(|a| {
        let Ok(a) = a.try_borrow() else { return };
        let Some(s) = a.as_ref() else { return };
        let (w, h) = window::window_rect_size(hwnd);
        let dark = s.dark;
        let dim = dim_ink(dark);
        match &s.frame {
            Some(frame) => p.copy(frame),
            None => p.fill(
                RECT {
                    left: 0,
                    top: 0,
                    right: w,
                    bottom: h,
                },
                s.edit.back_color(),
            ),
        }
        let row = |left: i32, right: i32| RECT {
            left,
            top: 0,
            right,
            bottom: h,
        };
        p.text(
            row(s.px(6.0), s.px(GLYPH_W - 2.0)),
            "\u{E721}",
            &s.glyph_font,
            dim,
            paint::Align::Center,
        );
        // The type chips, then the text box after them.
        let accent_text = if dark { 0x00FF_C060 } else { 0x00B8_5F00 };
        let tint = paint::mix(s.edit.back_color(), accent_text, 0.16);
        let mut x = s.px(GLYPH_W);
        for t in &s.tokens {
            let label = type_filter::label(t);
            let cw = p.text_width(&label, &s.count_font) + s.px(16.0);
            let r = RECT {
                left: x,
                top: s.px(4.0),
                right: x + cw,
                bottom: h - s.px(5.0),
            };
            p.round_rect(r, (r.bottom - r.top) / 2, tint, tint);
            p.text(r, &label, &s.count_font, accent_text, paint::Align::Center);
            x = r.right + s.px(4.0);
        }
        // At the right: the count, or in its place the type the text names, taken with Tab.
        // Either takes the room its text needs: 「Elemente: 128」 is wider than 「128 项」 and
        // 「Typ: Installationsprogramme  Tab」 than 「类型：安装包  Tab」; cut short, the one
        // lost its number and the other its key.
        let (side, least, ink) = match &s.suggest {
            Some(t) => (
                format!("{}  Tab", type_filter::label(t)),
                SUGGEST_W,
                accent_text,
            ),
            None => (s.count.clone(), COUNT_W, dim),
        };
        let side_w = s
            .px(least)
            .max(p.text_width(&side, &s.count_font) + s.px(8.0));
        let right = side_w + s.px(CLEAR_W + 4.0);
        let ew = (w - x - right).max(s.px(30.0));
        if (x, ew) != s.edit_at.get() {
            s.edit_at.set((x, ew));
            s.edit
                .set_bounds(x, (h - s.px(EDIT_H)) / 2, ew, s.px(EDIT_H));
        }
        p.text(
            row(w - side_w - s.px(CLEAR_W + 2.0), w - s.px(CLEAR_W + 2.0)),
            &side,
            &s.count_font,
            ink,
            paint::Align::Right,
        );
        // Cancel (E711): clears the text.
        p.text(
            row(w - s.px(CLEAR_W), w - s.px(4.0)),
            "\u{E711}",
            &s.clear_font,
            dim,
            paint::Align::Center,
        );
    });
}

/// How many files the fence shows now, at the right of the box ("4 / 31"), and whether one of
/// them is selected.
pub fn set_count(text: &str, picked: bool) {
    let hwnd = ACTIVE.with(|a| {
        let mut a = a.try_borrow_mut().ok()?;
        let s = a.as_mut()?;
        s.picked = picked;
        if s.count == text {
            return None;
        }
        s.count = text.to_string();
        tracing::debug!(fence = %s.fence, count = text, "filter box count");
        Some(s.window.hwnd())
    });
    if let Some(h) = hwnd {
        paint::invalidate(h);
    }
}

/// The box was opened by typing in the fence (`quick`), or by Ctrl+F or 筛选….
pub fn set_quick(quick: bool) {
    ACTIVE.with(|a| {
        if let Some(s) = a.borrow_mut().as_mut() {
            s.quick = quick;
        }
    });
}

pub fn has_focus(fence: FenceId) -> bool {
    ACTIVE.with(|a| {
        a.borrow()
            .as_ref()
            .is_some_and(|s| s.fence == fence && s.edit.has_focus())
    })
}

/// Text typed in the fence goes into the box at the caret, through the edit's normal change
/// path. [`BACKSPACE`] is pressed there as a key.
pub fn insert(fence: FenceId, text: &str) {
    if text.is_empty() || !has_focus(fence) {
        return;
    }
    let edit = ACTIVE.with(|a| {
        let a = a.borrow();
        a.as_ref().map(|s| (s.edit.window(), s.edit.handle()))
    });
    match edit {
        Some((hwnd, _)) if text == BACKSPACE => {
            window::post_message(hwnd, msg::WM_KEYDOWN, VK_BACK as usize, 1)
        }
        Some((_, edit)) => edit.replace_selection(text),
        None => {}
    }
}

/// The text of the box becomes `text`, the caret behind it.
pub fn put_back(fence: FenceId, text: &str) {
    ACTIVE.with(|a| {
        if let Some(s) = a.borrow().as_ref().filter(|s| s.fence == fence) {
            s.edit.set_text(text);
            s.edit.focus_at_end();
        }
    });
}

/// The command of a key that is for the icons of the fence and not for the text. A line of text
/// has no use for Up, Down, PageUp, PageDown and Tab: with each the keyboard goes to the icons.
/// F2, Alt+Enter, the menu key, Ctrl+Shift+Enter, and Ctrl+C and Ctrl+X while no text is
/// selected act on the selected icon. Delete, Home, End, Left, Right and Space are the text's,
/// as in File Explorer's search box, Delete at the end of the text too: a file is deleted only
/// when the keyboard has gone to the icons.
fn key_for_icons(vk: u32) -> Option<(CommandQueue, Command)> {
    let ctrl = window::key_down(msg::VK_CONTROL) && !window::key_down(msg::VK_MENU);
    let shift = window::key_down(msg::VK_SHIFT);
    let held = if ctrl { KEY_CTRL } else { 0 } | if shift { KEY_SHIFT } else { 0 };
    let to_fence = |fence| Command::FilterKeyToFence(fence, vk | held);
    ACTIVE.with(|a| {
        let a = a.try_borrow().ok()?;
        let s = a.as_ref()?;
        let command = match vk {
            // Ctrl+Tab shows the next tab, as in the fence.
            VK_TAB if !ctrl => Command::FilterKeyToFence(s.fence, 0),
            VK_TAB | VK_PRIOR | VK_NEXT | VK_UP | VK_DOWN => to_fence(s.fence),
            msg::VK_RETURN if s.quick && !ctrl && !s.combined().is_empty() => {
                Command::AcceptFenceFilter(s.fence)
            }
            VK_C | VK_X if ctrl && s.picked => {
                let (from, to) = s.edit.handle().selection();
                (from == to).then(|| to_fence(s.fence))?
            }
            msg::VK_RETURN if ctrl && shift && s.picked => to_fence(s.fence),
            // Ctrl+F while typing: the filter becomes one that stays.
            VK_F if ctrl && s.quick => Command::OpenFenceFilter(s.fence),
            msg::VK_F2 | edit::KEY_CONTEXT_MENU | ALT_ENTER if s.picked => to_fence(s.fence),
            _ => return None,
        };
        Some((s.queue.clone(), command))
    })
}

fn on_key(vk: u32) -> bool {
    // Tab takes the type the text names; Backspace in an empty box takes the last chip back.
    let took = ACTIVE.with(|a| {
        let mut a = a.try_borrow_mut().ok()?;
        let s = a.as_mut()?;
        if vk == VK_TAB && s.suggest.is_some() {
            let t = s.suggest.take()?;
            tracing::info!(fence = %s.fence, token = %type_filter::word(&t), "filter box: Tab takes the type");
            s.tokens.push(t);
            paint::invalidate(s.window.hwnd());
            return Some(Some(String::new()));
        }
        // Tab after a kind: word still being typed finishes it.
        if vk == VK_TAB {
            let text = s.edit.text();
            let (found, rest) = finished_types(&format!("{text} "));
            if !found.is_empty() {
                tracing::info!(fence = %s.fence, chips = found.len(), "filter box: Tab finishes the kind: word");
                for t in found {
                    if !s.tokens.contains(&t) {
                        s.tokens.push(t);
                    }
                }
                paint::invalidate(s.window.hwnd());
                return Some(Some(rest));
            }
        }
        if vk == VK_BACK && s.edit.text().is_empty() && s.tokens.pop().is_some() {
            tracing::info!(fence = %s.fence, "filter box: Backspace takes the last chip back");
            s.queue.push(Command::FenceFilterText {
                fence: s.fence,
                text: s.combined(),
            });
            paint::invalidate(s.window.hwnd());
            return Some(None);
        }
        None
    });
    match took {
        // The text leaves for the chip after the borrow: its change pushes the filter.
        Some(Some(rest)) => {
            ACTIVE.with(|a| {
                if let Some(s) = a.borrow().as_ref() {
                    s.edit.set_text(&rest);
                    s.edit.focus_at_end();
                }
            });
            return true;
        }
        Some(None) => return true,
        None => {}
    }
    if let Some((queue, command)) = key_for_icons(vk) {
        queue.push(command);
        return true;
    }
    match vk {
        k if k == msg::VK_RETURN => {
            close();
            true
        }
        k if k == msg::VK_ESCAPE => {
            let session = ACTIVE.with(|a| a.borrow_mut().take());
            if let Some(s) = session {
                s.queue.push(Command::FenceFilterText {
                    fence: s.fence,
                    text: String::new(),
                });
                s.queue.push(Command::FenceFilterClosed(s.fence));
            }
            true
        }
        _ => false,
    }
}

/// The fence whose filter box is open, if one is.
pub fn active_fence() -> Option<FenceId> {
    ACTIVE.with(|a| a.try_borrow().ok()?.as_ref().map(|s| s.fence))
}

/// The row of its fence is at `row` now: the box goes there with it. A row of another size
/// needs another box: false, and it stays where it is.
pub fn follow(row: RECT) -> bool {
    let to = ACTIVE.with(|a| {
        let mut a = a.try_borrow_mut().ok()?;
        let s = a.as_mut()?;
        let size = |r: &RECT| (r.right - r.left, r.bottom - r.top);
        if size(&row) != size(&s.row) {
            return Some(None);
        }
        let (dx, dy) = (row.left - s.row.left, row.top - s.row.top);
        s.row = row;
        let at = window::window_rect(s.window.hwnd());
        let moved = (dx, dy) != (0, 0);
        Some(Some(
            moved.then(|| (s.window.hwnd(), at.left + dx, at.top + dy)),
        ))
    });
    match to {
        Some(Some(Some((hwnd, x, y)))) => window::move_window_to(hwnd, x, y).is_ok(),
        Some(None) => false,
        _ => true,
    }
}

/// Closes the box; the filter stays as typed.
pub fn close() {
    let session = ACTIVE.with(|a| a.try_borrow_mut().ok()?.take());
    if let Some(s) = session {
        s.queue.push(Command::FenceFilterClosed(s.fence));
        drop(s.edit);
        drop(s.window);
    }
}
