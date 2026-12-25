//! A drop-down's list as a window of PecoFence's own: a layered popup whose picture the caller
//! draws (round corners on every PC, the rows' text as the field's), with the pointer, the
//! keys and the closing of a menu. [`run`] shows it and waits for the user, as a menu's
//! `TrackPopupMenu` does: it runs its own message loop, so the caller holds no borrow that a
//! message of another window needs.

use crate::bindings::*;
use crate::layered::LayeredImage;
use crate::window::{self, ClassOptions, MessageHandler, WindowBuilder, WindowClass, style};
use std::cell::RefCell;
use std::rc::Rc;

/// The window class of the list (the desktop steps find the list by it).
pub const LIST_CLASS: &str = "PecoFence.List";

/// The list's pictures, premultiplied BGRA, top-down: `frame` is the whole window, the list
/// (`width` wide, `pad` rows over and under `visible` rows of `row_h`) with its ground and
/// outline and `margin` pixels round it for its shadow; `rows`, `rows_hover` and `rows_keys`
/// hold every row of the list one under the other (`width` wide, `row_h` each) on a clear
/// ground, as it is at rest, under the pointer and as the row the keys stand on.
pub struct ListPictures {
    pub width: i32,
    pub row_h: i32,
    pub pad: i32,
    pub margin: i32,
    pub visible: usize,
    pub frame: Vec<u8>,
    pub rows: Vec<u8>,
    pub rows_hover: Vec<u8>,
    pub rows_keys: Vec<u8>,
}

/// Where a list of `count` rows opens for the field `field` (screen px): its left top corner
/// and how many rows show. Under the field when all its rows fit the work area there, else
/// on the side with more room (over the field when the list would leave the work area at the
/// bottom); a list longer than the room scrolls.
pub fn place(field: RECT, row_h: i32, pad: i32, count: usize) -> ((i32, i32), usize) {
    let monitor =
        crate::monitors::query(crate::monitors::monitor_from_point(field.left, field.top));
    let work = monitor.map_or(
        RECT {
            left: i32::MIN / 2,
            top: i32::MIN / 2,
            right: i32::MAX / 2,
            bottom: i32::MAX / 2,
        },
        |m| m.work_area,
    );
    let gap = 2;
    let fits = |room: i32| ((room - 2 * pad - gap) / row_h.max(1)).max(1) as usize;
    let (below, above) = (fits(work.bottom - field.bottom), fits(field.top - work.top));
    if below >= count || below >= above {
        ((field.left, field.bottom + gap), count.min(below))
    } else {
        let visible = count.min(above);
        let height = visible as i32 * row_h + 2 * pad;
        ((field.left, field.top - gap - height), visible)
    }
}

struct State {
    /// The row under the pointer or the keys' row (`keys`: the keys moved to it last), the
    /// first row shown, and how it ended (the row chosen, or none).
    hover: Option<usize>,
    keys: bool,
    first: usize,
    done: Option<Option<usize>>,
    /// Where the pointer was seen last: only a pointer that moved takes the row from the
    /// keys (Windows also sends a move when a window under the pointer changes).
    point: Option<(i32, i32)>,
}

/// The picture of the window: the frame with the rows from `first` on over it, the row
/// `hover` as it is under the pointer, or with `keys` as the keys' row.
fn compose(p: &ListPictures, first: usize, hover: Option<usize>, keys: bool) -> Vec<u8> {
    let mut out = p.frame.clone();
    let line = (p.width * 4) as usize;
    let stride = ((p.width + 2 * p.margin) * 4) as usize;
    let (row_h, margin) = (p.row_h as usize, p.margin as usize);
    for v in 0..p.visible {
        let row = first + v;
        let from = match (hover == Some(row), keys) {
            (true, true) => &p.rows_keys,
            (true, false) => &p.rows_hover,
            _ => &p.rows,
        };
        for y in 0..row_h {
            let at = (margin + p.pad as usize + v * row_h + y) * stride + margin * 4;
            let (Some(src), Some(dst)) = (
                from.get((row * row_h + y) * line..(row * row_h + y + 1) * line),
                out.get_mut(at..at + line),
            ) else {
                continue;
            };
            // Premultiplied "over".
            for (d, s) in dst
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(src.as_chunks::<4>().0)
            {
                let keep = 255 - u32::from(s[3]);
                for i in 0..4 {
                    d[i] = (u32::from(s[i]) + (u32::from(d[i]) * keep + 127) / 255).min(255) as u8;
                }
            }
        }
    }
    out
}

/// Shows the list with its left top corner at `at` (screen px) and waits until the user
/// chooses a row or leaves: the row's place in the list, None when it closed without a
/// choice. `labels` are the rows' texts (a typed letter goes to the next row that starts
/// with it), `enabled` says which rows can be chosen, `chosen` is the row the list opens on.
pub fn run(
    at: (i32, i32),
    pictures: &ListPictures,
    labels: &[String],
    enabled: &[bool],
    chosen: Option<usize>,
) -> Option<usize> {
    thread_local! {
        static CLASS: RefCell<Option<WindowClass>> = const { RefCell::new(None) };
    }
    let count = labels.len();
    if count == 0 {
        return None;
    }
    let visible = pictures.visible.min(count).max(1);
    let height = visible as i32 * pictures.row_h + 2 * pictures.pad;
    // The list opens with the chosen row in sight.
    let first = chosen.map_or(0, |c| {
        (c + 1)
            .saturating_sub(visible)
            .min(count - visible.min(count))
    });
    let state = Rc::new(RefCell::new(State {
        hover: chosen,
        keys: false,
        first,
        done: None,
        point: None,
    }));
    let can = |row: usize| enabled.get(row).copied().unwrap_or(false);
    let (row_h, pad, width) = (pictures.row_h, pictures.pad, pictures.width);
    // The window is the list and its shadow's room round it.
    let margin = pictures.margin;
    // The row at a point of the window, when the point is on one.
    let row_at = move |first: usize, x: i32, y: i32| {
        let inside = x >= 0 && x < width && y >= pad && y < pad + visible as i32 * row_h;
        inside
            .then(|| first + ((y - pad) / row_h.max(1)) as usize)
            .filter(|r| *r < count)
    };
    let handler: MessageHandler = {
        let state = state.clone();
        let enabled: Vec<bool> = (0..count).map(can).collect();
        let labels: Vec<String> = labels.iter().map(|l| l.to_lowercase()).collect();
        Box::new(
            move |_hwnd: HWND, message: u32, wparam: usize, lparam: isize| -> Option<isize> {
                let mut s = state.try_borrow_mut().ok()?;
                let can = |row: usize| enabled.get(row).copied().unwrap_or(false);
                // The next row from `from` on, `step` at a time, that can be chosen.
                let next = |from: Option<usize>, forward: bool| {
                    let mut at = from;
                    for _ in 0..count {
                        at = Some(match (at, forward) {
                            (None, true) => 0,
                            (None, false) => count - 1,
                            (Some(a), true) => (a + 1).min(count - 1),
                            (Some(a), false) => a.saturating_sub(1),
                        });
                        if at.is_some_and(can) {
                            return at;
                        }
                    }
                    from
                };
                // (A point of the list, not of its shadow's room.)
                let (x, y) = (
                    crate::msg::lo_i16(lparam) - margin,
                    crate::msg::hi_i16(lparam) - margin,
                );
                match message {
                    crate::msg::WM_MOUSEMOVE => {
                        let moved = s.point.replace((x, y)).is_some_and(|p| p != (x, y));
                        if let (true, Some(row)) =
                            (moved, row_at(s.first, x, y).filter(|r| can(*r)))
                        {
                            (s.hover, s.keys) = (Some(row), false);
                        }
                        Some(0)
                    }
                    // A press outside the list ends it, as a menu's does; a release on a row
                    // chooses it.
                    crate::msg::WM_LBUTTONDOWN
                    | crate::msg::WM_RBUTTONDOWN
                    | crate::msg::WM_MBUTTONDOWN => {
                        let on = x >= 0 && x < width && y >= 0 && y < height;
                        if !on {
                            s.done = Some(None);
                        }
                        Some(0)
                    }
                    crate::msg::WM_LBUTTONUP => {
                        if let Some(row) = row_at(s.first, x, y).filter(|r| can(*r)) {
                            s.done = Some(Some(row));
                        }
                        Some(0)
                    }
                    crate::msg::WM_MOUSEWHEEL => {
                        let notches = (wparam >> 16) as u16 as i16 as i32 / crate::msg::WHEEL_DELTA;
                        let most = count - visible.min(count);
                        s.first = (s.first as i32 - 3 * notches).clamp(0, most as i32) as usize;
                        Some(0)
                    }
                    crate::msg::WM_KEYDOWN => {
                        // Up, down, Home, End, Enter, Esc and Tab.
                        s.keys |= matches!(wparam, 0x26 | 0x28 | 0x24 | 0x23);
                        match wparam {
                            0x26 => s.hover = next(s.hover, false),
                            0x28 => s.hover = next(s.hover, true),
                            0x24 => s.hover = next(None, true),
                            0x23 => s.hover = next(None, false),
                            0x0D => s.done = Some(s.hover.filter(|r| can(*r))),
                            0x1B | 0x09 => s.done = Some(None),
                            _ => {}
                        }
                        // The keys' row stays in sight.
                        if let Some(h) = s.hover {
                            s.first = s.first.min(h).max((h + 1).saturating_sub(visible));
                        }
                        Some(0)
                    }
                    // A typed letter: the next row that starts with it.
                    crate::msg::WM_CHAR => {
                        let typed: String = char::from_u32(wparam as u32)
                            .map(|c| c.to_lowercase().collect())
                            .unwrap_or_default();
                        if !typed.trim().is_empty() {
                            let from = s.hover.map_or(0, |h| h + 1);
                            let hit = (0..count)
                                .map(|i| (from + i) % count)
                                .find(|r| can(*r) && labels[*r].starts_with(&typed));
                            if let Some(row) = hit {
                                (s.hover, s.keys) = (Some(row), true);
                                s.first = s.first.min(row).max((row + 1).saturating_sub(visible));
                            }
                        }
                        Some(0)
                    }
                    // Another window has the keyboard or the pointer: the list is left.
                    crate::msg::WM_ACTIVATE if crate::msg::lo_u16(wparam) == 0 => {
                        s.done.get_or_insert(None);
                        None
                    }
                    crate::msg::WM_CAPTURECHANGED
                    | crate::msg::WM_KILLFOCUS
                    | crate::msg::WM_CANCELMODE => {
                        s.done.get_or_insert(None);
                        None
                    }
                    crate::msg::WM_MOUSEACTIVATE => Some(crate::msg::MA_ACTIVATE),
                    _ => None,
                }
            },
        )
    };
    let made = CLASS.with(|c| {
        if c.borrow().is_none() {
            *c.borrow_mut() = WindowClass::register(LIST_CLASS, ClassOptions::default()).ok();
        }
        let c = c.borrow();
        WindowBuilder::new(c.as_ref()?)
            .title("list")
            .style(style::POPUP)
            .ex_style(style::EX_TOOLWINDOW | style::EX_TOPMOST | style::EX_LAYERED)
            .bounds(
                at.0 - margin,
                at.1 - margin,
                width + 2 * margin,
                height + 2 * margin,
            )
            .create(handler)
            .ok()
    });
    let Some(list) = made else {
        tracing::warn!("drop-down's list: its window could not be made");
        return None;
    };
    let hwnd = list.hwnd();
    let present = |first: usize, hover: Option<usize>, keys: bool| {
        let (w, h) = (width + 2 * margin, height + 2 * margin);
        let shown = LayeredImage::new(w, h, &compose(pictures, first, hover, keys))
            .and_then(|image| image.present(hwnd, at.0 - margin, at.1 - margin, 255));
        if let Err(error) = shown {
            tracing::warn!(%error, "drop-down's list: its picture could not be shown");
        }
    };
    present(first, chosen, false);
    list.show_no_activate();
    // The keyboard and the pointer are the list's while it shows.
    let has_keyboard = window::claim_foreground(hwnd);
    window::set_capture(hwnd);
    // The App can close the list while its loop runs (its plugin stops, its input is gone).
    crate::flyout::set_active(Some(hwnd));
    tracing::info!(
        rows = count,
        visible,
        corner = ?at,
        size = ?(width, height),
        ?chosen,
        has_keyboard,
        "drop-down's list: shown in its own window"
    );
    windows_core::link!("user32.dll" "system" fn GetMessageW(msg: *mut MSG, hwnd: *mut core::ffi::c_void, min: u32, max: u32) -> i32);
    windows_core::link!("user32.dll" "system" fn TranslateMessage(msg: *const MSG) -> i32);
    let mut drawn = (first, chosen, false);
    let outcome = loop {
        let now = {
            let s = state.borrow();
            if let Some(done) = s.done {
                break done;
            }
            (s.first, s.hover, s.keys)
        };
        if now != drawn {
            present(now.0, now.1, now.2);
            drawn = now;
        }
        let mut msg = MSG::default();
        // SAFETY: `msg` is a live out-struct; the messages go on to their windows.
        unsafe {
            if GetMessageW(&mut msg, core::ptr::null_mut(), 0, 0) <= 0 {
                // The program is quitting: the loop outside hears it too.
                PostQuitMessage(msg.wParam.0 as i32);
                break None;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    };
    crate::flyout::set_active(None);
    if window::get_capture() == hwnd {
        window::release_capture();
    }
    tracing::info!(
        ?outcome,
        "drop-down's list: closed (the row chosen, or none)"
    );
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rows_go_into_the_frame_inside_its_shadows_room_and_the_keys_row_has_its_own_picture() {
        // A list 2 px wide of two rows 1 px tall, 1 px of padding, 1 px of room round it.
        let row = |v: u8| [[v, v, v, 255]; 2].concat();
        let strip = |a: u8, b: u8| [row(a), row(b)].concat();
        let p = ListPictures {
            width: 2,
            row_h: 1,
            pad: 1,
            margin: 1,
            visible: 2,
            frame: vec![0; 4 * 6 * 4],
            rows: strip(10, 20),
            rows_hover: strip(11, 21),
            rows_keys: strip(12, 22),
        };
        // The value at pixel (x, y) of the window's picture.
        let at = |picture: &[u8], x: usize, y: usize| picture[(y * 4 + x) * 4];
        let rest = compose(&p, 0, None, false);
        assert_eq!((at(&rest, 1, 2), at(&rest, 2, 2)), (10, 10));
        assert_eq!((at(&rest, 1, 3), at(&rest, 2, 3)), (20, 20));
        // Nothing in the room round the list or in its padding.
        for (x, y) in [(0, 2), (3, 2), (1, 1), (1, 4), (1, 0), (1, 5)] {
            assert_eq!(at(&rest, x, y), 0, "({x}, {y})");
        }
        assert_eq!(at(&compose(&p, 0, Some(1), false), 1, 3), 21);
        assert_eq!(at(&compose(&p, 0, Some(1), true), 1, 3), 22);
        assert_eq!(at(&compose(&p, 0, Some(1), true), 1, 2), 10);
    }
}
