//! Docking a fence at the left or right edge of the screen (停靠到屏幕两侧): which place it
//! gets there, and what ends it. How it looks and opens is `fence_window/dock.rs`.

use super::*;
use pecofence_core::HorizontalAnchor;
use pecofence_render::fence_chrome::{DOCK_STRIP_H, DOCK_STRIP_W};

/// A fence let go this near (DIPs) to a side edge of its screen lies on it.
const NEAR_EDGE: f32 = 10.0;

impl App {
    /// The setting and the command line. The fence goes to that edge and rolls up to its strip;
    /// None: it opens where it is and is an ordinary fence again.
    pub(super) fn set_fence_dock(&mut self, fence: FenceId, side: Option<HorizontalAnchor>) {
        let id = self.state.host_of(fence);
        let (Some(w), Some(open)) = (self.fences.get(&id), self.open_rect(id)) else {
            return;
        };
        if self.docked_at(id) == side || w.is_desktop_arranged() {
            return;
        }
        self.ctx.behavior.release_push(w.hwnd());
        let Some(side) = side else {
            // The strip opens as a docked fence does; its window is an ordinary one once it
            // has landed (`dock_arrived`).
            let (strip, peeking) = (w.rests_rolled(), w.hover_expanded());
            self.state.set_dock(id, None);
            self.docking.insert(id);
            if strip {
                self.set_roll(id, false);
                return;
            }
            if peeking {
                self.handle(Command::CommitExpanded(id));
            }
            self.dock_arrived(id);
            self.schedule_save();
            return;
        };
        let Some(to) = self.docked_rect(id, open, side) else {
            return;
        };
        let rolled = w.is_rolled();
        self.put_dock(id, Some(side));
        // An open fence travels to the edge and rolls up there (`dock_arrived`); one that is
        // rolled up, or cannot travel, shows its strip there at once.
        let glides = !rolled && self.fences.get(&id).is_some_and(|w| w.glide_to(to));
        tracing::info!(%id, ?side, glides, to = ?(to.left, to.top, to.right, to.bottom), "fence docked at a side edge");
        if glides {
            self.docking.insert(id);
        } else if let Some(w) = self.fences.get(&id) {
            w.restore_geometry(to, true, to.bottom - to.top);
        }
        self.record_bounds(id, to, !glides, to.bottom - to.top, "docked");
        self.schedule_save();
    }

    /// The window of `id` came to rest after `set_fence_dock`: docked, it rolls up now;
    /// undocked, it looks for a free spot, as one let go there does.
    pub(super) fn dock_arrived(&mut self, id: FenceId) {
        if !self.docking.remove(&id) {
            return;
        }
        if self.docked_at(id).is_some() {
            self.set_roll(id, true);
        } else {
            self.put_dock(id, None);
            self.move_out_of_overlap(id);
        }
    }

    /// A box is about to open over the title row (a new name, a filter): a fence of which only
    /// the strip shows opens for it at once.
    pub(super) fn open_strip_now(&mut self, fence: FenceId) {
        let id = self.state.host_of(fence);
        if let (Some(w), Some(r)) = (self.fences.get(&id), self.open_rect(id))
            && w.dock().is_some()
            && w.rests_rolled()
        {
            w.restore_geometry(r, false, r.bottom - r.top);
            w.raise_while_open();
            self.record_bounds(id, r, false, r.bottom - r.top, "strip opened for a box");
            self.schedule_save();
        }
    }

    /// 停靠到屏幕顶部 takes over: the strip becomes the title row it goes there with.
    pub(super) fn leave_side_dock(&mut self, id: FenceId) {
        if self.docked_at(id).is_some()
            && let Some(r) = self.open_rect(id)
        {
            self.put_dock(id, None);
            if let Some(w) = self.fences.get(&id) {
                w.restore_geometry(r, w.is_rolled(), r.bottom - r.top);
            }
        }
    }

    /// Where the layout has `id`, open.
    pub(super) fn open_rect(&self, id: FenceId) -> Option<RECT> {
        let r = self.state.fence_px_rect(self.state.fence(id)?);
        Some(RECT {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        })
    }

    fn docked_at(&self, id: FenceId) -> Option<HorizontalAnchor> {
        self.state.fence(id).and_then(|f| f.dock)
    }

    /// Docked at `side` or no longer docked, in the layout and for the window, which stays
    /// where it is.
    fn put_dock(&mut self, id: FenceId, side: Option<HorizontalAnchor>) {
        self.state.set_dock(id, side);
        if let (Some(w), Some(f)) = (self.fences.get(&id), self.state.fence(id)) {
            w.set_expand_upward(f.opens_upward());
            w.set_dock(f.dock);
        }
    }

    /// `id` is about to be placed at `rect` (its open rect: Ctrl+Z, the command line): it stays
    /// docked when that lies on a side edge. Ctrl+Z of the drag that ended a dock begins it again.
    pub(super) fn dock_for_place(&mut self, id: FenceId, rect: RECT) {
        if self.undocked.get(&id).is_some_and(|(_, r, _)| *r == rect)
            && let Some((side, _, rolled)) = self.undocked.remove(&id)
        {
            self.put_dock(id, Some(side));
            if let Some(f) = self.state.fence_mut(id) {
                f.rolled_up = rolled;
            }
        } else if let Some(side) = self.docked_at(id) {
            self.put_dock(id, self.side_edge_at(&rect, side, 0.0));
        }
    }

    /// The monitors changed and `id` has no place of its own on these: its strip finds one
    /// beside those that are there, as when it was docked.
    pub(super) fn redock(&mut self, id: FenceId) {
        if let (Some(side), Some(r), Some(w)) =
            (self.docked_at(id), self.open_rect(id), self.fences.get(&id))
            && let Some(to) = self.docked_rect(id, r, side).filter(|to| *to != r)
        {
            w.restore_geometry(to, w.is_rolled(), w.expanded_height_px());
        }
    }

    /// The user let a docked fence go at `rect`, open. On a side edge of a screen it is docked
    /// there; away from one it is an ordinary fence, and stays open as it lay in the hand.
    /// Returns where it rests.
    pub(super) fn dock_follows_drop(&mut self, id: FenceId, rect: RECT) -> RECT {
        let (Some(side), Some(w), Some(before)) =
            (self.docked_at(id), self.fences.get(&id), self.open_rect(id))
        else {
            return rect;
        };
        if rect == before
            || w.rests_rolled()
            || w.rolling()
            || self.docking.contains(&id)
            || !super::fences::monitors_as_known(&self.state.work_areas)
        {
            return rect;
        }
        if let Some(now) = self.side_edge_at(&rect, side, NEAR_EDGE)
            && let Some(to) = self.docked_rect(id, rect, now)
        {
            if to != rect && !w.glide_to(to) {
                w.set_bounds(to);
            }
            if now != side {
                self.put_dock(id, Some(now));
            }
            return to;
        }
        tracing::info!(%id, ?side, rect = ?(rect.left, rect.top), "docked fence dragged off its edge: an ordinary fence again");
        let peeking = w.hover_expanded();
        let rolled = self.state.fence(id).is_some_and(|f| f.rolled_up);
        self.undocked.insert(id, (side, before, rolled));
        self.put_dock(id, None);
        if peeking {
            self.handle(Command::CommitExpanded(id));
        }
        rect
    }

    /// The side edge of its screen's work area that `r` lies on, `near` DIPs or less from it;
    /// `first` where it lies on both.
    fn side_edge_at(
        &self,
        r: &RECT,
        first: HorizontalAnchor,
        near: f32,
    ) -> Option<HorizontalAnchor> {
        let wa = self.work_area_at((r.left + r.right) / 2, (r.top + r.bottom) / 2)?;
        let near = (near * wa.scale()).round() as i32;
        [first, HorizontalAnchor::Left, HorizontalAnchor::Right]
            .into_iter()
            .find(|side| match side {
                HorizontalAnchor::Left => (r.left - wa.left).abs() <= near,
                HorizontalAnchor::Right => (wa.right - r.right).abs() <= near,
            })
    }

    /// Where `id`, open at `r`, lies docked at `side` of its screen: flush with the edge, as near
    /// to its height on the screen as its strip finds room beside the other fences; without
    /// room, where the strip covers least.
    fn docked_rect(&self, id: FenceId, r: RECT, side: HorizontalAnchor) -> Option<RECT> {
        let wa = self.work_area_at((r.left + r.right) / 2, (r.top + r.bottom) / 2)?;
        let w = (r.right - r.left).min(wa.right - wa.left);
        let h = (r.bottom - r.top).min(wa.bottom - wa.top);
        let [strip_w, strip_h] = [DOCK_STRIP_W, DOCK_STRIP_H].map(|d| (d * wa.scale()) as i32);
        let (left, strip) = match side {
            HorizontalAnchor::Left => (wa.left, wa.left),
            HorizontalAnchor::Right => (wa.right - w, wa.right - strip_w),
        };
        let gap = self.fences.get(&id).map_or(0, |w| self.gap_px(w.hwnd()));
        // (The strips by the layout: a fence that was just docked may still be on its way.)
        let strips = (self.state.host_fences().into_iter())
            .filter(|f| f.dock == Some(side) && f.id != id)
            .filter_map(|f| self.open_rect(f.id))
            .map(|r| RECT {
                bottom: r.top + strip_h,
                ..r
            });
        let others: Vec<RECT> = (self.resting_fence_rects(id).into_iter().chain(strips))
            .filter(|o| o.left < strip + strip_w && o.right > strip)
            .collect();
        let covers = |top: i32| -> i32 {
            let over = |o: &RECT| (top + strip_h).min(o.bottom) - top.max(o.top);
            others.iter().map(|o| over(o).max(0)).sum()
        };
        let top = std::iter::once(r.top)
            .chain(
                others
                    .iter()
                    .flat_map(|o| [o.bottom + gap, o.top - gap - strip_h]),
            )
            .map(|top| top.clamp(wa.top, wa.bottom - h))
            .min_by_key(|&top| (covers(top), (top - r.top).abs()))?;
        Some(RECT {
            left,
            top,
            right: left + w,
            bottom: top + h,
        })
    }
}
