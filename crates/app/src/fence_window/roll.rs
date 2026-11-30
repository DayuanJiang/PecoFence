//! Roll-up / expand height tween, auto-height settle, hover-peek close, whole-window show / hide fades and shadow coordination.

use super::*;

/// The rolled state the chrome shows: the end state of a roll in flight, else the resting one.
pub(super) fn roll_target_of(rolling_to: Option<bool>, rolled_up: bool) -> bool {
    rolling_to.unwrap_or(rolled_up)
}

/// A quick reveal and a softer exit. Reversing a partial fade keeps the rate for the
/// new direction, instead of taking a full fade to cover only the remaining distance.
pub(super) fn rolled_strip_fade_duration(from: f32, to: f32) -> Duration {
    let full = if to > from {
        motion::FASTER
    } else {
        motion::FAST
    };
    full.mul_f64(f64::from((to - from).abs()))
}

/// Use the distance the moving corner travels, in DIPs, so the same opening takes
/// the same time on different monitors. Keep it in Fluent's fast-to-normal range.
pub(super) fn staged_expand_duration(dx: i32, dy: i32, scale: f32) -> Duration {
    let distance = f64::from(dx).hypot(f64::from(dy)) / f64::from(scale);
    if distance == 0.0 {
        return Duration::ZERO;
    }
    const DIPS_PER_SECOND: f64 = 4000.0;
    Duration::from_secs_f64(distance / DIPS_PER_SECOND).clamp(motion::FAST, motion::NORMAL)
}

/// Top of window rect `r` once it is `h` tall: the top edge stays, or the bottom edge when the
/// title row is at the bottom (a 向上展开 fence that opened upward).
pub(super) fn top_for_height(row_bottom: bool, r: &RECT, h: i32) -> i32 {
    if row_bottom { r.bottom - h } else { r.top }
}

/// Roll-up / expand: the window height itself moves, which only the app can animate (an
/// HWND has no compositor properties), so this is a client tween ticked by the frame clock.
/// The content surface stays at its expanded size while the chrome follows the HWND.
/// Hover-only strips hide the content while the clip is moving.
pub(super) struct RollAnim {
    pub(super) height: Tween,
    /// A fence with a left tab column collapses to that column: its width moves too.
    pub(super) width: Option<Tween>,
    pub(super) rolled_at_end: bool,
    /// Fade out before shrinking and fade in once Windows has applied the expanded bounds.
    pub(super) content_fade: Option<RollContentFade>,
}

impl RollAnim {
    /// The expanded window size to use for content layout while opening.
    pub(super) fn open_content_size(&self, size: (i32, i32)) -> Option<(i32, i32)> {
        if self.rolled_at_end {
            return None;
        }
        if let Some(fade) = &self.content_fade {
            return (fade.opacity() > 0.0 && self.at_target_size(size)).then_some(size);
        }
        Some(self.target_size(size.0))
    }

    pub(super) fn target_size(&self, current_width: i32) -> (i32, i32) {
        (
            self.width
                .map_or(current_width, |w| w.target().round() as i32),
            self.height.target().round() as i32,
        )
    }

    fn at_target_size(&self, size: (i32, i32)) -> bool {
        self.target_size(size.0) == size
    }

    pub(super) fn needs_open_content(&self, size: (i32, i32)) -> bool {
        !self.rolled_at_end
            && self
                .content_fade
                .as_ref()
                .is_some_and(|fade| fade.tween.is_none() && !fade.is_done())
            && self.at_target_size(size)
    }

    pub(super) fn advance_content(
        &mut self,
        now: Instant,
        animate: bool,
        size: (i32, i32),
    ) -> Option<f32> {
        if !self.rolled_at_end && !self.at_target_size(size) {
            return None;
        }
        self.content_fade.as_mut()?.advance(now, animate)
    }
}

/// Sample on the geometry clock, and publish only when the opacity changes.
pub(super) struct RollContentFade {
    tween: Option<Tween>,
    duration: Duration,
    target: f32,
    applied: f32,
}

impl RollContentFade {
    pub(super) fn new(from: f32, to: f32, duration: Duration, start: Option<Instant>) -> Self {
        Self {
            tween: start.map(|now| Tween::new(from, to, duration, Curve::Linear, now)),
            duration,
            target: to,
            applied: from,
        }
    }

    pub(super) fn opacity(&self) -> f32 {
        self.applied
    }

    pub(super) fn is_done(&self) -> bool {
        self.applied == self.target
    }

    fn advance(&mut self, now: Instant, animate: bool) -> Option<f32> {
        if self.is_done() {
            return None;
        }
        let opacity = if animate {
            self.tween
                .get_or_insert_with(|| {
                    Tween::new(self.applied, self.target, self.duration, Curve::Linear, now)
                })
                .value_at(now)
        } else {
            self.target
        };
        if opacity == self.applied {
            return None;
        }
        self.applied = opacity;
        Some(opacity)
    }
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
    /// The fence stays readable while its controls or contents are in use, including when a
    /// menu, editor, or drag takes the pointer outside its window.
    fn engaged(&self) -> bool {
        self.mouse_inside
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
    }

    pub(super) fn hides_rolled_at_rest(&self) -> bool {
        // The rolled flag is set after the content folds away. A later width-only
        // adjustment to the resting strip must not light it up again.
        self.behavior.reveal_rolled_on_hover.get() && self.rolled_up && !self.bare()
    }

    /// Sync after an input or draw event, which may need to start the frame clock.
    pub(super) fn sync_activity_fades(&mut self, now: Instant) {
        if self.tick_activity_fades(now) {
            self.frames.request();
        }
    }

    /// Update compositor opacity and the cached shadow without redrawing the contents.
    pub(super) fn tick_activity_fades(&mut self, now: Instant) -> bool {
        let hide_rolled = self.hides_rolled_at_rest();
        let idle = hide_rolled
            || self.behavior.idle_opacity.get() < 1.0
            || self.merge_carry
            || self.idle_opacity_applied != 1.0
            || self.idle_fade.target() != 1.0;
        let reveal = self.reveal_items_on_hover && !self.bare();
        if !idle && !reveal {
            return false;
        }
        let engaged = self.engaged();
        let mut busy = idle && self.sync_idle_fade(now, engaged, hide_rolled);
        if reveal {
            let target = self.item_reveal_target(engaged);
            if self.item_reveal_opacity != target || self.item_reveal_fade.target() != target {
                if !self.motion.enabled() {
                    self.item_reveal_fade = Tween::at(target, now);
                } else if self.item_reveal_fade.target() != target {
                    self.item_reveal_fade
                        .retarget(target, motion::FAST, Curve::Linear, now);
                }
                self.apply_item_reveal_opacity(self.item_reveal_fade.value_at(now));
                busy |= !self.item_reveal_fade.is_done(now);
            }
        }
        busy
    }

    fn item_reveal_target(&self, engaged: bool) -> f32 {
        if !self.reveal_items_on_hover
            || self.bare()
            || engaged
            || self.merge_carry
            || self.peeking
            || self.zoom_open()
        {
            1.0
        } else {
            0.0
        }
    }

    /// On a settings or desktop layout change the new rule applies on the first draw.
    pub(super) fn snap_item_reveal(&mut self, now: Instant) {
        let opacity = self.item_reveal_target(self.reveal_items_on_hover && self.engaged());
        self.item_reveal_fade = Tween::at(opacity, now);
        self.apply_item_reveal_opacity(opacity);
    }

    fn apply_item_reveal_opacity(&mut self, opacity: f32) {
        if self.item_reveal_opacity != opacity {
            self.item_reveal_layer.set_opacity(opacity);
            self.item_reveal_opacity = opacity;
        }
    }

    fn sync_idle_fade(&mut self, now: Instant, engaged: bool, hide_rolled: bool) -> bool {
        // A hover-opened fence holds its glass through the close grace period, and a
        // staged roll holds it until landing, even with global idle dimming enabled.
        let holding_strip = self.hold_chrome_for_hover_close()
            || self
                .roll_anim
                .as_ref()
                .is_some_and(|roll| roll.rolled_at_end && roll.content_fade.is_some());
        let target = if self.merge_carry {
            MERGE_CARRY_OPACITY
        } else if self.bare()
            || engaged
            || holding_strip
            || (hide_rolled && self.shadow.ring().is_some())
        {
            1.0
        } else if hide_rolled {
            0.0
        } else {
            self.behavior.idle_opacity.get()
        };
        if self.idle_opacity_applied == target && self.idle_fade.target() == target {
            return false;
        }
        if !self.motion.enabled() {
            self.idle_fade = Tween::at(target, now);
        } else if self.idle_fade.target() != target {
            let from = self.idle_fade.value_at(now);
            let duration = if hide_rolled || self.idle_fade.target() == 0.0 {
                rolled_strip_fade_duration(from, target)
            } else {
                motion::FAST
            };
            self.idle_fade = Tween::new(from, target, duration, Curve::Linear, now);
        }
        let opacity = self.idle_fade.value_at(now);
        if opacity != self.idle_opacity_applied {
            self.idle_layer.set_opacity(opacity);
            self.idle_opacity_applied = opacity;
            self.apply_shadow_alpha(now);
        }
        !self.idle_fade.is_done(now)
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
        self.sync_activity_fades(Instant::now());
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
        if self.height_animating() {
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
        window::kill_timer(self.hwnd, TIMER_SHADOW);
        self.shadow_timer = false;
        let mut r = self.plate_rect();
        // A plate that moves its bottom edge: the shadow ends straight at the height of
        // `shadow_step_rect`, without the edge under the body (`ShadowWindow::set_cut`).
        let mut cut_extra = 0;
        if self.height_animating() {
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
        if !self.height_animating() {
            self.shadow.set_cut(None);
        }
        let resized = self.shadow.body_size() != Some((r.right - r.left, r.bottom - r.top));
        // A roll, an auto-height settle or the glide of a title row that shows on hover brings
        // a new bitmap with every frame: they go through one DIB section, tall enough for the
        // taller end of the animation (the glide's: the plate with the whole title row).
        let gliding = !self.title_reveal.is_done(Instant::now());
        let tallest = (self.height_animating() || gliding).then(|| {
            let h = r.bottom - r.top;
            let whole = if gliding { h + self.plate_inset_px } else { h };
            whole.max(self.height_target_px().map_or(h, |t| {
                t - self.plate_inset_px + self.square_top_px() + cut_extra
            }))
        });
        self.shadow.keep_upload(tallest);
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
        let next_w = self
            .roll_anim
            .as_ref()
            .and_then(|a| a.width)
            .map_or(cur.0, |t| t.value_at(soon).round() as i32);
        let w = cur.0.min(before.0).min(next_w).max(1);
        let h = cur.1.min(before.1).min(next_h).max(1);
        let mut out = r;
        out.right = r.left + w;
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
        r.top = (r.top + self.plate_inset_px).min(r.bottom - 1);
        // Square top corners at the screen edge: the shadow is cast by a shape that starts
        // one radius higher, so it runs straight up to the edge beside the plate.
        r.top -= self.square_top_px();
        r
    }

    /// After a chrome draw moved the plate's top edge or changed its alpha: the root clip and
    /// the shadow follow (per frame while the fold or the 全透明 fade runs).
    pub(super) fn sync_plate_shape(&mut self, inset_px: i32, alpha: f32) {
        if inset_px != self.plate_inset_px {
            self.plate_inset_px = inset_px;
            let (w, h) = self.chrome_panel.size_px();
            if let Err(error) = self.update_shape_clip(w, h) {
                tracing::warn!(%error, "plate clip update failed");
            }
            self.update_shadow_now();
        }
        if (alpha - self.plate_alpha).abs() > f32::EPSILON {
            self.plate_alpha = alpha;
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
            * self.idle_opacity_applied;
        self.shadow.set_alpha((a * 255.0).round() as u8);
    }

    /// The window height is being animated (roll-up / expand or an auto-height settle): the
    /// content surface is frozen and only the chrome and the shadow follow the bottom edge.
    pub(super) fn height_animating(&self) -> bool {
        self.roll_anim.is_some() || self.height_anim.is_some()
    }

    /// How far the fence reaches beyond its window rect `rest` once it opens, to the right and
    /// below (see `FenceWindow::open_hang_px`).
    pub(super) fn open_hang_px(&self, rest: &RECT) -> (i32, i32) {
        if !(self.roll_target() || self.peeking) {
            return (0, 0);
        }
        let right = if self.narrowed() {
            (rest.left + self.expanded_w_px - rest.right).max(0)
        } else {
            0
        };
        let below = if self.expand_upward || self.row_bottom {
            0
        } else {
            (rest.top + self.expanded_h_px - rest.bottom).max(0)
        };
        (right, below)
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

    /// A folded title can give its space back to an expanded fence at the work-area top.
    pub(super) fn flush_top_title_height(&self) -> i32 {
        if self.title_on_hover() && !self.bare() && !self.roll_target() && !self.peeking {
            self.title_h_px()
        } else {
            0
        }
    }

    /// Keep the strip intact between pointer leave and automatic roll-up. Otherwise its
    /// title and glass can disappear during the close delay, then reappear as the roll
    /// starts. The rolled strip's opacity owns the final fade at either anchored edge.
    fn hold_chrome_for_hover_close(&self) -> bool {
        self.peeking && self.behavior.reveal_rolled_on_hover.get()
    }

    /// Whether the title row is shown right now (title-on-hover rule): also while another
    /// fence is dragged over it to merge and while the title is being renamed. With 「不显示」
    /// the pointer brings it only where it brings a hover-only row past 鼠标移入时保持透明:
    /// in a rolled-up fence opened by the pointer and while the fence floats (Peek), and in a
    /// fence whose tabs run along the top: the row holds them, and tabs nobody sees would
    /// still take presses meant to move the fence.
    pub(super) fn title_visible_target(&self) -> bool {
        let pointer = self.pointer_reveals()
            && (!self.title_hidden
                || self.title_row_strip()
                || self.peeking
                || self.behavior.floating.get());
        !self.title_on_hover()
            || pointer
            || self.roll_target()
            || self.hold_chrome_for_hover_close()
            || self.merge_hint
            || self.title_renaming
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

    /// Whether the plate is shown right now: always, except on a fully transparent fence,
    /// whose plate appears while the pointer is over it, while it is rolled up, floats above
    /// other windows (Peek) or is selected with a desktop marquee (the ring is part of the
    /// shadow), and while something is dropped on it or merged into it.
    pub(super) fn plate_visible_target(&self) -> bool {
        // 像桌面一样排列: never a plate, in Peek too; hover, selection and drops show the
        // items' own fills, as on the desktop.
        if self.bare() {
            return false;
        }
        !self.is_clear()
            || self.pointer_reveals()
            || self.shadow.ring().is_some()
            || self.roll_target()
            || self.hold_chrome_for_hover_close()
            || self.behavior.floating.get()
            || self.merge_hint
            || self.drop_hover
            || self.drop_item.is_some()
            || self.drop_insert.is_some()
            || self.drop_tab.is_some()
            || self.title_renaming
    }

    /// End width (device px) of a collapse to (or expand from) a left tab column in flight.
    pub(super) fn width_target_px(&self) -> Option<i32> {
        self.roll_anim
            .as_ref()
            .and_then(|a| a.width)
            .map(|w| w.target().round() as i32)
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
        let r = window::window_rect(self.hwnd);
        pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom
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

    /// The pointer has left the fence (or the fence opens): a hover peek may start again.
    pub(super) fn lift_peek_block(&mut self, reason: &'static str) {
        if std::mem::take(&mut self.peek_blocked) {
            tracing::debug!(fence = %self.fence_id, reason, "hover peek allowed again");
        }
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
    pub(super) fn start_rolled_width_anim(&mut self, from_w: i32, to_w: i32) -> bool {
        if !self.motion.enabled() || !desktop::is_visible(self.hwnd) {
            return false;
        }
        let now = Instant::now();
        let h = self.rolled_h_px() as f32;
        // The height's tween carries the end of the run (`tick` lands when it is done).
        self.roll_anim = Some(RollAnim {
            height: self.motion.tween(h, h, motion::FAST, Curve::Smooth, now),
            width: Some(self.motion.tween(
                from_w as f32,
                to_w as f32,
                motion::FAST,
                Curve::Smooth,
                now,
            )),
            rolled_at_end: true,
            content_fade: None,
        });
        tracing::debug!(
            fence = %self.fence_id,
            from_w,
            to_w,
            "rolled row travels to its new width"
        );
        self.frames.request();
        true
    }

    pub(super) fn start_roll_anim(&mut self, rolled: bool) {
        self.hide_tip();
        if rolled {
            self.arrow_click_at = None;
        }
        if !rolled {
            self.lift_peek_block("the fence opens");
        }
        let now = Instant::now();
        // Painted x per tab before the target state changes: the pills slide the 64 DIP the
        // item-count reserve takes (or frees) instead of jumping there.
        let prev: Vec<(FenceId, f32)> = self
            .tabs
            .iter()
            .map(|t| t.id)
            .zip(self.tab_draw_xs(now))
            .collect();
        // 向上展开: which way the fence opens is decided as it starts to expand, from the room
        // on either side of its title row, which stays where it is. A roll that takes over a
        // running height animation keeps moving the same edge.
        let height_in_flight = self.height_animating();
        let side = (!rolled && (self.expand_upward || (height_in_flight && self.anim_upward)))
            .then(|| {
                let want = if self.auto_height {
                    self.wanted_height_px()
                } else {
                    self.expanded_h_px.max(self.title_h_px() + 40)
                };
                let (above, below) = self.expand_rooms_px();
                if height_in_flight {
                    // Keep measuring from the anchored edge, even when the window is already
                    // partway through collapsing and its other edge is in the wrong place.
                    let room = if self.anim_upward { above } else { below };
                    (self.anim_upward, want.min(room))
                } else {
                    crate::layout::clearance::expand_side(want, above, below)
                }
            });
        if let Some((up, _)) = side {
            self.row_bottom = up;
        }
        if !height_in_flight {
            self.anim_upward = self.row_bottom;
        }
        // The roll owns the height (and the content panel) from here on.
        self.height_anim = None;
        self.finish_content_swap_now();
        let cur = window::window_rect(self.hwnd);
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
        self.capped_h_px = None;
        let to_h = if rolled {
            self.rolled_h_px()
        } else if let Some((_, h)) = side {
            let h = h.max(self.title_h_px() + 1);
            if self.auto_height {
                self.expanded_h_px = h;
            }
            h
        } else if self.auto_height {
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
        self.column_collapsed = rolled && self.tabs_on_rail();
        self.compact_collapsed = rolled && self.compacts();
        // A resting strip may still be adjusting its width. Opening it starts from hidden content.
        let mid_roll = self.roll_anim.is_some() && !self.rolled_up;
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
            side = ?side,
            rooms = ?self.expand_rooms_px(),
            expanded_h = self.expanded_h_px,
            mid_roll,
            "roll starts"
        );
        let previous_fade = self
            .roll_anim
            .as_ref()
            .and_then(|roll| roll.content_fade.as_ref());
        let size_changes = to_h != cur_h || to_w.is_some_and(|w| w != cur_w);
        let staged =
            !self.bare() && (self.behavior.reveal_rolled_on_hover.get() || previous_fade.is_some());
        let (content_fade, content_duration) = if staged {
            // A reversal at full size keeps its alpha. If the new layout needs a
            // different size, it must keep the grid hidden before the bounds move.
            let from = if !rolled && size_changes {
                0.0
            } else {
                previous_fade.map_or_else(
                    || match (mid_roll, rolled) {
                        (false, false) => 0.0,
                        (false, true) => 1.0,
                        (true, _) => self.content_panel.visual.opacity(),
                    },
                    RollContentFade::opacity,
                )
            };
            let to = if rolled { 0.0 } else { 1.0 };
            let duration = self
                .anim_dur(motion::FASTER)
                .mul_f64(f64::from((to - from).abs()));
            (
                Some(RollContentFade::new(
                    from,
                    to,
                    duration,
                    rolled.then_some(now),
                )),
                duration,
            )
        } else {
            (None, Duration::ZERO)
        };
        if rolled {
            if content_fade.is_none() {
                // Default Expander: the content cross-fades while the height collapses.
                let _ = self.motion.fade_to(
                    &self.content_panel.visual,
                    0.0,
                    motion::FASTER,
                    Curve::Linear,
                );
            }
        } else {
            self.rolled_up = false;
            if self.script.is_some() {
                self.queue.push(Command::ToolShownChanged);
            }
            // Keep the grid in place if a reversal leaves the full-size surface visible.
            // Otherwise prepare it at its final size. A staged opening paints it at the end
            // of the resize, so a large grid cannot eat the first frames.
            if !mid_roll || size_changes {
                let w = to_w.unwrap_or_else(|| self.chrome_panel.size_px().0);
                let top = self.fitted_title_height_px();
                let _ = self.sync_content_layout((w, to_h), top, top);
            }
            self.web_shown(true);
            if !mid_roll {
                self.content_panel.visual.set_opacity(0.0);
            }
            self.content_panel.visual.set_visible(true);
            if content_fade.is_none() {
                let _ = self.redraw_content();
                let _ = self.motion.fade_to(
                    &self.content_panel.visual,
                    1.0,
                    motion::FASTER,
                    Curve::Linear,
                );
            }
        }
        if let Some(fade) = &content_fade {
            let _ = self.motion.stop(&self.content_panel.visual, Prop::Opacity);
            self.content_panel.visual.set_opacity(fade.opacity());
        }
        // The frame clock updates content opacity before assigning the smaller bounds.
        let geometry_start = if rolled {
            now + content_duration
        } else if staged {
            Instant::now()
        } else {
            now
        };
        // A staged opening reserves part of its motion for the content fade at full size.
        let (dur, curve) = if rolled {
            (motion::FAST, Curve::Smooth)
        } else if staged {
            let dx = to_w.map_or(0, |w| w - cur_w);
            (
                staged_expand_duration(dx, to_h - cur_h, self.scale()),
                Curve::Decelerate,
            )
        } else {
            (motion::SLOW, Curve::Decelerate)
        };
        let curve = if self.theme.liquid_glass {
            Curve::Smooth
        } else {
            curve
        };
        self.roll_anim = Some(RollAnim {
            height: self
                .motion
                .tween(cur_h as f32, to_h as f32, dur, curve, geometry_start),
            width: to_w.map(|w| {
                self.motion
                    .tween(cur_w as f32, w as f32, dur, curve, geometry_start)
            }),
            rolled_at_end: rolled,
            content_fade,
        });
        // A fence that gets smaller: its shadow sets out a frame before the plate does
        // (`shadow_step_rect`), so the first step finds no shadow standing below the plate.
        if to_h < cur_h || to_w.is_some_and(|w| w < cur_w) {
            self.update_shadow_now();
        }
        // Chevron angle (and anything else reading the roll progress) moves with the height:
        // same duration and curve, continuous when a roll is reversed mid-flight.
        self.roll_t = Tween::new(
            self.roll_t.value_at(now),
            rolled as u8 as f32,
            self.anim_dur(dur),
            curve,
            geometry_start,
        );
        // A left tab column keeps its pills where they are (it has no item count to make room
        // for, and it is hidden while rolled).
        if self.tabs.len() > 1 && self.tab_drag.is_none() && !self.tabs_on_rail() {
            self.sync_tab_slides(&prev, now);
        }
        // 时钟与日期 or a plugin with a caption (feedback #175): the title row swaps the name for
        // the time (the caption), or back; the new text fades in as a folder's name does, and
        // the clock ticks at what it now shows.
        if self.caption_when_rolled().is_some() {
            if self.motion.enabled() {
                self.chrome_fades.snap(ChromeKey::TitleSwap, 1.0, now);
                self.chrome_fades.set(true, ChromeKey::TitleSwap, 0.0, now);
            }
            if self.clock.is_some() {
                self.arm_clock();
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
        let cur_h = window::window_rect_size(self.hwnd).1;
        let now = Instant::now();
        if (to_h - cur_h).abs() < 2 || !self.motion.enabled() || !desktop::is_visible(self.hwnd) {
            return false;
        }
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
        let target_ch = (to_h - self.content_y).max(1);
        if target_ch > ch {
            let _ = self.content_panel.resize(w, target_ch);
            let _ = self.redraw_content();
        }
        self.frames.request();
        true
    }
}
