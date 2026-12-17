//! Inline fence rename: a small activatable popup hosting an EDIT control placed over the fence
//! title (plan §5.12 activation model **b** — the fence itself stays `WS_EX_NOACTIVATE`).
//!
//! Enter commits, Esc cancels, losing focus commits.

use crate::commands::{Command, CommandQueue};
use pecofence_core::{FenceId, ItemId, TitleAlign};
use pecofence_platform::tooltip::Tooltip;
use pecofence_platform::window::{
    self, ClassOptions, MessageHandler, Window, WindowBuilder, WindowClass, style,
};
use pecofence_platform::{HWND, RECT, datepick, desktop, dwm, edit, monitors, msg, paint};
use pecofence_render::ColorF;
use std::cell::RefCell;

const RENAME_CLASS: &str = "PecoFence.Rename";
/// The popup's note to itself that its date and time picker lost the keyboard or closed its
/// calendar.
const PICKER_LEFT: u32 = msg::WM_APP + 1;

thread_local! {
    static ACTIVE: RefCell<Option<RenameSession>> = const { RefCell::new(None) };
    static CLASS: RefCell<Option<WindowClass>> = const { RefCell::new(None) };
}

/// What the popup renames.
#[derive(Clone, Copy, Debug)]
pub enum RenameTarget {
    Fence(FenceId),
    Item(ItemId),
    /// A plugin fence's one-line box: the fence and the row.
    PluginLine(FenceId, crate::fence_window::ScriptTarget),
}

struct RenameSession {
    /// The tip under the box that says why Enter did not take the name (`show_hint`); made
    /// when first needed. Before `window`: it goes first.
    hint: Option<Tooltip>,
    /// The box is a dark field (the tip under it is dark too).
    dark: bool,
    window: Window,
    edit: edit::EditControl,
    fence: FenceId,
    target: RenameTarget,
    queue: CommandQueue,
    committed: bool,
    /// An item's box: the frame around its edit (the fence title's edit fills its popup).
    item_box: Option<ItemBox>,
    /// A plugin's box of several lines was left with Ctrl+Enter: the plugin also gets `submit`.
    submit: bool,
    /// A plugin's box whose plugin listens to `input`: it hears the text as it is typed.
    live: bool,
    /// A plugin's number box: its least value, its greatest value and its step.
    number: Option<(f64, f64, f64)>,
    /// A plugin's date or time: Windows' picker stands over the box and holds the value
    /// (`true`: a time of day).
    picker: Option<(datepick::DatePicker, bool)>,
    /// A plugin's box: the field as the fence showed it when the box opened, and its ground's
    /// colour, and the field's corner radius in DIPs. The box is painted from them, so opening
    /// it changes only the accent line.
    ground: Option<(paint::ScreenCopy, u32, f32)>,
}

/// What the picker of a plugin's date or time opens with: a time of day or a day, the value
/// (None: no date) and the first and last day that can be chosen.
pub struct Pick {
    pub time: bool,
    pub at: Option<datepick::Moment>,
    pub min: Option<datepick::Moment>,
    pub max: Option<datepick::Moment>,
}

/// A plugin that listens hears its open box's text: not while the input method composes, nor
/// while a word it committed is arriving a character at a time (the text is not the user's
/// yet).
fn tell_typed() {
    ACTIVE.with(|a| {
        if let Ok(a) = a.try_borrow()
            && let Some(s) = a.as_ref()
            && let RenameTarget::PluginLine(fence, target) = s.target
            && s.live
            && !s.edit.composing()
        {
            let text = s.edit.text();
            s.queue.push(Command::PluginLineTyped {
                fence,
                target,
                text,
            });
        }
    });
}

/// The open number box, when the up or the down arrow is pressed: its value goes to the next
/// step that way and stays inside its least and greatest value, as a browser's arrows. False:
/// no number box is open.
fn step_number(up: bool) -> bool {
    let stepped = ACTIVE.with(|a| {
        let a = a.try_borrow().ok()?;
        let s = a.as_ref()?;
        let (min, max, step) = s.number?;
        // An empty box, or one that holds no number, starts from 0 (inside the two ends).
        let base = if min == f64::MIN { 0.0 } else { min };
        let typed: Option<f64> = s.edit.text().trim().parse().ok();
        let now = typed
            .filter(|n| n.is_finite())
            .unwrap_or(0.0)
            .clamp(min, max);
        let steps = (now - base) / step;
        let next = match up {
            true => (steps + 1e-9).floor() + 1.0,
            false => (steps - 1e-9).ceil() - 1.0,
        };
        let value = (base + next * step).clamp(min, max);
        s.edit
            .set_text(&pecofence_plugin_host::view::number_text(value));
        Some(())
    });
    if stepped.is_some() {
        tell_typed();
    }
    stepped.is_some()
}

/// Most lines the box of an icon's name grows to: the lines a selected icon's name unfolds to
/// (`fence_window`'s `MAX_UNFOLD_LINES`). A longer name scrolls inside the box.
const ITEM_BOX_MAX_LINES: i32 = 6;
/// Narrowest text area of an icon's name box in DIPs (the label of 48 px icons at the default
/// text size), so a smaller icon size still gets a box one can type in.
const ITEM_BOX_MIN_TEXT_DIP: f32 = 64.0;

/// How far the edit of an icon's name box reaches into the frame on each side, in DIPs: the
/// control (GDI text: whole-pixel advances, a font height rounded to a pixel) can lay a name
/// out a pixel or two wider than the label under the icon does (DirectWrite), so a name that
/// just fills its lines there took one line more in the box (「a1 新年活动安排与分工」 at
/// 150 %: two lines under the icon, three in the box). Two DIPs a side are 4, 6 and 6 px at
/// 100, 125 and 150 %. The box itself is no wider for it and the centred text stays where it
/// was. Part S of polish-rename.ps1 compares the lines of names and boxes.
const ITEM_BOX_SLACK_DIP: f32 = 2.0;

/// Where the edit sits in an item's rename box (pixels): `pad_x` in from the left and right
/// edges. An icon's name starts `pad_top` under the top edge and the box is as tall as its
/// lines (`line_h` each, at most `max_lines`) plus `pad_bottom`; a row's name (`max_lines`
/// 1) is one line centred in the box.
#[derive(Clone, Copy, Debug)]
struct ItemBox {
    /// Read by the tests only, since the edit has its own inset (`edit_x`).
    #[cfg_attr(not(test), allow(dead_code))]
    pad_x: i32,
    /// Where the edit itself starts and ends: `pad_x`, less `ITEM_BOX_SLACK_DIP` for an
    /// icon's name.
    edit_x: i32,
    pad_top: i32,
    pad_bottom: i32,
    line_h: i32,
    max_lines: i32,
    /// A title's one line: where its text stands in the box (an icon's name is always centred,
    /// a row's starts at the left).
    align: TitleAlign,
    /// A plugin's box of several lines: Enter starts a new line, the box keeps its height and
    /// scrolls (the note editor's control and keys).
    breaks: bool,
    /// A row's name box (list and details views) is as wide as the name it holds, as File
    /// Explorer's: the narrowest and the widest it may be in px, the widest being the name
    /// column. (0, 0): the box keeps the width it opened with.
    row_w: (i32, i32),
    /// A plugin's box whose text stays further from its right edge than from its left (its
    /// style's `paddingRight`: a button stands in its corner): how much further, in px.
    more_right: i32,
}

impl ItemBox {
    /// How wide the edit is in a box `w` px wide.
    fn edit_w(&self, w: i32) -> i32 {
        (w - 2 * self.edit_x - self.more_right).max(1)
    }
}

/// A fence title or a tab's caption as it is drawn (`FenceWindow::title_text_place`): `x` px
/// from the window's left edge to the start of its text, the height of its row in px, its
/// size in DIPs and its font (a theme's face, else the built-in one; the weight).
#[derive(Clone, Debug, PartialEq)]
pub struct TitlePlace {
    pub x: i32,
    pub row_h: i32,
    pub font_dip: f32,
    pub face: Option<String>,
    pub weight: i32,
    /// A centred or right-aligned single title: its alignment, where its text ends and the
    /// room it is aligned in (from, to), all in px from the window's left edge.
    pub aligned: Option<(TitleAlign, i32, (i32, i32))>,
}

/// The name box over a title: its screen rectangle and where its edit sits in it. The text
/// starts where the title's does, on a line in the middle of the title row, so the name does
/// not move when the box opens (it stood 4 px left of the title and 5 px above it, in a
/// 14 DIP regular font whatever the title's size and weight). `r` is the fence window.
/// A centred title's box is centred on the title's text and as wide as the title's room
/// allows on both sides; a right-aligned title's box ends where its text ends and reaches back
/// over the room. Their text is centred or right-aligned in the box, so the name stays where
/// it stood and grows as the title will.
fn title_box_place(r: RECT, dpi: u32, title: &TitlePlace) -> (RECT, ItemBox) {
    let scale = dpi.max(96) as f32 / 96.0;
    let px = |dip: f32| (dip * scale).round() as i32;
    // As an item's box: the 1 px border and 3 DIPs at the sides, the border and 1 DIP above,
    // 1 DIP and the 2 DIP accent line below.
    let (pad_x, pad_top, pad_bottom) = (px(3.0) + 1, px(1.0) + 1, px(3.0));
    let h = (pad_top + px(title.font_dip * 4.0 / 3.0) + pad_bottom).min(title.row_h);
    let top = r.top + (title.row_h - h) / 2;
    let (left, right, align) = match title.aligned {
        Some((TitleAlign::Center, end, (from, to))) => {
            // Twice the text's centre, so a half pixel is not lost.
            let c2 = title.x + end;
            let half = ((c2 - 2 * from).min(2 * to - c2) / 2).max(px(40.0));
            let left = r.left + (c2 - 2 * half) / 2 - pad_x;
            (left, left + 2 * half + 2 * pad_x, TitleAlign::Center)
        }
        Some((TitleAlign::Right, end, (from, _))) => {
            let right = r.left + end + pad_x;
            let left = (r.left + from - pad_x).min(right - px(80.0));
            (left, right, TitleAlign::Right)
        }
        _ => {
            let left = r.left + title.x - pad_x;
            // Up to the count and the chevron at the right, as before.
            (
                left,
                (r.right - px(44.0)).max(left + px(80.0)),
                TitleAlign::Left,
            )
        }
    };
    let rect = RECT {
        left,
        top,
        right,
        bottom: top + h,
    };
    let item_box = ItemBox {
        pad_x,
        edit_x: pad_x,
        pad_top,
        pad_bottom,
        line_h: 0,
        max_lines: 1,
        align,
        breaks: false,
        row_w: (0, 0),
        more_right: 0,
    };
    (rect, item_box)
}

/// Opens (or re-targets) the rename popup over `fence_hwnd`'s title bar, or over `row` (screen
/// rect of the tab's row in a left tab column). `title` is the title or tab caption the box
/// replaces, where the fence can say where its text is: the box then sits on that text, in its
/// font (a tab's box on its own tab; it opened at the left end of the row, over the first
/// tab; a row of the left tab column on the row's caption). `ink` is the colour the fence's
/// text is drawn in (see [`box_colors`]).
pub fn begin_inline_rename(
    fence_hwnd: HWND,
    fence: FenceId,
    current: String,
    row: Option<RECT>,
    title: Option<TitlePlace>,
    queue: CommandQueue,
    ink: ColorF,
) {
    let r = window::window_rect(fence_hwnd);
    let dpi = monitors::dpi_for_window(fence_hwnd).max(96);
    if let Some(title) = title {
        let (rect, item_box) = match row {
            // A row of the left tab column: the box sits on the row's caption (`title.x`
            // counts from the row's left edge) and ends with the row.
            Some(row) => {
                let (mut rect, item_box) = title_box_place(row, dpi, &title);
                rect.right = row.right.max(rect.left + (80.0 * dpi as f32 / 96.0) as i32);
                (rect, item_box)
            }
            None => title_box_place(r, dpi, &title),
        };
        // The built-in title faces: the Small optical size under 13 DIPs, as the title.
        let built_in = if title.font_dip < 13.0 {
            pecofence_platform::fonts::small_face()
        } else {
            pecofence_platform::fonts::text_face()
        };
        tracing::debug!(%fence, ?rect, ?title, "name box opens on the title's text");
        begin_rename_at(
            rect,
            dpi,
            title.font_dip,
            fence,
            RenameTarget::Fence(fence),
            current,
            None,
            Some((
                item_box,
                title.face.as_deref().unwrap_or(built_in),
                title.weight,
            )),
            queue,
            ink,
            None,
        );
        return;
    }
    let scale = dpi as f32 / 96.0;
    let h = (24.0 * scale) as i32;
    let rect = match row {
        Some(row) => {
            let top = (row.top + row.bottom - h) / 2;
            RECT {
                left: row.left,
                top,
                right: row.right,
                bottom: top + h,
            }
        }
        None => {
            let x = r.left + (8.0 * scale) as i32;
            let y = r.top + (4.0 * scale) as i32;
            let w = ((r.right - r.left) - (52.0 * scale) as i32).max((80.0 * scale) as i32);
            RECT {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            }
        }
    };
    begin_rename_at(
        rect,
        dpi,
        14.0,
        fence,
        RenameTarget::Fence(fence),
        current,
        None,
        None,
        queue,
        ink,
        None,
    );
}

/// A plugin fence's one-line box (`input: { type: "line" }`) over `rect` (screen px, the field
/// the fence draws), framed as an icon's name box: its edit has the keyboard and the input
/// method. Enter or a click elsewhere hands the text to the plugin, Esc keeps the old one.
/// `placeholder` shows grey while the box is empty; its text is `font_dip` tall (the fence's
/// 文字大小). A box of several lines (`type: "text"`, `lines` > 1) keys as the note editor:
/// Enter starts a new line; Esc, Ctrl+Enter and a click elsewhere hand the text over. It takes
/// at most `max` characters.
#[allow(clippy::too_many_arguments)]
pub fn begin_line_input(
    fence_hwnd: HWND,
    rect: RECT,
    at: (FenceId, crate::fence_window::ScriptTarget),
    (current, placeholder): (String, String),
    (lines, max): (usize, usize),
    queue: CommandQueue,
    ink: ColorF,
    font_dip: f32,
    (live, number, pick): (bool, Option<(f64, f64, f64)>, Option<Pick>),
    glass: bool,
    (more_right, over): (i32, Vec<RECT>),
) {
    let dpi = monitors::dpi_for_window(fence_hwnd).max(96);
    let px = |dip: f32| (dip * dpi as f32 / 96.0).round() as i32;
    // The text stands where the fence draws it: in from the field's sides, and several lines
    // under its top padding (the fence's paddings at its text size).
    use pecofence_render::fence_chrome::{FIELD_PAD_X, FIELD_PAD_Y, TOOL_TEXT_SIZES};
    let k = font_dip / TOOL_TEXT_SIZES[1];
    let side = px((FIELD_PAD_X * k).round());
    let pad = if lines > 1 {
        px((FIELD_PAD_Y * k).round())
    } else {
        0
    };
    // The field as it shows now: the box's frame, and its ground beside the text.
    let light_text = 0.2126 * ink.r + 0.7152 * ink.g + 0.0722 * ink.b > 0.5;
    let hover = pecofence_render::fence_chrome::field_hover_share(light_text, lines > 1);
    let ground = paint::ScreenCopy::take(rect).and_then(|copy| {
        let shown = copy.ground(side / 2)?;
        Some((
            copy,
            focused_ground(shown, hover, light_text),
            if glass { 8.0 } else { 4.0 },
        ))
    });
    let item_box = ItemBox {
        pad_x: side,
        edit_x: side,
        pad_top: pad,
        pad_bottom: pad,
        line_h: 0,
        max_lines: 1,
        align: TitleAlign::Left,
        breaks: lines > 1,
        row_w: (0, 0),
        more_right: (more_right - side).max(0),
    };
    let face = pecofence_platform::fonts::text_face();
    // The control breaks lines at "\r\n" only.
    let current = match lines {
        1 => current,
        _ => current.replace("\r\n", "\n").replace('\n', "\r\n"),
    };
    begin_rename_at(
        rect,
        dpi,
        font_dip,
        at.0,
        RenameTarget::PluginLine(at.0, at.1),
        current,
        None,
        Some((item_box, face, 400)),
        queue,
        ink,
        ground,
    );
    // In a borrow of its own: the calls below send the box messages whose handlers read the
    // session.
    ACTIVE.with(|a| {
        if let Some(s) = a.borrow_mut().as_mut() {
            (s.live, s.number) = (live, number);
            let size = (rect.right - rect.left, rect.bottom - rect.top);
            let (popup, font_of) = (s.window.hwnd(), s.edit.window());
            s.picker = pick.as_ref().and_then(|p| {
                let picker = datepick::DatePicker::create(popup, size, p.time, font_of, on_key);
                tracing::info!(time = p.time, value = ?p.at, min = ?p.min, max = ?p.max, made = picker.is_some(), "plugin fence: Windows' date and time picker stands over the box");
                Some((picker?, p.time))
            });
            // The box under the picker takes no click: a press in the picker's right half
            // went to it.
            if s.picker.is_some() {
                s.edit.set_bounds(0, 0, 0, 0);
            }
        }
    });
    // In a borrow of its own: the picker tells the popup what it is given, and the box under
    // it that it lost the keyboard.
    ACTIVE.with(|a| {
        if let Some((picker, _)) = a.borrow().as_ref().and_then(|s| s.picker.as_ref())
            && let Some(p) = &pick
        {
            picker.set_range(p.min, p.max);
            picker.set(p.at);
            picker.focus(!p.time);
        }
    });
    ACTIVE.with(|a| {
        if let Some(s) = a.borrow().as_ref() {
            // A button that stands in the box (its corner) stays: the editor's window leaves
            // it free, so that the fence shows it and takes its clicks.
            let all = RECT {
                left: 0,
                top: 0,
                right: rect.right - rect.left,
                bottom: rect.bottom - rect.top,
            };
            let holes: Vec<RECT> = (over.iter())
                .map(|r| RECT {
                    left: (r.left - rect.left).max(0),
                    top: (r.top - rect.top).max(0),
                    right: (r.right - rect.left).min(all.right),
                    bottom: (r.bottom - rect.top).min(all.bottom),
                })
                .filter(|r| r.right > r.left && r.bottom > r.top)
                .collect();
            let (edit_w, edit_h) = window::window_rect_size(s.edit.window());
            let (lay, margins) = s.edit.format_rect();
            tracing::info!(
                box_w = all.right,
                box_h = all.bottom,
                side,
                more_right,
                edit_w,
                edit_h,
                text_left = lay.left,
                text_right = lay.right,
                ?margins,
                "plugin fence: the box's editor and the edit in it (px)"
            );
            if !holes.is_empty() {
                let parts = (holes.iter()).fold(vec![all], |parts, hole| without(parts, *hole));
                tracing::info!(
                    left_free = holes.len(),
                    parts = parts.len(),
                    "plugin fence: the box's editor leaves the parts over it free"
                );
                pecofence_platform::window::set_window_region(s.window.hwnd(), Some(&parts));
            }
            s.edit.set_cue(&placeholder);
            s.edit.set_limit(max);
            if lines > 1 {
                // The caret after the text, as the note editor opens.
                s.edit.focus_at_end();
            }
        }
    });
}

/// The colours of a name box: the text in the colour of the name the box replaces (`ink`, as
/// the fence draws it: picked for the plate behind it, or 「文字颜色」 白色 / 黑色), on the field
/// that colour reads on. Light text gets the dark field, dark text the light one, whatever the
/// colour mode: in dark mode over a light wallpaper the names are dark on a light plate, and a
/// dark box was the one dark block in the fence. Returns whether the field is the dark one and
/// the text colour (a COLORREF, the ink's own alpha blended over the field).
pub(crate) fn box_colors(ink: ColorF) -> (bool, u32) {
    let dark = 0.2126 * ink.r + 0.7152 * ink.g + 0.0722 * ink.b > 0.5;
    (dark, ink_over(ink, edit::back_color(dark)))
}

/// The ground of a plugin's open box. `shown` (a COLORREF) is the colour its field shows
/// when it opens: the field under the pointer, which has `hover` more white over it than at
/// rest (`field_hover_share`). The ground is the field at rest: that white taken off again.
/// Where the text is light it stays there (a lighter box lost the plate's tint and read as
/// a flash); where the text is dark it is 2 L* lighter, so that the box that is typed in
/// stands out (measured on the screen that comes to about 3, the pointer's part being an
/// estimate).
fn focused_ground(shown: u32, hover: f32, light_text: bool) -> u32 {
    let [r, g, b, _] = shown.to_le_bytes();
    let rest =
        [r, g, b].map(|c| ((f32::from(c) - 255.0 * hover) / (1.0 - hover)).clamp(0.0, 255.0));
    let at = |part: f32| rest.map(|c| c + (255.0 - c) * part);
    let ground = match light_text {
        true => rest,
        // (In steps of a 400th of the way: fine enough near any colour.)
        false => (1..=400u16)
            .map(|step| at(f32::from(step) / 400.0))
            .find(|c| lstar(*c) - lstar(rest) >= 2.0)
            .unwrap_or(at(1.0)),
    };
    let [r, g, b] = ground.map(|c| c.round() as u8);
    u32::from_le_bytes([r, g, b, 0])
}

/// `parts` (rectangles that do not overlap) with `hole` cut out of them.
fn without(parts: Vec<RECT>, hole: RECT) -> Vec<RECT> {
    let mut out = Vec::with_capacity(parts.len() + 3);
    for p in parts {
        let cut = RECT {
            left: hole.left.max(p.left),
            top: hole.top.max(p.top),
            right: hole.right.min(p.right),
            bottom: hole.bottom.min(p.bottom),
        };
        if cut.right <= cut.left || cut.bottom <= cut.top {
            out.push(p);
            continue;
        }
        // Over the hole, under it, and at its left and right between those two.
        let bands = [
            RECT {
                bottom: cut.top,
                ..p
            },
            RECT {
                top: cut.bottom,
                ..p
            },
            RECT {
                top: cut.top,
                bottom: cut.bottom,
                right: cut.left,
                ..p
            },
            RECT {
                top: cut.top,
                bottom: cut.bottom,
                left: cut.right,
                ..p
            },
        ];
        out.extend(
            bands
                .into_iter()
                .filter(|r| r.right > r.left && r.bottom > r.top),
        );
    }
    out
}

/// CIE L* (0 to 100) of an sRGB colour given in 0 to 255.
fn lstar(rgb: [f32; 3]) -> f32 {
    let linear = |c: f32| match c / 255.0 {
        c if c <= 0.04045 => c / 12.92,
        c => ((c + 0.055) / 1.055).powf(2.4),
    };
    let y = 0.2126 * linear(rgb[0]) + 0.7152 * linear(rgb[1]) + 0.0722 * linear(rgb[2]);
    if y > 0.008856 {
        116.0 * y.cbrt() - 16.0
    } else {
        903.3 * y
    }
}

/// The colour (COLORREF) `ink` shows as on the ground `field` (COLORREF): its own alpha
/// blended over it.
fn ink_over(ink: ColorF, field: u32) -> u32 {
    let [r, g, b, _] = field.to_le_bytes();
    let over = |c: f32, field: u8| {
        let a = ink.a.clamp(0.0, 1.0);
        (c * 255.0 * a + field as f32 * (1.0 - a))
            .round()
            .clamp(0.0, 255.0) as u8
    };
    u32::from_le_bytes([over(ink.r, r), over(ink.g, g), over(ink.b, b), 0])
}

/// How much of an item's editing name the rename box selects (UTF-16 units): the stem only, so
/// typing replaces the name and keeps the extension (Explorer since Vista). `None` = everything:
/// folders, hidden extensions (`.lnk`, Explorer's "hide extensions"), leading-dot names.
pub fn rename_select_len(editing_name: &str, path: &str, is_folder: bool) -> Option<usize> {
    if is_folder {
        return None;
    }
    let ext = std::path::Path::new(path).extension()?.to_string_lossy();
    let suffix = format!(".{ext}");
    let lower = editing_name.to_lowercase();
    if !lower.ends_with(&suffix.to_lowercase()) || editing_name.len() <= suffix.len() {
        return None;
    }
    Some(editing_name.encode_utf16().count() - suffix.encode_utf16().count())
}

/// The extension hidden by the shell's display name must survive rename. Older item paths are
/// case-folded, so comparing them to the visible name must ignore case too; the suffix keeps
/// the file's own spelling (`.JPG`).
pub fn rename_hidden_suffix(display_name: &str, file_name: &str, is_folder: bool) -> String {
    if is_folder {
        return String::new();
    }
    let file_lower = file_name.to_lowercase();
    let display_lower = display_name.to_lowercase();
    file_lower
        .strip_prefix(&display_lower)
        .map(|tail| {
            file_name
                .get(file_name.len().saturating_sub(tail.len())..)
                .filter(|t| t.to_lowercase() == tail)
                .unwrap_or(tail)
                .to_string()
        })
        .unwrap_or_else(|| {
            std::path::Path::new(file_name)
                .extension()
                .map(|e| format!(".{}", e.to_string_lossy()))
                .unwrap_or_default()
        })
}

/// A name no file can have: empty once Win32 drops trailing dots and spaces, or holding a
/// reserved character or one of the 32 control characters Windows refuses (a NUL would end
/// the name early in the rename call). The DEL character (what Ctrl+Backspace typed into an
/// EDIT control) is refused as well: Windows would take it, and no one could see or type it.
pub fn invalid_file_name(name: &str) -> bool {
    let name = name.trim().trim_end_matches(['.', ' ']);
    name.is_empty() || has_reserved_char(name) || name.chars().any(|c| c < ' ' || c == '\u{7f}')
}

/// The characters Explorer refuses in a file name.
pub fn has_reserved_char(name: &str) -> bool {
    name.chars()
        .any(|c| matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
}

/// Opens the rename popup over an item's label rectangle (screen pixels), its text in the
/// names' own font: `font_face` at `font_dip` DIPs. `select_end` limits the initial selection
/// to the first N UTF-16 units (the stem); `None` selects everything.
///
/// `wrap_inset_dip` (the label's side inset inside its cell) is given for an icon's name,
/// centred under the icon: the box is centred too, wraps the name at the label's width like
/// the Windows desktop's and is as tall as the name's lines, growing and shrinking while the
/// user types. `None` is a list or details row: one line over the name column, `text_scale`
/// (`layout::row_text_scale`) taller with Windows' text size. `ink` is the colour the name is
/// drawn in (see [`box_colors`]).
#[allow(clippy::too_many_arguments)]
pub fn begin_item_rename(
    label_rect: RECT,
    dpi: u32,
    font_face: &str,
    font_dip: f32,
    text_scale: f32,
    fence: FenceId,
    item: ItemId,
    current: String,
    select_end: Option<usize>,
    wrap_inset_dip: Option<f32>,
    queue: CommandQueue,
    ink: ColorF,
) {
    let (r, item_box) = item_box_place(label_rect, dpi, font_dip, text_scale, wrap_inset_dip);
    begin_rename_at(
        r,
        dpi,
        font_dip,
        fence,
        RenameTarget::Item(item),
        current,
        select_end,
        Some((item_box, font_face, 400)),
        queue,
        ink,
        None,
    );
}

/// Screen rectangle of an item's rename box as it opens and where its edit sits in it
/// (`line_h` is filled in once the edit exists). See [`begin_item_rename`] for the arguments.
fn item_box_place(
    label_rect: RECT,
    dpi: u32,
    font_dip: f32,
    text_scale: f32,
    wrap_inset_dip: Option<f32>,
) -> (RECT, ItemBox) {
    let scale = dpi.max(96) as f32 / 96.0;
    let px = |dip: f32| (dip * scale).round() as i32;
    // Around the text: the 1 px border and 3 DIPs at the sides, the border and 1 DIP above,
    // 1 DIP and the 2 DIP accent line below.
    let (pad_x, pad_top, pad_bottom) = (px(3.0) + 1, px(1.0) + 1, px(3.0));
    let mut r = label_rect;
    let item_box = match wrap_inset_dip {
        Some(inset) => {
            let text_w =
                (r.right - r.left - 2 * px(inset)).max(px(ITEM_BOX_MIN_TEXT_DIP * text_scale));
            let w = text_w + 2 * pad_x;
            r.left = (r.left + r.right - w) / 2;
            r.right = r.left + w;
            // The first text line sits where the label's first line was. One line tall until
            // the edit says how many the name takes (`fit_item_box`).
            r.top -= pad_top;
            r.bottom = r.top + pad_top + px(font_dip * 4.0 / 3.0) + pad_bottom;
            ItemBox {
                pad_x,
                // Never onto the 1 px border.
                edit_x: (pad_x - px(ITEM_BOX_SLACK_DIP)).max(1),
                pad_top,
                pad_bottom,
                line_h: 0,
                max_lines: ITEM_BOX_MAX_LINES,
                align: TitleAlign::Center,
                breaks: false,
                row_w: (0, 0),
                more_right: 0,
            }
        }
        None => {
            let min_w = (96.0 * text_scale * scale) as i32;
            if r.right - r.left < min_w {
                let cx = (r.left + r.right) / 2;
                r.left = cx - min_w / 2;
                r.right = cx + min_w / 2;
            }
            r.bottom = r.top + (item_rename_h(text_scale) * scale) as i32;
            ItemBox {
                pad_x,
                edit_x: pad_x,
                pad_top: 0,
                pad_bottom: 0,
                line_h: 0,
                max_lines: 1,
                align: TitleAlign::Left,
                breaks: false,
                row_w: (min_w.min(r.right - r.left), r.right - r.left),
                more_right: 0,
            }
        }
    };
    (r, item_box)
}

/// Height of a row's rename box in DIPs (24 for the default 12 DIP names).
pub fn item_rename_h(text_scale: f32) -> f32 {
    (24.0 * text_scale).round()
}

/// Sizes an icon's name box to the lines its text takes now (the popup keeps its top edge and
/// width) and shows the text from its first line; a text with more lines than the box may
/// show keeps the caret in view instead. Rows keep their one line.
fn fit_item_box(window: &Window, ctl: &edit::EditControl, b: &ItemBox) {
    if b.max_lines <= 1 {
        // A row's name: the box is as wide as the name, with room for the caret and the next
        // letter, between its narrowest width and the name column (the list view's column is
        // the whole row: a box across the fence for a name of five letters).
        let (narrowest, widest) = b.row_w;
        if widest > 0 {
            let r = window.window_rect();
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let want =
                (ctl.text_width() + 2 * b.edit_x + ctl.line_height()).clamp(narrowest, widest);
            if want != w {
                tracing::debug!(
                    from = w,
                    to = want,
                    widest,
                    "row rename box follows its text"
                );
                let _ = window.set_bounds(r.left, r.top, want, h);
                ctl.set_bounds(b.edit_x, (h - b.line_h) / 2, want - 2 * b.edit_x, b.line_h);
                ctl.scroll_caret();
                paint::invalidate(window.hwnd());
            }
        }
        return;
    }
    let count = ctl.line_count();
    let lines = count.min(b.max_lines);
    let r = window.window_rect();
    let w = r.right - r.left;
    let h = b.pad_top + lines * b.line_h + b.pad_bottom;
    if h != r.bottom - r.top {
        tracing::debug!(
            lines = count,
            shown = lines,
            height = h,
            "item rename box resized"
        );
        let _ = window.set_bounds(r.left, r.top, w, h);
        ctl.set_bounds(b.edit_x, b.pad_top, b.edit_w(w), lines * b.line_h);
        paint::invalidate(window.hwnd());
    }
    if count <= b.max_lines {
        ctl.scroll_to_top();
    } else {
        ctl.scroll_caret();
    }
}

/// The frame of an item's box around its edit, a Fluent text box like the filter box's: the
/// edit's background, a 1 px border and the accent line of a focused box along the bottom.
fn paint_item_box(hwnd: HWND, dark: bool, dpi: u32) {
    let p = paint::Paint::begin(hwnd);
    let px = |dip: f32| (dip * dpi.max(96) as f32 / 96.0).round() as i32;
    let (w, h) = window::window_rect_size(hwnd);
    let back = edit::back_color(dark);
    let border = if dark { 0x0050_5050 } else { 0x00C8_C8C8 };
    let all = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    let accent = pecofence_platform::theme::accent_palette().map_or(0x00B8_5F00, |c| {
        let rgb = if dark { c.light2 } else { c.dark1 };
        u32::from_le_bytes([rgb[0], rgb[1], rgb[2], 0])
    });
    // A plugin's box: the field as the fence shows it (its frame and round corners), with its
    // own ground flat where the text was. `try_borrow`: a paint can come while the session is
    // being changed.
    let field = ACTIVE.with(|a| {
        let a = a.try_borrow().ok()?;
        let s = a.as_ref()?;
        let (copy, color, radius) = s.ground.as_ref()?;
        p.copy(copy);
        // The field keeps its frame as the screen shows it; inside it, the ground of the
        // box that is typed in.
        let d = px(2.0);
        p.fill(
            RECT {
                left: d,
                top: d,
                right: w - d,
                bottom: h - d,
            },
            *color,
        );
        Some(px(*radius / 2.0))
    });
    if field.is_none() {
        p.fill(all, back);
        p.round_rect(all, px(4.0), back, border);
    }
    // One focus mark for every box, of one line or of several, as WinUI's text box and
    // Fluent UI's Input and Textarea have it: the accent, 2 px, along the bottom edge inside
    // the round corners.
    let inset = field.unwrap_or(px(3.0));
    p.fill(
        RECT {
            left: inset,
            top: h - px(2.0),
            right: w - inset,
            bottom: h,
        },
        accent,
    );
}

#[allow(clippy::too_many_arguments)]
fn begin_rename_at(
    r: RECT,
    dpi: u32,
    font_dip: f32,
    fence: FenceId,
    target: RenameTarget,
    current: String,
    select_end: Option<usize>,
    item_box: Option<(ItemBox, &str, i32)>,
    queue: CommandQueue,
    ink: ColorF,
    ground: Option<(paint::ScreenCopy, u32, f32)>,
) {
    // An item's box edits its name in the names' own font (face, weight), a title's in the
    // title's.
    let font = item_box.map(|(_, face, weight)| (face, weight));
    let item_box = item_box.map(|(b, _, _)| b);
    end_active(false);
    CLASS.with(|c| {
        if c.borrow().is_none() {
            *c.borrow_mut() = WindowClass::register(RENAME_CLASS, ClassOptions::default()).ok();
        }
    });
    let (x, y, w, h) = (r.left, r.top, r.right - r.left, r.bottom - r.top);
    let (dark, text_color) = box_colors(ink);
    // On a plugin field's own ground the text keeps the ink it has in the fence.
    let text_color = ground.as_ref().map_or(text_color, |g| ink_over(ink, g.1));
    tracing::debug!(
        ?ink,
        dark_field = dark,
        text = format_args!("{text_color:06x}"),
        ground = ?ground.as_ref().map(|g| format!("{:06x}", g.1)),
        "name box takes the colour of the text it replaces, a plugin's box also its field's ground"
    );
    let framed = item_box.is_some();

    let handler: MessageHandler = Box::new(
        move |hwnd: HWND, message: u32, wparam: usize, lparam: isize| -> Option<isize> {
            // Whether a date or time picker stands over the box, has the keyboard, and has its
            // calendar dropped.
            let picker = || {
                ACTIVE.with(|a| {
                    let a = a.try_borrow().ok()?;
                    let (p, _) = a.as_ref()?.picker.as_ref()?;
                    Some((p.has_focus(), p.dropped()))
                })
            };
            match message {
                // (The box under a picker gave the keyboard to the picker.)
                msg::WM_COMMAND if msg::hi_u16(wparam) == edit::EN_KILLFOCUS => {
                    if picker().is_none() {
                        end_active(true);
                    }
                    Some(0)
                }
                // The picker lost the keyboard or closed its calendar: looked at when Windows
                // has settled who has the keyboard (a calendar opened with the mouse takes it
                // before the picker says that its calendar is dropped).
                datepick::WM_NOTIFY_MSG => {
                    use datepick::Note::{CloseUp, KillFocus};
                    if matches!(datepick::note(lparam), Some(KillFocus | CloseUp)) {
                        window::post_message(hwnd, PICKER_LEFT, 0, 0);
                    }
                    None
                }
                // It closes with its value when the keyboard went to another window.
                PICKER_LEFT => {
                    let state = picker();
                    tracing::debug!(
                        ?state,
                        "date and time picker lost the keyboard or closed its calendar: whether it has the keyboard, whether the calendar is dropped"
                    );
                    if state == Some((false, false)) {
                        end_active(true);
                    }
                    Some(0)
                }
                // The text changed: an icon's name box follows its lines, and the hint about
                // the last Enter goes.
                msg::WM_COMMAND if framed && msg::hi_u16(wparam) == edit::EN_CHANGE => {
                    // The tip is out of the session while it is taken down, as in `show_hint`:
                    // with Windows' animations off it goes at once, inside this call, and
                    // Windows then paints the box when it waits for a paint (after a key that
                    // replaced selected text); the paint asks the session for the colours.
                    // Held in the session meanwhile, that was a panic (0.4.0 to 0.5.5).
                    let tip = ACTIVE.with(|a| a.try_borrow_mut().ok()?.as_mut()?.hint.take());
                    if let Some(mut tip) = tip {
                        tip.hide();
                        ACTIVE.with(|a| {
                            if let Ok(mut a) = a.try_borrow_mut()
                                && let Some(s) = a.as_mut()
                            {
                                s.hint = Some(tip);
                            }
                        });
                    }
                    ACTIVE.with(|a| {
                        if let Ok(a) = a.try_borrow()
                            && let Some(s) = a.as_ref()
                            && let Some(b) = &s.item_box
                        {
                            fit_item_box(&s.window, &s.edit, b);
                        }
                    });
                    // A number box takes digits, a sign, a point and an exponent: what else
                    // was typed or pasted goes at once.
                    ACTIVE.with(|a| {
                        if let Ok(a) = a.try_borrow()
                            && let Some(s) = a.as_ref().filter(|s| s.number.is_some())
                            && !s.edit.composing()
                        {
                            let text = s.edit.text();
                            let kept = |c: &char| c.is_ascii_digit() || "+-.eE".contains(*c);
                            let clean: String = text.chars().filter(kept).collect();
                            if clean != text {
                                s.edit.set_text(&clean);
                            }
                        }
                    });
                    tell_typed();
                    Some(0)
                }
                edit::WM_CTLCOLOREDIT_MSG => {
                    ACTIVE.with(|a| a.borrow().as_ref().map(|s| s.edit.ctl_color(wparam)))
                }
                msg::WM_ERASEBKGND if framed => Some(1),
                msg::WM_PAINT if framed => {
                    paint_item_box(hwnd, dark, dpi);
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
        // Topmost: during Peek and Win+D the fences float in the topmost band, and a normal
        // popup would open behind its fence, seen only faintly through the glass (#99). The
        // popup closes as soon as it loses focus, so it never stays over another app.
        WindowBuilder::new(class)
            .title("rename")
            .style(style::POPUP | style::CLIPCHILDREN)
            .ex_style(style::EX_TOOLWINDOW | style::EX_TOPMOST)
            .bounds(x, y, w, h)
            .create(handler)
            .ok()
    });
    let Some(window) = created else { return };
    let ctl = match item_box {
        // A plugin's box of several lines: the note editor's control.
        Some(b) if b.breaks => edit::EditControl::create_multiline(
            window.hwnd(),
            b.edit_w(w),
            h - b.pad_top - b.pad_bottom,
            dpi,
            font_dip,
            0.0,
            &current,
            dark,
            on_key,
        ),
        // An icon's name: wraps, sized to its lines below.
        Some(b) if b.max_lines > 1 => edit::EditControl::create_wrapping(
            window.hwnd(),
            b.edit_w(w),
            h - b.pad_top - b.pad_bottom,
            dpi,
            font_dip,
            &current,
            dark,
            on_key,
        ),
        // A centred or right-aligned title: its text keeps that place in the box.
        Some(b) if b.align == TitleAlign::Center => edit::EditControl::create_centered(
            window.hwnd(),
            w,
            h,
            dpi,
            font_dip,
            &current,
            dark,
            on_key,
        ),
        Some(b) if b.align == TitleAlign::Right => edit::EditControl::create_right(
            window.hwnd(),
            w,
            h,
            dpi,
            font_dip,
            &current,
            dark,
            on_key,
        ),
        _ => edit::EditControl::create(window.hwnd(), w, h, dpi, font_dip, &current, dark, on_key),
    };
    let Ok(mut ctl) = ctl else {
        return;
    };
    ctl.set_text_color(text_color);
    if let Some((_, color, _)) = &ground {
        ctl.set_back_color(*color);
    }
    if let Some((face, weight)) = font {
        // A plugin's box stands over text drawn in grey-scale: its own text is smoothed so.
        match ground {
            Some(_) => ctl.set_font_grey(face, font_dip, dpi, weight),
            None => ctl.set_font_weight(face, font_dip, dpi, weight),
        }
        ctl.set_margins(0);
    }
    let item_box = item_box.map(|b| ItemBox {
        line_h: ctl.line_height(),
        ..b
    });
    if let Some(b) = &item_box {
        // Rounded as a Fluent text box; Windows draws the corners where it can (a GPU).
        let _ = dwm::set_corner_preference(window.hwnd(), dwm::CornerPreference::RoundSmall);
        if b.breaks {
            let text_h = h - b.pad_top - b.pad_bottom;
            // The control broke its lines when it was made, with the font it was made with,
            // and breaks them again when its size or its text changes, not when its font
            // does: a line near the box's width stood on two lines in the open box and on one
            // at rest. So it gets another width first, then its own.
            ctl.set_bounds(b.edit_x, b.pad_top, b.edit_w(w) + 1, text_h);
            ctl.set_bounds(b.edit_x, b.pad_top, b.edit_w(w), text_h);
        } else if b.max_lines > 1 {
            ctl.set_bounds(b.edit_x, b.pad_top, b.edit_w(w), b.line_h);
            fit_item_box(&window, &ctl, b);
        } else {
            // A row's name: one line, centred in the box, starting where the row's text does.
            ctl.set_bounds(b.edit_x, (h - b.line_h) / 2, b.edit_w(w), b.line_h);
        }
    }
    window::show_normal(window.hwnd());
    // Explorer may hold the foreground (a file 新建 on the desktop routed into a fence, feedback
    // #207): a plain switch is refused and the typed name went to Explorer's own hidden box.
    if !window::claim_foreground(window.hwnd()) {
        tracing::info!("name box shown without the keyboard: Windows refused the foreground");
    }
    match select_end {
        Some(n) => ctl.focus_and_select(0, n as i32),
        None => ctl.focus_and_select_all(),
    }
    if let Some(b) = &item_box {
        // The selection put the caret after the stem: the name still shows from its start.
        fit_item_box(&window, &ctl, b);
        // Also a name of more lines than the box holds: it opened on its last lines (the
        // caret's), with the start of the name out of sight. Typing brings the caret back.
        if b.max_lines > 1 {
            ctl.scroll_to_top();
        }
    }
    ACTIVE.with(|a| {
        *a.borrow_mut() = Some(RenameSession {
            hint: None,
            dark,
            window,
            edit: ctl,
            fence,
            target,
            queue,
            committed: false,
            item_box,
            submit: false,
            live: false,
            number: None,
            picker: None,
            ground,
        })
    });
    // Painted now and on screen before the caller takes the name off the icon or the title:
    // painted when the message loop was next idle, the box came one to two frames after the
    // name had gone. Windows shows a new window a frame after its first paint. A title's and
    // a plugin row's box wait for that frame here (16 ms at 60 Hz). An icon's box does not:
    // the App takes the name off the icon when a worker has seen the frame
    // (`notify_when_shown`). Waiting here held the UI thread for that long, 61 ms on the test
    // boxes, and the box showed two refreshes later than the name box of Windows' desktop.
    let shown = ACTIVE.with(|a| a.borrow().as_ref().map(|s| s.window.hwnd()));
    if let Some(hwnd) = shown {
        window::paint_now(hwnd);
        if !matches!(target, RenameTarget::Item(_)) {
            dwm::wait_for_frame();
        }
    }
}

/// Posts `WM_APP_NAME_BOX_SHOWN` to `control` once Windows has put the windows on screen
/// again, from a worker thread that waits for that frame: the name box painted just now is
/// on screen then.
pub fn notify_when_shown(control: HWND) {
    let control = control.0 as isize;
    let spawned = std::thread::Builder::new()
        .name("pecofence-name-box".into())
        .spawn(move || {
            dwm::wait_for_frame();
            window::post_message(
                HWND(control as *mut core::ffi::c_void),
                crate::commands::WM_APP_NAME_BOX_SHOWN,
                0,
                0,
            );
        });
    if let Err(error) = spawned {
        // No thread: the frame is waited for here, as before.
        tracing::warn!(%error, "name box: no worker to wait for its frame");
        dwm::wait_for_frame();
        window::post_message(
            HWND(control as *mut core::ffi::c_void),
            crate::commands::WM_APP_NAME_BOX_SHOWN,
            0,
            0,
        );
    }
}

fn on_key(vk: u32) -> bool {
    // A plugin's box of several lines: Enter is a new line, Ctrl+Enter and Esc end it as the
    // note editor's do.
    let breaks = ACTIVE.with(|a| {
        let a = a.borrow();
        a.as_ref()
            .and_then(|s| s.item_box)
            .is_some_and(|b| b.breaks)
    });
    if breaks {
        let ctrl = window::key_down(msg::VK_CONTROL);
        let ends = vk == msg::VK_ESCAPE || (vk == msg::VK_RETURN && ctrl);
        if ends {
            ACTIVE.with(|a| {
                if let Some(s) = a.borrow_mut().as_mut() {
                    s.submit = vk == msg::VK_RETURN;
                }
            });
            end_active(true);
        }
        return ends;
    }
    // A number box: the up and the down arrow step its value.
    if (vk == 0x26 || vk == 0x28) && step_number(vk == 0x26) {
        return true;
    }
    // Tab takes the name as Enter does (on Windows' desktop too); it did nothing.
    const VK_TAB: u32 = 0x09;
    match vk {
        k if k == msg::VK_RETURN || k == VK_TAB => {
            // Explorer keeps the editor open on a name with a reserved character; the App says
            // why. An emptied box commits as before (`rename_item_file` keeps the name then).
            let kept = ACTIVE.with(|a| {
                let a = a.borrow();
                let Some(s) = a.as_ref() else {
                    return false;
                };
                let RenameTarget::Item(item) = s.target else {
                    return false;
                };
                let name = s.edit.text().replace(['\r', '\n'], "");
                if has_reserved_char(&name) {
                    s.queue.push(Command::RenameItemInvalid);
                } else {
                    // The App looks at the name first: one another file has keeps the box
                    // open with the reason under it, any other closes it (`end_active`).
                    s.queue.push(Command::RenameItemEnter { item, name });
                }
                true
            });
            if !kept {
                end_active(true);
            }
            true
        }
        k if k == msg::VK_ESCAPE => {
            end_active(false);
            true
        }
        _ => false,
    }
}

/// Shows `text` in a tip under the open name box (why Enter did not take the name), where
/// the user is looking; it goes when the text changes or the box closes. False when no name
/// box is open.
pub fn show_hint(text: &str) -> bool {
    // The tip is out of the session while it is made and shown: showing it can let the name
    // box paint, and the paint asks the session for the box's colours.
    let taken = ACTIVE.with(|a| {
        let mut a = a.borrow_mut();
        let s = a.as_mut()?;
        Some((s.window.hwnd(), s.dark, s.hint.take()))
    });
    let Some((hwnd, dark, tip)) = taken else {
        return false;
    };
    let tip = tip.or_else(|| {
        Tooltip::create(hwnd, dark)
            .map_err(|e| tracing::warn!(error = %e, "name box: no window for its hint"))
            .ok()
    });
    let Some(mut tip) = tip else {
        return false;
    };
    let r = window::window_rect(hwnd);
    tip.show(text, r.left, r.bottom + 4, r.top - 4);
    tracing::debug!(at = ?(r.left, r.bottom + 4), "name box: hint shown under it");
    ACTIVE.with(|a| {
        if let Some(s) = a.borrow_mut().as_mut() {
            s.hint = Some(tip);
        }
    });
    true
}

/// The most UTF-16 units the name box of a file in a folder whose path is `folder_len` units
/// long may take, with `hidden_len` units of an extension that is not shown: 255 for the file
/// name and 259 for the whole path, as Explorer's name box stops (a longer name failed at Enter
/// with the system's error text, and the typed name was lost). `current_len`: the name the box
/// opens with. Where that is longer already than the path would leave, the file lives past 259
/// characters (long paths are on, or a program that knows them made it) and can be renamed
/// there: only the name's own 255 hold, where the box used to take one character.
pub fn name_limit(folder_len: usize, hidden_len: usize, current_len: usize) -> usize {
    let by_name = 255usize.saturating_sub(hidden_len).max(1);
    let by_path = 259usize
        .saturating_sub(folder_len + 1)
        .saturating_sub(hidden_len);
    if by_path < current_len {
        by_name
    } else {
        by_name.min(by_path).max(1)
    }
}

/// Puts `text` into the open name box in place of what it holds, the caret after it (a typed
/// name that comes back with the box).
pub fn set_active_text(text: &str) {
    // The control tells its owner about the change: nothing of the session is borrowed then.
    let edit = ACTIVE.with(|a| a.borrow().as_ref().map(|s| s.edit.handle()));
    if let Some(edit) = edit {
        edit.select(0, usize::MAX);
        edit.replace_selection(text);
    }
}

/// The open name box takes at most `units` UTF-16 units from here on (typing and pasting).
pub fn limit_active(units: usize) {
    ACTIVE.with(|a| {
        if let Some(s) = a.borrow().as_ref() {
            s.edit.set_limit(units);
            tracing::debug!(units, "name box: longest name it takes");
        }
    });
}

/// The text in the open name box of `item` now, without line breaks; None when that icon's
/// name box is not the one that is open.
pub fn active_item_text(item: ItemId) -> Option<String> {
    ACTIVE.with(|a| {
        let a = a.borrow();
        let s = a.as_ref()?;
        matches!(s.target, RenameTarget::Item(i) if i == item)
            .then(|| s.edit.text().replace(['\r', '\n'], ""))
    })
}

/// What the open rename popup targets, if one is open.
pub fn active_target() -> Option<RenameTarget> {
    ACTIVE.with(|a| a.borrow().as_ref().map(|s| s.target))
}

/// The fence that owns the open rename popup, if one is open.
pub fn active_fence() -> Option<FenceId> {
    ACTIVE
        .try_with(|a| a.try_borrow().ok()?.as_ref().map(|s| s.fence))
        .ok()
        .flatten()
}

/// Finishes the active session (if any). `commit` pushes the new title or item name.
pub fn end_active(commit: bool) {
    // `try_with`: when the app quits with a name box open, the box is destroyed while the
    // thread-local is torn down, and its EN_KILLFOCUS comes back here (a panic at exit before).
    let session = ACTIVE.try_with(|a| a.borrow_mut().take()).ok().flatten();
    if let Some(mut s) = session {
        // Closed by its own keys (Enter, Esc), not by a click elsewhere: the keyboard is still
        // here and goes on to the fence below. Read before the popup is destroyed.
        let had_keyboard = desktop::foreground_window() == s.window.hwnd();
        if commit && !s.committed {
            s.committed = true;
            // A picker's value as HTML writes it: a day, no day, a time of day.
            let text = match s.picker.as_ref().map(|(p, time)| (p.get(), *time)) {
                Some((Some([_, _, _, h, m]), true)) => format!("{h:02}:{m:02}"),
                Some((Some([y, m, d, ..]), false)) => format!("{y:04}-{m:02}-{d:02}"),
                Some((None, _)) => String::new(),
                None => s.edit.text(),
            };
            match s.target {
                RenameTarget::Fence(fence) => {
                    s.queue.push(Command::RenameFence { fence, title: text })
                }
                RenameTarget::Item(item) => {
                    // The wrapping box takes pasted text as it comes: a line break is no
                    // part of a file name.
                    let name = text.replace(['\r', '\n'], "");
                    s.queue.push(Command::RenameItemCommit {
                        item,
                        name,
                        restore_focus: had_keyboard.then_some(s.fence),
                    })
                }
                RenameTarget::PluginLine(fence, target) => {
                    let text = match s.item_box.is_some_and(|b| b.breaks) {
                        true => text.replace("\r\n", "\n"),
                        false => text.replace(['\r', '\n'], " "),
                    };
                    s.queue.push(Command::PluginLineClosed {
                        fence,
                        target,
                        text: Some(text),
                        submit: s.submit,
                    })
                }
            }
        } else {
            match s.target {
                RenameTarget::Item(item) => {
                    s.queue.push(Command::ItemRenameCancelled {
                        fence: s.fence,
                        item,
                        restore_focus: had_keyboard,
                    });
                }
                RenameTarget::PluginLine(fence, target) => {
                    s.queue.push(Command::PluginLineClosed {
                        fence,
                        target,
                        text: None,
                        submit: false,
                    });
                    s.queue.push(Command::RedrawAll);
                }
                RenameTarget::Fence(_) => {
                    s.queue.push(Command::RedrawAll);
                }
            }
        }
        match s.target {
            RenameTarget::Fence(fence) | RenameTarget::PluginLine(fence, _) => {
                tracing::debug!(%fence, commit, had_keyboard, "fence name box closed");
                if had_keyboard {
                    s.queue.push(Command::FocusFence(fence));
                }
            }
            RenameTarget::Item(item) => {
                tracing::debug!(
                    fence = %s.fence,
                    %item,
                    commit,
                    had_keyboard,
                    "item name box closed"
                );
            }
        }
        drop(s.edit);
        drop(s.window);
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ITEM_BOX_MAX_LINES, TitlePlace, box_colors, focused_ground, has_reserved_char,
        invalid_file_name, item_box_place, lstar, rename_hidden_suffix, rename_select_len,
        title_box_place, without,
    };
    use pecofence_core::TitleAlign;
    use pecofence_platform::RECT;

    #[test]
    fn a_plugins_open_box_has_its_fields_ground_at_rest_and_is_never_a_flash() {
        let l = |c: u32| {
            let [r, g, b, _] = c.to_le_bytes();
            lstar([r, g, b].map(f32::from))
        };
        // A field at rest with `hover` of white over it, as the screen shows it under the
        // pointer (COLORREF: 0x00BBGGRR).
        let hovered = |rest: u32, hover: f32| {
            let [r, g, b, _] = rest.to_le_bytes();
            let [r, g, b] =
                [r, g, b].map(|c| (f32::from(c) + (255.0 - f32::from(c)) * hover).round() as u8);
            u32::from_le_bytes([r, g, b, 0])
        };
        // Light text: the open box is the field at rest, with the plate's tint (not lighter;
        // at most 1 L* off by the rounding to whole levels).
        for rest in [0x0031_2622u32, 0x0048_3A30, 0x0070_5848] {
            let ground = focused_ground(hovered(rest, 0.033), 0.033, true);
            assert!(
                (l(ground) - l(rest)).abs() <= 1.0,
                "{rest:08X}: {ground:08X}"
            );
            let [r, _, b, _] = ground.to_le_bytes();
            assert!(b > r, "the tint stays: {ground:08X}");
        }
        // Dark text: about 2 L* lighter than at rest, never 3.
        for rest in [0x00C8_B4A0u32, 0x00E6_D8CC, 0x00A0_9080] {
            let lift = l(focused_ground(hovered(rest, 0.16), 0.16, false)) - l(rest);
            assert!((1.0..3.0).contains(&lift), "{rest:08X}: {lift} L*");
        }
    }

    #[test]
    fn the_editors_window_leaves_a_part_over_its_box_free() {
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let area = |parts: &[RECT]| -> i32 {
            (parts.iter())
                .map(|r| (r.right - r.left) * (r.bottom - r.top))
                .sum()
        };
        // A button of 24 in the top right corner of a box of 260 by 126, 4 in.
        let parts = without(vec![rect(0, 0, 260, 126)], rect(232, 4, 256, 28));
        assert_eq!(area(&parts), 260 * 126 - 24 * 24);
        assert!(
            (parts.iter()).all(|p| p.right <= 232 || p.left >= 256 || p.bottom <= 4 || p.top >= 28)
        );
        // A part beside the box cuts nothing.
        assert_eq!(
            without(vec![rect(0, 0, 10, 10)], rect(20, 0, 30, 10)).len(),
            1
        );
    }
    use pecofence_render::{Image, Theme};

    /// The name box follows the text it replaces: in dark mode over a light wallpaper the
    /// names are dark on a light plate and so is the box; in light mode over a dark one both
    /// are light on dark. Where the mode's own text is kept, so are the box's old colours.
    #[test]
    fn the_name_box_takes_the_colour_of_the_text_it_replaces() {
        // The modes' own text: the colours the box always had (COLORREFs, 0x00BBGGRR).
        assert_eq!(box_colors(Theme::dark().text_primary), (true, 0x00FF_FFFF));
        assert_eq!(
            box_colors(Theme::light().text_primary),
            (false, 0x001B_1B1B)
        );
        // Fluent, text picked from the plate: a plain wallpaper as the fence gets it.
        let crop = |theme: &Theme, grey: u8| {
            let mut image = Image::solid(32, 24, [grey; 3]);
            let m = theme.acrylic_tint();
            image.tint(m.color, m.luminosity_opacity, m.noise, m.chroma);
            image
        };
        let dark = Theme::dark();
        let on_light = dark.over_acrylic(&crop(&dark, 238), 1.0, None, None);
        assert_eq!(box_colors(on_light.text_primary), (false, 0x001B_1B1B));
        let light = Theme::light();
        let on_dark = light.over_acrylic(&crop(&light, 20), 1.0, None, None);
        assert_eq!(box_colors(on_dark.text_primary), (true, 0x00FF_FFFF));
        // Liquid Glass: its navy text on the light field, in both modes.
        for mode in [Theme::dark(), Theme::light()] {
            let glass = mode.with_liquid_glass();
            let picked = glass.over_glass(&Image::solid(16, 16, [238; 3]));
            assert_eq!(box_colors(picked.text_primary), (false, 0x0036_2013));
            let picked = glass.over_glass(&Image::solid(16, 16, [20; 3]));
            assert_eq!(box_colors(picked.text_primary), (true, 0x00FF_FFFF));
        }
        // 「文字颜色」 白色 on a light plate, 黑色 on a dark one: the box goes with the text.
        use pecofence_core::LabelColor;
        let white = on_light.with_label_color(LabelColor::White);
        assert_eq!(box_colors(white.text_primary), (true, 0x00FF_FFFF));
        let black = on_dark.with_label_color(LabelColor::Black);
        assert_eq!(box_colors(black.text_primary), (false, 0x001B_1B1B));
    }

    /// An icon's name box is centred under the icon, as wide as the label's text plus its
    /// frame (inside the cell at the default icon size), with its first line where the label's
    /// was; a row's box keeps the name column and one line.
    /// The name box of a fence: its text starts at the title's x (16 DIPs, more behind an
    /// icon) and its one line is in the middle of the 36 DIP title row, at 100 % and 150 %.
    /// It was a 24 DIP box 8 DIPs from the left and 4 from the top, its text 4 px left of the
    /// title's and 5 px above it.
    #[test]
    fn a_fences_name_box_sits_on_the_title_text() {
        let fence = RECT {
            left: 8,
            top: 8,
            right: 308,
            bottom: 248,
        };
        let title = |x: i32, row_h: i32, font_dip: f32| TitlePlace {
            x,
            row_h,
            font_dip,
            face: None,
            weight: 600,
            aligned: None,
        };
        let (r, b) = title_box_place(fence, 96, &title(16, 36, 14.0));
        // Text at box.left + edit_x: the title's 8 + 16.
        assert_eq!(r.left + b.edit_x, 24);
        assert_eq!(
            (r.top, r.bottom),
            (14, 38),
            "24 px box in the middle of 8..44"
        );
        assert_eq!(r.right, 308 - 44);
        assert_eq!(b.max_lines, 1);
        let big = RECT {
            left: 12,
            top: 12,
            right: 462,
            bottom: 372,
        };
        let (r, b) = title_box_place(big, 144, &title(24, 54, 18.0));
        assert_eq!(r.left + b.edit_x, 36);
        assert_eq!(
            r.top - 12,
            12 + 54 - r.bottom,
            "the same room above and below"
        );
        assert!(r.bottom - r.top <= 54);
        // A centred title (text 120..180 in a room 16..260 of a 300 px fence): the box is
        // centred on the text and takes the room the nearer end leaves on both sides.
        let centred = TitlePlace {
            aligned: Some((TitleAlign::Center, 180, (16, 260))),
            ..title(120, 36, 14.0)
        };
        let (r, b) = title_box_place(fence, 96, &centred);
        assert_eq!((r.left + r.right) / 2, 8 + 150, "centred on the text");
        assert_eq!(r.right - b.edit_x, 8 + 260, "up to the end of the room");
        assert_eq!(b.align, TitleAlign::Center);
        // Right-aligned (text 200..260): the box ends where the text ends and reaches back.
        let right = TitlePlace {
            aligned: Some((TitleAlign::Right, 260, (16, 260))),
            ..title(200, 36, 14.0)
        };
        let (r, b) = title_box_place(fence, 96, &right);
        assert_eq!(
            r.right - b.edit_x,
            8 + 260,
            "the text ends where the title's did"
        );
        assert_eq!(r.left + b.edit_x, 8 + 16);
        assert_eq!(b.align, TitleAlign::Right);
    }

    #[test]
    fn an_icons_name_box_is_centred_and_stays_in_its_cell() {
        // The label area of a 48 px icon's cell at 100 %: the cell's 80 px, 8 px inset.
        let label = RECT {
            left: 300,
            top: 220,
            right: 380,
            bottom: 252,
        };
        let (r, b) = item_box_place(label, 96, 12.0, 1.0, Some(8.0));
        assert_eq!(
            (r.left, r.right),
            (304, 376),
            "64 px of text, 4 px frame each side"
        );
        assert!(r.left >= label.left && r.right <= label.right);
        // The edit reaches into the frame (never onto the border): the name gets more room
        // than its label had, in a box that is no wider.
        assert!(b.edit_x >= 1 && b.edit_x < b.pad_x);
        assert!(r.right - r.left - 2 * b.edit_x > 64);
        assert_eq!(
            r.top + b.pad_top,
            label.top,
            "first line where the label's was"
        );
        assert_eq!(
            r.bottom - r.top,
            b.pad_top + 16 + b.pad_bottom,
            "one line to start"
        );
        assert_eq!(b.max_lines, ITEM_BOX_MAX_LINES);
        // 150 %: everything scales, still centred on the cell.
        let label = RECT {
            left: 450,
            top: 330,
            right: 570,
            bottom: 378,
        };
        let (r, b) = item_box_place(label, 144, 12.0, 1.0, Some(8.0));
        assert_eq!(r.left + r.right, label.left + label.right);
        assert_eq!(r.right - r.left, 96 + 2 * b.pad_x);
        assert!(r.left >= label.left && r.right <= label.right);
        // A 32 px icon's narrower cell still gets 64 px of text to type in.
        let small = RECT {
            left: 300,
            top: 220,
            right: 364,
            bottom: 252,
        };
        let (r, b) = item_box_place(small, 96, 12.0, 1.0, Some(8.0));
        assert_eq!(r.right - r.left, 64 + 2 * b.pad_x);
        assert_eq!(r.left + r.right, small.left + small.right);
        // A row: the name column as given, one line, 24 px high.
        let row = RECT {
            left: 332,
            top: 162,
            right: 712,
            bottom: 190,
        };
        let (r, b) = item_box_place(row, 96, 12.0, 1.0, None);
        assert_eq!((r.left, r.right, r.top, r.bottom), (332, 712, 162, 186));
        assert_eq!(b.max_lines, 1);
        assert_eq!(
            b.edit_x, b.pad_x,
            "a row's text starts where the row's does"
        );
        // A narrow name column still gets the 96 px minimum, centred.
        let narrow = RECT {
            left: 400,
            top: 162,
            right: 440,
            bottom: 190,
        };
        let (r, _) = item_box_place(narrow, 96, 12.0, 1.0, None);
        assert_eq!((r.left, r.right), (372, 468));
    }

    #[test]
    fn the_name_box_stops_where_the_path_is_full() {
        // A file on the desktop (C:\Users\pf\Desktop, 19) with a hidden .txt: 259 - 20 - 4.
        assert_eq!(super::name_limit(19, 4, 8), 235);
        // A short folder: the file name's own 255, less the hidden extension.
        assert_eq!(super::name_limit(2, 4, 8), 251);
        assert_eq!(super::name_limit(2, 0, 8), 255);
        // A deep folder that the name still fits: what the path leaves.
        assert_eq!(super::name_limit(250, 4, 3), 4);
    }

    #[test]
    fn a_file_past_the_longest_path_keeps_a_name_box_that_takes_a_name() {
        // The folder alone is longer than 259: the box took one character, so the file could
        // not be renamed in a fence at all (File Explorer renames it).
        assert_eq!(super::name_limit(300, 4, 12), 251);
        assert_eq!(super::name_limit(300, 0, 12), 255);
        // The folder fits, the name it has does not: the same.
        assert_eq!(super::name_limit(250, 4, 12), 251);
    }

    #[test]
    fn names_no_file_can_have_are_invalid() {
        assert!(invalid_file_name(""));
        assert!(invalid_file_name("   "));
        assert!(invalid_file_name("..."));
        assert!(invalid_file_name("bad:name"));
        assert!(invalid_file_name("a/b"));
        assert!(invalid_file_name("what?"));
        assert!(invalid_file_name("note.txt\0junk"));
        assert!(invalid_file_name("a\tb"));
        assert!(invalid_file_name("abc def\u{7f}"));
        assert!(!invalid_file_name("note"));
        assert!(!invalid_file_name("report.txt"));
        // Trailing dots and spaces are dropped by Win32, not refused.
        assert!(!invalid_file_name("note. "));
        // The editor's Enter only holds back reserved characters: an emptied box commits.
        assert!(has_reserved_char("bad:name"));
        assert!(has_reserved_char("a|b"));
        assert!(!has_reserved_char(""));
        assert!(!has_reserved_char("..."));
        assert!(!has_reserved_char("note"));
    }

    #[test]
    fn rename_keeps_only_hidden_extensions_despite_case_folded_paths() {
        assert_eq!(rename_hidden_suffix("Report.TXT", "report.txt", false), "");
        assert_eq!(rename_hidden_suffix("Report", "report.txt", false), ".txt");
        assert_eq!(
            rename_hidden_suffix("Shortcut", "shortcut.lnk", false),
            ".lnk"
        );
        assert_eq!(rename_hidden_suffix("Docs.Backup", "docs.backup", true), "");
        assert_eq!(rename_hidden_suffix("报告.PDF", "报告.pdf", false), "");
        // Feedback #25: the hidden extension keeps its case on disk.
        assert_eq!(rename_hidden_suffix("ABC", "ABC.ZIP", false), ".ZIP");
        assert_eq!(rename_hidden_suffix("abc", "ABC.Zip", false), ".Zip");
    }

    #[test]
    fn rename_selects_the_stem_only_when_the_extension_is_shown() {
        assert_eq!(
            rename_select_len("report.pdf", r"C:\d\report.pdf", false),
            Some(6)
        );
        assert_eq!(
            rename_select_len("archive.tar.gz", r"C:\d\archive.tar.gz", false),
            Some(11)
        );
        // Explorer hides `.lnk`: the editing name has no extension to keep.
        assert_eq!(
            rename_select_len("Shortcut", r"C:\d\Shortcut.lnk", false),
            None
        );
        // Leading-dot names have no extension (Rust and Explorer agree).
        assert_eq!(rename_select_len(".bashrc", r"C:\d\.bashrc", false), None);
        assert_eq!(rename_select_len("Docs", r"C:\d\Docs", true), None);
        // Non-ASCII stems count UTF-16 units.
        assert_eq!(
            rename_select_len("报告.docx", r"C:\d\报告.docx", false),
            Some(2)
        );
    }
}
