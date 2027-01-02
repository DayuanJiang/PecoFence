//! A strip on an edge of the screen that notices a pointer resting there, over any window. It is
//! not seen (alpha 1 of 255) and keeps no click: a layered window gets the pointer's first
//! move, turns click-through at once and looks at the pointer on a timer until it has left. A
//! press that comes before that move goes on to the window below.
//! While the pointer is elsewhere nothing runs. A drag of files has the mouse captured, so no
//! move arrives, the strip stays solid and OLE finds it as a drop target.
//! For the panel at the top edge and for the fences docked at a side edge.

use pecofence_platform::dragdrop::{DropHandler, DropTargetRegistration};
use pecofence_platform::window::{self, Window, WindowBuilder, WindowClass, style};
use pecofence_platform::{HWND, POINT, RECT, desktop, msg};
use std::cell::Cell;
use std::rc::Rc;
use windows_core::Result;

const TIMER_REST: usize = 2;
const TIMER_LOOK: usize = 1;
const LOOK_MS: u32 = 15;
/// A pointer that moves further than this along the edge (px) is not at rest. (Across it the
/// strip is narrower than this.)
const STILL: i32 = 4;

/// Whether a mouse button is down, or was since this was last asked.
fn pressed() -> bool {
    // Every button is asked: asking forgets the presses before it.
    let asked = [0x01, 0x02, 0x04].map(window::key_pressed_async);
    asked.contains(&true)
}

/// What the strip noticed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeEvent {
    /// The pointer came onto it.
    Came,
    /// The pointer rested on it with no button down.
    Rested,
}

pub struct EdgeStrip {
    /// (Ended before the window goes: afterwards it would keep what takes the files.)
    _drop: Option<DropTargetRegistration>,
    window: Window,
    _class: Rc<WindowClass>,
}

impl EdgeStrip {
    /// A strip at `rect` (screen px): `tell` hears what it notices, a pointer at rest after
    /// `rest_ms`; `files` gets what is dragged over it.
    pub fn create(
        rect: RECT,
        rest_ms: u32,
        tell: impl Fn(EdgeEvent) + 'static,
        files: Box<dyn DropHandler>,
    ) -> Result<Self> {
        let class = WindowClass::shared("PecoFence.EdgeStrip")?;
        // Where the wait for a resting pointer began; None while it does not count.
        let at: Cell<Option<POINT>> = Cell::new(None);
        let window = WindowBuilder::new(&class)
            .title("PecoFence edge")
            .style(style::POPUP)
            .ex_style(
                style::EX_TOPMOST | style::EX_TOOLWINDOW | style::EX_NOACTIVATE | style::EX_LAYERED,
            )
            .bounds(
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
            )
            .create(Box::new(move |hwnd, m, wparam, _| match m {
                msg::WM_MOUSEACTIVATE => Some(msg::MA_NOACTIVATE),
                msg::WM_MOUSEMOVE | msg::WM_LBUTTONDOWN | msg::WM_RBUTTONDOWN => {
                    click_through(hwnd, true);
                    let _ = pressed();
                    window::set_timer(hwnd, TIMER_LOOK, LOOK_MS);
                    window::set_timer(hwnd, TIMER_REST, rest_ms);
                    at.set(Some(window::cursor_pos()));
                    tell(EdgeEvent::Came);
                    if m != msg::WM_MOUSEMOVE {
                        tracing::info!("edge strip: a press came before a move, handed on");
                        window::press_again(m == msg::WM_RBUTTONDOWN);
                        window::kill_timer(hwnd, TIMER_REST);
                    }
                    Some(0)
                }
                msg::WM_TIMER => {
                    let (r, p) = (window::window_rect(hwnd), window::cursor_pos());
                    if p.x < r.left || p.x >= r.right || p.y < r.top || p.y >= r.bottom {
                        window::kill_timer(hwnd, TIMER_LOOK);
                        window::kill_timer(hwnd, TIMER_REST);
                        click_through(hwnd, false);
                    } else if pressed() {
                        // A click on what lies under the strip, a window held by its title:
                        // the pointer is there for that. It has to leave and come back.
                        window::kill_timer(hwnd, TIMER_REST);
                        at.set(None);
                    } else if at
                        .get()
                        .is_some_and(|a| (p.x - a.x).abs().max((p.y - a.y).abs()) > STILL)
                    {
                        // On its way along the edge.
                        at.set(Some(p));
                        window::set_timer(hwnd, TIMER_REST, rest_ms);
                    } else if wparam == TIMER_REST {
                        window::kill_timer(hwnd, TIMER_REST);
                        at.set(None);
                        tell(EdgeEvent::Rested);
                    }
                    Some(0)
                }
                _ => None,
            }))?;
        window::set_layered_alpha(window.hwnd(), 1);
        window.show_no_activate();
        let drop = DropTargetRegistration::register(window.hwnd(), files)
            .inspect_err(|e| tracing::warn!(error = %e, "edge strip: no drop target"))
            .ok();
        tracing::info!(?rect, "edge strip made");
        Ok(Self {
            window,
            _drop: drop,
            _class: class,
        })
    }
}

impl EdgeStrip {
    /// Out of the way of a full-screen program, and back.
    pub fn show(&self, on: bool) {
        let hwnd = self.window.hwnd();
        if desktop::is_visible(hwnd) == on {
            return;
        }
        tracing::info!(
            on,
            "edge strip shown or out of the way of a full-screen program"
        );
        if on {
            self.window.show_no_activate();
        } else {
            desktop::hide_window(hwnd);
        }
    }
}

fn click_through(hwnd: HWND, on: bool) {
    let ex = desktop::ex_style(hwnd);
    desktop::set_ex_style(
        hwnd,
        if on {
            ex | style::EX_TRANSPARENT
        } else {
            ex & !style::EX_TRANSPARENT
        },
    );
}

/// Whether a program fills this monitor (a game, a video, a presentation): the window in front,
/// or, while that is on another monitor, the one in the middle of this.
pub fn filled_by_a_program(monitor: &RECT) -> bool {
    let (x, y) = (
        (monitor.left + monitor.right) / 2,
        (monitor.top + monitor.bottom) / 2,
    );
    [
        desktop::foreground_window(),
        desktop::window_from_point(x, y),
    ]
    .into_iter()
    .any(|w| fills(desktop::root_ancestor(w), monitor))
}

/// Whether the window `front` does. A maximized window with a title reaches as far where the
/// taskbar hides itself, and the desktop does too.
fn fills(front: HWND, monitor: &RECT) -> bool {
    let (r, m) = (window::window_rect(front), monitor);
    let all = r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom;
    const WS_CAPTION: u32 = 0x00C0_0000;
    let titled = desktop::style(front) & WS_CAPTION == WS_CAPTION;
    all && !(titled && desktop::is_zoomed(front))
        && desktop::window_pid(front) != std::process::id()
        && !matches!(
            desktop::class_name(front).as_str(),
            "Progman" | "WorkerW" | ""
        )
}
