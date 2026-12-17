//! A popup that PecoFence draws and that takes the keys and the pointer while it shows, as a
//! menu does: the flyouts of a light plugin's date and time inputs. [`run`] makes the layered
//! window, takes the foreground and the capture, hands what the user does to the caller's
//! [`Popup`] and shows its pictures, in a message loop of its own: the caller holds no borrow
//! that a message of another window needs. (The drop-down's list, `listpopup.rs`, has the
//! same loop and moves onto this one.)

use crate::bindings::*;
use crate::layered::LayeredImage;
use crate::window::{self, ClassOptions, MessageHandler, WindowBuilder, WindowClass, style};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

/// The window class of such a popup (the desktop steps and Peek know it by this).
pub const FLYOUT_CLASS: &str = "PecoFence.Flyout";

/// What the user did, with points in the window's pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    /// The pointer moved to a point.
    Move(i32, i32),
    Down(i32, i32),
    Up(i32, i32),
    /// The wheel at a point, with its delta (120 a notch, positive away from the user).
    Wheel(i32, i32, i32),
    Key {
        vk: u32,
        ctrl: bool,
        alt: bool,
    },
    Char(char),
    /// The timer asked for by [`Popup::repeat`] came round.
    Tick,
}

/// Why a popup closed without its own doing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Left {
    /// Windows did not give it the keyboard: it was not shown.
    Refused,
    /// A press outside its window.
    Outside,
    /// Another window took the keyboard or the pointer.
    Foreground,
    /// The App asked ([`close_active`]), or Windows cancelled its mode.
    Cancelled,
    /// The screens changed.
    Display,
    /// The session ends, or the program quits.
    Quit,
    /// The window it belongs to is gone or hidden.
    Owner,
}

pub trait Popup {
    /// What the user did; true when the popup ends by it.
    fn input(&mut self, input: Input) -> bool;
    /// The picture of the whole window (premultiplied BGRA, top-down) when it changed since
    /// it was asked for last.
    fn picture(&mut self) -> Option<Vec<u8>>;
    /// A timer of this many ms while something repeats (a held button).
    fn repeat(&self) -> Option<u32>;
    /// Its state in one line, for the test script's dump.
    fn state(&self) -> String;
}

thread_local! {
    static CLASS: RefCell<Option<WindowClass>> = const { RefCell::new(None) };
    /// The popup whose loop runs now, and its state's line.
    static ACTIVE: Cell<Option<HWND>> = const { Cell::new(None) };
    static STATE: RefCell<String> = const { RefCell::new(String::new()) };
}

/// A popup's loop begins (its window) or ends (None): the list's window says so too.
pub fn set_active(hwnd: Option<HWND>) {
    ACTIVE.set(hwnd);
    STATE.with(|s| s.borrow_mut().clear());
}

/// The open popup closes without a value (its plugin stops, its input is gone).
pub fn close_active() -> bool {
    let open = ACTIVE.get();
    if let Some(hwnd) = open {
        window::post_message(hwnd, crate::msg::WM_CANCELMODE, 0, 0);
    }
    open.is_some()
}

/// The open popup's window rectangle and state, for the test script's dump.
pub fn shown() -> Option<(RECT, String)> {
    let hwnd = ACTIVE.get()?;
    Some((
        window::window_rect(hwnd),
        STATE.with(|s| s.borrow().clone()),
    ))
}

/// Where a popup of `size` opens for the field `field` (screen px): under it with their left
/// edges in line, 2 px apart, or over it where the room under it is too low and the room
/// over it is larger; `centred`: its middle on the field's (a time's chosen row lies over the
/// field, as WinUI places it). Always inside the work area of the field's monitor.
pub fn place(field: RECT, (w, h): (i32, i32), centred: bool) -> (i32, i32) {
    let monitor =
        crate::monitors::query(crate::monitors::monitor_from_point(field.left, field.top));
    let work = monitor.map_or(field, |m| m.work_area);
    let gap = 2;
    let (x, y) = match centred {
        true => (
            (field.left + field.right - w) / 2,
            (field.top + field.bottom - h) / 2,
        ),
        false
            if field.bottom + gap + h > work.bottom
                && field.top - work.top > work.bottom - field.bottom =>
        {
            (field.left, field.top - gap - h)
        }
        false => (field.left, field.bottom + gap),
    };
    (
        x.min(work.right - w).max(work.left),
        y.min(work.bottom - h).max(work.top),
    )
}

/// Shows `popup` in a window at `bounds` (screen px: left, top, width, height) that belongs
/// to `owner` and waits until it ends: None when the popup ended itself, else why it was left.
pub fn run(owner: HWND, bounds: (i32, i32, i32, i32), popup: &mut dyn Popup) -> Option<Left> {
    const WM_SYSCHAR: u32 = 0x0106;
    const SC_KEYMENU: usize = 0xF100;
    const TIMER: usize = 1;
    let (x, y, w, h) = bounds;
    // What the window heard, for the loop to hand on; and why it must end.
    let heard: Rc<RefCell<VecDeque<Input>>> = Rc::default();
    let left: Rc<Cell<Option<Left>>> = Rc::default();
    let handler: MessageHandler = {
        let (heard, left) = (heard.clone(), left.clone());
        // Where the pointer was seen last: Windows also sends a move when a window under
        // the pointer changes.
        let point = Cell::new(None);
        Box::new(
            move |hwnd: HWND, message: u32, wparam: usize, lparam: isize| -> Option<isize> {
                use crate::msg::*;
                let at = (lo_i16(lparam), hi_i16(lparam));
                let hear = |input: Input| heard.borrow_mut().push_back(input);
                let leave = |why: Left| {
                    if left.get().is_none() {
                        left.set(Some(why));
                    }
                };
                let key = |vk: usize, alt: bool| Input::Key {
                    vk: vk as u32,
                    ctrl: window::key_down(VK_CONTROL),
                    alt,
                };
                match message {
                    WM_MOUSEMOVE => {
                        if point.replace(Some(at)).is_some_and(|p| p != at) {
                            hear(Input::Move(at.0, at.1));
                        }
                        Some(0)
                    }
                    WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
                        let on = at.0 >= 0 && at.0 < w && at.1 >= 0 && at.1 < h;
                        match (on, message == WM_LBUTTONDOWN) {
                            (false, _) => leave(Left::Outside),
                            (true, true) => hear(Input::Down(at.0, at.1)),
                            (true, false) => {}
                        }
                        Some(0)
                    }
                    WM_LBUTTONUP => {
                        hear(Input::Up(at.0, at.1));
                        Some(0)
                    }
                    // (The wheel's point is a point of the screen.)
                    WM_MOUSEWHEEL => {
                        let p = window::screen_to_client(hwnd, POINT { x: at.0, y: at.1 });
                        hear(Input::Wheel(p.x, p.y, (wparam >> 16) as u16 as i16 as i32));
                        Some(0)
                    }
                    WM_KEYDOWN => {
                        hear(key(wparam, false));
                        Some(0)
                    }
                    // With Alt held; Alt+F4 leaves. A lone Alt opens no menu.
                    WM_SYSKEYDOWN => {
                        match wparam {
                            0x73 => leave(Left::Cancelled),
                            _ => hear(key(wparam, true)),
                        }
                        Some(0)
                    }
                    WM_SYSCHAR => Some(0),
                    WM_SYSCOMMAND if wparam & 0xFFF0 == SC_KEYMENU => Some(0),
                    WM_CHAR => {
                        if let Some(c) = char::from_u32(wparam as u32) {
                            hear(Input::Char(c));
                        }
                        Some(0)
                    }
                    WM_TIMER if wparam == TIMER => {
                        hear(Input::Tick);
                        Some(0)
                    }
                    WM_ACTIVATE if lo_u16(wparam) == 0 => {
                        leave(Left::Foreground);
                        None
                    }
                    WM_CAPTURECHANGED | WM_KILLFOCUS => {
                        leave(Left::Foreground);
                        None
                    }
                    WM_CANCELMODE => {
                        leave(Left::Cancelled);
                        None
                    }
                    WM_CLOSE => {
                        leave(Left::Cancelled);
                        Some(0)
                    }
                    WM_DISPLAYCHANGE | WM_DPICHANGED => {
                        leave(Left::Display);
                        None
                    }
                    WM_QUERYENDSESSION | WM_ENDSESSION => {
                        leave(Left::Quit);
                        None
                    }
                    WM_MOUSEACTIVATE => Some(MA_ACTIVATE),
                    _ => None,
                }
            },
        )
    };
    let made = CLASS.with(|c| {
        if c.borrow().is_none() {
            *c.borrow_mut() = WindowClass::register(FLYOUT_CLASS, ClassOptions::default()).ok();
        }
        let c = c.borrow();
        WindowBuilder::new(c.as_ref()?)
            .title("flyout")
            .style(style::POPUP)
            .ex_style(style::EX_TOOLWINDOW | style::EX_TOPMOST | style::EX_LAYERED)
            .bounds(x, y, w, h)
            .create(handler)
            .ok()
    });
    let Some(popup_window) = made else {
        tracing::warn!("flyout: its window could not be made");
        return Some(Left::Refused);
    };
    let hwnd = popup_window.hwnd();
    let present = |picture: &[u8]| {
        let shown = LayeredImage::new(w, h, picture).and_then(|i| i.present(hwnd, x, y, 255));
        if let Err(error) = shown {
            tracing::warn!(%error, "flyout: its picture could not be shown");
        }
    };
    if let Some(picture) = popup.picture() {
        present(&picture);
    }
    // The window that has the keyboard now gets it back at the end.
    let before = crate::desktop::foreground_window();
    popup_window.show_no_activate();
    // No keyboard, no popup: a topmost window that no key could close would stay.
    if !window::claim_foreground(hwnd) {
        let front = crate::desktop::class_name(crate::desktop::foreground_window());
        tracing::info!(%front, "flyout: Windows did not give it the keyboard, it is not shown; the window in front");
        return Some(Left::Refused);
    }
    // Letters and digits arrive as keys: no input method on this window.
    crate::ime::set_enabled(hwnd, false);
    window::set_capture(hwnd);
    // (Taking the foreground and the capture are not reasons to leave.)
    left.set(None);
    set_active(Some(hwnd));
    STATE.with(|s| *s.borrow_mut() = popup.state());
    tracing::info!(
        corner = ?(x, y),
        size = ?(w, h),
        "flyout: shown in its own window with the keyboard and the pointer"
    );
    let mut ticking = None;
    let outcome = loop {
        let inputs: Vec<Input> = heard.borrow_mut().drain(..).collect();
        if inputs.into_iter().any(|input| popup.input(input)) {
            break None;
        }
        if let Some(why) = left.get() {
            break Some(why);
        }
        if !crate::desktop::is_window(owner) || !crate::desktop::is_visible(owner) {
            break Some(Left::Owner);
        }
        if let Some(picture) = popup.picture() {
            present(&picture);
            STATE.with(|s| *s.borrow_mut() = popup.state());
        }
        // The timer runs as fast as the popup asks now.
        let repeat = popup.repeat();
        match repeat {
            _ if repeat == ticking => {}
            Some(ms) => popup_window.set_timer(TIMER, ms),
            None => popup_window.kill_timer(TIMER),
        }
        ticking = repeat;
        let mut msg = MSG::default();
        // SAFETY: `msg` is a live out-struct; the messages go on to their windows.
        unsafe {
            if GetMessageW(&mut msg, None, 0, 0).0 <= 0 {
                // The program is quitting: the loop outside hears it too.
                PostQuitMessage(msg.wParam.0 as i32);
                break Some(Left::Quit);
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    };
    set_active(None);
    if window::get_capture() == hwnd {
        window::release_capture();
    }
    // The keyboard goes back where it was (a fence in a Peek, the user's program).
    if crate::desktop::foreground_window() == hwnd && crate::desktop::is_window(before) {
        window::claim_foreground(before);
    }
    tracing::info!(left = ?outcome, "flyout: closed (by itself, or why it was left)");
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_popup_opens_under_its_field_or_over_it_and_stays_in_the_work_area() {
        let work = crate::monitors::enumerate()
            .into_iter()
            .find(|m| m.primary)
            .map(|m| m.work_area)
            .expect("a monitor");
        let field = |left: i32, top: i32| RECT {
            left,
            top,
            right: left + 200,
            bottom: top + 28,
        };
        // Room under the field: 2 px under it, left edges in line.
        let f = field(work.left + 40, work.top + 40);
        assert_eq!(place(f, (300, 351), false), (f.left, f.bottom + 2));
        // At the bottom edge: over the field.
        let f = field(work.left + 40, work.bottom - 30);
        assert_eq!(place(f, (300, 351), false), (f.left, f.top - 2 - 351));
        // At the right edge: moved left, inside the work area.
        let f = field(work.right - 100, work.top + 40);
        assert_eq!(place(f, (300, 351), false).0, work.right - 300);
        // Centred on the field, and held inside the work area at the top.
        let f = field(work.left + 400, work.top + 400);
        assert_eq!(
            place(f, (242, 398), true),
            (f.left + 100 - 121, f.top + 14 - 199)
        );
        let f = field(work.left + 400, work.top + 10);
        assert_eq!(place(f, (242, 398), true).1, work.top);
    }
}
