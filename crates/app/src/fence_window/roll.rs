//! Roll-up / expand height tween, auto-height settle, hover-peek close, whole-window show / hide fades and shadow coordination.

use super::*;

/// Whether the rolled-up row of a fully transparent fence shows its plate: under the pointer,
/// and at rest when the row has no name to be found by.
pub(super) fn rolled_row_needs_plate(pointer_inside: bool, title: &str) -> bool {
    pointer_inside || title.trim().is_empty()
}

/// The rolled state the chrome shows: the end state of a roll in flight, else the resting one.
pub(super) fn roll_target_of(rolling_to: Option<bool>, rolled_up: bool) -> bool {
    rolling_to.unwrap_or(rolled_up)
}

/// Top of window rect `r` once it is `h` tall: the top edge stays, or the bottom edge when the
/// title row is at the bottom (a 向上展开 fence that opened upward).
/// A height animation may size its window once (`FenceWindow::on_frame`) with PECOFENCE_SIZE_ONCE
/// in the environment. Without it the window takes a size at every step, as in 0.5.5: on a PC
/// with a graphics card the first pictures of an animation that follows a rest reach the screen
/// late (owner's PC, release test of 0.5.6, a roll-up at 1/30 speed: the screen stood up to
/// 0.14 s behind the program until 0.28 s after the command). A window sized at every step
/// gets shorter on time meanwhile, with a straight lower edge; one that keeps its size shows
/// nothing of the roll-up until the pictures come.
pub(super) fn sizes_once() -> bool {
    static ONCE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ONCE.get_or_init(|| {
        let once = pecofence_core::brand::var_os("PECOFENCE_SIZE_ONCE").is_some();
        if once {
            tracing::info!(
                "PECOFENCE_SIZE_ONCE: height animations size their window once where they can"
            );
        }
        once
    })
}

/// For the desktop tests (`title-bottom.ps1`): with PECOFENCE_HOLD_STEPS=<n> in the environment
/// the first n steps of every height animation make no picture (the window takes its size at
/// each of them; nothing is drawn and the compositor is told nothing), as on a PC where the
/// pictures of an animation that follows a rest reach the screen later than the window's sizes.
/// What shows meanwhile is the last picture, where the compositor keeps it for the new size.
pub(super) fn held_steps() -> u32 {
    static HOLD: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *HOLD.get_or_init(|| {
        let steps = pecofence_core::brand::var_os("PECOFENCE_HOLD_STEPS")
            .and_then(|v| v.to_str()?.parse().ok())
            .unwrap_or(0);
        if steps > 0 {
            tracing::info!(
                steps,
                "PECOFENCE_HOLD_STEPS: the first steps of every height animation make no picture"
            );
        }
        steps
    })
}

pub(super) fn top_for_height(row_bottom: bool, r: &RECT, h: i32) -> i32 {
    if row_bottom { r.bottom - h } else { r.top }
}

/// Left edge of window rect `r` when it becomes `w` wide and keeps its edge at `side`: the title
/// row of its open rect, the open rect of its title row, and every step between the two.
pub(crate) fn left_for_width(side: HorizontalAnchor, r: &RECT, w: i32) -> i32 {
    match side {
        HorizontalAnchor::Left => r.left,
        HorizontalAnchor::Right => r.right - w,
    }
}

/// Horizontal anchor of `rect` on its monitor's work area, falling back to `fallback` when the
/// monitor cannot be queried.
fn compact_align_at(rect: &RECT, fallback: HorizontalAnchor) -> HorizontalAnchor {
    let cx = (rect.left + rect.right) / 2;
    let cy = (rect.top + rect.bottom) / 2;
    let Some(m) = monitors::query(monitors::monitor_from_point(cx, cy)) else {
        return fallback;
    };
    let wa = pecofence_core::geometry::WorkArea {
        device_path: String::new(),
        gdi_name: String::new(),
        left: m.work_area.left,
        top: m.work_area.top,
        right: m.work_area.right,
        bottom: m.work_area.bottom,
        dpi: m.dpi,
        mon_left: m.work_area.left,
        mon_top: m.work_area.top,
        mon_right: m.work_area.right,
        mon_bottom: m.work_area.bottom,
    };
    pecofence_core::geometry::horizontal_anchor(crate::state::px_rect(rect), &wa)
}

/// Width component of a roll animation: the tween and the side edge that stays still.
#[derive(Clone, Copy)]
pub(super) struct WidthAnim {
    pub(super) width: Tween,
    pub(super) align: HorizontalAnchor,
}

/// Roll-up / expand: the window height itself moves, which only the app can animate (an
/// HWND has no compositor properties), so this is a client tween ticked by the frame clock.
/// While it runs nothing is re-rasterised but the chrome (the content surface is frozen at its
/// expanded size and simply revealed / concealed by the shrinking HWND while its opacity
/// cross-fades on the compositor).
pub(super) struct RollAnim {
    pub(super) height: Tween,
    /// A fence with a left tab column or `rollUp.compactRolled`: its width moves too.
    pub(super) width: Option<WidthAnim>,
    pub(super) rolled_at_end: bool,
    /// Opening without an animation: its picture at the open size is made, the window follows
    /// (`FrameHandle::draws_ahead`).
    pub(super) drawn_ahead: bool,
}

/// Whole-window fade (root visual opacity, plus a 0.97 scale for entrances / exits). The
/// completion arrives as `WM_APP_FADE_DONE` with the generation, so a fade that was reversed
/// or restarted in the meantime is ignored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum VisFade {
    /// Fading in; the shadow is shown at once and fades with the plate.
    Showing,
    /// Fading out; the window is hidden when the fade completes (`destroy` = the app then
    /// drops the window).
    Hiding { destroy: bool },
}

/// What happened during the current whole-window fade, for the debug line at its end: how long
/// it took, what ended it, how evenly the frame clock stepped the shadow along, and how often
/// the anchor moved the window in the z-order meanwhile.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct FadeTrace {
    pub(super) started: Option<Instant>,
    /// Shadow alpha steps taken by the frame clock, and the longest wait between two.
    pub(super) shadow_steps: u32,
    pub(super) max_step_gap_ms: u32,
    pub(super) last_step: Option<Instant>,
    /// Z-order placements of the window by the anchor.
    pub(super) zorder_moves: u32,
}

impl FadeTrace {
    pub(super) fn new(now: Instant) -> Self {
        Self {
            started: Some(now),
            ..Self::default()
        }
    }

    pub(super) fn shadow_step(&mut self, now: Instant) {
        if self.started.is_none() {
            return;
        }
        self.shadow_steps += 1;
        if let Some(prev) = self.last_step.replace(now) {
            let gap = now.duration_since(prev).as_millis() as u32;
            self.max_step_gap_ms = self.max_step_gap_ms.max(gap);
        }
    }

    /// Milliseconds since the fade started.
    pub(super) fn elapsed_ms(&self) -> u64 {
        self.started.map_or(0, |t| t.elapsed().as_millis() as u64)
    }
}

/// Shows a fence window with a 167 ms fade (`entrance` adds the 0.97 → 1 scale of a new
/// window); the shadow is shown at once at alpha 0 and fades with the plate. Already-visible
/// windows are left alone. Borrow-free around `ShowWindow`, which re-enters the handler with
/// WM_SHOWWINDOW.
pub(super) fn show_with_fade(view: &ViewCell, hwnd: HWND, entrance: bool) {
    let visible = desktop::is_visible(hwnd);
    let animate = {
        let mut guard = view.borrow_mut();
        match guard.as_mut() {
            // A retired window is on its way out: nothing may bring it back. One of another
            // virtual desktop waits for a switch there.
            Some(v) if v.retired || v.off_desktop => return,
            // Visible and not mid fade-out: nothing to do.
            Some(v) if visible && v.vis_fade.is_none() => return,
            Some(v) => v.prepare_fade_in(entrance),
            None => false,
        }
    };
    if !visible {
        desktop::show_no_activate(hwnd);
    }
    if !animate {
        return;
    }
    let shadow = {
        let mut guard = view.borrow_mut();
        let Some(v) = guard.as_mut() else {
            return;
        };
        // A refused batch rests the window (and the shadow's alpha) at once; otherwise the
        // shadow is still at alpha 0 and fades in under the frame clock.
        v.start_fade_in(entrance);
        v.shadow.hwnd()
    };
    show_shadow(shadow, hwnd);
}

/// Hides a fence window with a 167 ms fade; `exit` adds the 0.97 scale of a window going
/// away for good, `destroy` makes the completion post `Command::FadeOutDone` so the app can
/// drop the window. Returns false when the window was hidden at once (animations off, or not
/// visible) — the caller may then destroy it immediately. While the fade runs the shadow stays
/// visible and fades with the plate (its HWND is hidden on completion); on a plain hide it is
/// hidden here, with no borrow held: `ShowWindow` on it may re-enter the message loop.
pub(super) fn hide_with_fade(view: &ViewCell, hwnd: HWND, exit: bool, destroy: bool) -> bool {
    if !desktop::is_visible(hwnd) {
        return false;
    }
    let (animated, shadow) = {
        let mut guard = view.borrow_mut();
        match guard.as_mut() {
            Some(v) => (v.begin_fade_out(exit, destroy), Some(v.shadow.hwnd())),
            None => (false, None),
        }
    };
    dock::sync_stand_in(view, hwnd);
    if !animated {
        if let Some(shadow) = shadow {
            desktop::hide_window(shadow);
        }
        desktop::hide_window(hwnd);
    }
    animated
}

/// The shortest time between two shadow bitmaps while an edge is dragged, from what the last
/// one cost: six times that (the shadow then takes at most a sixth of the UI thread), never
/// under one frame and never over `SHADOW_MIN_INTERVAL_MS`. A fence of ordinary size gets a
/// new shadow with every frame, so it stays on the plate's edge; a very large one keeps the
/// old 40 ms.
pub(super) fn shadow_interval_ms(cost: Duration) -> u128 {
    (cost.as_micros() * 6 / 1000).clamp(SHADOW_FRAME_MS, SHADOW_MIN_INTERVAL_MS)
}

/// How much of a fence shows while it is dragged over the title it would join as a tab.
const MERGE_CARRY_OPACITY: f32 = 0.55;

/// How far ahead the shadow of an animated plate looks (`shadow_step_rect`): one frame at 60 Hz.
const SHADOW_STEP_AHEAD: Duration = Duration::from_millis(17);

/// Shows a fence's shadow window just below it. Called with no view borrow held.
pub(super) fn show_shadow(shadow: HWND, fence: HWND) {
    desktop::show_no_activate(shadow);
    let _ = desktop::insert_after(shadow, fence);
}

impl FenceViewState {
    /// Update only compositor opacity and the cached shadow, never rasterize icons per frame.
    pub(super) fn sync_idle_fade(&mut self, now: Instant) -> bool {
        // Off (the default) and at full strength: nothing to work out, per frame or per draw.
        if self.behavior.idle_opacity.get() >= 1.0
            && !self.merge_carry
            && self.idle_opacity_applied == 1.0
            && self.idle_fade.target() == 1.0
        {
            return false;
        }
        let engaged = self.mouse_inside
            || (self.win_active && self.focus_visible)
            || self.drag.is_some()
            || self.remote_drag.is_some()
            || self.tab_drag.is_some()
            || self.col_drag.is_some()
            || self.scrollbar_pressed()
            || self.ole_drag
            || self.marquee.is_some()
            || self.title_renaming
            || self.renaming.is_some()
            // A note's editor and the filter box are windows of their own over the fence: they
            // do not fade, so the fence under them must not either.
            || crate::note_edit::open_for() == Some(self.active)
            || crate::filter_box::active_fence() == Some(self.active)
            || self.merge_hint
            || self.drop_hover
            || self.drop_item.is_some()
            || self.drop_insert.is_some()
            || self.drop_tab.is_some()
            || self.behavior.floating.get()
            || self.menu_open
            // (The pointer may be on its strip, a window of its own.)
            || (self.dock.is_some() && self.peeking);
        let target = if self.merge_carry {
            MERGE_CARRY_OPACITY
        } else if self.bare() || engaged {
            1.0
        } else {
            self.behavior.idle_opacity.get()
        };
        if !self.motion.enabled() {
            self.idle_fade = Tween::at(target, now);
        } else if self.idle_fade.target() != target {
            self.idle_fade
                .retarget(target, motion::FAST, Curve::Linear, now);
        }
        let opacity = self.idle_fade.value_at(now);
        if opacity != self.idle_opacity_applied {
            self.idle_layer.set_opacity(opacity);
            if let Some(s) = &self.stand_in {
                s.set_opacity(opacity);
            }
            self.idle_opacity_applied = opacity;
            self.apply_shadow_alpha(now);
        }
        let busy = !self.idle_fade.is_done(now);
        if busy {
            self.frames.request();
        }
        busy
    }

    /// A title drag of this fence is over another fence's title (`on`) or has left it: while
    /// the drop would make it a tab there it shows through (`MERGE_CARRY_OPACITY`, 167 ms
    /// each way), so the lit title it would join is seen under it. A drop beside the other
    /// fence keeps it solid.
    pub(super) fn merge_carry(&mut self, on: bool) {
        if self.merge_carry == on {
            return;
        }
        self.merge_carry = on;
        tracing::debug!(fence = %self.fence_id, on, "title drag over a merge target: the dragged fence shows through");
        self.sync_idle_fade(Instant::now());
    }

    /// One step of a height animation whose window keeps its size (`FenceWindow::on_frame`):
    /// the clip, the chrome's surface and its picture for `w` x `h`, as WM_SIZE does them for
    /// a window that has that size, and the shadow.
    pub(super) fn height_step_draw(&mut self, w: i32, h: i32) {
        // As WM_SIZE does for a window of this size: the backdrop (Liquid Glass has its lens
        // and bezel, with the rounded lower corners and the light along the lower edge, where
        // the backdrop's rectangle ends). The top edge stays where it is in these animations:
        // whether it lies on the screen's edge is not asked again at every step.
        self.update_backdrop();
        Self::trace_height_step(self.fence_id, w, h);
        let drawn = self
            .update_shape_clip(w, h)
            .and_then(|_| self.chrome_panel.resize(w, h))
            .and_then(|_| self.draw_chrome_panel());
        if let Err(e) = drawn {
            tracing::error!(error = %e, "height step redraw failed");
        }
        self.update_shadow();
    }

    /// Where the title, or the first tab, starts (px) in a title row `w` px wide of the fence as
    /// it is now, rolled up or open. (A left tab column stands at the left end of both.)
    fn title_x_in(&self, w: i32) -> f32 {
        if self.tabs_on_rail() {
            return 0.0;
        }
        let scrolled = self.tab_scroll.get();
        self.row_w_for.set(Some(w));
        let x = if self.title_row_strip() {
            self.tab_rects().first().map_or(0.0, |(x, _)| *x)
        } else {
            self.lone_title_text_span().0
        };
        self.row_w_for.set(None);
        self.tab_scroll.set(scrolled);
        x * self.scale()
    }

    /// Without an animation the picture of the open fence, `w` x `h`, can show for a moment in
    /// the window of the row, which is narrower with `rollUp.compactRolled`: before the window
    /// grows (`draw_ahead`), and after it shrank until the row is drawn. Its title stands where
    /// the row's does then, wherever 标题对齐 puts it.
    fn glue_title(&self, w: i32, h: i32) -> Result<()> {
        let at = self.title_moves.get();
        // Anew at the window's next size (`update_shape_clip`), where it is the same place.
        self.root_anchor.set((Some(-1), None));
        let keeps_bottom = self.row_bottom || self.anim_upward;
        self.motion.anchor_at(
            &self.root,
            Some((at, w as f32)),
            keeps_bottom.then_some(h as f32),
        )
    }

    /// The chrome's picture and the clip for window rect `r`, which the window gets in the next
    /// frame (`FrameHandle::draws_ahead`). What lies outside the window does not show yet.
    pub(super) fn draw_ahead(&mut self, r: RECT) {
        self.update_backdrop_at(r);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let drawn = self
            .update_shape_clip(w, h)
            .and_then(|_| {
                if window::window_rect_size(self.hwnd).0 < w {
                    self.glue_title(w, h)
                } else {
                    Ok(())
                }
            })
            .and_then(|_| self.chrome_panel.resize(w, h))
            .and_then(|_| self.draw_chrome_panel());
        if let Err(e) = drawn {
            tracing::error!(error = %e, "drawing ahead of the window's size failed");
        }
    }

    /// One line per step of a height animation, at trace level under its own target
    /// (`RUST_LOG=...,pecofence::height_step=trace`): the size the fence shows from this step
    /// on, whichever way the step is made (the window sized for it, or once for the animation).
    /// What the desktop tests read where they used to read the window's height. Switched off it
    /// costs the level check of a log line.
    pub(super) fn trace_height_step(fence: FenceId, w: i32, h: i32) {
        tracing::trace!(target: "pecofence::height_step", %fence, w, h, "height step");
    }

    /// The height animation that runs is one that sizes the fence's window and the shadow's
    /// once: the lower edge alone moves, at this width, the fence pushes no other and reaches
    /// none on its way. Decided when it is first asked after the animation began or got a new
    /// end, and kept for the whole animation: a fence that began to push another a step or
    /// two into its opening (nothing is pushed before the first step) had taken its full size
    /// by then, went back to the size of its step and grew again (a room for dragged icons
    /// over two fences below: the window's height read 150, 246, 158 and on to 246).
    pub(super) fn height_once(&self) -> bool {
        if !self.height_animating() {
            self.once.set(None);
            return false;
        }
        if let Some(once) = self.once.get() {
            return once;
        }
        let width_moves = self.roll_anim.as_ref().is_some_and(|a| a.width.is_some());
        let pushes = self.behavior.pushes(self.hwnd);
        let reaches = self
            .height_target_px()
            .is_some_and(|t| self.reaches_fence_below(t));
        let once = sizes_once() && !self.anim_upward && !width_moves && !pushes && !reaches;
        tracing::debug!(
            fence = %self.fence_id,
            once,
            upward = self.anim_upward,
            width_moves,
            pushes,
            reaches_fence_below = reaches,
            "height animation: its window is sized once or at every step, decided for the whole animation"
        );
        self.once.set(Some(once));
        once
    }

    /// From here to the animation's end its window is sized at every step.
    pub(super) fn size_per_step(&self) {
        self.once.set(Some(false));
    }

    /// This step of the running height animation makes no picture (`held_steps`).
    pub(super) fn holds_step(&self) -> bool {
        let held = self.steps_held.get();
        if held >= held_steps() {
            return false;
        }
        self.steps_held.set(held + 1);
        tracing::debug!(fence = %self.fence_id, step = held + 1, "height step held: no picture");
        true
    }

    /// The animation began or got a new end: how it sizes its window is asked anew. One that
    /// sizes at every step keeps doing so until it has landed.
    fn height_anim_begins(&self, running: bool) {
        if !running {
            self.steps_held.set(0);
        }
        if !(running && self.once.get() == Some(false)) {
            self.once.set(None);
        }
    }

    /// Another fence lies where this one's lower edge goes on its way to `target_h`: under
    /// its top edge, in its columns, and nearer to the edge's end than the gap fences keep.
    /// Such a fence is pushed down (`app/push.rs`), or stops this one short. Read from the
    /// windows as they stand, so it says yes a little more often than the push does.
    fn reaches_fence_below(&self, target_h: i32) -> bool {
        // 允许栅栏重叠: a fence that opens by a click moves and stops for none.
        if self.behavior.allow_overlap.get() && !self.peeking {
            return false;
        }
        let r = self.shown_rect();
        let end = if target_h > r.bottom - r.top {
            let scale = self.dpi.max(96) as f32 / 96.0;
            r.top + target_h + snap_gap_px(self.behavior.snap_gap_dip.get(), scale).max(0)
        } else {
            r.bottom
        };
        snap::other_fence_rects(self.hwnd)
            .iter()
            .any(|o| o.left < r.right && r.left < o.right && o.top > r.top && o.top < end)
    }

    /// The window's rectangle; while a height animation keeps the window larger than the fence
    /// (`FenceWindow::on_frame`), the part of it that shows.
    pub(super) fn shown_rect(&self) -> RECT {
        let mut r = window::window_rect(self.hwnd);
        if let Some((h, _)) = self.behavior.step_height(self.hwnd) {
            r.bottom = r.top + h;
        }
        r
    }

    /// A height animation is dropped where it stands (a drag, a placement): when it sized the
    /// window once, the next frame gives the window the size of the part that shows
    /// (`FenceWindow::end_height_step`).
    pub(super) fn height_step_dropped(&self) {
        if self.behavior.step_height(self.hwnd).is_some() {
            self.frames.request();
        }
    }

    pub(super) fn update_shadow(&mut self) {
        if pecofence_core::brand::var_os("PECOFENCE_NO_SHADOW").is_some() {
            self.shadow.hide();
            return;
        }
        let r = self.plate_rect();
        if self.shadow.body_size() == Some((r.right - r.left, r.bottom - r.top)) {
            // Move only: cheap reposition, never throttled (a lagging shadow reads as a ghost).
            self.shadow.update(r, self.dpi);
            return;
        }
        if self.sizes_change() {
            // Frame-clock driven resize: one upload per frame keeps the shadow on the plate.
            self.update_shadow_now();
            return;
        }
        let now = Instant::now();
        let min_interval = shadow_interval_ms(self.shadow_cost);
        if let Some(t) = self.shadow_uploaded {
            let since = now.duration_since(t).as_millis();
            if since < min_interval {
                // Too soon after the previous upload: let the body render at full rate and
                // refresh the shadow with a trailing timer, due when the interval since that
                // upload is over. A timer already waiting is left alone: restarted by every
                // size step, it let the shadow fall two intervals behind an edge that kept
                // moving.
                if !self.shadow_timer {
                    self.shadow_timer = true;
                    window::set_timer(
                        self.hwnd,
                        TIMER_SHADOW,
                        (min_interval - since).max(1) as u32,
                    );
                }
                return;
            }
        }
        self.update_shadow_now();
    }

    pub(super) fn update_shadow_now(&mut self) {
        // Only a timer that waits is ended: this runs at every frame of a roll.
        if self.shadow_timer {
            window::kill_timer(self.hwnd, TIMER_SHADOW);
            self.shadow_timer = false;
        }
        self.shadow.set_radius(if self.strip_shows() {
            self.theme.strip_radius
        } else {
            self.theme.corner_radius
        });
        let mut r = self.plate_rect();
        // A plate that moves its bottom edge: the shadow ends straight at the height of
        // `shadow_step_rect`, without the edge under the body (`ShadowWindow::set_cut`).
        let mut cut_extra = 0;
        if self.sizes_change() {
            self.shadow_settles = None;
            r = self.shadow_step_rect(r);
            if !self.anim_upward {
                cut_extra = self.shadow.pad_px(self.dpi) * 2;
                self.shadow.set_cut(Some(r.bottom - r.top));
                r.bottom += cut_extra;
            } else {
                self.shadow.set_cut(None);
            }
        } else if self.shadow_steps.take().is_some()
            && self
                .shadow
                .shown_size()
                .is_some_and(|(w, h)| w < r.right - r.left || h < r.bottom - r.top)
        {
            // An animation that made the plate larger has just landed: the plate's last step
            // can still be a frame late, so the shadow takes its final size two frames on.
            self.shadow_settles = Some(Instant::now() + SHADOW_STEP_AHEAD * 2);
        }
        if let Some(at) = self.shadow_settles {
            let now = Instant::now();
            if now < at {
                self.shadow_timer = true;
                let wait = at.duration_since(now).as_millis().max(1) as u32;
                window::set_timer(self.hwnd, TIMER_SHADOW, wait);
                return;
            }
            self.shadow_settles = None;
        }
        if !self.sizes_change() {
            self.shadow.set_cut(None);
        }
        let resized = self.shadow.body_size() != Some((r.right - r.left, r.bottom - r.top));
        // A roll, an auto-height settle or the glide of a title row that shows on hover brings
        // a new bitmap with every frame: they go through one DIB section, tall enough for the
        // taller end of the animation (the glide's: the plate with the whole title row).
        let gliding = !self.title_reveal.is_done(Instant::now());
        let tallest = (self.sizes_change() || gliding).then(|| {
            let h = r.bottom - r.top;
            let whole = if gliding { h + self.plate_inset_px } else { h };
            whole.max(self.height_target_px().map_or(h, |t| {
                t - self.plate_inset_px + self.square_top_px() + cut_extra
            }))
        });
        self.shadow.keep_upload(tallest);
        // The fence's window keeps its size through this animation: the shadow's too, at the
        // height it has at the taller end (the one it has now, or the one it lands with).
        let fixed = self.height_once().then(|| {
            let now = window::window_rect(self.shadow.hwnd());
            let end = self.height_target_px().map_or(0, |t| {
                t - self.plate_inset_px + self.square_top_px() + self.shadow.pad_px(self.dpi) * 2
            });
            (now.bottom - now.top).max(end)
        });
        self.shadow.keep_size(fixed);
        let started = Instant::now();
        self.shadow.update(r, self.dpi);
        let now = Instant::now();
        if resized {
            // What a new bitmap for this size costs sets how often an edge drag may ask for one.
            self.shadow_cost = now.duration_since(started);
        }
        self.shadow_uploaded = Some(now);
    }

    /// The shadow's rect for one step of a height (or width) animation whose plate is `r`: the
    /// smaller of this step, the step before and the step that comes next. The plate (the
    /// compositor) and the shadow (a layered window) reach the screen on their own, and now
    /// and then, on a PC without a GPU in every frame, one of them is a frame late: a shadow
    /// still at the larger size stood under a plate that was already shorter, with bare
    /// desktop between the two (motion-09). A shadow that is never ahead of the plate on the
    /// way up nor behind it on the way down hides behind the plate when that happens.
    fn shadow_step_rect(&mut self, r: RECT) -> RECT {
        let cur = (r.right - r.left, r.bottom - r.top);
        let now = Instant::now();
        let (before, at, gap) = match self.shadow_steps {
            // Asked again within one step (WM_MOVE and WM_SIZE of one resize).
            Some((step, before, at, gap)) if step == cur => (before, at, gap),
            Some((step, _, at, _)) => (step, now, now.duration_since(at)),
            None => (
                self.shadow.shown_size().unwrap_or(cur),
                now,
                SHADOW_STEP_AHEAD,
            ),
        };
        self.shadow_steps = Some((cur, before, at, gap));
        // The size the animation has one frame from now: one and a half times as long as the
        // last frame took (a frame at 60 Hz at least, three at most), so a step that comes a
        // little late is covered too. (The tweens are of the window; the plate is as much
        // shorter as it is now.)
        let soon = at + gap.clamp(SHADOW_STEP_AHEAD, SHADOW_STEP_AHEAD * 3) * 3 / 2;
        let win = self.behavior.frame_rect(self.hwnd);
        let off = (win.bottom - win.top) - cur.1;
        let next_h = self
            .roll_anim
            .as_ref()
            .map(|a| a.height)
            .or(self.height_anim)
            .map_or(cur.1, |t| t.value_at(soon).round() as i32 - off);
        let (next_w, width_align) = self
            .roll_anim
            .as_ref()
            .and_then(|a| a.width)
            .map_or((cur.0, HorizontalAnchor::Left), |wa| {
                (wa.width.value_at(soon).round() as i32, wa.align)
            });
        let w = cur.0.min(before.0).min(next_w).max(1);
        let h = cur.1.min(before.1).min(next_h).max(1);
        let mut out = r;
        out.left = left_for_width(width_align, &r, w);
        out.right = out.left + w;
        // The edge the animation keeps still.
        if self.anim_upward {
            out.top = r.bottom - h;
        } else {
            out.bottom = r.top + h;
        }
        out
    }

    /// Screen rect of the visible plate: the window, minus a title row that title on hover
    /// has folded away (the shadow casts from this).
    pub(super) fn plate_rect(&self) -> RECT {
        // Inside the app's frame: where the frame's batch is about to put the window.
        let mut r = self.behavior.frame_rect(self.hwnd);
        if self.title_below() {
            // The row is folded away at the bottom.
            r.bottom = (r.bottom - self.plate_inset_px).max(r.top + 1);
        } else {
            r.top = (r.top + self.plate_inset_px).min(r.bottom - 1);
        }
        // Square top corners at the screen edge: the shadow is cast by a shape that starts
        // one radius higher, so it runs straight up to the edge beside the plate.
        r.top -= self.square_top_px();
        // The same for a strip at the side edge.
        if self.strip_shows() {
            let by = (self.theme.strip_radius * self.scale()).ceil() as i32;
            if self.docked_right() {
                r.right += by;
            } else {
                r.left -= by;
            }
        }
        r
    }

    /// The edge the fence keeps as its height changes (`row_bottom`), for every caller that
    /// changes it. Where that takes the title row to the window's other edge (`title_below`),
    /// the fence is laid out and drawn for it.
    pub(super) fn set_row_bottom(&mut self, on: bool, reason: &'static str) {
        if self.row_bottom == on {
            return;
        }
        let below = self.title_below();
        self.row_bottom = on;
        tracing::debug!(
            fence = %self.fence_id,
            row_bottom = on,
            title_below = self.title_below(),
            rolled = self.rolled_up,
            animating = self.height_animating(),
            reason,
            "the edge the fence keeps changed"
        );
        if self.title_below() != below {
            self.row_place_changed();
        }
    }

    /// The title row went to the window's other edge (`title_below` changed): an open fence
    /// gets its content above or below the row and everything drawn again, a rolled one (its
    /// row is all of it) its shape and its chevron. One whose height is moving is laid out when
    /// it lands (`FenceWindow::land`).
    pub(super) fn row_place_changed(&mut self) {
        if self.height_animating() {
            return;
        }
        let (w, h) = self.chrome_panel.size_px();
        let drawn = if self.rolled_up {
            self.update_shape_clip(w, h)
                .and_then(|_| self.draw_chrome_panel())
        } else {
            self.layout_panels(w, h).and_then(|_| self.redraw())
        };
        if let Err(e) = drawn {
            tracing::error!(error = %e, "layout after the title row changed its edge failed");
        }
        self.update_shadow_now();
    }

    /// After a chrome draw moved the plate's top edge or changed its alpha: the root clip and
    /// the shadow follow (per frame while the fold or the 全透明 fade runs).
    pub(super) fn sync_plate_shape(&mut self, inset_px: i32, alpha: f32) {
        let moved = inset_px != self.plate_inset_px;
        let faded = (alpha - self.plate_alpha).abs() > f32::EPSILON;
        // The clip has the plate's corners only while a plate shows.
        let came_or_went = (alpha > 0.0) != (self.plate_alpha > 0.0);
        self.plate_inset_px = inset_px;
        self.plate_alpha = alpha;
        if moved || came_or_went {
            let (w, h) = self.chrome_panel.size_px();
            if let Err(error) = self.update_shape_clip(w, h) {
                tracing::warn!(%error, "plate clip update failed");
            }
        }
        if moved {
            self.update_shadow_now();
        }
        if faded {
            self.apply_shadow_alpha(Instant::now());
        }
        // The glide is over: the shadow's bitmaps no longer share a kept section. Its last
        // frames often move the plate by no pixel, so no shadow update came after it, and the
        // section stayed with the fence until its next resize.
        if !self.height_animating() && self.title_reveal.is_done(Instant::now()) {
            self.shadow.keep_upload(None);
        }
    }

    /// The shadow's constant alpha: the whole-window fade times the plate's own alpha, so a
    /// fully transparent fence casts no shadow until its plate shows.
    pub(super) fn apply_shadow_alpha(&mut self, now: Instant) {
        let a = self.shadow_alpha.value_at(now).clamp(0.0, 1.0)
            * self.plate_alpha
            * self.idle_fade.value_at(now)
            * self.dock_shadow(now);
        self.shadow.set_alpha((a * 255.0).round() as u8);
    }

    /// The window height is being animated (roll-up / expand or an auto-height settle): the
    /// content surface is frozen and only the chrome and the shadow follow the bottom edge.
    pub(super) fn height_animating(&self) -> bool {
        self.roll_anim.is_some() || self.height_anim.is_some()
    }

    /// A roll or height animation sets the window's left or top edge at every step: a row at the
    /// right opens or closes, or a fence with its title row at the bottom.
    pub(super) fn roll_moves_place(&self) -> bool {
        let width = self.roll_anim.as_ref().and_then(|a| a.width);
        width.is_some_and(|w| w.align != HorizontalAnchor::Left)
            || (self.height_animating() && self.anim_upward)
    }

    /// A name, a note or a filter is being typed in the fence, which stays open meanwhile.
    pub(super) fn typed_into(&self) -> bool {
        self.renaming.is_some()
            || self.title_renaming
            // The note's editor draws nothing itself: a fence that rolled up left the typing
            // unseen.
            || self.note_edit.is_some()
            || crate::filter_box::active_fence() == Some(self.active)
            || (self.filter_active && self.win_active)
    }

    /// An animation gives the window another size at its steps. (Not that of a docked fence.)
    pub(super) fn sizes_change(&self) -> bool {
        self.height_animating() && !self.dock_rolls()
    }

    /// How far the fence reaches beyond its window rect `rest` once it opens, to the left,
    /// to the right, and below (see `FenceWindow::open_hang_px`).
    pub(super) fn open_hang_px(&self, rest: &RECT) -> crate::layout::clearance::OpenHang {
        // A docked fence opens over what is there and takes no room for it.
        if !(self.roll_target() || self.peeking) || self.dock.is_some() {
            return crate::layout::clearance::OpenHang::default();
        }
        let extra = if self.narrowed() {
            (self.expanded_w_px - (rest.right - rest.left)).max(0)
        } else {
            0
        };
        let (left, right) = if extra == 0 {
            (0, 0)
        } else if self.column_collapsed {
            (0, extra)
        } else {
            match compact_align_at(rest, self.compact_align) {
                HorizontalAnchor::Left => (0, extra),
                HorizontalAnchor::Right => (extra, 0),
            }
        };
        let below = if self.expand_upward || self.row_bottom {
            0
        } else {
            (rest.top + self.expanded_h_px - rest.bottom).max(0)
        };
        crate::layout::clearance::OpenHang { left, right, below }
    }

    pub(super) fn rolled_at_rest(&self) -> bool {
        self.rolled_up && !self.peeking && !self.height_animating() && !self.retired
    }

    /// The rolled state the chrome should show: the end state of a roll in flight, else the
    /// resting one. Chevron, item count and tab-strip layout follow this so they animate with
    /// the collapse rather than flipping when it lands (`rolled_up` itself is committed at the
    /// end so persistence and hit-testing see the settled state).
    pub(super) fn roll_target(&self) -> bool {
        roll_target_of(
            self.roll_anim.as_ref().map(|a| a.rolled_at_end),
            self.rolled_up,
        )
    }

    /// Step 1 of a fade-in, before `ShowWindow`: the root is made transparent (and shrunk to
    /// 0.97 for an entrance) so the first composed frame is invisible. Returns false when
    /// animations are off — the caller then shows the window plainly.
    pub(super) fn prepare_fade_in(&mut self, entrance: bool) -> bool {
        window::kill_timer(self.hwnd, TIMER_VISIBILITY_FINISH);
        self.vis_deadline = None;
        self.peek_faded = false;
        self.covered_faded = false;
        if !self.motion.enabled() {
            self.vis_fade = None;
            self.reset_root();
            return false;
        }
        self.vis_gen += 1;
        let now = Instant::now();
        tracing::debug!(
            title = %self.title,
            generation = self.vis_gen,
            replaces = ?self.vis_fade,
            dpi = self.dpi,
            "fade in started"
        );
        self.fade_trace = FadeTrace::new(now);
        // Reversing a fade-out continues from its current opacity instead of restarting at 0.
        if self.vis_fade.is_none() {
            self.root.set_opacity(0.0);
            if entrance {
                self.motion.set_scale(&self.root, ENTRANCE_SCALE);
            }
            self.shadow.set_alpha(0);
            self.shadow_alpha = Tween::at(0.0, now);
        }
        // The shadow fades with the plate: same 167 ms linear, continuous when reversing.
        self.shadow_alpha
            .retarget(1.0, motion::FAST, Curve::Linear, now);
        self.shadow_fading = true;
        self.frames.request();
        self.vis_fade = Some(VisFade::Showing);
        true
    }

    /// Step 2 of a fade-in, after `ShowWindow`: Fluent Direct Entrance — opacity 0 → 1 over
    /// 167 ms linear, scale 0.97 → 1 over 250 ms decelerate; the shadow's constant alpha
    /// follows the opacity on the frame clock. Returns false when the compositor refused the
    /// batch: the window (and its shadow) is then already at rest (opaque, unscaled).
    pub(super) fn start_fade_in(&mut self, entrance: bool) -> bool {
        let root = self.root.clone();
        let motion = self.motion.clone();
        let done = self.poster(WM_APP_FADE_DONE, self.vis_gen);
        let started = motion.batch(
            || {
                motion.fade_to(&root, 1.0, motion::FAST, Curve::Linear)?;
                if entrance {
                    motion.scale_to(&root, 1.0, motion::NORMAL, Curve::Decelerate)?;
                }
                Ok(())
            },
            done,
        );
        if let Err(e) = started {
            // No completion will ever arrive: finish synchronously or the fence stays invisible.
            tracing::warn!(error = %e, "fade-in batch failed; showing plainly");
            self.vis_fade = None;
            self.reset_root();
            return false;
        }
        self.vis_deadline =
            Some(Instant::now() + Duration::from_millis(COMPOSITION_FINISH_MS as u64));
        window::set_timer(self.hwnd, TIMER_VISIBILITY_FINISH, COMPOSITION_FINISH_MS);
        true
    }

    /// Fluent Direct Exit: opacity → 0 over 167 ms linear (Fluent fades are linear; the
    /// Direct Exit curve applies to the scale → 0.97 over 167 ms decelerate for an `exit`,
    /// i.e. a fence being deleted or merged away). The shadow's alpha fades alongside on the
    /// frame clock, so no frame shows a plate without its shadow or a shadow without its plate.
    /// The window is hidden when the fade completes (`WM_APP_FADE_DONE`). Returns false when
    /// animations are off or the compositor refused the batch: the caller hides plainly.
    pub(super) fn begin_fade_out(&mut self, exit: bool, destroy: bool) -> bool {
        window::kill_timer(self.hwnd, TIMER_VISIBILITY_FINISH);
        self.vis_deadline = None;
        self.peek_faded = false;
        self.covered_faded = false;
        self.hide_tip();
        // A retired window must always end in `FadeOutDone`, whoever hides it (quick hide,
        // Peek) while its exit fade is still running.
        let destroy = destroy || self.retired;
        if !self.motion.enabled() {
            self.vis_fade = None;
            return false;
        }
        self.vis_gen += 1;
        tracing::debug!(
            title = %self.title,
            generation = self.vis_gen,
            replaces = ?self.vis_fade,
            dpi = self.dpi,
            "fade out started"
        );
        self.fade_trace = FadeTrace::new(Instant::now());
        self.vis_fade = Some(VisFade::Hiding { destroy });
        let root = self.root.clone();
        let motion = self.motion.clone();
        let done = self.poster(WM_APP_FADE_DONE, self.vis_gen);
        let started = motion.batch(
            || {
                motion.fade_to(&root, 0.0, motion::FAST, Curve::Linear)?;
                if exit {
                    motion.scale_to(&root, ENTRANCE_SCALE, motion::FAST, Curve::Decelerate)?;
                }
                Ok(())
            },
            done,
        );
        if let Err(e) = started {
            tracing::warn!(error = %e, "fade-out batch failed; hiding plainly");
            self.vis_fade = None;
            return false;
        }
        let now = Instant::now();
        self.shadow_alpha
            .retarget(0.0, motion::FAST, Curve::Linear, now);
        self.shadow_fading = true;
        self.frames.request();
        self.vis_deadline = Some(now + Duration::from_millis(COMPOSITION_FINISH_MS as u64));
        window::set_timer(self.hwnd, TIMER_VISIBILITY_FINISH, COMPOSITION_FINISH_MS);
        true
    }

    /// Resting visual state of a shown window (after a fade or a plain show): opaque,
    /// unscaled, shadow at full alpha.
    pub(super) fn reset_root(&mut self) {
        window::kill_timer(self.hwnd, TIMER_VISIBILITY_FINISH);
        self.vis_deadline = None;
        self.peek_faded = false;
        let _ = self.motion.stop(&self.root, Prop::Opacity);
        let _ = self.motion.stop(&self.root, Prop::Scale);
        // Still under a fence opened on top of it (`set_covered`): it stays faded out.
        let opacity = if self.covered_faded { 0.0 } else { 1.0 };
        self.root.set_opacity(opacity);
        self.motion.set_scale(&self.root, 1.0);
        self.shadow_alpha = Tween::at(opacity, Instant::now());
        self.shadow_fading = false;
        self.apply_shadow_alpha(Instant::now());
    }

    /// Resting visual state of a hidden window: transparent, unscaled, shadow alpha 0. A fade-in
    /// shows the window before its opacity 0 reaches the compositor (that happens when the
    /// message loop runs again), so a window kept opaque while hidden flashed fully opaque for a
    /// frame and only then faded in; the same opacity 1, set as a fade-out ended, could also
    /// reach the screen before the window was gone. A plain show makes it opaque in
    /// `WM_SHOWWINDOW`. With animations off nothing fades: it rests opaque as before.
    pub(super) fn rest_hidden(&mut self) {
        if !self.motion.enabled() {
            self.reset_root();
            return;
        }
        window::kill_timer(self.hwnd, TIMER_VISIBILITY_FINISH);
        self.vis_deadline = None;
        self.peek_faded = false;
        let _ = self.motion.stop(&self.root, Prop::Opacity);
        let _ = self.motion.stop(&self.root, Prop::Scale);
        self.root.set_opacity(0.0);
        self.motion.set_scale(&self.root, 1.0);
        self.shadow_alpha = Tween::at(0.0, Instant::now());
        self.shadow_fading = false;
        self.apply_shadow_alpha(Instant::now());
    }

    /// Whether the Peek may fade this window: animations on, shown, and no show / hide fade
    /// owns the root.
    fn peek_fade_allowed(&self) -> bool {
        self.motion.enabled()
            && self.vis_fade.is_none()
            && !self.retired
            && !self.off_desktop
            && desktop::is_visible(self.hwnd)
    }

    /// Peek, before the fence comes over the window that hides it: transparent, its shadow
    /// too. The fence is raised only once this has reached the screen (a raise in the same
    /// turn showed it opaque for a frame), then `peek_fade_to(1.0)` fades it in. False: the
    /// Peek shows it at once, as it does with animations off.
    pub(super) fn peek_fade_prepare(&mut self) -> bool {
        if !self.peek_fade_allowed() {
            tracing::debug!(
                title = %self.title,
                animations = self.motion.enabled(),
                fade = ?self.vis_fade,
                "peek fade: fence left as it is"
            );
            return false;
        }
        let now = Instant::now();
        let _ = self.motion.stop(&self.root, Prop::Opacity);
        self.root.set_opacity(0.0);
        self.shadow_alpha = Tween::at(0.0, now);
        self.shadow_fading = false;
        self.apply_shadow_alpha(now);
        self.peek_faded = true;
        tracing::debug!(
            title = %self.title,
            "peek fade: fence made transparent before its raise"
        );
        true
    }

    /// Fades a fence the Peek took (`peek_fade_prepare`, or `take` for one that is opaque
    /// now and fades out as the Peek ends) to `to`, with the dimmer: 83 ms linear, no scale,
    /// continuing from wherever a fade in flight is; the shadow's alpha follows on the frame
    /// clock. Nothing waits for its end: the app calls `peek_fade_rest` when the Peek is over.
    pub(super) fn peek_fade_to(&mut self, to: f32, take: bool) -> bool {
        if take && !self.peek_faded {
            if !self.peek_fade_allowed() {
                return false;
            }
            self.peek_faded = true;
        }
        if !self.peek_faded {
            return false;
        }
        if let Err(e) = self
            .motion
            .fade_to(&self.root, to, motion::FASTER, Curve::Linear)
        {
            tracing::warn!(error = %e, "peek fade failed; opacity set at once");
            let _ = self.motion.stop(&self.root, Prop::Opacity);
            self.root.set_opacity(to);
        }
        let now = Instant::now();
        self.shadow_alpha
            .retarget(to, motion::FASTER, Curve::Linear, now);
        self.shadow_fading = true;
        self.frames.request();
        tracing::debug!(title = %self.title, to, "peek fade started");
        true
    }

    /// Under a fence opened on top of it, whose glass showed its title row through (it read as
    /// that fence stuck behind it): it fades out with the Peek's fade while covered and back
    /// when uncovered. A show / hide fade or the Peek that owns the root is left alone.
    pub(super) fn set_covered(&mut self, covered: bool) {
        if covered == self.covered_faded
            || self.vis_fade.is_some()
            || self.peek_faded
            || (covered && (self.retired || !desktop::is_visible(self.hwnd)))
        {
            return;
        }
        self.covered_faded = covered;
        let to = if covered { 0.0 } else { 1.0 };
        tracing::debug!(title = %self.title, covered, "fence under one opened on top: fading");
        let now = Instant::now();
        if self.motion.enabled() {
            let _ = self
                .motion
                .fade_to(&self.root, to, motion::FASTER, Curve::Linear);
            self.shadow_alpha
                .retarget(to, motion::FASTER, Curve::Linear, now);
            self.shadow_fading = true;
            self.frames.request();
        } else {
            self.root.set_opacity(to);
            self.shadow_alpha = Tween::at(to, now);
            self.apply_shadow_alpha(now);
        }
    }

    /// The Peek is over (or its fade was cancelled): opaque with its shadow again, unless a
    /// show / hide fade took the root meanwhile or the window was hidden, which rest it
    /// themselves.
    pub(super) fn peek_fade_rest(&mut self) {
        if !std::mem::take(&mut self.peek_faded) {
            return;
        }
        if self.vis_fade.is_some() || !desktop::is_visible(self.hwnd) {
            tracing::debug!(
                title = %self.title,
                fade = ?self.vis_fade,
                "peek fade: rest left to the window's own fade"
            );
            return;
        }
        self.reset_root();
        tracing::debug!(title = %self.title, "peek fade: fence opaque again");
    }

    /// Advances the shadow's fade for one frame (see `shadow_alpha`); true while it still moves.
    pub(super) fn tick_shadow_alpha(&mut self, now: Instant) -> bool {
        if !self.shadow_fading {
            return false;
        }
        self.apply_shadow_alpha(now);
        self.fade_trace.shadow_step(now);
        if self.shadow_alpha.is_done(now) {
            self.shadow_fading = false;
            return false;
        }
        true
    }

    /// Title on hover for this fence: its own choice, else the global setting; 「不显示」
    /// folds the row the same way. A fence whose tabs are on the left has no title row to
    /// fold away.
    pub(super) fn title_on_hover(&self) -> bool {
        !self.tabs_on_rail()
            && (self.title_hidden
                || self
                    .title_on_hover_override
                    .unwrap_or_else(|| self.behavior.title_on_hover.get()))
    }

    /// 「不显示」 gives the fence no title row at all while it is open (GitHub #283): its plate
    /// and its content start at the window's top edge, so it stands one gap from the fence
    /// above it (the row's place, kept empty, made that 36 DIPs more). Not with tabs along the
    /// top: that row holds them, and it comes with the pointer. A left tab column and
    /// 像桌面一样排列 have no title row to begin with.
    pub(super) fn rowless(&self) -> bool {
        self.title_hidden && !self.bare() && !self.tabs_on_rail() && !self.title_row_strip()
    }

    /// The window has no title row now: a `rowless` fence, except where its row is out
    /// (`title_visible_target`: rolled up, its title being renamed, a fence dragged over it
    /// to merge, 筛选).
    pub(super) fn row_gone(&self) -> bool {
        self.rowless() && !self.title_visible_target()
    }

    /// 筛选 has something in the title row: its box, or the tag of a filter that stays.
    pub(super) fn filter_row(&self) -> bool {
        self.filter_box || self.filter_tag.is_some()
    }

    /// Whether the title row is shown right now (title-on-hover rule): also while another
    /// fence is dragged over it to merge, while the title is being renamed and while it holds
    /// the filter box or its tag. With 「不显示」
    /// the pointer brings it only in a fence whose tabs run along the top: the row holds
    /// them, and tabs nobody sees would still take presses meant to move the fence. Every
    /// other fence with 「不显示」 has no row for the pointer to bring (`rowless`), in a hover
    /// peek and in a Peek too.
    pub(super) fn title_visible_target(&self) -> bool {
        let pointer = self.pointer_reveals() && (!self.title_hidden || self.title_row_strip());
        !self.title_on_hover()
            || pointer
            || self.roll_target()
            || self.merge_hint
            || self.title_renaming
            || self.filter_row()
    }

    /// 外观 → 全透明: no plate (glass, tint, rim, shadow) at rest.
    pub(super) fn is_clear(&self) -> bool {
        self.opacity <= 0.0 || self.bare()
    }

    /// 鼠标移入时保持透明 (GitHub #222) acts: the option is on and the fence is fully
    /// transparent. The pointer over it then shows nothing the fence hides at rest.
    pub(super) fn stays_clear(&self) -> bool {
        self.transparent_on_hover && self.opacity <= 0.0 && !self.bare()
    }

    /// The pointer is over the fence and shows what the fence hides at rest: the plate of a
    /// fully transparent fence, a title row folded away by title on hover, the lock glyph.
    /// Not with 鼠标移入时保持透明, except in a rolled-up fence opened by the pointer (hover
    /// peek): that one keeps the plate and title row it shows rolled up; and except while the
    /// fence floats above other windows (Peek): its plate shows then anyway, so the pointer
    /// brings the title row as on every other fence.
    pub(super) fn pointer_reveals(&self) -> bool {
        self.mouse_inside && (!self.stays_clear() || self.peeking || self.behavior.floating.get())
    }

    /// The title row is folded away and the pointer does not bring it back
    /// (鼠标移入时保持透明 with title on hover, or 「不显示」). The row still moves the fence,
    /// and the pointer over it takes the move cursor, the only sign of where it is; the
    /// roll-up chevron, which is not drawn then, takes no click.
    pub(super) fn title_row_unseen(&self) -> bool {
        (self.stays_clear() || self.title_hidden) && !self.title_visible_target()
    }

    /// Whether floating above other windows (Peek) draws this fence differently: a fully
    /// transparent plate shows while it floats (`plate_visible_target`), Liquid Glass floats
    /// at full opacity (`material_opacity`: a 更透明 plate, and the see-through pane over a
    /// live wallpaper that cannot be read), and a Fluent fence in light mode that took light
    /// text from its plate shows dark text again (`material_foreground`). A fence arranged
    /// like the desktop looks the same either way.
    pub(super) fn floating_changes_look(&self) -> bool {
        !self.bare()
            && (self.opacity <= 0.0
                || (self.theme.liquid_glass && self.opacity < 1.0)
                || self.over_unreadable_wallpaper()
                || self.peek_changes_text())
    }

    /// A rolled-up fully transparent fence has its plate where its title row alone could not
    /// be found on the wallpaper: under the pointer, also with 鼠标移入时保持透明 (which keeps
    /// the open fence clear), and at rest when the row has no name to show. With a name the
    /// row is transparent at rest like the open fence (GitHub #298, feedback #304): the
    /// title stands on the wallpaper in the ink picked for it, with its halo.
    fn rolled_plate(&self) -> bool {
        self.roll_target() && rolled_row_needs_plate(self.mouse_inside, &self.title)
    }

    /// The fence is part of the desktop selection (a marquee on the desktop, Ctrl+click on
    /// titles). The ring Settings › 「栅栏」 puts around the fence it edits is not one: with it
    /// a fully transparent fence kept its plate for as long as the page was open, so 「全透明」
    /// picked there looked like 「默认」 (feedback #327).
    fn desktop_selected(&self) -> bool {
        (self.behavior.selection.try_borrow())
            .is_ok_and(|s| s.iter().any(|(hwnd, _)| *hwnd == self.hwnd))
    }

    /// Whether the plate is shown right now: always, except on a fully transparent fence,
    /// whose plate appears while the pointer is over it, floats above other windows (Peek)
    /// or is selected with a desktop marquee (the ring is part of the shadow), while
    /// something is dropped on it or merged into it, and on its rolled-up row as
    /// `rolled_plate` says.
    pub(super) fn plate_visible_target(&self) -> bool {
        // 像桌面一样排列: never a plate, in Peek too; hover, selection and drops show the
        // items' own fills, as on the desktop.
        if self.bare() {
            return false;
        }
        !self.is_clear()
            || self.pointer_reveals()
            || self.desktop_selected()
            || self.rolled_plate()
            || self.behavior.floating.get()
            || self.merge_hint
            || self.drop_hover
            || self.drop_item.is_some()
            || self.drop_insert.is_some()
            || self.drop_tab.is_some()
            || self.title_renaming
    }

    /// The window's width changes at its left edge: a rolled row as wide as its title at the right
    /// of the screen, and its way to and from the open fence.
    pub(super) fn keeps_right_edge(&self) -> bool {
        let side = match self.roll_anim.as_ref().and_then(|a| a.width) {
            Some(width) => width.align,
            None if self.compact_collapsed => self.compact_align,
            None => HorizontalAnchor::Left,
        };
        side == HorizontalAnchor::Right
    }

    /// A width animation begins: what is drawn now stands on the edge the animation keeps before
    /// its first step (`update_shape_clip`), or by its title when the window takes the width in
    /// one step (`glue_title`).
    fn anchor_for_width_anim(&self, one_step: bool) {
        let (w, h) = self.chrome_panel.size_px();
        let anchored = if one_step {
            self.glue_title(w, h)
        } else {
            self.update_shape_clip(w, h)
        };
        if let Err(error) = anchored {
            tracing::warn!(%error, "the picture was not put on the edge its fence keeps");
        }
    }

    /// End width (device px) and horizontal anchor of a width roll animation in flight.
    pub(super) fn width_target_px(&self) -> Option<(i32, HorizontalAnchor)> {
        self.roll_anim
            .as_ref()
            .and_then(|a| a.width)
            .map(|wa| (wa.width.target().round() as i32, wa.align))
    }

    /// End height (device px) of the roll / auto-height tween in flight.
    pub(super) fn height_target_px(&self) -> Option<i32> {
        self.roll_anim
            .as_ref()
            .map(|a| a.height.target())
            .or_else(|| self.height_anim.map(|t| t.target()))
            .map(|h| h.round() as i32)
    }

    /// A popup that kept a hover peek open has closed: the 400 ms close countdown starts
    /// now (a WM_MOUSEMOVE inside the fence cancels it as usual). `SetTimer` is safe under
    /// the borrow.
    pub(super) fn resume_peek_close(&self) {
        if self.peeking {
            window::kill_timer(self.hwnd, TIMER_PEEK_CLOSE);
            window::set_timer(self.hwnd, TIMER_PEEK_CLOSE, PEEK_CLOSE_MS);
        }
    }

    /// The pointer is inside the window's rectangle as it is now. No hit test, so it is safe
    /// under the view borrow (WindowFromPoint would send WM_NCHITTEST to this window).
    pub(super) fn pointer_in_rect(&self) -> bool {
        let pt = window::cursor_pos();
        let mut r = window::window_rect(self.hwnd);
        // Rolling up in a window that keeps its size: the part rolled away is not the fence.
        if let Some((h, true)) = self.behavior.step_height(self.hwnd) {
            r.bottom = r.top + h;
        }
        (pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom)
            || self.on_stand_in(pt)
    }

    /// How long after a hover expansion began a click where the pointer rested on the arrow
    /// still counts as the arrow's: the click was on its way before the row moved.
    const ARROW_REST_FOR: Duration = Duration::from_millis(1000);

    /// The press at client px (`x`, `y`) is the one a pointer resting on the roll arrow was
    /// there for: a hover expansion began under it less than a second ago, took the title row
    /// away (the fence had no room below, or opens upward), and the pointer has not moved
    /// since. It keeps the fence open, as a click on the arrow of a hover-expanded fence does.
    pub(super) fn rested_on_arrow(&self, x: i32, y: i32) -> bool {
        let Some(((ax, ay), at)) = self.peek_arrow_at else {
            return false;
        };
        if !self.peeking || self.chevron_at(x, y) {
            return false;
        }
        let pt = window::client_to_screen(self.hwnd, pecofence_platform::POINT { x, y });
        let (dx, dy) = window::drag_threshold();
        let rested = (pt.x - ax).abs() <= dx && (pt.y - ay).abs() <= dy;
        let waited = at.elapsed();
        let counts = rested && waited < Self::ARROW_REST_FOR;
        tracing::debug!(
            fence = %self.fence_id,
            rested,
            waited_ms = waited.as_millis() as u64,
            counts,
            "press in a hover-expanded fence whose arrow left the resting pointer"
        );
        counts
    }

    /// How long after a click on the arrow opened the fence a press at the same place, the
    /// pointer unmoved, still counts as the second click on the arrow.
    const ARROW_CLICK_FOR: Duration = Duration::from_secs(5);

    /// The press at client px (`x`, `y`) comes from a pointer that has not moved since its
    /// click on the roll arrow opened the fence, and the title row has gone from under it
    /// (向上展开, a row at the bottom of the screen): on no icon and no control, it is the
    /// second click on the arrow, which rolls the fence up again.
    pub(super) fn arrow_click_rest(&self, x: i32, y: i32) -> bool {
        let Some(((ax, ay), at)) = self.arrow_click_at else {
            return false;
        };
        // A pointer left where it was for longer than this was not there for a second click.
        if at.elapsed() >= Self::ARROW_CLICK_FOR {
            return false;
        }
        if self.peeking || self.roll_target() || self.chevron_at(x, y) || self.title_row_at(x, y) {
            return false;
        }
        let pt = window::client_to_screen(self.hwnd, pecofence_platform::POINT { x, y });
        let (dx, dy) = window::drag_threshold();
        let rested = (pt.x - ax).abs() <= dx && (pt.y - ay).abs() <= dy;
        let on_icon = self.hit_item(x, y).is_some();
        tracing::debug!(
            fence = %self.fence_id,
            rested,
            on_icon,
            "press in a fence whose arrow left the pointer when its click opened it"
        );
        rested && !on_icon
    }

    /// The pointer is at the screen point `pt`: once it has moved from where it clicked the
    /// arrow, a press is a press on what is under it.
    pub(super) fn forget_arrow_click(&mut self, pt: (i32, i32)) {
        if let Some(((ax, ay), _)) = self.arrow_click_at {
            let (dx, dy) = window::drag_threshold();
            if (pt.0 - ax).abs() > dx || (pt.1 - ay).abs() > dy {
                self.arrow_click_at = None;
            }
        }
    }

    /// The fence opens, or a hover expansion is kept open: with the pointer over the fence,
    /// the view button keeps away until the pointer has moved (`forget_view_rest`). A button
    /// that came up under a resting pointer took the next click on the title (the second
    /// double-click that rolls the fence up again) and changed the view instead.
    pub(super) fn hold_view_button(&mut self, reason: &'static str) {
        self.view_rest_at = self.pointer_in_rect().then(|| {
            let p = window::cursor_pos();
            (p.x, p.y)
        });
        tracing::debug!(
            fence = %self.fence_id,
            reason,
            held = self.view_rest_at.is_some(),
            "view button after an open (held: the pointer is over the fence, the button waits for it to move)"
        );
    }

    /// The pointer is at the screen point `pt`: once it has moved from where it was when the
    /// fence opened, the view button may come.
    pub(super) fn forget_view_rest(&mut self, pt: (i32, i32)) {
        if let Some((ax, ay)) = self.view_rest_at {
            let (dx, dy) = window::drag_threshold();
            if (pt.0 - ax).abs() > dx || (pt.1 - ay).abs() > dy {
                self.view_rest_at = None;
                tracing::debug!(
                    fence = %self.fence_id,
                    "pointer moved since the fence opened: the view button may show"
                );
                let _ = self.redraw_chrome_only();
            }
        }
    }

    /// The window goes from under the pointer by itself: it rolls up, or it slides back as the
    /// fence that pushed it does (a step in every frame; a tenth of a second covers slow ones).
    /// A docked fence is pushed by none.
    fn slides(&self) -> bool {
        self.dock.is_none()
            && (self.roll_anim.is_some()
                || (self.moved_at).is_some_and(|t| t.elapsed() < Duration::from_millis(100)))
    }

    /// The pointer is off the fence. While the window slides that may be the window's doing: a row
    /// at the bottom of the screen, rolled up by its arrow in 83 ms, came back under the resting
    /// pointer 0.1 s later, and the hover peek opened it again.
    pub(super) fn pointer_off(&mut self, reason: &'static str) {
        if self.peek_blocked && self.slides() {
            self.left_sliding = true;
            tracing::debug!(fence = %self.fence_id, reason, "the fence slides: hover peek stays blocked until the pointer comes to it at rest");
            self.end_compact_hold(reason);
        } else {
            self.lift_peek_block(reason);
        }
    }

    /// The pointer comes to the fence: from elsewhere, or the window slid back under it.
    pub(super) fn pointer_on(&mut self) {
        if self.left_sliding && !self.slides() {
            self.lift_peek_block("the pointer came back to the fence at rest");
        }
    }

    /// The pointer has left the fence (or the fence opens): a hover peek may start again.
    pub(super) fn lift_peek_block(&mut self, reason: &'static str) {
        self.left_sliding = false;
        if std::mem::take(&mut self.peek_blocked) {
            tracing::debug!(fence = %self.fence_id, reason, "hover peek allowed again");
        }
        self.end_compact_hold(reason);
    }

    fn end_compact_hold(&mut self, reason: &'static str) {
        // The row that kept its width under the pointer narrows now (at once, as when its
        // name changes; a roll still in flight does it when it lands).
        if std::mem::take(&mut self.compact_hold) && self.compacts() {
            tracing::debug!(fence = %self.fence_id, reason, "rolled row narrows to its title");
            self.queue.push(Command::RolledWidthStale(self.fence_id));
        }
    }

    /// A fence that rests rolled up takes another width (`settle_rolled_size`): the row
    /// travels there in 167 ms on the curve of a roll-up, as its width does when a fence
    /// rolls up to its title or to its tab column. False when it takes the width at once:
    /// Windows' animations are off, or the window does not show.
    pub(super) fn start_rolled_width_anim(
        &mut self,
        from_w: i32,
        to_w: i32,
        align: HorizontalAnchor,
    ) -> bool {
        if !self.motion.enabled() || !desktop::is_visible(self.hwnd) {
            return false;
        }
        let now = Instant::now();
        let h = self.rolled_h_px() as f32;
        // The height's tween carries the end of the run (`tick` lands when it is done).
        self.height_anim_begins(false);
        self.roll_anim = Some(RollAnim {
            height: self.motion.tween(h, h, motion::FAST, Curve::Smooth, now),
            width: Some(WidthAnim {
                width: self.motion.tween(
                    from_w as f32,
                    to_w as f32,
                    motion::FAST,
                    Curve::Smooth,
                    now,
                ),
                align,
            }),
            rolled_at_end: true,
            drawn_ahead: false,
        });
        // (Animated at every 展开动画快慢: a row that takes a new width is not a roll.)
        self.anchor_for_width_anim(false);
        tracing::debug!(
            fence = %self.fence_id,
            from_w,
            to_w,
            ?align,
            "rolled row travels to its new width"
        );
        self.frames.request();
        true
    }

    /// The resting pointer opens the rolled-up fence, for as long as it stays over it.
    pub(super) fn hover_open(&mut self) {
        self.peeking = true;
        self.pointer_peek = true;
        if self.expanded_h_px <= self.title_h_px() {
            self.expanded_h_px = self.title_h_px() + (200.0 * self.scale()) as i32;
        }
        self.start_roll_anim(false);
        // (A docked fence: once its wait is over, `dock_step`.)
        if self.dock.is_none() {
            self.hover_opens();
        }
    }

    /// The fence opens under the pointer or a dragged file from this moment.
    pub(super) fn hover_opens(&mut self) {
        // The rolled fences the pointer comes to next follow after the short wait.
        if self.pointer_peek {
            self.behavior.rolled_fence_hover_expanded();
            if self.dock.is_some() {
                // (By now the pointer is on the window of the strip, off the title row.)
                self.behavior.note_rolled_title_pointer(false);
            }
        }
        // Above the other fences while it is open: a neighbour the push cannot clear (it stops
        // at the bottom of the screen) must not cover it (#197).
        self.hover_raised = true;
        self.queue.push(Command::RaiseForHover(self.hwnd));
    }

    pub(super) fn start_roll_anim(&mut self, rolled: bool) {
        self.hide_tip();
        // 展开动画快慢: everything that belongs to the roll takes this share of its time.
        let speed = self.behavior.roll_speed.get();
        if rolled {
            self.arrow_click_at = None;
            self.view_rest_at = None;
        }
        if !rolled {
            self.lift_peek_block("the fence opens");
            self.hold_view_button("the fence opens");
        }
        let now = Instant::now();
        if self.dock.is_some() {
            return self.start_dock_roll(rolled, now);
        }
        // Painted x per tab before the target state changes: the pills slide the 64 DIP the
        // item-count reserve takes (or frees) instead of jumping there.
        let prev: Vec<(FenceId, f32)> = self
            .tabs
            .iter()
            .map(|t| t.id)
            .zip(self.tab_draw_xs(now))
            .collect();
        let title_x = if self.roll_animates() {
            0.0
        } else {
            self.title_x_in(self.row_w_px())
        };
        // 向上展开: which way the fence opens is decided as it starts to expand, from the room
        // on either side of its title row, which stays where it is. A roll that takes over a
        // running height animation keeps moving the same edge.
        let side = (!rolled && self.expand_upward && !self.height_animating()).then(|| {
            let want = if self.follows_grid() {
                self.wanted_height_px()
            } else {
                self.expanded_h_px.max(self.title_h_px() + 40)
            };
            let (above, below) = self.expand_rooms_px();
            crate::layout::clearance::expand_side(want, above, below)
        });
        if let Some((up, _)) = side {
            self.set_row_bottom(up, "an expansion picked its side");
        }
        if !self.height_animating() {
            self.anim_upward = self.row_bottom;
        }
        // The roll owns the height (and the content panel) from here on.
        self.height_anim = None;
        self.finish_content_swap_now();
        // The part that shows, where an animation in flight keeps the window larger.
        let cur = self.behavior.frame_rect(self.hwnd);
        let (cur_w, cur_h) = (cur.right - cur.left, cur.bottom - cur.top);
        // A fence with a left tab column collapses to the column (its title bar) rather than
        // to a title row, and with `rollUp.compactRolled` the title row is only as wide as it
        // needs: the width moves with the height. Opening goes back to the width it keeps.
        let to_w = (self.tabs_on_rail() || self.compacts() || self.narrowed()).then(|| {
            if rolled {
                self.rolled_w_px()
            } else {
                self.expanded_w_px
            }
        });
        let width_align = if self.tabs_on_rail() || self.column_collapsed {
            HorizontalAnchor::Left
        } else {
            self.compact_align
        };
        self.column_collapsed = rolled && self.tabs_on_rail();
        self.compact_collapsed = rolled && self.compacts();
        self.capped_h_px = None;
        let to_h = if rolled {
            self.rolled_h_px()
        } else if let Some((_, h)) = side {
            let h = h.max(self.title_h_px() + 1);
            if self.follows_grid() {
                self.expanded_h_px = h;
            }
            h
        } else if self.follows_grid() {
            // Items may have changed while rolled (the remembered height is stale then): expand
            // straight to the fitting height so the settle does not add a second glide.
            let h = self.fitting_height_px();
            self.expanded_h_px = h;
            h
        } else {
            // With pushNeighbors the fences below slide down only to the bottom of the work
            // area: this open stops where they leave room (the content scrolls), and
            // `expanded_h_px` keeps the height the fence opens to once there is room again.
            // A hover peek opens in full, above the fences it cannot push (#197): it is gone
            // again when the pointer leaves.
            let floor = self.title_h_px() + 40;
            let full = self.expanded_h_px.max(floor);
            let h = self
                .kept_room_below_px()
                .filter(|_| !self.peeking)
                .map_or(full, |room| full.min(room.max(floor)));
            if h < full {
                tracing::debug!(
                    fence = %self.fence_id,
                    full,
                    opens_to = h,
                    "the fences below cannot go lower: opening to the room they leave"
                );
                self.capped_h_px = Some(h);
            }
            h
        };
        let mid_roll = self.roll_anim.is_some();
        // Where the roll starts, where it goes and what decided that (#262: a hover peek opened
        // 94 px too low and nothing in the log said from where or how tall).
        tracing::debug!(
            fence = %self.fence_id,
            rolled,
            peeking = self.peeking,
            from = ?(cur.left, cur.top, cur_w, cur_h),
            to_h,
            to_w = ?to_w,
            upward = self.anim_upward,
            title_below = self.title_below(),
            side = ?side,
            rooms = ?self.expand_rooms_px(),
            expanded_h = self.expanded_h_px,
            mid_roll,
            ?speed,
            "roll starts"
        );
        if rolled {
            // WinUI Expander: the content cross-fades out (83 ms linear) while the height
            // collapses; the surface stays at its expanded size and the shrinking HWND
            // conceals it, so nothing is re-rasterised. (Without an animation it goes with the
            // window's new size, `land`: gone now, the open fence was seen empty for a picture.)
            if self.roll_animates() {
                let _ = self.motion.fade_to(
                    &self.content_panel.visual,
                    0.0,
                    speed.time(motion::FASTER),
                    Curve::Linear,
                );
            }
        } else {
            self.rolled_up = false;
            if self.script.is_some() {
                self.queue.push(Command::ToolShownChanged);
            }
            // Rasterise the content once at its final size; the growing HWND reveals it. It
            // starts where it does in the open fence: at the top edge of one without a title
            // row (`rowless`).
            // Under a row at the bottom (`title_below`) it starts at the window's top edge and
            // is cut where the row begins at every step (`update_shape_clip`).
            let w = to_w.unwrap_or_else(|| self.chrome_panel.size_px().0);
            self.content_y = self.content_top_px();
            let top = self.content_y;
            let head = self.head_px();
            let _ = self.resize_content((w - self.content_x).max(1), (to_h - head).max(1));
            self.content_panel
                .visual
                .set_offset(self.content_x as f32, top as f32, 0.0);
            self.layout_web();
            self.web_shown(true);
            if !mid_roll {
                self.content_panel.visual.set_opacity(0.0);
            }
            self.content_panel.visual.set_visible(true);
            let _ = self.redraw_content();
            let _ = self.motion.fade_to(
                &self.content_panel.visual,
                1.0,
                speed.time(motion::FASTER),
                Curve::Linear,
            );
        }
        // Open: WinUI Expander's 333 ms decelerate. Close: 167 ms eased in and out, as Liquid
        // Glass always closed. Expander's collapse curve (1,1,0,1) is almost vertical at
        // mid-time: a 560 px fence lost up to 288 px in one frame and read as a cut (88 px now).
        let (dur, curve) = if rolled {
            (motion::FAST, Curve::Smooth)
        } else {
            (motion::SLOW, Curve::Decelerate)
        };
        let dur = speed.time(dur);
        let curve = if self.theme.liquid_glass {
            Curve::Smooth
        } else {
            curve
        };
        self.height_anim_begins(mid_roll);
        self.roll_anim = Some(RollAnim {
            height: self
                .motion
                .tween(cur_h as f32, to_h as f32, dur, curve, now),
            width: to_w.map(|w| WidthAnim {
                width: self.motion.tween(cur_w as f32, w as f32, dur, curve, now),
                align: width_align,
            }),
            rolled_at_end: rolled,
            drawn_ahead: false,
        });
        if let Some(to_w) = to_w {
            if to_w != cur_w && !self.roll_animates() {
                self.title_moves
                    .set((self.title_x_in(to_w) - title_x) / (to_w - cur_w) as f32);
            }
            self.anchor_for_width_anim(!self.roll_animates());
        }
        // A fence that gets smaller: its shadow sets out a frame before the plate does
        // (`shadow_step_rect`), so the first step finds no shadow standing below the plate.
        // Where the animation sizes its windows once (`height_once`) the first step does it:
        // the shadow's window keeps its height there and only its picture changes, and a new
        // picture in a window that keeps its size is on screen with the plate's step of the
        // same frame (a new size takes a frame longer, which is why the present for a size per
        // step is made here, a frame ahead). Made here as well, the shadow lost its lower band
        // two refreshes before the plate moved (every picture of a roll-up at 1/100 speed).
        if (to_h < cur_h || to_w.is_some_and(|w| w < cur_w)) && !self.height_once() {
            self.update_shadow_now();
        }
        // Chevron angle (and anything else reading the roll progress) moves with the height:
        // same duration and curve, continuous when a roll is reversed mid-flight.
        self.roll_t
            .retarget(rolled as u8 as f32, self.anim_dur(dur), curve, now);
        // A left tab column keeps its pills where they are (it has no item count to make room
        // for, and it is hidden while rolled).
        if self.tabs.len() > 1 && self.tab_drag.is_none() && !self.tabs_on_rail() {
            self.sync_tab_slides(&prev, now);
        }
        // 时钟与日期 or a plugin with a caption (feedback #175), alone in its window: the title
        // row swaps the name for the time (the caption), or back; the new text fades in as a
        // folder's name does. With more than one tab there is no caption and nothing to fade.
        // A clock ticks at what it now shows, in a strip too (its seconds only while open).
        if self.clock.is_some() {
            self.arm_clock();
        }
        if self.caption_when_rolled().is_some() {
            if self.roll_animates() {
                self.chrome_fades.snap(ChromeKey::TitleSwap, 1.0, now);
                self.chrome_fades.set(true, ChromeKey::TitleSwap, 0.0, now);
            }
            tracing::debug!(fence = %self.fence_id, rolled, "rolled caption: the title row shows the {}", if rolled { "caption" } else { "name" });
        }
        self.frames.request();
    }

    /// Starts (or retargets) the auto-height settle towards `to_h`: 250 ms point-to-point,
    /// the Fluent value for a container changing size in place. Returns false when the caller
    /// should snap instead (tiny change, animations off, window hidden, or a roll owns the
    /// height). The content is rasterised once at the larger of the two sizes so the moving
    /// bottom edge only ever reveals or conceals finished rows.
    pub(super) fn start_height_anim(&mut self, to_h: i32) -> bool {
        if self.roll_anim.is_some() {
            return false;
        }
        let shown = self.shown_rect();
        let cur_h = shown.bottom - shown.top;
        let now = Instant::now();
        if (to_h - cur_h).abs() < 2 || !self.motion.enabled() || !desktop::is_visible(self.hwnd) {
            return false;
        }
        self.height_anim_begins(self.height_anim.is_some());
        match self.height_anim.as_mut() {
            Some(t) => t.retarget(to_h as f32, motion::NORMAL, Curve::PointToPoint, now),
            None => {
                self.anim_upward = self.row_bottom;
                self.height_anim = Some(self.motion.tween(
                    cur_h as f32,
                    to_h as f32,
                    motion::NORMAL,
                    Curve::PointToPoint,
                    now,
                ));
            }
        }
        // Gets shorter: the shadow sets out a frame before the plate (`shadow_step_rect`).
        if to_h < cur_h {
            self.update_shadow_now();
        }
        let (w, ch) = self.content_panel.size_px();
        let target_ch = (to_h - self.head_px()).max(1);
        if target_ch > ch {
            let _ = self.resize_content(w, target_ch);
            let _ = self.redraw_content();
        }
        self.frames.request();
        true
    }
}
