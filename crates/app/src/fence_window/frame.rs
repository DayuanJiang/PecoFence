//! Per-frame plumbing: the client-tween tick and the window-height animation phases.

use super::*;

impl FenceViewState {
    /// Advances client-side tweens and per-frame auto-scroll for one frame: the scroll glide,
    /// marquee / drag edge auto-scroll, the scrollbar's width and alpha, and the state fades.
    /// Each surface is redrawn at most once, only when something on it moved. Returns true
    /// while anything still moves (the caller then requests another frame). Must not change
    /// window geometry or send messages synchronously (posting is fine) — the caller does
    /// that with no borrow held.
    pub(super) fn tick(&mut self, now: Instant, draw_chrome: bool) -> bool {
        let mut more = self.sync_idle_fade(now);
        more |= self.tick_shadow_alpha(now);
        let mut content = false;
        let mut glide_done = false;
        // A content draw that only a scroll glide (and its scrollbar) asks for moves the
        // picture it has (`redraw_content`); a fade or a motion that was running anyway, or a
        // drag that scrolls, draws everything.
        let mut scroll_frame = self.scroll_anim.is_some() && !self.content_busy;
        if let Some(t) = self.scroll_anim {
            self.scroll_y = t.value_at(now);
            let done = t.is_done(now);
            if done {
                // Exactly the (pixel-snapped) destination, whatever the eased sample was.
                self.scroll_y = t.target();
                self.scroll_anim = None;
                glide_done = true;
            }
            content = true;
            more |= !done;
        }
        if self.marquee_autoscroll(now) {
            content = true;
            more = true;
            scroll_frame = false;
        }
        if self.drag_autoscroll(now) {
            content = true;
            more = true;
            scroll_frame = false;
        }
        if self.todo_autoscroll(now) {
            content = true;
            more = true;
            scroll_frame = false;
        }
        if self.tab_strip_autoscroll(now) {
            more = true;
        }
        if self.sb_busy {
            content = true;
            self.sb_arrow_fades.prune(now, |_| true);
            self.sb_busy = !self.sb_width.is_done(now)
                || !self.sb_alpha.is_done(now)
                || !self.sb_parts.is_done(now)
                || self.sb_arrow_fades.busy(now);
            more |= self.sb_busy;
        }
        if self.content_busy {
            content = true;
        }
        if self.rolled_up && self.roll_anim.is_none() {
            // Rolled: nothing is visible. A glide caught by the roll ends on its destination
            // at once: the fence opens where its content was heading (back to its place after
            // a Peek search, the row a wheel notch asked for), not part of the way there.
            self.content_busy = false;
            if let Some(glide) = self.scroll_anim.take() {
                self.scroll_y = glide.target();
            }
            content = false;
        }
        if content {
            if glide_done {
                if !std::mem::take(&mut self.quiet_glide) {
                    self.note_scroll_activity();
                }
                self.request_hover_refresh();
            }
            if self.marquee.is_some() {
                self.update_marquee_selection();
            }
            let before = self.scroll_y;
            self.scroll_frame = scroll_frame;
            let _ = self.redraw_content();
            if self.scroll_y != before {
                // The draw clamped the offset (content shrank mid-glide): drop the glide.
                self.scroll_anim = None;
            }
            more |= self.content_busy;
        }
        if self.chrome_busy && draw_chrome {
            let _ = self.draw_chrome_panel();
            more |= self.chrome_busy;
        }
        more
    }
}

/// What a frame needs of a fence window, so that its animations can go on while a popup menu
/// keeps the App borrowed (see `App::track_menu`).
pub struct FrameHandle {
    id: FenceId,
    pub(super) hwnd: HWND,
    pub(super) view: Rc<RefCell<Option<FenceViewState>>>,
}

impl FenceWindow {
    /// The fence is zoomed, at rest or on its way back (`fence_window/zoom.rs`).
    pub fn zoom_open(&self) -> bool {
        self.view.borrow().as_ref().is_some_and(|v| v.zoom_open())
    }

    /// The fence is anywhere inside the zoom gesture: opening, zoomed, or closing.
    pub fn zoom_busy(&self) -> bool {
        self.view.borrow().as_ref().is_some_and(|v| v.zoom_busy())
    }

    /// Starts the close tween of a zoom another fence took over. Does nothing while a zoom
    /// tween is already running or the fence is not zoomed.
    pub fn close_zoom(&self) {
        let hwnd = self.hwnd();
        if let Some(v) = self.view.borrow_mut().as_mut() {
            v.close_zoom(hwnd);
        }
    }

    /// The fence opens or rolls up now, without an animation.
    pub fn rolls_at_once(&self) -> bool {
        (self.view.borrow().as_ref()).is_some_and(|v| v.roll_anim.is_some() && !v.roll_animates())
    }

    pub fn frame_handle(&self) -> FrameHandle {
        FrameHandle {
            id: self.id,
            hwnd: self.hwnd(),
            view: self.view.clone(),
        }
    }

    /// One compositor frame, see [`FrameHandle::on_frame`].
    pub fn on_frame(&self, now: Instant) -> bool {
        self.frame_handle().on_frame(now)
    }
}

impl FrameHandle {
    fn hwnd(&self) -> HWND {
        self.hwnd
    }

    /// One step of a dropped window's glide to its landing place (`FenceWindow::glide_to`).
    /// The window moves with no borrow held (WM_MOVE re-enters the handler). When it has
    /// arrived, the app hears the bounds once more: what waits for a fence at rest (the loose
    /// icons of 像桌面一样排列, the push pass) is laid out for where it is now. Returns whether
    /// the window moved in this frame and whether the glide goes on.
    fn tick_glide(&self, now: Instant) -> (bool, bool) {
        let hwnd = self.hwnd();
        let Some((to, done)) = self.view.borrow_mut().as_mut().and_then(|v| {
            let g = v.glide.as_mut()?;
            // The glide's clock starts with its first frame: what the caller did after asking
            // for it (an import saves and repaints first) does not eat the motion.
            g.begin(now);
            let (at, goal) = (g.at(now), g.to);
            // A roll that moves the same edges began meanwhile: it starts from the goal
            // (`start_glide` does not begin during one).
            Some(if v.roll_moves_place() {
                (goal, true)
            } else {
                at
            })
        }) else {
            return (false, false);
        };
        let r = window::window_rect(hwnd);
        let moved = (r.left, r.top) != to;
        if moved {
            let _ = window::move_window_to(hwnd, to.0, to.1);
        }
        if done {
            let handles = self.view.borrow_mut().as_mut().and_then(|v| {
                let notify = v.glide.take()?.notify;
                Some((notify, v.queue.clone(), v.behavior.clone()))
            });
            match handles {
                Some((true, queue, behavior)) => {
                    queue_bounds_changed(&queue, &behavior, self.id, hwnd)
                }
                // A display change's glide: auto height waited while it moved (`move_pending`).
                Some((false, queue, _)) => queue.push(Command::GlideEnded(self.id)),
                None => {}
            }
        }
        (moved, !done)
    }

    /// One compositor frame: advances the roll / auto-height animation and every other client
    /// tween. Returns true while something still moves (the app then asks the frame clock for
    /// the next frame). Re-entrancy: the window is resized with no borrow held.
    pub fn on_frame(&self, now: Instant) -> bool {
        let hwnd = self.hwnd();
        // Zoom (`fence_window/zoom.rs`): the window rect and the icon factor advance on the
        // same tween. The rect is applied with no borrow held; the WM_SIZE that follows lays
        // the content out at the new scale, so icons grow with the fence.
        let zoom = self
            .view
            .borrow_mut()
            .as_mut()
            .and_then(|v| v.zoom_step(hwnd, now));
        if let Some((r, done)) = zoom {
            let _ =
                window::set_window_bounds(hwnd, r.left, r.top, r.right - r.left, r.bottom - r.top);
            if !done {
                return true;
            }
        }
        let (glided, gliding) = self.tick_glide(now);
        let moved = flush_window_drag(&self.view, hwnd, now, None) | glided;
        // A title drag moved the window on mouse moves since the last frame: the backdrop
        // catches up once for where it is now.
        if let Some(v) = self.view.borrow_mut().as_mut()
            && v.backdrop_stale
        {
            v.refresh_backdrop();
        }
        // Phase 1: compute under a short borrow.
        let (height, more, upward) = {
            let mut guard = self.view.borrow_mut();
            let Some(v) = guard.as_mut() else {
                return false;
            };
            let upward = v.anim_upward;
            // A collapse to a left tab column or `rollUp.compactRolled` also moves the width.
            let width = v
                .roll_anim
                .as_ref()
                .and_then(|a| a.width)
                .map(|wa| (wa.width.value_at(now).round() as i32, wa.align));
            let height = v
                .roll_anim
                .as_ref()
                .map(|a| (a.height, Some(a.rolled_at_end)))
                .or_else(|| v.height_anim.map(|t| (t, None)))
                .map(|(t, rolled)| (t.value_at(now).round() as i32, t.is_done(now), rolled));
            // If the size changes, WM_SIZE will render the new chrome. Drawing hover
            // feedback here would first publish the same frame at the previous size.
            let draw_chrome = !moved
                && height.is_none_or(|(h, _, _)| {
                    let (cur_w, cur_h) = window::window_rect_size(hwnd);
                    h == cur_h && width.is_none_or(|(w, _)| w == cur_w)
                });
            let more = v.tick(now, draw_chrome) || gliding;
            (
                height.map(|(h, done, rolled)| (width, h, done, rolled)),
                more,
                upward,
            )
        };
        // Phase 2: window geometry with no borrow held (WM_SIZE re-enters the handler; while
        // an animation runs it only redraws the chrome and moves the shadow).
        let Some((w, h, done, rolled_at_end)) = height else {
            self.end_height_step();
            return more;
        };
        if let Some(goes_on) = self.dock_step(now, more) {
            return goes_on;
        }
        let r = window::window_rect(hwnd);
        let (left, w) = match w {
            Some((w, align)) => (left_for_width(align, &r, w), w),
            None => (r.left, r.right - r.left),
        };
        // (A docked fence that would reach below the screen stands higher.)
        let docked = (self.view.borrow().as_ref())
            .filter(|v| v.dock.is_some())
            .map(|v| v.dock_top.min(v.dock_work.bottom - h).max(v.dock_work.top));
        let top = docked.unwrap_or_else(|| top_for_height(upward, &r, h));
        // Inside the app's frame a size that makes the window smaller waits for the push pass:
        // the window, its shadow and the fences it pushes then move in one batch, and the
        // animation lands after it. (A refresh that fell between the resize and the moves
        // showed a bare strip of wallpaper between the shortened plate and a fence below
        // that had not followed yet.) A window that grows is resized at once, as before: its
        // plate is filled for the new size in WM_SIZE, a few ms after the resize, and the
        // fences it pushes move after that, out from under it. Moved in one batch with the
        // resize, they stood a step away from the plate's old edge until the fill came.
        let behavior = self.view.borrow().as_ref().map(|v| v.behavior.clone());
        // A height that moves the lower edge alone, of a fence that holds no other fence away:
        // the window is sized once for the animation (the larger of its two ends: at the first
        // step when it grows, after the last when it gets smaller) and the steps in between
        // change the clip and the chrome's picture only. Every new size of a top-level window
        // makes Windows find the window under the pointer anew; on a PC where a full-screen
        // layered window of another program lies under the pointer (NVIDIA's overlay) that
        // takes up to a display refresh with the window manager's lock held, and this thread
        // waited behind it in its next call (owner's PC, 2026-12-08: 12 to 13 frames of 12 ms
        // and more in six rolls and openings; with the fence under the pointer none).
        if let Some(b) = behavior.as_ref() {
            let was = b.step_height(hwnd);
            let (cur_w, cur_h) = (r.right - r.left, r.bottom - r.top);
            let target = self
                .view
                .borrow()
                .as_ref()
                .and_then(|v| v.height_target_px());
            let pushes = b.pushes(hwnd);
            // Decided once for the animation (`height_once`); what it could not see ahead (a
            // top or a width that began to move, a push after all) ends it for good below.
            let once = (self.view.borrow().as_ref()).is_some_and(|v| v.height_once());
            if let Some(target) = target
                && once
                && top == r.top
                && left == r.left
                && w == cur_w
                && !pushes
            {
                let shrinks = target < h || (target == h && was.is_some_and(|(_, s)| s));
                if was.is_none() {
                    tracing::debug!(
                        fence = %self.id,
                        window_h = cur_h,
                        step_h = h,
                        target,
                        "height animation: the window is sized once"
                    );
                }
                // Noted before the resize: its WM_SIZE draws nothing then.
                b.set_step_height(hwnd, Some((h, shrinks)));
                // A step of the same height draws nothing new, as a window that keeps its size
                // gets no WM_SIZE.
                if let Some(v) = self.view.borrow_mut().as_mut() {
                    if was.map(|(shown, _)| shown) != Some(h) {
                        v.height_step_draw(w, h);
                    }
                    // The first step: from here on the shadow ends straight under the plate
                    // (`update_shadow_now`), also while the height is still the one at rest.
                    if was.is_none() {
                        v.update_shadow_now();
                    }
                }
                // The window's one new size comes after the step's picture and right after the
                // shadow's (the end of `height_step_draw`): Windows looks for the window under
                // the pointer once for the two, and while it looks (up to a display refresh on
                // a PC with an overlay) this frame has no call left that would wait behind it.
                // Sized first, the draw that followed waited 12 ms in its first call, and the
                // shadow's new size a few ms later made the next frame wait as well (owner's PC).
                if target > cur_h {
                    let _ = window::set_window_bounds(hwnd, r.left, top, w, target);
                }
                if !done {
                    return true;
                }
                b.set_step_height(hwnd, None);
                if window::window_rect_size(hwnd).1 != h {
                    let _ = window::set_window_bounds(hwnd, r.left, top, w, h);
                }
                self.land(rolled_at_end);
                return more;
            }
            if once && let Some(v) = self.view.borrow().as_ref() {
                v.size_per_step();
            }
            if was.is_some() {
                // It pushes a fence now, or its top or width began to move: a size per step
                // from here to the animation's end, as before.
                b.set_step_height(hwnd, None);
                tracing::debug!(
                    fence = %self.id,
                    pushes,
                    top_moves = top != r.top,
                    width_moves = w != cur_w,
                    "height animation: the window is sized at every step again"
                );
            }
        }
        let pos = window::WindowPos {
            hwnd,
            x: left,
            y: top,
            size: Some((w, h)),
        };
        let to = RECT {
            left,
            top,
            right: left + w,
            bottom: top + h,
        };
        if done && self.draws_ahead(&r, to) {
            return true;
        }
        let drawn = (self.view.borrow().as_ref())
            .is_some_and(|v| v.roll_anim.as_ref().is_some_and(|a| a.drawn_ahead));
        if (drawn || (w <= r.right - r.left && h <= r.bottom - r.top))
            && let Some(behavior) = behavior
            && behavior.defer_position(pos)
        {
            if done {
                behavior
                    .frame_landings
                    .borrow_mut()
                    .push((hwnd, rolled_at_end));
            }
            return more || !done;
        }
        let _ = window::set_window_bounds(hwnd, left, top, w, h);
        if !done {
            return true;
        }
        self.land(rolled_at_end);
        more
    }

    /// A fence that opens without an animation (`FenceViewState::roll_animates`), from window
    /// rect `from` to `to` in one step: its picture for `to` is made a frame ahead of the
    /// window's size, once. True in that frame. In the next one the window grows in the frame's
    /// batch, with the fences it pushes. A picture reaches the screen later than window moves of
    /// the same frame: the pushed fences stood at their new places for a picture with nothing
    /// above them.
    fn draws_ahead(&self, from: &RECT, to: RECT) -> bool {
        let mut guard = self.view.borrow_mut();
        let Some(v) = guard.as_mut() else {
            return false;
        };
        let grows = to.bottom - to.top > from.bottom - from.top
            && to.right - to.left >= from.right - from.left;
        let animates = v.roll_animates();
        let Some(roll) = v.roll_anim.as_mut() else {
            return false;
        };
        if animates || !grows || std::mem::replace(&mut roll.drawn_ahead, true) {
            return false;
        }
        v.draw_ahead(to);
        true
    }

    /// A height animation that sized the window once (`on_frame`) is gone without landing (a
    /// drag, a placement, the fence retired): the window takes the size of the part that
    /// showed, and is its fence again.
    fn end_height_step(&self) {
        let hwnd = self.hwnd();
        let Some(b) = self
            .view
            .try_borrow()
            .ok()
            .and_then(|g| g.as_ref().map(|v| v.behavior.clone()))
        else {
            return;
        };
        let Some((h, _)) = b.step_height(hwnd) else {
            return;
        };
        b.set_step_height(hwnd, None);
        let r = window::window_rect(hwnd);
        tracing::debug!(fence = %self.id, window_h = r.bottom - r.top, step_h = h, "height animation gone without landing: the window takes the height that showed");
        if r.bottom - r.top != h {
            let _ = window::set_window_bounds(hwnd, r.left, r.top, r.right - r.left, h);
        }
    }

    /// Before the frame's batch of window positions is applied. For a window the batch only
    /// moves, the shadow window comes back: it moves in the batch. A window the batch resizes
    /// (it gets smaller) needs a new shadow bitmap, which no batch carries, and Windows spends
    /// about 5 ms between two resizes of windows (measured on a PC with a GPU): its shadow
    /// shrinks now, just before the batch, behind the plate that is still at its old size.
    /// A rolled-up fence left its old shadow outline standing on the wallpaper for that time.
    pub fn shadow_before_batch(&self, resized: bool) -> Option<HWND> {
        let mut guard = self.view.borrow_mut();
        let v = guard.as_mut()?;
        if resized {
            v.update_shadow();
            return None;
        }
        Some(v.shadow.hwnd())
    }

    /// The end of a height animation, once the window has its final size.
    pub fn land(&self, rolled_at_end: Option<bool>) {
        let hwnd = self.hwnd();
        // Phase 3: final geometry — lay the frozen content out once and rasterise everything.
        let (queue, behavior, own_drag, goal) = {
            let mut guard = self.view.borrow_mut();
            let Some(v) = guard.as_mut() else {
                return;
            };
            v.roll_anim = None;
            v.height_anim = None;
            // The edges can be resized again (or, rolled up, no longer): the strips outside
            // them follow.
            v.shadow.resync_grab();
            if let Some(rolled) = rolled_at_end {
                v.rolled_up = rolled;
                v.queue.push(Command::RolledFrontChanged);
                if v.script.is_some() {
                    v.queue.push(Command::ToolShownChanged);
                }
                v.content_panel.visual.set_opacity(1.0);
                v.content_panel.visual.set_visible(!rolled);
                v.web_shown(desktop::is_visible(hwnd));
                // Rolled up after a hover peek raised it: back among the other fences.
                if rolled && std::mem::take(&mut v.hover_raised) {
                    v.queue.push(Command::EndHoverRaise(hwnd));
                }
                // Nothing of the content shows from here on: a selection nobody can see is
                // dropped, so no later key or command acts on it.
                if rolled {
                    let had = v.selected.len();
                    let _ = v.end_selection();
                    // The keyboard stays in the fence (it was rolled up by keys): the focus
                    // mark stays too, on the title row from here on (`title_focus`).
                    v.type_ahead.clear();
                    if had > 0 {
                        tracing::debug!(had, "roll-up landed: the hidden selection is dropped");
                    }
                }
                // The title row it shrank to is no longer under the pointer (rolled up from
                // its menu, or with the pointer over the content): nothing to wait for.
                if rolled && v.peek_blocked && !v.pointer_in_rect() {
                    v.pointer_off("the rolled fence is not under the pointer");
                }
                // The pointer left while it rolled up at its full width (`compact_hold`).
                if rolled && !v.compact_hold && v.compacts() && !v.compact_collapsed {
                    v.queue.push(Command::RolledWidthStale(v.fence_id));
                }
            }
            // The resting window gets a crop cut for its final rect (one crop + upload per
            // animation, in the pass that redraws everything anyway).
            v.update_backdrop();
            let (w, h) = window::window_rect_size(hwnd);
            if let Err(e) = v.layout_panels(w, h).and_then(|_| {
                // An icon size step made the fence shorter after its place was chosen: the
                // selected icon was left below the new lower edge.
                if std::mem::take(&mut v.reveal_after_height) && !v.rolled_up {
                    v.reveal_selection();
                }
                v.redraw()
            }) {
                tracing::error!(error = %e, "redraw after height animation failed");
            }
            v.update_shadow_now();
            // Rolled up with 向上展开 switched off meanwhile: the row stays, and from now on it
            // is the top of the fence again (the bounds recorded below hang the rect below it).
            if rolled_at_end == Some(true) && !v.expand_upward {
                v.set_row_bottom(false, "rolled up with 向上展开 off");
            }
            let r = window::window_rect(hwnd);
            tracing::debug!(
                fence = %v.fence_id,
                rolled_at_end = ?rolled_at_end,
                rect = ?(r.left, r.top, r.right - r.left, r.bottom - r.top),
                kept_bottom = v.anim_upward,
                row_bottom = v.row_bottom,
                title_below = v.title_below(),
                peeking = v.peeking,
                "height animation landed"
            );
            v.anim_upward = v.row_bottom;
            // A title drag the fence moves itself (Liquid Glass: no system move loop).
            let own_drag = v.remote_drag.as_ref().is_some_and(|d| {
                d.hwnd == hwnd && matches!(d.origin, super::tabs::WindowDragOrigin::Caption { .. })
            });
            let goal = v.glide.as_ref().map(|g| g.to);
            (v.queue.clone(), v.behavior.clone(), own_drag, goal)
        };
        // Landed while its title is being dragged: the drag's end records where the fence
        // rests. Recorded here, the place it was passing became a step of Ctrl+Z, also for a
        // drag that was cancelled afterwards.
        let dragged = behavior
            .size_move
            .borrow()
            .as_ref()
            .is_some_and(|m| m.moving && m.hwnd == hwnd)
            || own_drag;
        if dragged {
            tracing::debug!(fence = %self.id, "roll landed during a title drag: bounds wait for its end");
            return;
        }
        // On its way to another place (Ctrl+Z, a drop on another fence): it rests there. Saved
        // where it was passing, the place was the user's newest move for the app, and a row at the
        // right of its fence came back at the left.
        let mut rect = window::window_rect(hwnd);
        if let Some((x, y)) = goal {
            rect = RECT {
                left: x,
                top: y,
                right: x + rect.right - rect.left,
                bottom: y + rect.bottom - rect.top,
            };
        }
        let rect = behavior.resting_rect(hwnd, rect);
        queue.push(Command::FenceBoundsChanged {
            fence: self.id,
            rect,
        });
    }
}
