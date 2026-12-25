//! A fence docked at the left or right edge of the screen (停靠到屏幕两侧). Rolled up, its window
//! is a strip with the fence's name at that edge. Open, it stands beside the strips, and a small
//! window of its own (`StandIn`) keeps its strip among them. Everything else of a rolled fence
//! (hover, drag dwell, search, saving) is the rolled fence's own.
//!
//! The layout's rect of a docked fence lies flush with the edge, with the strip's top as its top
//! (`layout_rect`): the open fence may stand higher, where it would reach below the screen.

use super::*;
use pecofence_render::fence_chrome::{DOCK_GAP, DOCK_STRIP_W, StripLook};

/// How long the stand-in stays after the fence's window is the strip again: over the refreshes
/// in which the picture and the window's place may reach the screen apart.
const LEAVE_MS: u32 = 60;
/// How long the picture of a closed fence stays out of sight after its window went back to the
/// edge. The stand-in shows the strip meanwhile.
const MOVED: Duration = Duration::from_millis(40);

/// How long a fence that takes another one's place is there before that one goes: over the
/// refreshes in which its first picture may still be on the way.
const HAND_OVER: Duration = Duration::from_millis(50);

pub const DOCK_STRIP_CLASS: &str = "PecoFence.DockStrip";

/// The strip of a docked fence while its window stands open beside it.
pub(super) struct StandIn {
    /// (Ended before the window goes.)
    _drop: Option<DropTargetRegistration>,
    window: Window,
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    panel: Panel,
    glass: RefCell<pecofence_render::gpu_glass::GpuGlass>,
    /// What it was drawn from last; None: draw it again.
    drawn: Option<(String, FenceStyle, Theme, RECT, Option<u64>)>,
    _class: Rc<WindowClass>,
}

impl StandIn {
    fn create(ctx: &FenceContext, fence: &FenceWindow) -> Result<Self> {
        let class = WindowClass::shared(DOCK_STRIP_CLASS)?;
        let (queue, id) = (ctx.queue.clone(), fence.id);
        // (The view owns this window.)
        let view = Rc::downgrade(&fence.view);
        let window = WindowBuilder::new(&class)
            .title("PecoFence strip")
            .style(style::POPUP)
            .ex_style(style::EX_TOOLWINDOW | style::EX_NOACTIVATE | style::EX_NOREDIRECTIONBITMAP)
            .parent(fence.hwnd())
            .bounds(0, 0, 1, 1)
            .create(Box::new(move |hwnd, m, _, _| {
                match m {
                    msg::WM_MOUSEACTIVATE => return Some(msg::MA_NOACTIVATE),
                    msg::WM_TIMER => {
                        window::kill_timer(hwnd, 1);
                        desktop::hide_window(hwnd);
                    }
                    // As a click on the arrow: a fence the pointer opened stays open, one that
                    // stays open rolls up. The second click of a double-click does nothing.
                    msg::WM_LBUTTONDOWN => {
                        let double = pecofence_platform::sysparams::double_click_time_ms();
                        let view = view.upgrade()?;
                        let mut view = view.borrow_mut();
                        let pressed = &mut view.as_mut()?.strip_pressed;
                        if !pressed.is_some_and(|at| at.elapsed().as_millis() < u128::from(double))
                        {
                            *pressed = Some(Instant::now());
                            queue.push(Command::ToggleRollUp(id));
                        }
                    }
                    msg::WM_RBUTTONUP => {
                        let p = window::cursor_pos();
                        let shown = view.upgrade()?.borrow().as_ref()?.active;
                        queue.push(Command::FenceMenu {
                            fence: shown,
                            x: p.x,
                            y: p.y,
                        });
                    }
                    _ => return None,
                }
                Some(0)
            }))?;
        crate::desktop_peek::window_made(window.hwnd());
        let _ = dwm::set_transitions_disabled(window.hwnd(), true);
        let target = ctx.stack.create_target(window.hwnd())?;
        let root = ctx.stack.compositor.create_container_visual();
        target.set_root(&root);
        let panel = Panel::new(&ctx.stack)?;
        root.children().insert_at_top(&panel.visual);
        Ok(Self {
            _drop: DropTargetRegistration::register(window.hwnd(), fence.drop_handler(ctx)).ok(),
            window,
            _target: target,
            root,
            panel,
            glass: RefCell::default(),
            drawn: None,
            _class: class,
        })
    }

    pub(super) fn set_opacity(&self, opacity: f32) {
        self.root.set_opacity(opacity);
    }

    /// The wallpaper or the theme changed.
    pub(super) fn redraw_next(&mut self) {
        self.drawn = None;
    }

    pub(super) fn recreate(&mut self, stack: &RenderStack) {
        self.glass.borrow_mut().reset();
        self.drawn = None;
        if let Err(error) = self.panel.recreate(stack) {
            tracing::error!(%error, "surface recreation failed");
        }
    }
}

impl FenceViewState {
    /// The window is the strip of a docked fence.
    pub(super) fn strip_shows(&self) -> bool {
        self.dock.is_some() && self.at_strip
    }

    /// A docked fence slides out from beside its strip, or back.
    pub(super) fn dock_rolls(&self) -> bool {
        self.dock.is_some() && self.roll_anim.is_some()
    }

    pub(super) fn docked_right(&self) -> bool {
        self.dock == Some(HorizontalAnchor::Right)
    }

    fn px(&self, dip: f32) -> i32 {
        (dip * self.scale()).round() as i32
    }

    /// The name on the strip: that of the tab on show.
    pub(super) fn strip_name(&self) -> &str {
        let shown = self.tabs.iter().find(|t| t.id == self.active);
        shown.map_or(&self.title, |t| &t.title)
    }

    /// Width and height of the strip (px): as high as the name needs.
    pub(super) fn strip_px(&self) -> (i32, i32) {
        let h = self.chrome.strip_height(self.strip_name());
        (self.px(DOCK_STRIP_W), self.px(h))
    }

    /// The width (px) the title row is laid out for: the window's, or behind a strip the open
    /// fence's, so that nothing of the row is found on the strip.
    pub(super) fn row_w_px(&self) -> i32 {
        if let Some(w) = self.row_w_for.get() {
            w
        } else if self.strip_shows() {
            self.expanded_w_px
        } else {
            self.chrome_panel.size_px().0
        }
    }

    /// The strip on the screen: at the edge of the work area, at its place there.
    pub(super) fn strip_rect(&self) -> RECT {
        let (work, (w, h)) = (self.dock_work, self.strip_px());
        let left = if self.docked_right() {
            work.right - w
        } else {
            work.left
        };
        let top = self.dock_top.min(work.bottom - h).max(work.top);
        RECT {
            left,
            top,
            right: left + w,
            bottom: top + h,
        }
    }

    /// The open fence on the screen: beside the strips, level with its own, or as much higher as
    /// it needs to stay on the screen.
    pub(super) fn dock_open_rect(&self) -> RECT {
        let work = self.dock_work;
        let beside = self.px(DOCK_STRIP_W) + self.px(DOCK_GAP);
        let w = self.expanded_w_px.min(work.right - work.left - beside);
        let h = self.expanded_h_px.min(work.bottom - work.top);
        let left = if self.docked_right() {
            work.right - beside - w
        } else {
            work.left + beside
        };
        let top = self.dock_top.min(work.bottom - h).max(work.top);
        RECT {
            left,
            top,
            right: left + w,
            bottom: top + h,
        }
    }

    /// The pointer is on the strip, or, while the fence is open, anywhere between the edge and
    /// the fence: on the way to it, or along the edge to the next strip.
    pub(super) fn on_stand_in(&self, pt: pecofence_platform::POINT) -> bool {
        let (mut r, open) = (self.strip_rect(), self.dock_open_rect());
        if !self.at_strip {
            (r.top, r.bottom) = (r.top.min(open.top), r.bottom.max(open.bottom));
        }
        self.dock.is_some()
            && pt.x >= r.left.min(open.right)
            && pt.x < r.right.max(open.left)
            && pt.y >= r.top
            && pt.y < r.bottom
    }

    /// How a strip is drawn: the fence's look, its tab colour (or its tint) over all of it.
    pub(super) fn strip_style(&self) -> FenceStyle {
        let shown = self.tabs.iter().find(|t| t.id == self.active);
        let color = shown.and_then(|t| t.color);
        FenceStyle {
            tint: (color.map(|c| ColorF::from_rgba8(c[0], c[1], c[2], 0xFF))).or(self.style.tint),
            tint_title_only: false,
            tab_rail: 0.0,
            title_below: false,
            dock: self.dock,
            strip: Some(StripLook {
                right: self.docked_right(),
            }),
            ..self.style
        }
    }

    /// The rounded shape of a strip `w` x `h` px: straight at the edge of the screen.
    pub(super) fn clip_strip(&self, root: &ContainerVisual, w: i32, h: i32) -> Result<()> {
        let radius = self.theme.strip_radius * self.scale();
        let side = radius.ceil();
        let left = if self.docked_right() { 0.0 } else { -side };
        self.motion
            .clip_rounded_at(root, (left, 0.0), w as f32 + side, h as f32, radius)
    }

    /// Draws the stand-in when it would look otherwise than it does.
    pub(super) fn draw_stand_in(&mut self) -> Result<()> {
        let Some(mut s) = self.stand_in.take() else {
            return Ok(());
        };
        let (at, style) = (self.strip_rect(), self.strip_style());
        let theme = self.strip_theme.unwrap_or_else(|| {
            (self.material_foreground()).with_label_color(self.behavior.label_color.get())
        });
        let look = (
            self.strip_name().to_string(),
            style,
            theme,
            at,
            self.live_drawn,
        );
        let mut drawn = Ok(());
        if s.drawn.as_ref() != Some(&look) {
            if s.drawn.is_none() {
                s.glass.borrow_mut().take_inks(&self.gpu_glass.borrow());
            }
            drawn = self.draw_stand_in_as(&mut s, at, theme, style);
            s.drawn = drawn.is_ok().then_some(look);
        }
        s.root.set_opacity(self.idle_opacity_applied);
        self.stand_in = Some(s);
        drawn
    }

    fn draw_stand_in_as(
        &mut self,
        s: &mut StandIn,
        at: RECT,
        theme: Theme,
        style: FenceStyle,
    ) -> Result<()> {
        let (w, h, scale) = (at.right - at.left, at.bottom - at.top, self.scale());
        self.clip_strip(&s.root, w, h)?;
        s.panel.resize(w, h)?;
        let wallpaper = self.backdrops.for_mode(self.backdrop_mode()).clone();
        let live_frames = self.live_frames.clone();
        let key = format!("{}:strip", self.backdrop_key);
        let mid = (at.left + w / 2, at.top + h / 2);
        let crop = (wallpaper.iter())
            .find(|b| b.holds(mid.0, mid.1))
            .or(wallpaper.first())
            .map(|b| b.crop_screen_rect(at.left, at.top, w, h));
        let backdrop = match &crop {
            Some(_) if self.theme.liquid_glass => Backdrop::GpuGlass {
                material: &s.glass,
                wallpaper: &wallpaper,
                rect: [at.left, at.top, w, h],
                scale,
                live: live_frames
                    .under((at.left, at.top, w, h))
                    .map(|f| f.glass(scale)),
            },
            Some(image) => {
                let (width, height) = (w as f32 / scale, h as f32 / scale);
                Backdrop::Glass(
                    BackdropCrop {
                        image,
                        key: &key,
                        width,
                        height,
                    },
                    scale,
                )
            }
            None => Backdrop::Solid,
        };
        let (chrome, opacity) = (self.chrome.clone(), self.material_opacity());
        let clear = self.is_clear();
        let bitmaps = self.bitmaps.clone();
        bitmaps.borrow_mut().remove(&key);
        let ok = s.panel.draw(self.dpi, |session, wd, hd| {
            chrome.draw(
                session,
                &mut bitmaps.borrow_mut(),
                &theme,
                scale,
                wd,
                hd,
                backdrop,
                self.strip_name(),
                None,
                None,
                None,
                true,
                1.0,
                opacity,
                &[],
                None,
                TitleDeco::default(),
                TitleState {
                    plate_clear: if clear { 1.0 } else { 0.0 },
                    ..TitleState::default()
                },
                style,
            )
        })?;
        bitmaps.borrow_mut().remove(&key);
        self.note_draw_result(ok);
        Ok(())
    }

    /// The roll of a docked fence. Its window has the size of the open fence from the first
    /// moment to the last, and the compositor slides the picture out from beside the strips, or
    /// back: nothing is drawn or sized meanwhile. (`FrameHandle::dock_step` places the window.)
    pub(super) fn start_dock_roll(&mut self, rolled: bool, now: Instant) {
        self.height_anim = None;
        self.capped_h_px = None;
        self.anim_upward = false;
        self.finish_content_swap_now();
        if !rolled {
            if self.follows_grid() {
                self.expanded_h_px = self.fitting_height_px();
            }
            self.rolled_up = false;
            if self.script.is_some() {
                self.queue.push(Command::ToolShownChanged);
            }
        }
        // The pointer went along the strips from one fence to the next: the two change places at
        // once, as the menus of a menu bar do. The other one goes when this one has been there
        // for a moment (`dock_step`): before, there was neither for two pictures.
        let here = (self.hwnd, self.strip_rect().left);
        let mut hands_over = std::mem::take(&mut self.dock_hands_over);
        self.dock_takes = None;
        self.dock_asked = now;
        if rolled {
            self.keeps_no_place();
        } else if self.peeking
            && let Some(other) = self.behavior.dock_open.replace(Some(here))
            && other.0 != self.hwnd
            && other.1 == here.1
        {
            hands_over = true;
            self.dock_takes = Some(other.0);
        }
        let slide = Duration::from_millis(self.behavior.dock_slide_ms.get().into());
        let (dur, curve) = match rolled {
            true if hands_over => (Duration::ZERO, Curve::Linear),
            false if hands_over => (HAND_OVER, Curve::Linear),
            true => ((slide / 2).max(motion::FASTER), Curve::Smooth),
            false if self.theme.liquid_glass => (slide, Curve::Smooth),
            false => (slide, Curve::Decelerate),
        };
        tracing::debug!(
            fence = %self.fence_id,
            rolled,
            peeking = self.peeking,
            hands_over,
            open = ?self.dock_open_rect(),
            ms = dur.as_millis(),
            "roll starts"
        );
        let mut ends = [self.strip_px().1 as f32, self.expanded_h_px as f32];
        if rolled {
            ends.reverse();
        }
        self.roll_anim = Some(RollAnim {
            height: Tween::new(ends[0], ends[1], self.anim_dur(dur), curve, now),
            width: None,
            rolled_at_end: rolled,
            drawn_ahead: false,
        });
        // (The arrow stands as at the end from the start: the picture is not drawn meanwhile.)
        self.roll_t = Tween::at(rolled as u8 as f32, now);
        if rolled && hands_over && self.dock_opened == 2 {
            // (Its shadow goes now, the picture with the next frame, `dock_step`: with both in
            // one, the shadow was seen alone for a picture.)
            self.dock_opened = 3;
        } else if !self.at_strip {
            self.slide(rolled, dur, curve);
        }
        // (Not a frame later: gone at once, a fence left its shadow behind.)
        self.apply_shadow_alpha(now);
        if self.clock.is_some() {
            self.arm_clock();
        }
        self.frames.request();
    }

    /// The pointer is on the strip, and has not pressed on a window that covers it.
    fn pointer_rests_on_strip(&self) -> bool {
        let (r, p) = (self.strip_rect(), window::cursor_pos());
        let there = p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom;
        there && !(self.dock_from_edge && window::key_down_async(msg::VK_LBUTTON))
    }

    /// The pointer left the strip before the wait was over: the fence stays closed. Nothing of
    /// it was seen yet.
    fn call_off_opening(&mut self) {
        tracing::debug!(fence = %self.fence_id, "docked fence not opened: the pointer left before the wait was over");
        let before = self.dock_takes;
        self.peeking = false;
        self.dock_hands_over = true;
        self.start_roll_anim(true);
        if let Some(other) = before {
            // That fence is still the open one of the edge.
            let edge = self.strip_rect().left;
            self.behavior.dock_open.set(Some((other, edge)));
        }
    }

    /// The next strip the pointer comes to does not take this fence's place (`Behavior::dock_open`).
    pub(super) fn keeps_no_place(&self) {
        let open = self.behavior.dock_open.get();
        self.behavior
            .dock_open
            .set(open.filter(|o| o.0 != self.hwnd));
    }

    /// The picture goes `out` of the window at the side of the strips, or into it.
    pub(super) fn slide(&self, out: bool, dur: Duration, curve: Curve) {
        let r = self.dock_open_rect();
        let far = if self.docked_right() {
            r.right - r.left
        } else {
            r.left - r.right
        };
        let x = if out { far as f32 } else { 0.0 };
        if dur.is_zero() {
            let _ = self.motion.stop(&self.root, Prop::Offset);
            self.root.set_offset(x, 0.0, 0.0);
        } else {
            let _ = self.motion.move_to(&self.root, x, 0.0, dur, curve);
        }
    }

    /// How much of a docked fence is still, or again, out of sight while it slides (0 ..= 1).
    pub(super) fn dock_hidden(&self, now: Instant) -> f32 {
        let Some(anim) = self.roll_anim.as_ref().filter(|_| self.dock.is_some()) else {
            return 0.0;
        };
        let (from, to) = (anim.height.origin(), anim.height.target());
        let way = (anim.height.value_at(now) - from) / (to - from);
        if anim.rolled_at_end { way } else { 1.0 - way }
    }

    /// How much of its shadow a docked fence has. It lies where the fence stands once it is
    /// open, so an opening fence gets it when it has arrived, and a closing one has none:
    /// before, it was seen as the outline of a fence that was not there.
    pub(super) fn dock_shadow(&self, now: Instant) -> f32 {
        let roll = self.roll_anim.as_ref().filter(|_| self.dock.is_some());
        let arrived = self.dock_opened == 2;
        roll.is_none_or(|a| arrived && !a.rolled_at_end && a.height.is_done(now)) as u8 as f32
    }
}

impl FrameHandle {
    /// One frame of a docked fence's roll (None: this fence runs none).
    pub(super) fn dock_step(&self, now: Instant, more: bool) -> Option<bool> {
        let r = {
            let mut guard = self.view.borrow_mut();
            let v = guard.as_mut()?;
            let anim = v.roll_anim.as_ref().filter(|_| v.dock.is_some())?;
            let (rolled, done) = (anim.rolled_at_end, anim.height.is_done(now));
            // The frames before the slide are the last ones of the wait: the pointer may still
            // go. (Over another open fence, which it takes the place of, until the last one.)
            let waits = v.at_strip || v.dock_opened < if v.dock_takes.is_some() { 1 } else { 2 };
            if !rolled && waits && v.peeking && v.pointer_peek {
                if !v.pointer_rests_on_strip() {
                    v.call_off_opening();
                    return Some(true);
                }
                if v.dock_opened == 1 && !v.at_strip && now < v.dock_due {
                    return Some(true);
                }
            }
            if v.at_strip && !rolled {
                // The first frame of an opening: the stand-in shows. With the next one the
                // picture goes out of the window's sight behind it, and with the third the
                // window leaves. Windows shows what one frame changes a picture apart: in one
                // and the same, the strip was gone, or seen beside its place, for a picture.
                (v.at_strip, v.dock_opened) = (false, 0);
                drop(guard);
                sync_stand_in(&self.view, self.hwnd);
                return Some(true);
            }
            v.apply_shadow_alpha(now);
            match (rolled, v.dock_opened) {
                (false, 0) => {
                    v.dock_opened = 1;
                    v.slide(true, Duration::ZERO, Curve::Linear);
                    if v.dock_takes.is_some() {
                        v.hover_opens();
                    }
                    return Some(true);
                }
                (false, 1) => {
                    v.dock_opened = 2;
                    // (The pointer is on the strip, not on the title.)
                    v.title_hover = false;
                    v.chrome_fades.snap(ChromeKey::Hover, 0.0, now);
                    v.dock_open_rect()
                }
                (true, 3) => {
                    v.dock_opened = 2;
                    v.slide(true, Duration::ZERO, Curve::Linear);
                    return Some(true);
                }
                _ if !done => return Some(true),
                // Back the same way: the window is the strip again with one frame, its picture
                // comes into sight some frames later, and then the stand-in goes. (With the next
                // frame, Windows now and then showed the picture before it had moved the window:
                // the strip was there twice, the second one where the fence had been.)
                (true, 2) => {
                    (v.at_strip, v.dock_opened, v.dock_due) = (true, 4, now + MOVED);
                    v.strip_rect()
                }
                (true, 4) if now < v.dock_due => return Some(true),
                (true, _) => {
                    v.at_strip = true;
                    v.slide(false, Duration::ZERO, Curve::Linear);
                    drop(guard);
                    self.land(Some(true));
                    sync_stand_in(&self.view, self.hwnd);
                    return Some(more);
                }
                (false, _) => {
                    let other = v.dock_takes.take();
                    tracing::debug!(
                        first_frame_ms = (v.dock_slid - v.dock_asked).as_millis(),
                        last_frame_ms = v.dock_asked.elapsed().as_millis(),
                        "docked fence open: from the end of the rest"
                    );
                    drop(guard);
                    self.land(Some(false));
                    if let Some(other) = other {
                        window::post_message(other, WM_APP_DOCK_HAND_OVER, 0, 0);
                    }
                    return Some(more);
                }
            }
        };
        // No borrow held: WM_SIZE lays everything out and draws it at the new size.
        let _ =
            window::set_window_bounds(self.hwnd, r.left, r.top, r.right - r.left, r.bottom - r.top);
        if let Some(v) = self.view.borrow_mut().as_mut().filter(|v| !v.at_strip) {
            // The way counts from here: drawing the open fence is not part of it.
            let now = Instant::now();
            v.dock_slid = now;
            let (dur, curve) = v.roll_anim.as_mut().map(|a| a.height.restart(now))?;
            let at_once = v.dock_takes.is_some();
            v.slide(false, if at_once { Duration::ZERO } else { dur }, curve);
            if v.peeking {
                window::set_timer(self.hwnd, TIMER_PEEK_CLOSE, PEEK_CLOSE_MS);
                // (Above a window all strips of the edge come with it, not before.)
                if !at_once {
                    v.hover_opens();
                }
            }
        }
        Some(true)
    }
}

/// Shows the stand-in at the strip's place while the fence is open and shown there, and hides it
/// otherwise. No borrow may be held.
pub(super) fn sync_stand_in(view: &ViewCell, hwnd: HWND) {
    let (strip, show, at, soon) = {
        let mut guard = view.borrow_mut();
        let Some(v) = guard.as_mut().filter(|v| v.stand_in.is_some()) else {
            return;
        };
        let r = window::window_rect(hwnd);
        let mut at = v.strip_rect();
        let mut show = v.dock.is_some()
            && !v.at_strip
            && desktop::is_visible(hwnd)
            && !matches!(v.vis_fade, Some(VisFade::Hiding { .. }));
        if show && v.dragged() {
            // In the hand: the strip goes along the edge with the fence, and away with it.
            let home = v.dock_open_rect();
            let near = v.px(DOCK_STRIP_W);
            show = (r.left - home.left).abs() <= near || (r.right - home.right).abs() <= near;
            let h = at.bottom - at.top;
            at.top = r.top.min(v.dock_work.bottom - h).max(v.dock_work.top);
            at.bottom = at.top + h;
        } else if show {
            let _ = v.draw_stand_in();
        }
        let soon = v.strip_shows() && desktop::is_visible(hwnd);
        let Some(s) = v.stand_in.as_ref() else {
            return;
        };
        (s.window.hwnd(), show, at, soon)
    };
    if show {
        window::kill_timer(strip, 1);
        let _ = window::set_window_bounds(
            strip,
            at.left,
            at.top,
            at.right - at.left,
            at.bottom - at.top,
        );
        desktop::show_no_activate(strip);
        stack_stand_in(view, hwnd);
    } else if soon && desktop::is_visible(strip) {
        window::set_timer(strip, 1, LEAVE_MS);
    } else {
        desktop::hide_window(strip);
    }
}

/// The stand-in lies above its fence, wherever that goes among the windows.
pub(super) fn stack_stand_in(view: &ViewCell, hwnd: HWND) {
    let guard = view.try_borrow().ok();
    let strip = guard.and_then(|v| Some(v.as_ref()?.stand_in.as_ref()?.window.hwnd()));
    if let Some(strip) = strip.filter(|s| desktop::is_visible(*s)) {
        let placed = if desktop::is_topmost(hwnd) {
            desktop::set_topmost(strip, true)
        } else {
            desktop::insert_above(strip, hwnd).map(|_| ())
        };
        if let Err(error) = placed {
            tracing::debug!(%error, "the strip of an open docked fence keeps its place among the windows");
        }
    }
}

/// `WM_APP_DOCK_HAND_OVER`: the pointer has gone on to the strip of another fence, which opens in
/// this one's place.
pub(super) fn on_hand_over(h: &handler::HandlerCtx) -> Option<isize> {
    if let Some(v) = h.view.borrow_mut().as_mut()
        && v.peeking
        && v.pointer_peek
        && !v.typed_into()
        // (The drag of an icon out of it goes on over the next fence.)
        && v.drag.is_none()
        && !v.ole_drag
    {
        v.peeking = false;
        v.dock_hands_over = true;
        v.start_roll_anim(true);
    }
    Some(0)
}

impl FenceWindow {
    pub fn dock(&self) -> Option<HorizontalAnchor> {
        self.view.borrow().as_ref().and_then(|v| v.dock)
    }

    /// Docked or not from now on. The window keeps its place and size: the caller moves it
    /// (`App::set_fence_dock`).
    pub fn set_dock(&self, ctx: &FenceContext, side: Option<HorizontalAnchor>) {
        if self.dock() == side {
            return;
        }
        let stand_in = side.and_then(|_| {
            StandIn::create(ctx, self)
                .inspect_err(|error| tracing::warn!(%error, "no window for the strip of an open docked fence"))
                .ok()
        });
        let mut before = None;
        self.with_view(|v| {
            tracing::debug!(fence = %v.fence_id, from = ?v.dock, to = ?side, rolled = v.rolled_up, "fence docked at a side edge, or no longer");
            v.keeps_no_place();
            v.slide(false, Duration::ZERO, Curve::Linear);
            v.dock = side;
            (v.at_strip, v.dock_opened) = (false, 2);
            // (Its window goes when nothing is borrowed.)
            before = std::mem::replace(&mut v.stand_in, stand_in);
            if side.is_some() {
                v.set_row_bottom(false, "docked at a side edge");
            }
            v.sync_edge_top();
        });
    }

    /// The fence was shown or hidden: so is its strip beside it while it is open.
    pub fn sync_strip(&self) {
        sync_stand_in(&self.view, self.hwnd());
    }

    /// The strip on the screen, whether it is the fence's window now or its stand-in.
    pub fn strip_rect(&self) -> Option<RECT> {
        let guard = self.view.try_borrow().ok()?;
        guard
            .as_ref()
            .filter(|v| v.dock.is_some())
            .map(|v| v.strip_rect())
    }

    /// Window rect `r` of a docked fence as the layout has it; that of any other fence as it is.
    pub fn layout_rect(&self, r: RECT) -> RECT {
        let guard = self.view.borrow();
        let Some(v) = guard.as_ref().filter(|v| v.dock.is_some() && !v.at_strip) else {
            return r;
        };
        let (home, work) = (v.dock_open_rect(), v.dock_work);
        let (dx, flush) = if v.docked_right() {
            (work.right - home.right, r.right == work.right)
        } else {
            (work.left - home.left, r.left == work.left)
        };
        if flush {
            return r;
        }
        let top = if r.top == home.top { v.dock_top } else { r.top };
        RECT {
            left: r.left + dx,
            top,
            right: r.right + dx,
            bottom: top + r.bottom - r.top,
        }
    }

    /// Docked, the fence's place along the edge is `top` now; the window goes there (`glide`: it
    /// travels, true when it does). `work`: the work area it is docked in.
    pub fn move_strip(&self, top: i32, work: RECT, glide: bool) -> bool {
        let mut to = None;
        self.with_view(|v| {
            (v.dock_top, v.dock_work) = (top, work);
            let r = if v.at_strip {
                v.strip_rect()
            } else {
                v.dock_open_rect()
            };
            to = Some(r).filter(|r| v.roll_anim.is_none() && *r != window::window_rect(v.hwnd));
        });
        let glides = glide && to.is_some_and(|r| self.glide_to(r));
        if let Some(r) = to.filter(|_| !glides) {
            self.set_bounds(r);
        }
        sync_stand_in(&self.view, self.hwnd());
        glides
    }

    /// The pointer rested at the edge of the screen over the strip, which another window may
    /// cover: the fence opens as from a pointer that rests on the strip.
    pub fn open_from_edge(&self) {
        self.with_view(|v| {
            if v.strip_shows()
                && v.rolled_up
                && !v.peek_blocked
                && v.roll_anim.is_none()
                && !v.retired
                && desktop::is_visible(v.hwnd)
            {
                let due = Duration::from_millis(v.behavior.dock_frames_ms().into());
                (v.dock_due, v.dock_from_edge) = (Instant::now() + due, true);
                v.hover_open();
            }
        });
    }

    /// `settle_rolled_size` of a docked fence: its strip, as high as its name needs now.
    pub(super) fn settle_strip(&self) -> Option<RECT> {
        let mut at = None;
        self.with_view(|v| {
            if v.rolled_up && !v.peeking && v.roll_anim.is_none() && !v.retired {
                (v.at_strip, v.column_collapsed, v.compact_collapsed) = (true, false, false);
                at = Some(v.strip_rect());
            }
        });
        let at = at.filter(|at| *at != self.rect())?;
        let _ = (self.window).set_bounds(at.left, at.top, at.right - at.left, at.bottom - at.top);
        self.with_view(|v| v.update_shadow_now());
        Some(at)
    }
}
