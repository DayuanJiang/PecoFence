//! Soft drop shadow for a fence, drawn in a separate click-through layered window so the fence
//! HWND stays exactly the size of its visible body (plan review: no dead zones around fences).

use pecofence_platform::layered::{self, LayeredImage};
use pecofence_platform::window::{
    self, ClassOptions, MessageHandler, Window, WindowBuilder, WindowClass, style,
};
use pecofence_platform::{HWND, RECT, desktop, msg};
use pecofence_render::Image;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use windows_core::Result;

pub const SHADOW_CLASS: &str = "PecoFence.Shadow";
/// The class of the frame outside a fence's edges (`GrabEdges`), a class of its own: tests and
/// tools find a fence's shadow by `SHADOW_CLASS`.
pub const GRAB_EDGE_CLASS: &str = "PecoFence.GrabEdge";

thread_local! {
    static GRAB_CLASS: RefCell<Option<Rc<WindowClass>>> = const { RefCell::new(None) };
    /// The shadow windows that have a grab frame, each with its frame (`set_grab_target`).
    static GRAB_SHADOWS: RefCell<Vec<(HWND, HWND)>> = const { RefCell::new(Vec::new()) };
    /// The drags that are on now (`DRAG_OURS`, `DRAG_FOREIGN`).
    static DRAGS: Cell<u8> = const { Cell::new(0) };
    /// The shadow window whose timer watches a drag of another program (`watch_foreign_drag`);
    /// 0: none.
    static DRAG_WATCH: Cell<isize> = const { Cell::new(0) };
    /// The shadow window that was posted `WM_GRAB_RESTACK` and has not handled it yet; 0: none.
    static RESTACK_ASKED: Cell<isize> = const { Cell::new(0) };
}

/// `WM_TIMER` id of the shadow window that watches a drag of another program, and how often
/// it looks.
const TIMER_DRAG_WATCH: usize = 2;
const DRAG_WATCH_MS: u32 = 500;

/// A drag of icons out of a fence (`do_drag_drop`).
pub const DRAG_OURS: u8 = 1;
/// A drag of another program (heard by `app::dnd::watch_desktop_drops`).
pub const DRAG_FOREIGN: u8 = 2;

/// A drag of icons or files started or ended. While one is on no fence has its grab frame
/// (it is cloaked): the frame takes no drop, and the strip just outside a fence's edge has to be the bare
/// desktop for a drag, so that what is let go there goes into the fence beside it
/// (`App::fence_beside`) instead of nowhere. The frames come back when the last drag has
/// ended, however it ended.
pub fn set_drag(who: u8, on: bool) {
    let before = DRAGS.with(Cell::get);
    let now = if on { before | who } else { before & !who };
    if now == before {
        return;
    }
    DRAGS.with(|d| d.set(now));
    if who & DRAG_FOREIGN != 0 {
        watch_foreign_drag(on);
    }
    if (before == 0) != (now == 0) {
        let started = std::time::Instant::now();
        let all = GRAB_SHADOWS.with(|s| s.borrow().clone());
        // Cloaked, a frame takes no point and stays where it is among the windows: nothing
        // is worked out again when the drag has ended. Hidden and put around their fences
        // again one by one, thirty frames took 7 ms at the start of every drag of an icon
        // and 40 ms at its end (stress round, the frames' cost with many fences).
        for (_, frame) in &all {
            let _ = desktop::set_cloak(*frame, now != 0);
        }
        tracing::debug!(
            hidden = now != 0,
            frames = all.len(),
            ms = started.elapsed().as_secs_f32() * 1000.0,
            "grab frames: out of the way while a drag is on, back when it has ended"
        );
    }
}

/// A drag of another program is known only from the events its mouse capture sends. Should
/// its end go unheard (the program ended with the button still held: its window is gone, and
/// the release that follows sends nothing), nothing would bring the frames back. So while
/// such a drag counts as on, a timer on one of the shadow windows looks at the mouse buttons:
/// with both up, no drag is on (`foreign_drag_tick`).
fn watch_foreign_drag(on: bool) {
    let host = DRAG_WATCH.with(|w| w.replace(0));
    if host != 0 {
        window::kill_timer(HWND(host as *mut core::ffi::c_void), TIMER_DRAG_WATCH);
    }
    if on && let Some((shadow, _)) = GRAB_SHADOWS.with(|s| s.borrow().first().copied()) {
        window::set_timer(shadow, TIMER_DRAG_WATCH, DRAG_WATCH_MS);
        DRAG_WATCH.with(|w| w.set(shadow.0 as isize));
    }
}

fn foreign_drag_tick() {
    if window::key_down_async(msg::VK_LBUTTON) || window::key_down_async(msg::VK_RBUTTON) {
        return;
    }
    tracing::info!(
        "grab frames: a drag of another program ended unheard (no mouse button is down), they come back"
    );
    set_drag(DRAG_FOREIGN, false);
}

/// A shadow went to another place among the windows and nothing else about it changed: the
/// frames go directly above their shadows again, all of them in one step once the pass that
/// moved the shadows is over (a press on a fence's title puts every fence's windows in order
/// again). Windows does not take an owned window along when its owner is placed with
/// `SWP_NOOWNERZORDER`, as every fence and shadow is, so a frame kept the place it got when it
/// was last put around its fence. One that got it while the fences stood above the other
/// programs (Windows shows the desktop, a Peek, a docked fence in front for a hover: the
/// shadow is always on top then, and so is a frame placed above it) stayed always on top when
/// the fences went back to the desktop: with nothing to show, its strips took the pointer
/// over every other program's window, as resize edges of a fence that lay under that window
/// (feedback #316 and #318).
fn ask_restack(shadow: HWND) {
    if RESTACK_ASKED.with(Cell::get) == 0 {
        RESTACK_ASKED.with(|a| a.set(shadow.0 as isize));
        window::post_message(shadow, WM_GRAB_RESTACK, 0, 0);
    }
}

/// See `ask_restack`. A hidden frame is left out: `GrabEdges::place` gives it its place when it
/// shows again.
fn restack_frames() {
    RESTACK_ASKED.with(|a| a.set(0));
    let started = std::time::Instant::now();
    let pairs: Vec<(HWND, HWND)> = GRAB_SHADOWS.with(|s| {
        s.borrow()
            .iter()
            .filter(|(_, frame)| desktop::is_visible(*frame))
            .map(|&(shadow, frame)| (frame, shadow))
            .collect()
    });
    let on_top_before = pairs
        .iter()
        .filter(|(f, _)| desktop::is_topmost(*f))
        .count();
    let moved = desktop::insert_each_directly_above(&pairs);
    tracing::debug!(
        frames = pairs.len(),
        moved,
        on_top_before,
        on_top = pairs
            .iter()
            .filter(|(f, _)| desktop::is_topmost(*f))
            .count(),
        ms = started.elapsed().as_secs_f32() * 1000.0,
        "grab frames: followed their shadows to another place among the windows"
    );
}

/// How far outside a fence's edge a press still resizes it (DIPs). The fence window is exactly
/// its visible body, so the resize zone was only the 6 DIPs inside the edge: a pointer one
/// pixel outside drew a rectangle on the desktop instead. Windows' own windows can be
/// grabbed 7 px outside their visible frame.
const GRAB_EDGE_DIP: f32 = 4.0;
/// Posted to the shadow window: which edges can be resized is asked again.
const WM_GRAB_SYNC: u32 = msg::WM_APP + 40;
/// `WM_TIMER` id of the shadow window, and how long the shadow has stood still before the
/// frame is put around the fence again. Following every step of a drag or a roll made the
/// shadow itself late (95 ms behind a dragged edge, for 60 allowed).
const TIMER_GRAB_SETTLE: usize = 1;
/// Posted to a shadow window whose place among the windows changed: every frame goes directly
/// above its shadow again (`restack_frames`), once for all the shadows a pass moved.
const WM_GRAB_RESTACK: u32 = msg::WM_APP + 41;
const GRAB_SETTLE_MS: u32 = 80;
/// While the shadow moves, its timer ticks this often and looks whether it stands still.
const GRAB_SETTLE_TICK_MS: u32 = 40;

/// A frame of up to four strips just outside a fence's edges that hands a press to the fence
/// as a press on its own resize edge. It is one window with nothing to show (no redirection
/// bitmap, so it costs no surface) whose region is the strips of the edges the fence resizes
/// now: beside a locked fence, over and under a rolled-up one and around 像桌面一样排列 there
/// is no strip, and the desktop keeps its clicks. The window is owned by the fence's shadow
/// window, so it keeps the shadow's place among the windows; the shadow's
/// `WM_WINDOWPOSCHANGED` hides it, and it is put around the fence again when the shadow has
/// come to rest.
struct GrabEdges {
    frame: Window,
    /// The fence.
    target: HWND,
    /// The shadow's margin around the body and the strips' width, device px.
    pad: Cell<i32>,
    width: Cell<i32>,
    /// The shadow is moving or changing size: the frame is hidden until it has stood still
    /// for `GRAB_SETTLE_MS` (`place`).
    parked: Cell<bool>,
    /// The timer of that wait. Every step of a drag or a roll pushes it back, without a call
    /// into Windows (a SetTimer per step, and so per frame of a roll, until 2026-12-08).
    settle: crate::quiet_timer::QuietTimer,
}

/// What the fence answers for the point of its edge nearest to the screen point (`x`, `y`).
fn edge_code(target: HWND, x: i32, y: i32) -> (isize, isize) {
    let r = window::window_rect(target);
    let at = msg::make_lparam(
        x.clamp(r.left, (r.right - 1).max(r.left)),
        y.clamp(r.top, (r.bottom - 1).max(r.top)),
    );
    (window::send_message(target, msg::WM_NCHITTEST, 0, at), at)
}

fn resizes(code: isize) -> bool {
    (msg::HTLEFT..=msg::HTBOTTOMRIGHT).contains(&code)
}

thread_local! {
    /// `fence_under_frames` is asking Windows which window is at a point: every grab frame
    /// lets the question through.
    static PROBING: Cell<bool> = const { Cell::new(false) };
}

/// The fence other than `target` that would take the screen point if no grab frame stood
/// there. A strip reaches 4 DIPs out from its fence: over a neighbour nearer than that (a
/// fence gap of 0 to 3, fences that touch or lie over one another) it covered the neighbour's
/// own edge and its outermost icons, and a press there sized the wrong fence.
fn fence_under_frames(target: HWND, x: i32, y: i32) -> bool {
    PROBING.with(|p| p.set(true));
    let under = desktop::root_ancestor(desktop::window_from_point(x, y));
    PROBING.with(|p| p.set(false));
    under != target && desktop::class_name(under) == crate::anchor::FENCE_CLASS
}

const WM_NCRBUTTONDOWN: u32 = 0x00A4;

impl GrabEdges {
    fn create(shadow: HWND, target: HWND) -> Result<Self> {
        let class = GRAB_CLASS.with(|c| -> Result<Rc<WindowClass>> {
            if let Some(class) = c.borrow().as_ref() {
                return Ok(class.clone());
            }
            let class = Rc::new(WindowClass::register(
                GRAB_EDGE_CLASS,
                ClassOptions::default(),
            )?);
            *c.borrow_mut() = Some(class.clone());
            Ok(class)
        })?;
        let handler: MessageHandler = Box::new(move |hwnd, m, _wparam, lparam| match m {
            msg::WM_MOUSEACTIVATE => Some(msg::MA_NOACTIVATE),
            msg::WM_NCHITTEST => {
                // The Start menu in front: like its fence, the frame takes the press that may
                // follow as an ordinary window, so that the press closes the Start menu.
                crate::anchor::follow_shell_flyout(&[hwnd]);
                if PROBING.with(Cell::get) {
                    return Some(msg::HTTRANSPARENT);
                }
                let (x, y) = (msg::lo_i16(lparam), msg::hi_i16(lparam));
                // Another fence stands there: the point is that fence's.
                if fence_under_frames(target, x, y) {
                    return Some(msg::HTTRANSPARENT);
                }
                let (code, _) = edge_code(target, x, y);
                if resizes(code) {
                    // Windows shows the resize pointer for this answer.
                    Some(code)
                } else {
                    // The fence was locked or rolled up since the frame was placed.
                    window::post_message(shadow, WM_GRAB_SYNC, 0, 0);
                    Some(msg::HTTRANSPARENT)
                }
            }
            msg::WM_NCLBUTTONDOWN => {
                let (code, at) = edge_code(target, msg::lo_i16(lparam), msg::hi_i16(lparam));
                tracing::info!(
                    x = msg::lo_i16(lparam),
                    y = msg::hi_i16(lparam),
                    code,
                    "press just outside a fence's edge: the fence resizes"
                );
                if resizes(code) {
                    window::release_capture();
                    window::send_message(target, msg::WM_NCLBUTTONDOWN, code as usize, at);
                }
                Some(0)
            }
            // The strip is the fence's edge for the other buttons too: a right-click opens
            // the fence's menu as on its own edge, a double-click on the bottom strip fits
            // the height. They went nowhere (before the strip the desktop took them).
            WM_NCRBUTTONDOWN | msg::WM_NCRBUTTONUP | msg::WM_NCLBUTTONDBLCLK => {
                let (code, at) = edge_code(target, msg::lo_i16(lparam), msg::hi_i16(lparam));
                if resizes(code) {
                    window::send_message(target, m, code as usize, at);
                }
                Some(0)
            }
            msg::WM_DESTROY => Some(0),
            _ => None,
        });
        let frame = WindowBuilder::new(&class)
            .title("grab edges")
            .style(style::POPUP)
            .ex_style(style::EX_NOACTIVATE | style::EX_TOOLWINDOW | style::EX_NOREDIRECTIONBITMAP)
            .parent(shadow)
            .bounds(0, 0, 1, 1)
            .create(handler)?;
        Ok(Self {
            frame,
            target,
            pad: Cell::new(0),
            width: Cell::new(0),
            parked: Cell::new(false),
            settle: crate::quiet_timer::QuietTimer::new(TIMER_GRAB_SETTLE, GRAB_SETTLE_TICK_MS),
        })
    }

    /// The shadow moved, changed size, showed or hid: the frame goes away, and comes back
    /// around the fence once the shadow has stood still (`place`). This runs inside the
    /// fence's own code, at every step of a drag or a roll: it does nothing after the first.
    fn follow(&self, shadow: HWND) {
        if !self.parked.replace(true) {
            self.frame.hide();
        }
        if desktop::is_visible(shadow) {
            self.settle.arm(shadow, GRAB_SETTLE_MS);
        } else {
            self.settle.stop(shadow);
        }
    }

    /// Puts the frame around the body the shadow stands for, with a strip for every edge the
    /// fence resizes now.
    fn place(&self, shadow: HWND) {
        self.settle.stop(shadow);
        self.parked.set(false);
        let (pad, g) = (self.pad.get(), self.width.get());
        let s = window::window_rect(shadow);
        let (w, h) = (s.right - s.left - 2 * pad, s.bottom - s.top - 2 * pad);
        let shown = desktop::is_visible(shadow) && desktop::is_visible(self.target);
        if !shown || g <= 0 || w <= 0 || h <= 0 {
            tracing::debug!(target = ?self.target, shown, g, w, h, "grab frame: none");
            self.frame.hide();
            return;
        }
        let r = window::window_rect(self.target);
        let (mx, my) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
        let edge = |x: i32, y: i32| resizes(edge_code(self.target, x, y).0);
        // Top and bottom take the corners; in the frame's own coordinates.
        let strips: Vec<RECT> = [
            (edge(mx, r.top), (0, 0, w + 2 * g, g)),
            (edge(mx, r.bottom - 1), (0, g + h, w + 2 * g, 2 * g + h)),
            (edge(r.left, my), (0, g, g, g + h)),
            (edge(r.right - 1, my), (g + w, g, w + 2 * g, g + h)),
        ]
        .into_iter()
        .filter(|(on, _)| *on)
        .map(|(_, (left, top, right, bottom))| RECT {
            left,
            top,
            right,
            bottom,
        })
        .collect();
        tracing::debug!(
            target = ?self.target,
            strips = strips.len(),
            body = ?(s.left + pad, s.top + pad, w, h),
            "grab frame: a strip for every edge the fence resizes"
        );
        if strips.is_empty() {
            self.frame.hide();
            return;
        }
        let _ = self
            .frame
            .set_bounds(s.left + pad - g, s.top + pad - g, w + 2 * g, h + 2 * g);
        window::set_window_region(self.frame.hwnd(), Some(&strips));
        // Hidden, it does not follow its owner when the windows are put in order again (a
        // click on the desktop does that): shown where it was left, it stood under the
        // desktop and took no press.
        let _ = desktop::insert_above(self.frame.hwnd(), shadow);
        self.frame.show_no_activate();
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowStyle {
    /// Gaussian sigma in DIPs.
    pub sigma: f32,
    /// Vertical offset in DIPs.
    pub offset_y: f32,
    /// Peak opacity 0..1.
    pub opacity: f32,
    /// Corner radius of the casting shape in DIPs.
    pub radius: f32,
}

impl ShadowStyle {
    /// A plate lying on the print, not hovering over it: short offset, tight blur.
    pub const DARK: Self = Self {
        sigma: 8.0,
        offset_y: 4.0,
        opacity: 0.30,
        radius: 8.0,
    };
    pub const LIGHT: Self = Self {
        sigma: 8.0,
        offset_y: 4.0,
        opacity: 0.16,
        radius: 8.0,
    };

    pub fn pad_px(&self, scale: f32) -> i32 {
        ((self.sigma * 3.0 + self.offset_y) * scale).ceil() as i32
    }
}

/// White ring around a fence selected with a marquee on the desktop, drawn into the shadow just
/// outside the body, so it follows every move, resize, roll and fade of the fence. It matches
/// the drop outline: a white 2 DIP stroke with a dark 1 DIP hairline outside it, readable on
/// light and dark wallpapers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SelectionRing {
    /// The fence's corner radius (DIPs); the ring is concentric with it.
    pub radius_dip: f32,
}

/// Distance between the body edge and the ring (DIPs).
const RING_GAP_DIP: f32 = 1.0;
/// White stroke, then the dark hairline outside it (DIPs).
const RING_STROKE_DIP: f32 = 2.0;
const RING_HAIR_DIP: f32 = 1.0;
/// Opacity of the stroke and the hairline (the drop outline's).
const RING_WHITE_ALPHA: f32 = 0.92;
const RING_HAIR_ALPHA: f32 = 0.45;

/// Coverage of the distance band `from..to` (px) at signed distance `d`, anti-aliased.
fn ring_band(d: f32, from: f32, to: f32) -> f32 {
    (d - from + 0.5).clamp(0.0, 1.0) * (to - d + 0.5).clamp(0.0, 1.0)
}

/// Composites `ring` over the padded shadow `img` of a `w` x `h` body at `pad`. Only the band
/// around the body edge is visited.
fn draw_ring(img: &mut Image, pad: i32, w: i32, h: i32, scale: f32, ring: &SelectionRing) {
    let gap = RING_GAP_DIP * scale;
    let white = gap + RING_STROKE_DIP * scale;
    let outer = white + RING_HAIR_DIP * scale;
    let radius = (ring.radius_dip * scale).min(w.min(h) as f32 * 0.5);
    let reach = outer.ceil() as i32 + 1;
    let (sw, sh) = (img.width as i32, img.height as i32);
    let (x0, x1) = ((pad - reach).max(0), (pad + w + reach).min(sw));
    // Rows this close to the top or bottom edge cross a corner or the horizontal stroke.
    let corner = radius.ceil() as i32 + reach;
    let sdf = |fx: f32, fy: f32| -> f32 {
        let dx = (fx - w as f32 / 2.0).abs() - (w as f32 / 2.0 - radius);
        let dy = (fy - h as f32 / 2.0).abs() - (h as f32 / 2.0 - radius);
        (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - radius
    };
    for y in (pad - reach).max(0)..(pad + h + reach).min(sh) {
        let by = y - pad;
        let spans = if by < corner || by >= h - corner {
            [(x0, x1), (0, 0)]
        } else {
            [(x0, pad + 1), (pad + w - 1, x1)]
        };
        for (from, to) in spans {
            for x in from..to {
                let d = sdf(x as f32 + 0.5 - pad as f32, by as f32 + 0.5);
                if d <= gap - 0.5 || d >= outer + 0.5 {
                    continue;
                }
                let i = ((y * sw + x) * 4) as usize;
                let (mut c, mut a) = (img.bgra[i] as f32 / 255.0, img.bgra[i + 3] as f32 / 255.0);
                // Premultiplied "over", inside out: the white stroke, then the hairline.
                for (colour, alpha) in [
                    (1.0, RING_WHITE_ALPHA * ring_band(d, gap, white)),
                    (0.0, RING_HAIR_ALPHA * ring_band(d, white, outer)),
                ] {
                    c = colour * alpha + c * (1.0 - alpha);
                    a = alpha + a * (1.0 - alpha);
                }
                let c = (c * 255.0).round() as u8;
                img.bgra[i..i + 4].copy_from_slice(&[c, c, c, (a * 255.0).round() as u8]);
            }
        }
    }
}

#[cfg(test)]
#[test]
fn moving_an_elastic_edge_marks_only_the_exterior_strip() {
    let outline = [
        [0.0, 0.0],
        [100.0, 0.0],
        [100.0, 80.0],
        [0.0, 80.0],
        [-4.0, 53.0],
        [-4.0, 42.0],
    ];
    let strips = exterior_strips(&outline, 100, 80, 20);
    assert_eq!(strips, [[14, 60, 20, 76]]);
    let mask = outline_mask(&outline, strips[0], 20);
    assert_eq!(mask[(49 + 20 - 60) * 6 + (18 - 14)], u8::MAX);
    assert_eq!(mask[0], 0);
}

fn exterior_strips(points: &[[f32; 2]], w: i32, h: i32, pad: i32) -> Vec<[i32; 4]> {
    let mut bounds = [[i32::MAX, i32::MAX, i32::MIN, i32::MIN]; 4];
    for &[x, y] in points {
        let x_at = x.floor() as i32 + pad;
        let y_at = y.floor() as i32 + pad;
        for (rect, outside) in bounds
            .iter_mut()
            .zip([x < 0.0, y < 0.0, x > w as f32, y > h as f32])
        {
            if outside {
                rect[0] = rect[0].min(x_at - 2);
                rect[1] = rect[1].min(y_at - 2);
                rect[2] = rect[2].max(x_at + 3);
                rect[3] = rect[3].max(y_at + 3);
            }
        }
    }
    let [left, top, right, bottom] = bounds;
    [
        [left[0], left[1], pad, left[3]],
        [top[0], top[1], top[2], pad],
        [pad + w, right[1], right[2], right[3]],
        [bottom[0], pad + h, bottom[2], bottom[3]],
    ]
    .into_iter()
    .map(|[l, t, r, b]| [l.max(0), t.max(0), r.min(w + 2 * pad), b.min(h + 2 * pad)])
    .filter(|&[l, t, r, b]| l < r && t < b)
    .collect()
}

fn outline_mask(points: &[[f32; 2]], [l, t, r, b]: [i32; 4], pad: i32) -> Vec<u8> {
    let width = r - l;
    let mut coverage = vec![0_u8; (width * (b - t)) as usize];
    let mut crossings = Vec::with_capacity(8);
    for y in t..b {
        for sample in [0.25, 0.75] {
            let at = (y - pad) as f32 + sample;
            crossings.clear();
            for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
                if (a[1] > at) != (b[1] > at) {
                    crossings.push(a[0] + (at - a[1]) * (b[0] - a[0]) / (b[1] - a[1]) + pad as f32);
                }
            }
            crossings.sort_by(f32::total_cmp);
            for interval in crossings.as_chunks::<2>().0 {
                let lo = interval[0];
                let hi = interval[1];
                for x in (lo.floor() as i32).max(l)..(hi.ceil() as i32).min(r) {
                    let amount = (hi.min(x as f32 + 1.0) - lo.max(x as f32)).clamp(0.0, 1.0);
                    let value = &mut coverage[((y - t) * width + x - l) as usize];
                    *value = value.saturating_add((amount * 127.5).round() as u8);
                }
            }
        }
    }
    coverage
}

/// Renders the shadow bitmap for a body of `w` x `h` pixels, returning the padded image.
fn render_shadow(w: i32, h: i32, scale: f32, style: &ShadowStyle) -> Image {
    let pad = style.pad_px(scale);
    let sw = w + pad * 2;
    let sh = h + pad * 2;
    let radius = (style.radius * scale).min(w.min(h) as f32 * 0.5);
    let oy = style.offset_y * scale;
    let mut img = Image {
        width: sw as u32,
        height: sh as u32,
        bgra: vec![0u8; (sw * sh * 4) as usize],
    };
    // Anti-aliased coverage of the rounded body (signed-distance field) at a body-local point.
    let body_cov = |fx: f32, fy: f32| -> f32 {
        let dx = (fx - w as f32 / 2.0).abs() - (w as f32 / 2.0 - radius);
        let dy = (fy - h as f32 / 2.0).abs() - (h as f32 / 2.0 - radius);
        let d = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - radius;
        (0.5 - d).clamp(0.0, 1.0)
    };
    // Alpha mask of the rounded body, shifted down by the offset.
    for y in 0..sh {
        for x in 0..sw {
            let fx = x as f32 + 0.5 - pad as f32;
            let fy = y as f32 + 0.5 - pad as f32 - oy;
            let a = (body_cov(fx, fy) * 255.0) as u8;
            let i = ((y * sw + x) * 4) as usize;
            img.bgra[i + 3] = a; // black, premultiplied: colour stays 0
        }
    }
    img.blur_alpha(style.sigma * scale);
    // Apply opacity and cut the shadow out from under the rounded body (the fence clips
    // itself to the same radius as the SDF) so the anti-aliased corner arc blends into the
    // shadow instead of leaving square notches; the cut-out also avoids double darkening of
    // the Mica backdrop through the fence's translucent pixels. On the straight edges coverage
    // is exactly 0 or 1, identical to a rectangle test.
    for y in 0..sh {
        for x in 0..sw {
            let i = ((y * sw + x) * 4) as usize;
            let cov = body_cov(x as f32 + 0.5 - pad as f32, y as f32 + 0.5 - pad as f32);
            let a = img.bgra[i + 3] as f32 * style.opacity * (1.0 - cov);
            img.bgra[i] = 0;
            img.bgra[i + 1] = 0;
            img.bgra[i + 2] = 0;
            img.bgra[i + 3] = a.round().clamp(0.0, 255.0) as u8;
        }
    }
    img
}

/// Nine-slice template: a shadow rendered once for a small body; any larger body is produced
/// by stretching the middle row/column (exact, because the shadow only depends on the distance
/// to the nearest body edge once past the rounded corners).
struct ShadowTemplate {
    img: Image,
    pad: i32,
    /// Fixed corner extent (pixels) copied verbatim; the rest is stretched.
    corner: i32,
}

impl ShadowTemplate {
    /// Corner extent (body pixels) past which the shadow no longer depends on the corner.
    fn corner_px(scale: f32, style: &ShadowStyle) -> i32 {
        ((style.radius + style.sigma * 3.0 + style.offset_y) * scale).ceil() as i32 + 2
    }

    /// Smallest body edge `make` / `make_wide` can stretch along.
    fn min_body(&self) -> i32 {
        self.corner * 2 + 2
    }

    fn build(scale: f32, style: &ShadowStyle) -> Self {
        let corner = Self::corner_px(scale, style);
        let body = corner * 2 + 8;
        Self::build_for(scale, style, body, body)
    }

    /// Template for bodies of exactly `h` px that stretch only horizontally (a rolled fence's
    /// title row, or one frame of a roll whose height is under the two-corner minimum): a
    /// 76 px (100 %) wide render instead of the full-width Gaussian.
    fn build_for_height(scale: f32, style: &ShadowStyle, h: i32) -> Self {
        let corner = Self::corner_px(scale, style);
        Self::build_for(scale, style, corner * 2 + 8, h)
    }

    fn build_for(scale: f32, style: &ShadowStyle, w: i32, h: i32) -> Self {
        Self {
            img: render_shadow(w, h, scale, style),
            pad: style.pad_px(scale),
            corner: Self::corner_px(scale, style),
        }
    }

    /// One destination row (`sw` px wide) from template row `ty`: both corners verbatim, the
    /// middle repeats the template's centre pixel (slice copies instead of per-pixel mapping).
    fn build_row(&self, ty: i32, sw: i32, dst: &mut [u8]) {
        let tw = self.img.width as i32;
        let c = self.pad + self.corner; // template pixels before the stretch zone
        let rb = (sw * 4) as usize;
        let cl = (c * 4) as usize;
        let t = &self.img.bgra;
        let trow = (ty * tw * 4) as usize;
        dst[..cl].copy_from_slice(&t[trow..trow + cl]);
        let tr = trow + ((tw - c) * 4) as usize;
        dst[rb - cl..].copy_from_slice(&t[tr..tr + cl]);
        let px: [u8; 4] = t[trow + cl..trow + cl + 4].try_into().unwrap();
        for chunk in dst[cl..rb - cl].as_chunks_mut::<4>().0 {
            *chunk = px;
        }
    }

    /// Builds a `w`x`h` body shadow (padded) from the template.
    fn make(&self, w: i32, h: i32) -> Image {
        let pad = self.pad;
        let sw = w + pad * 2;
        let sh = h + pad * 2;
        let tw = self.img.width as i32;
        let th = self.img.height as i32;
        let c = pad + self.corner; // template pixels before the stretch zone
        debug_assert!(sw >= 2 * c + 2 && sh >= 2 * c + 2 && tw > 2 * c);
        let rb = (sw * 4) as usize; // destination row bytes
        let mut out = vec![0u8; rb * sh as usize];
        let cu = c as usize;
        for y in 0..cu {
            self.build_row(y as i32, sw, &mut out[y * rb..(y + 1) * rb]);
        }
        // Middle band: every row is identical → build once, replicate with memcpy.
        let mid_rows = (sh as usize) - 2 * cu;
        {
            let (head, tail) = out.split_at_mut((cu + 1) * rb);
            self.build_row(c, sw, &mut head[cu * rb..]);
            let src = &head[cu * rb..];
            for row in tail[..(mid_rows - 1) * rb].chunks_exact_mut(rb) {
                row.copy_from_slice(src);
            }
        }
        for y in (sh as usize - cu)..(sh as usize) {
            let ty = th - (sh - y as i32);
            self.build_row(ty, sw, &mut out[y * rb..(y + 1) * rb]);
        }
        Image {
            width: sw as u32,
            height: sh as u32,
            bgra: out,
        }
    }

    /// The rows of the padded image of a body `h` px tall that differ from those of a body
    /// `prev_h` px tall and as wide (both at least `min_body`): the bottom corner rows of the
    /// new image, and, when it grew, the rows from the old bottom corner rows down to them.
    /// The top corner rows and the middle rows above are the same in both.
    fn restretch_rows(&self, prev_h: i32, h: i32) -> std::ops::Range<i32> {
        let c = self.pad + self.corner;
        (prev_h.min(h) + self.pad * 2 - c)..(h + self.pad * 2)
    }

    /// Turns the padded image of a `w`x`prev_h` body at the top of `canvas` (rows of
    /// `(w + 2 pad) * 4` bytes, room for the new image) into that of a `w`x`h` body by
    /// writing `restretch_rows` only. The result is what `make(w, h)` builds.
    fn restretch(&self, w: i32, prev_h: i32, h: i32, canvas: &mut [u8]) {
        let sw = w + self.pad * 2;
        let sh = h + self.pad * 2;
        let th = self.img.height as i32;
        let c = self.pad + self.corner;
        debug_assert!(prev_h.min(h) >= self.min_body() && w >= self.min_body());
        let rb = (sw * 4) as usize;
        for y in self.restretch_rows(prev_h, h) {
            // A middle row above the bottom corner rows, the template's own row inside them.
            let ty = if y < sh - c { c } else { th - (sh - y) };
            let at = y as usize * rb;
            self.build_row(ty, sw, &mut canvas[at..at + rb]);
        }
    }

    /// Builds a body shadow `w` wide and exactly the template's body height (padded) by
    /// stretching every row horizontally (`build_for_height` templates).
    fn make_wide(&self, w: i32) -> Image {
        let pad = self.pad;
        let sw = w + pad * 2;
        let sh = self.img.height as i32;
        let c = pad + self.corner;
        debug_assert!(sw >= 2 * c + 2 && self.img.width as i32 > 2 * c);
        let rb = (sw * 4) as usize;
        let mut out = vec![0u8; rb * sh as usize];
        for y in 0..sh as usize {
            self.build_row(y as i32, sw, &mut out[y * rb..(y + 1) * rb]);
        }
        Image {
            width: sw as u32,
            height: sh as u32,
            bgra: out,
        }
    }
}

thread_local! {
    /// Templates in use, by (DPI, style): every fence on a monitor shares one.
    static TEMPLATES: RefCell<Vec<((u32, [u32; 4]), Weak<ShadowTemplate>)>> =
        const { RefCell::new(Vec::new()) };
}

/// The template for `dpi` and `style`, built once while any shadow window holds it.
fn shared_template(dpi: u32, scale: f32, style: &ShadowStyle) -> Rc<ShadowTemplate> {
    let key = (
        dpi,
        [style.sigma, style.offset_y, style.opacity, style.radius].map(f32::to_bits),
    );
    TEMPLATES.with_borrow_mut(|templates| {
        templates.retain(|(_, t)| t.strong_count() > 0);
        if let Some(t) = templates
            .iter()
            .find(|(k, _)| *k == key)
            .and_then(|(_, t)| t.upgrade())
        {
            return t;
        }
        let t = Rc::new(ShadowTemplate::build(scale, style));
        templates.push((key, Rc::downgrade(&t)));
        t
    })
}

struct ElasticShadow {
    key: (i32, i32, u32),
    base: Image,
    upload: LayeredImage,
    dirty: Vec<[i32; 4]>,
}

pub struct ShadowWindow {
    window: Window,
    style: ShadowStyle,
    template: Option<(u32, Rc<ShadowTemplate>)>,
    /// Horizontal-only template for the current short body height (DPI, body height): a
    /// rolled fence is 36 DIP tall, under the two-corner minimum of `template`, so its width
    /// changes would otherwise re-run the full Gaussian.
    short: Option<(u32, i32, ShadowTemplate)>,
    last: Option<(RECT, u32)>,
    /// The bitmap for `last` has been presented. The window keeps it, so its pixels are
    /// released right away and `set_alpha` only changes the blend.
    presented: bool,
    /// Constant alpha of the layered window (`SourceConstantAlpha`): the fence's whole-window
    /// fade drives it so the shadow fades with the plate.
    alpha: u8,
    ring: Option<SelectionRing>,
    /// While the body's height animates (`keep_upload`): the tallest body the animation
    /// reaches, and the DIB section the frames' bitmaps go through. A section of its own for
    /// every frame was up to half of what a roll frame's shadow cost.
    keep: Option<i32>,
    canvas: Option<LayeredImage>,
    elastic: Option<ElasticShadow>,
    /// While `keep` holds: the window keeps the size of the section's whole room and only its
    /// picture changes from frame to frame (`keep_size`); and the window has that size now.
    fixed: Option<i32>,
    roomy: bool,
    /// The frame outside a fence's edges (`set_grab_target`); none for a notice's shadow.
    grab: Rc<RefCell<Option<GrabEdges>>>,
    /// `Some(rows)`: only the body's first `rows` rows show, the shadow is cut off straight
    /// under them and has no bottom edge (`set_cut`); what the window shows now.
    cut: Option<i32>,
    last_cut: Option<i32>,
}

impl ShadowWindow {
    pub fn register_class() -> Result<WindowClass> {
        WindowClass::register(SHADOW_CLASS, ClassOptions::default())
    }

    pub fn create(class: &WindowClass, style: ShadowStyle) -> Result<Self> {
        // As `window::create_click_through`, and the grab frame follows the window.
        let grab: Rc<RefCell<Option<GrabEdges>>> = Rc::new(RefCell::new(None));
        let strips = grab.clone();
        let handler: MessageHandler =
            Box::new(move |hwnd, message, wparam, lparam| match message {
                msg::WM_MOUSEACTIVATE => Some(msg::MA_NOACTIVATE),
                msg::WM_NCHITTEST => Some(msg::HTTRANSPARENT),
                msg::WM_DESTROY => {
                    GRAB_SHADOWS.with(|s| s.borrow_mut().retain(|(h, _)| *h != hwnd));
                    // The message that asks the frames to follow went with this window: the
                    // next shadow that moves asks again.
                    if RESTACK_ASKED.with(Cell::get) == hwnd.0 as isize {
                        RESTACK_ASKED.with(|a| a.set(0));
                    }
                    // The watch of a drag of another program goes on with another shadow.
                    if DRAG_WATCH.with(Cell::get) == hwnd.0 as isize {
                        watch_foreign_drag(DRAGS.with(Cell::get) & DRAG_FOREIGN != 0);
                    }
                    Some(0)
                }
                msg::WM_TIMER if wparam == TIMER_DRAG_WATCH => {
                    foreign_drag_tick();
                    Some(0)
                }
                msg::WM_WINDOWPOSCHANGED => {
                    // SAFETY: lparam is the WINDOWPOS of the message being processed.
                    let (place, order) = unsafe {
                        (
                            window::windowpos_place_changed(lparam),
                            window::windowpos_order_changed(lparam),
                        )
                    };
                    if let Ok(g) = strips.try_borrow()
                        && let Some(g) = g.as_ref()
                    {
                        if place {
                            g.follow(hwnd);
                        } else if order {
                            // A shadow that only goes to another place among the windows:
                            // the frame stays as it is and goes there with it. A press on a
                            // fence's title puts every fence's windows in order again: each
                            // of the thirty frames was hidden for that and put around its
                            // fence again 80 ms later (stress round, the frames' cost with
                            // many fences).
                            ask_restack(hwnd);
                        }
                    }
                    None
                }
                WM_GRAB_RESTACK => {
                    restack_frames();
                    Some(0)
                }
                msg::WM_TIMER | WM_GRAB_SYNC => {
                    if let Ok(g) = strips.try_borrow()
                        && let Some(g) = g.as_ref()
                        // The shadow moved again since the timer was set: it waits for the rest.
                        && (message != msg::WM_TIMER || g.settle.due(hwnd))
                    {
                        g.place(hwnd);
                    }
                    Some(0)
                }
                _ => None,
            });
        let window = WindowBuilder::new(class)
            .title("shadow")
            .style(style::POPUP)
            .ex_style(
                style::EX_LAYERED
                    | style::EX_TRANSPARENT
                    | style::EX_NOACTIVATE
                    | style::EX_TOOLWINDOW,
            )
            .bounds(0, 0, 1, 1)
            .create(handler)?;
        Ok(Self {
            grab,
            window,
            style,
            template: None,
            short: None,
            last: None,
            presented: false,
            alpha: 255,
            ring: None,
            keep: None,
            cut: None,
            last_cut: None,
            canvas: None,
            elastic: None,
            fixed: None,
            roomy: false,
        })
    }

    /// The fence this shadow belongs to: a press up to 4 DIPs outside one of its edges
    /// resizes it (see `GrabEdges`).
    pub fn set_grab_target(&self, fence: HWND) {
        match GrabEdges::create(self.window.hwnd(), fence) {
            Ok(g) => {
                let frame = g.frame.hwnd();
                // A frame made while a drag is on is out of the way like the others.
                if DRAGS.with(Cell::get) != 0 {
                    let _ = desktop::set_cloak(frame, true);
                }
                *self.grab.borrow_mut() = Some(g);
                GRAB_SHADOWS.with(|s| s.borrow_mut().push((self.window.hwnd(), frame)));
            }
            Err(e) => tracing::warn!(error = %e, "no grab frame outside this fence's edges"),
        }
    }

    /// The fence's lock or roll state changed without the shadow moving: which edges can be
    /// grabbed from outside is asked again.
    pub fn resync_grab(&self) {
        if self.grab.borrow().is_some() {
            window::post_message(self.window.hwnd(), WM_GRAB_SYNC, 0, 0);
        }
    }

    /// `Some(h)` while the body's height animates towards at most `h` px: the bitmaps of the
    /// following `update`s share one DIB section tall enough for that body. `None` when the
    /// animation is over: the section is let go (the window keeps what was presented).
    pub fn keep_upload(&mut self, tallest_body: Option<i32>) {
        self.keep = tallest_body;
        if tallest_body.is_none() {
            self.canvas = None;
            self.fixed = None;
            // The window still has the animation's size: the next `update` gives it the
            // shadow's own, also for the body it showed last.
            if std::mem::take(&mut self.roomy) {
                self.last = None;
            }
        }
    }

    /// With `keep_upload`: the shadow window is `window_h` px tall while the height animates,
    /// the height its window has at the taller end of the animation; the frames change its
    /// picture only (the rows below the shadow are clear). For a fence whose own window keeps
    /// its size through the animation: a window that changes its size makes Windows find the
    /// window under the pointer anew each time (`LayeredImage::present_in_room`). A fence that
    /// gets smaller starts with its shadow's window at that height already, so its shadow
    /// asks nothing of Windows until the animation has landed.
    pub fn keep_size(&mut self, window_h: Option<i32>) {
        self.fixed = window_h.filter(|_| self.keep.is_some());
    }

    pub fn ring(&self) -> Option<SelectionRing> {
        self.ring
    }

    /// Adds or removes the selection ring; the next `update` renders it.
    pub fn set_ring(&mut self, ring: Option<SelectionRing>) {
        if self.ring != ring {
            self.ring = ring;
            self.invalidate();
        }
    }

    /// While a plate's height animates: the shadow of the following `update`s ends straight
    /// after the body's first `rows` rows, with its sides but without the edge under the body
    /// (the caller passes a body that much taller that the edge lies below the cut). That
    /// edge, a step away from the plate's moving edge, showed through the plate as a band.
    /// `None`: the whole shadow again.
    pub fn set_cut(&mut self, rows: Option<i32>) {
        self.cut = rows;
    }

    /// The size of the body the shadow shows for: `body_size`, less what `set_cut` cut off.
    pub fn shown_size(&self) -> Option<(i32, i32)> {
        self.body_size()
            .map(|(w, h)| (w, self.last_cut.map_or(h, |c| c.min(h))))
    }

    /// How far the shadow reaches beyond the body on each side at `dpi`.
    pub fn pad_px(&self, dpi: u32) -> i32 {
        self.style.pad_px(dpi.max(96) as f32 / 96.0)
    }

    /// Body size (device px) the current shadow bitmap was rendered for.
    pub fn body_size(&self) -> Option<(i32, i32)> {
        self.last.map(|(r, _)| (r.right - r.left, r.bottom - r.top))
    }

    pub fn hwnd(&self) -> HWND {
        self.window.hwnd()
    }

    pub fn set_style(&mut self, style: ShadowStyle) {
        if self.style != style {
            self.style = style;
            self.template = None;
            self.short = None;
            self.invalidate();
        }
    }

    /// Forgets the presented bitmap so the next `update` renders and presents it again (the
    /// window may have lost its content, e.g. across a display change).
    pub fn invalidate(&mut self) {
        self.last = None;
        self.presented = false;
        self.elastic = None;
    }

    /// Constant alpha the shadow is shown with (0 = invisible, 255 = the style's opacity).
    /// Changing it updates only the window's blend alpha — no bitmap, copy or re-render — so a
    /// whole-window fade can carry the shadow along frame by frame.
    /// Current constant alpha (see `set_alpha`).
    pub fn alpha(&self) -> u8 {
        self.alpha
    }

    pub fn set_alpha(&mut self, alpha: u8) {
        if alpha == self.alpha {
            return;
        }
        self.alpha = alpha;
        if let Some((body, dpi)) = self.last
            && self.presented
            && let Err(e) = layered::set_alpha(self.window.hwnd(), alpha)
        {
            // Rare: the call failed outright. (Content the system silently dropped is not
            // detected here; `invalidate` on display changes covers that.)
            tracing::warn!(error = %e, "shadow alpha update failed; re-rendering");
            self.last = None;
            self.update(body, dpi);
        }
    }

    fn make_bitmap(&mut self, w: i32, h: i32, dpi: u32) -> Image {
        let scale = dpi.max(96) as f32 / 96.0;
        let pad = self.style.pad_px(scale);
        if self.template.as_ref().is_none_or(|(d, _)| *d != dpi) {
            self.template = Some((dpi, shared_template(dpi, scale, &self.style)));
        }
        let tpl = &self.template.as_ref().unwrap().1;
        let min_body = tpl.min_body();
        let mut img = if w >= min_body && h >= min_body {
            tpl.make(w, h)
        } else if w >= min_body {
            // Short body (rolled title row, the tail of a roll / expand): a narrow template
            // for this exact height, stretched sideways — rebuilt only when the height or DPI
            // changes, so width changes of a rolled fence are memcpy-only.
            if self
                .short
                .as_ref()
                .is_none_or(|(d, sh, _)| (*d, *sh) != (dpi, h))
            {
                self.short = Some((
                    dpi,
                    h,
                    ShadowTemplate::build_for_height(scale, &self.style, h),
                ));
            }
            self.short.as_ref().unwrap().2.make_wide(w)
        } else {
            render_shadow(w, h, scale, &self.style)
        };
        if let Some(ring) = self.ring {
            draw_ring(&mut img, pad, w, h, scale, &ring);
        }
        img
    }

    /// The shadow supplies the small pieces of the plate that bulge beyond the
    /// native client area. Restore the former strips from the ordinary shadow,
    /// then paint only the new strips into the same DIB.
    pub fn update_outline(
        &mut self,
        body: RECT,
        dpi: u32,
        points: &[[f32; 2]],
        fill: pecofence_render::ColorF,
        rim: pecofence_render::ColorF,
    ) -> bool {
        let scale = dpi.max(96) as f32 / 96.0;
        let pad = self.style.pad_px(scale);
        let (w, h) = (body.right - body.left, body.bottom - body.top);
        if w <= 0 || h <= 0 || self.cut.is_some() {
            return false;
        }
        let dirty = exterior_strips(points, w, h, pad);
        let key = (w, h, dpi);
        if dirty.is_empty() && self.elastic.is_none() {
            return false;
        }
        if self
            .elastic
            .as_ref()
            .is_none_or(|overlay| overlay.key != key)
        {
            if dirty.is_empty() {
                return false;
            }
            let base = self.make_bitmap(w, h, dpi);
            let Ok(upload) = LayeredImage::new(base.width as i32, base.height as i32, &base.bgra)
            else {
                return false;
            };
            self.elastic = Some(ElasticShadow {
                key,
                base,
                upload,
                dirty: Vec::new(),
            });
        }
        let overlay = self.elastic.as_mut().unwrap();
        let pitch = overlay.base.width as usize * 4;
        let pixels = overlay.upload.pixels_mut();
        for &[l, t, r, b] in &overlay.dirty {
            for y in t..b {
                let row = y as usize * pitch;
                let bytes = row + l as usize * 4..row + r as usize * 4;
                pixels[bytes.clone()].copy_from_slice(&overlay.base.bgra[bytes]);
            }
        }
        for &[l, t, r, b] in &dirty {
            let coverage = outline_mask(points, [l, t, r, b], pad);
            let width = (r - l) as usize;
            for y in t..b {
                for x in l..r {
                    let sample = ((y - t) as usize * width) + (x - l) as usize;
                    let mask = f32::from(coverage[sample]) / 255.0;
                    let edge = (mask * (1.0 - mask) * 3.6).min(1.0);
                    let highlight = if x < pad || y < pad { 0.85 } else { 0.49 };
                    let a = fill.a * mask;
                    let glow = rim.a.max(0.57) * edge * highlight;
                    let i = y as usize * pitch + x as usize * 4;
                    let alpha = f32::from(overlay.base.bgra[i + 3]) / 255.0;
                    let channel =
                        |f: f32, r: f32| (255.0 * (f * a * (1.0 - glow) + r * glow)).round() as u8;
                    pixels[i..i + 4].copy_from_slice(&[
                        channel(fill.b, rim.b),
                        channel(fill.g, rim.g),
                        channel(fill.r, rim.r),
                        (255.0 * (glow + (1.0 - glow) * (a + (1.0 - a) * alpha))).round() as u8,
                    ]);
                }
            }
        }
        overlay.dirty = dirty;
        if overlay
            .upload
            .present(
                self.window.hwnd(),
                body.left - pad,
                body.top - pad,
                self.alpha,
            )
            .is_err()
        {
            self.invalidate();
            return false;
        }
        self.last = Some((body, dpi));
        self.last_cut = self.cut;
        self.presented = true;
        if overlay.dirty.is_empty() {
            self.elastic = None;
        }
        self.elastic.is_some()
    }
    /// Repositions/redraws the shadow for a fence body rectangle (screen pixels).
    pub fn update(&mut self, body: RECT, dpi: u32) {
        let scale = dpi.max(96) as f32 / 96.0;
        let w = body.right - body.left;
        let h = body.bottom - body.top;
        if w <= 0 || h <= 0 {
            return;
        }
        if self.last == Some((body, dpi)) && self.last_cut == self.cut {
            return;
        }
        let pad = self.style.pad_px(scale);
        if let Some(g) = self.grab.borrow().as_ref() {
            g.pad.set(pad);
            g.width.set((GRAB_EDGE_DIP * scale).round() as i32);
            // The body has another place or size: the frame goes and comes back around it
            // (`follow`). A new size is presented with the layered image, which tells the
            // window nothing (no WM_WINDOWPOSCHANGED): after a height set by the command
            // line, a fit or auto height without animation the frame stood around the old
            // body, under the fence, and the new edge had none.
            g.follow(self.window.hwnd());
        }
        // The rows of the image that are presented (`set_cut`).
        let shown_rows = self.cut.map_or(i32::MAX, |c| pad + c.max(1));
        // Pure move (same size, same DPI): the bitmap is still valid, so just reposition the
        // layered window — no re-upload, no lag behind the body while dragging.
        if let Some((prev, prev_dpi)) = self.last
            && prev_dpi == dpi
            && self.last_cut == self.cut
            && (prev.right - prev.left, prev.bottom - prev.top) == (w, h)
        {
            let sw = w + pad * 2;
            let sh = h + pad * 2;
            let _ = self.window.set_bounds_z(
                body.left - pad,
                body.top - pad,
                sw,
                sh,
                window::ZOrder::Keep,
                window::swp::NOSIZE,
            );
            self.last = Some((body, dpi));
            return;
        }
        if self.template.as_ref().is_none_or(|(d, _)| *d != dpi) {
            self.template = Some((dpi, shared_template(dpi, scale, &self.style)));
        }
        let tpl = &self.template.as_ref().unwrap().1;
        let min_body = tpl.min_body();
        let started = std::time::Instant::now();
        // A step of a height animation (`keep_upload`): the image in the kept section differs
        // from this one only in its height, so only the rows that differ are written, in
        // place. (Building the whole image and copying it into the section was 1.2 to 2.2 ms
        // of a roll frame for a 780 x 600 px fence at 150 %; these rows are a tenth of it.)
        if self.ring.is_none()
            && w >= min_body
            && h >= min_body
            && let Some((prev, prev_dpi)) = self.last
            && prev_dpi == dpi
            && prev.right - prev.left == w
            && prev.bottom - prev.top >= min_body
            && let Some(section) = self.canvas.as_mut()
            && section.size() == (w + pad * 2, prev.bottom - prev.top + pad * 2)
            && section.set_rows(h + pad * 2)
        {
            let prev_h = prev.bottom - prev.top;
            tpl.restretch(w, prev_h, h, section.pixels_mut());
            let written = started.elapsed();
            let (hwnd, x, y) = (self.window.hwnd(), body.left - pad, body.top - pad);
            let presented = if let Some(window_h) = self.fixed {
                self.roomy = true;
                section.present_in_room(hwnd, x, y, self.alpha, shown_rows, window_h)
            } else {
                self.roomy = false;
                section.present_top(hwnd, x, y, self.alpha, shown_rows)
            };
            tracing::trace!(
                target: "pecofence::render_timing",
                w,
                h,
                rows = tpl.restretch_rows(prev_h, h).len(),
                make_us = written.as_micros(),
                copy_us = 0,
                present_us = (started.elapsed() - written).as_micros(),
                "shadow stages"
            );
            match presented {
                Ok(()) => {
                    self.presented = true;
                    self.last = Some((body, dpi));
                    self.last_cut = self.cut;
                }
                Err(e) => {
                    tracing::warn!(error = %e, "shadow update failed");
                    self.presented = false;
                    // Retry with a full render on the next update.
                    self.last = None;
                    self.canvas = None;
                }
            }
            return;
        }
        let img = self.make_bitmap(w, h, dpi);
        if pecofence_core::brand::var_os("PECOFENCE_DEBUG_SHADOW").is_some() {
            let mut bmp = Vec::new();
            let (iw, ih) = (img.width as i32, img.height as i32);
            let size = 54 + (iw * ih * 4) as u32;
            bmp.extend_from_slice(b"BM");
            bmp.extend_from_slice(&size.to_le_bytes());
            bmp.extend_from_slice(&0u32.to_le_bytes());
            bmp.extend_from_slice(&54u32.to_le_bytes());
            bmp.extend_from_slice(&40u32.to_le_bytes());
            bmp.extend_from_slice(&iw.to_le_bytes());
            bmp.extend_from_slice(&(-ih).to_le_bytes());
            bmp.extend_from_slice(&1u16.to_le_bytes());
            bmp.extend_from_slice(&32u16.to_le_bytes());
            bmp.extend_from_slice(&[0u8; 24]);
            bmp.extend_from_slice(&img.bgra);
            let _ = std::fs::write("target/shadow_debug.bmp", bmp);
            let nz = img
                .bgra
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] > 0)
                .count();
            let maxa = img
                .bgra
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| p[3])
                .max()
                .unwrap_or(0);
            tracing::info!(
                w = iw,
                h = ih,
                pad,
                nonzero_alpha = nz,
                max_alpha = maxa,
                "shadow bitmap"
            );
        }
        // Presented once; the window keeps the content, so the DIB is released here and
        // fades go through `set_alpha`. While the height animates the section is kept for the
        // next frame's bitmap instead.
        let (iw, ih) = (img.width as i32, img.height as i32);
        let made = started.elapsed();
        let kept = self
            .canvas
            .take()
            .and_then(|mut section| section.refill(iw, ih, &img.bgra).then_some(section));
        let upload = match kept {
            Some(section) => Ok(section),
            None => {
                let room = self.keep.map_or(ih, |tallest| tallest + pad * 2);
                LayeredImage::with_room(iw, ih, room, &img.bgra)
            }
        };
        let copied = started.elapsed();
        let fixed = self.fixed;
        self.roomy = fixed.is_some();
        let presented = upload.and_then(|mut up| {
            let (hwnd, x, y) = (self.window.hwnd(), body.left - pad, body.top - pad);
            let done = if let Some(window_h) = fixed {
                up.present_in_room(hwnd, x, y, self.alpha, shown_rows, window_h)
            } else {
                up.present_top(hwnd, x, y, self.alpha, shown_rows)
            };
            if self.keep.is_some() {
                self.canvas = Some(up);
            }
            done
        });
        tracing::trace!(
            target: "pecofence::render_timing",
            w,
            h,
            rows = ih,
            make_us = made.as_micros(),
            copy_us = (copied - made).as_micros(),
            present_us = (started.elapsed() - copied).as_micros(),
            "shadow stages"
        );
        self.presented = match presented {
            Ok(()) => true,
            Err(e) => {
                tracing::warn!(error = %e, "shadow update failed");
                false
            }
        };
        if !self.presented {
            // Retry with a full render on the next update.
            self.last = None;
            return;
        }
        if pecofence_core::brand::var_os("PECOFENCE_DEBUG_SHADOW").is_some() {
            let r = window::window_rect(self.window.hwnd());
            tracing::info!(?r, visible = self.window.is_visible(), body = ?body, "shadow window placed");
        }
        self.last = Some((body, dpi));
        self.last_cut = self.cut;
    }

    /// Hides the shadow (showing and z-placing it happens through `hwnd()` by the fence
    /// window code, with no view borrow held).
    pub fn hide(&self) {
        self.window.hide();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alpha(img: &Image, x: i32, y: i32) -> u8 {
        img.bgra[((y * img.width as i32 + x) * 4 + 3) as usize]
    }

    /// The cut-out follows the rounded silhouette: the corner pixels outside the arc keep
    /// shadow (no light notch), the straight edges and the interior stay clear.
    #[test]
    fn shadow_follows_rounded_corners() {
        let style = ShadowStyle::DARK;
        let (w, h) = (40, 40);
        let img = render_shadow(w, h, 1.0, &style);
        let pad = style.pad_px(1.0);
        // Bottom-left body corner pixel lies outside the 8 px arc: shadowed.
        let corner = alpha(&img, pad, pad + h - 1);
        assert!(corner > 0, "corner pixel unshadowed: {corner}");
        // Just outside the body beside it is shadowed too, and the corner pixel (closer to the
        // body's mass) is no lighter than half of it: no bright notch against the shadow.
        let outside = alpha(&img, pad - 1, pad + h - 1);
        assert!(
            outside > 0 && corner * 2 >= outside,
            "{corner} vs {outside}"
        );
        // Interior and straight edges are fully cut out.
        assert_eq!(alpha(&img, pad + w / 2, pad + h / 2), 0);
        assert_eq!(alpha(&img, pad + w / 2, pad), 0);
        assert_eq!(alpha(&img, pad + w / 2, pad + h - 1), 0);
        assert_eq!(alpha(&img, pad, pad + h / 2), 0);
        // Same corner at 150 %: still continuous.
        let img = render_shadow(w, h, 1.5, &style);
        let pad = style.pad_px(1.5);
        assert!(alpha(&img, pad, pad + h - 1) > 0);
        assert_eq!(alpha(&img, pad + w / 2, pad + h / 2), 0);
    }

    fn assert_close(a: &Image, b: &Image, tol: i32, what: &str) {
        assert_eq!((a.width, a.height), (b.width, b.height), "{what}: size");
        let worst = a
            .bgra
            .iter()
            .zip(&b.bgra)
            .map(|(x, y)| (*x as i32 - *y as i32).abs())
            .max()
            .unwrap_or(0);
        assert!(worst <= tol, "{what}: max alpha difference {worst}");
    }

    /// The horizontal-only template reproduces the direct render for short bodies at every
    /// DPI (the shadow depends only on the distance to the nearest edge past the corners).
    #[test]
    fn short_body_template_matches_direct_render() {
        let style = ShadowStyle::DARK;
        for (w, h, scale) in [
            (400, 36, 1.0),
            (400, 36, 2.0),
            (800, 72, 2.0),
            (300, 60, 1.5),
        ] {
            let tpl = ShadowTemplate::build_for_height(scale, &style, h);
            assert!(w >= tpl.min_body());
            let sliced = tpl.make_wide(w);
            let direct = render_shadow(w, h, scale, &style);
            assert_close(&sliced, &direct, 1, &format!("{w}x{h}@{scale}"));
        }
    }

    /// The two-way nine-slice still matches the direct render after the row refactor.
    #[test]
    fn full_template_matches_direct_render() {
        let style = ShadowStyle::LIGHT;
        let tpl = ShadowTemplate::build(1.0, &style);
        let (w, h) = (200, 200);
        assert!(w >= tpl.min_body());
        assert_close(
            &tpl.make(w, h),
            &render_shadow(w, h, 1.0, &style),
            1,
            "200x200",
        );
    }

    /// A roll's frames: the rows rewritten in place give, byte for byte, the image built whole
    /// for every height, rolling up and opening again, at 100 % and at 150 %.
    #[test]
    fn rows_rewritten_for_a_new_height_give_the_image_built_whole() {
        for scale in [1.0, 1.5] {
            let style = ShadowStyle::DARK;
            let tpl = ShadowTemplate::build(scale, &style);
            let w = tpl.min_body() + 40;
            let tall = tpl.min_body() + 300;
            let rb = ((w + tpl.pad * 2) * 4) as usize;
            let mut canvas = vec![0u8; rb * (tall + tpl.pad * 2) as usize];
            let first = tpl.make(w, tall);
            canvas[..first.bgra.len()].copy_from_slice(&first.bgra);
            let mut prev = tall;
            let down = [
                tall - 1,
                tall - 40,
                tall - 170,
                tpl.min_body() + 3,
                tpl.min_body(),
            ];
            let up = [tpl.min_body() + 1, tpl.min_body() + 90, tall - 7, tall];
            for h in down.into_iter().chain(up) {
                tpl.restretch(w, prev, h, &mut canvas);
                let whole = tpl.make(w, h);
                assert!(
                    canvas[..whole.bgra.len()] == whole.bgra[..],
                    "scale {scale}: {prev} px to {h} px"
                );
                // Shrinking writes the bottom corner rows only; growing, those and the rows
                // the body grew by.
                let rows = tpl.restretch_rows(prev, h).len() as i32;
                assert_eq!(rows, tpl.pad + tpl.corner + (h - prev).max(0));
                prev = h;
            }
        }
    }

    /// The selection ring sits outside the body (white 1–3 DIP out, the hairline 3–4 DIP),
    /// concentric with its corners, and the band-only walk paints exactly what a walk over
    /// every pixel would.
    #[test]
    fn selection_ring_hugs_the_body_outside() {
        let ring = SelectionRing { radius_dip: 8.0 };
        for (w, h, scale, pad) in [(200, 100, 2.0, 56), (120, 72, 1.0, 28), (90, 36, 1.5, 42)] {
            let blank = || Image {
                width: (w + pad * 2) as u32,
                height: (h + pad * 2) as u32,
                bgra: vec![0u8; ((w + pad * 2) * (h + pad * 2) * 4) as usize],
            };
            let mut img = blank();
            draw_ring(&mut img, pad, w, h, scale, &ring);
            // Reference: the same coverage evaluated at every pixel.
            let radius = (ring.radius_dip * scale).min(w.min(h) as f32 * 0.5);
            let gap = RING_GAP_DIP * scale;
            let white = gap + RING_STROKE_DIP * scale;
            let outer = white + RING_HAIR_DIP * scale;
            let sw = w + pad * 2;
            for y in 0..h + pad * 2 {
                for x in 0..sw {
                    let fx = x as f32 + 0.5 - pad as f32;
                    let fy = y as f32 + 0.5 - pad as f32;
                    let dx = (fx - w as f32 / 2.0).abs() - (w as f32 / 2.0 - radius);
                    let dy = (fy - h as f32 / 2.0).abs() - (h as f32 / 2.0 - radius);
                    let d = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt()
                        + dx.max(dy).min(0.0)
                        - radius;
                    let aw = RING_WHITE_ALPHA * ring_band(d, gap, white);
                    let ah = RING_HAIR_ALPHA * ring_band(d, white, outer);
                    let c = aw * (1.0 - ah);
                    let a = ah + aw * (1.0 - ah);
                    let want = [c, c, c, a].map(|v| (v * 255.0).round() as u8);
                    let i = ((y * sw + x) * 4) as usize;
                    assert_eq!(&img.bgra[i..i + 4], &want, "{w}x{h}@{scale} at ({x},{y})");
                }
            }
            // Left of the body: mid-stroke white, then the hairline; the body stays clear.
            let row = (pad + h / 2) * sw;
            let mid = (pad as f32 - 2.0 * scale) as i32;
            let i = ((row + mid) * 4) as usize;
            assert_eq!(&img.bgra[i..i + 4], &[235, 235, 235, 235]);
            let hair = pad - white.ceil() as i32 - 1;
            let i = ((row + hair) * 4) as usize;
            assert_eq!(&img.bgra[i..i + 4], &[0, 0, 0, 115]);
            let inside = ((row + pad + 1) * 4) as usize;
            assert_eq!(img.bgra[inside + 3], 0);
        }
    }
}
