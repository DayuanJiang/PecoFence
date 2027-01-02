//! Docking a fence at the left or right edge of the screen (停靠到屏幕两侧): which place it
//! gets there, what ends it, and how it opens over a window that covers the edge. How it looks
//! and opens is `fence_window/dock.rs`; the rects here are the layout's, flush with the edge,
//! with the strip's top as their top.

use super::*;
use crate::edge_strip::{EdgeEvent, EdgeStrip, filled_by_a_program};
use pecofence_core::HorizontalAnchor;
use pecofence_render::fence_chrome::{DOCK_GAP, DOCK_STRIP_W};

/// A fence let go this near (DIPs) to a side edge of its screen lies on it.
const NEAR_EDGE: f32 = 10.0;
/// How much of the edge (px) notices a pointer over another window.
const EDGE_PX: i32 = 2;
/// How often a fence that stays above the windows looks whether a program fills the screen.
const FILLED_LOOK_MS: u32 = 1000;

fn area_rect(wa: &WorkArea) -> RECT {
    RECT {
        left: wa.left,
        top: wa.top,
        right: wa.right,
        bottom: wa.bottom,
    }
}

impl App {
    /// The setting and the command line. The fence goes to that edge and rolls up to its strip;
    /// None: it opens beside it and is an ordinary fence again.
    pub(super) fn set_fence_dock(&mut self, fence: FenceId, side: Option<HorizontalAnchor>) {
        let id = self.state.host_of(fence);
        self.end_docking(id);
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
            if strip || w.rolling() {
                self.set_roll(id, false);
                self.docking.insert(id);
                // The layout has it at once where it comes to rest: beside the edge, or where it
                // finds room from there (`dock_arrived`).
                let spot = self.free_spot(id);
                if let Some(w) = self.fences.get(&id) {
                    let (r, h) = (
                        spot.unwrap_or_else(|| w.resting_rect()),
                        w.expanded_height_px(),
                    );
                    self.state.set_fence_bounds(id, r, false, h, false, false);
                }
                return;
            }
            self.docking.insert(id);
            if peeking {
                self.handle(Command::CommitExpanded(id));
            }
            self.dock_arrived(id);
            self.schedule_save();
            return;
        };
        let rolled = w.is_rolled();
        self.put_dock(id, Some(side));
        let Some((to, work)) = self.docked_rect(id, open, side) else {
            return;
        };
        // An open fence travels to the edge and rolls up there (`dock_arrived`); one that is
        // rolled up, or cannot travel, shows its strip there at once.
        let glides =
            !rolled && (self.fences.get(&id)).is_some_and(|w| w.move_strip(to.top, work, true));
        tracing::info!(%id, ?side, glides, to = ?(to.left, to.top, to.right, to.bottom), "fence docked at a side edge");
        if glides {
            self.docking.insert(id);
        } else if let Some(w) = self.fences.get(&id) {
            w.restore_geometry(to, true, to.bottom - to.top);
        }
        self.record_bounds(id, to, true, to.bottom - to.top, "docked");
        self.arrange_strips();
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
            return;
        }
        self.put_dock(id, None);
        if let Some(w) = self.fences.get(&id) {
            let (rect, h) = (w.rect(), w.expanded_height_px());
            self.record_bounds(id, rect, false, h, "no longer docked");
        }
        self.move_out_of_overlap(id);
        self.arrange_strips();
    }

    /// Something else is asked of a fence that `set_fence_dock` has sent on its way: it is at its
    /// end at once, where the layout has it. (Before, a `fence move` within that tenth of a second
    /// took the window for a docked one still: it stood at the edge while the layout had it
    /// elsewhere.)
    pub(super) fn end_docking(&mut self, id: FenceId) {
        if self.docking.remove(&id)
            && let Some(f) = self.state.fence(id).cloned()
        {
            tracing::info!(%id, dock = ?f.dock, "docking ends at once: the next change of the fence is here");
            self.put_dock(id, f.dock);
            self.place_from_state(&f);
            // (Nothing at the edge waits for the pointer any more when it is no longer docked.)
            self.arrange_strips();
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
        self.end_docking(id);
        if self.docked_at(id).is_some()
            && let Some(r) = self.open_rect(id)
        {
            self.put_dock(id, None);
            if let Some(w) = self.fences.get(&id) {
                w.restore_geometry(r, w.is_rolled(), r.bottom - r.top);
            }
            self.arrange_strips();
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

    pub(super) fn docked_at(&self, id: FenceId) -> Option<HorizontalAnchor> {
        self.state.fence(id).and_then(|f| f.dock)
    }

    /// Docked at `side` or no longer docked, in the layout and for the window, which stays
    /// where it is.
    fn put_dock(&mut self, id: FenceId, side: Option<HorizontalAnchor>) {
        self.state.set_dock(id, side);
        if let (Some(w), Some(f)) = (self.fences.get(&id), self.state.fence(id)) {
            w.set_expand_upward(f.opens_upward());
            w.set_dock(&self.ctx, f.dock);
        }
    }

    /// Ctrl+Z puts `id` back at `rect`: at the place a drag took it from its edge, docked again.
    pub(super) fn dock_for_undo(&mut self, id: FenceId, rect: RECT) {
        if self.undocked.get(&id).is_some_and(|(_, r, _)| *r == rect)
            && let Some((side, _, rolled)) = self.undocked.remove(&id)
        {
            self.put_dock(id, Some(side));
            if let Some(f) = self.state.fence_mut(id) {
                f.rolled_up = rolled;
            }
        } else {
            self.dock_for_place(id, rect);
        }
    }

    /// `id` is about to be placed at `rect` (its open rect): it stays docked when that lies on a
    /// side edge.
    pub(super) fn dock_for_place(&mut self, id: FenceId, rect: RECT) {
        self.end_docking(id);
        if let Some(side) = self.docked_at(id) {
            self.put_dock(
                id,
                self.side_edge_at((rect.left, rect.right), rect.top, side, 0.0),
            );
        }
    }

    /// The user let a docked fence go at `rect`, open. On a side edge of a screen it is docked
    /// there; away from one it is an ordinary fence, and stays open as it lay in the hand.
    /// Returns where it rests, as the layout has it.
    pub(super) fn dock_follows_drop(&mut self, id: FenceId, rect: RECT) -> RECT {
        let (Some(side), Some(w), Some(before)) =
            (self.docked_at(id), self.fences.get(&id), self.open_rect(id))
        else {
            return rect;
        };
        let flush = w.layout_rect(rect);
        if flush == before
            || w.rests_rolled()
            || w.rolling()
            || !super::fences::monitors_as_known(&self.state.work_areas)
        {
            return flush;
        }
        // On the edge lies the fence, or the pointer that holds it: taken by the far end of its
        // title, the fence hangs over the edge by then.
        let (x, w) = (window::cursor_pos().x, rect.right - rect.left);
        let edge = |x, x2| self.side_edge_at((x, x2), flush.top, side, NEAR_EDGE);
        let lies = edge(rect.left, rect.right).map(|now| (now, rect.left));
        if let Some((now, left)) = lies.or_else(|| Some((edge(x, x)?, x - w / 2))) {
            if now != side {
                self.put_dock(id, Some(now));
            }
            let r = RECT {
                left,
                right: left + w,
                ..flush
            };
            if let Some((to, work)) = self.docked_rect(id, r, now)
                && let Some(w) = self.fences.get(&id)
            {
                w.move_strip(to.top, work, true);
                return to;
            }
        }
        tracing::info!(%id, ?side, rect = ?(rect.left, rect.top), "docked fence dragged off its edge: an ordinary fence again");
        let (peeking, rolled) = (
            self.fences.get(&id).is_some_and(|w| w.hover_expanded()),
            self.state.fence(id).is_some_and(|f| f.rolled_up),
        );
        self.undocked.insert(id, (side, before, rolled));
        self.put_dock(id, None);
        if peeking {
            self.handle(Command::CommitExpanded(id));
        }
        rect
    }

    /// The side edge of its screen's work area that a fence from `left` to `right` lies on: as
    /// an open docked fence does, beside the strips, or nearer, `near` DIPs more or less;
    /// `first` where it lies on both.
    fn side_edge_at(
        &self,
        (left, right): (i32, i32),
        top: i32,
        first: HorizontalAnchor,
        near: f32,
    ) -> Option<HorizontalAnchor> {
        let wa = self.work_area_at((left + right) / 2, top + 1)?;
        let px = |dip: f32| (dip * wa.scale()).round() as i32;
        let lies = -px(near)..=px(DOCK_STRIP_W) + px(DOCK_GAP) + px(near);
        [first, HorizontalAnchor::Left, HorizontalAnchor::Right]
            .into_iter()
            .find(|side| match side {
                HorizontalAnchor::Left => lies.contains(&(left - wa.left)),
                HorizontalAnchor::Right => lies.contains(&(wa.right - right)),
            })
    }

    /// Where `id`, open at `r`, lies docked at `side` of its screen, and that work area: as near
    /// to its height on the screen as its strip finds room beside the other fences and strips;
    /// without room, where the strip covers least.
    fn docked_rect(&self, id: FenceId, r: RECT, side: HorizontalAnchor) -> Option<(RECT, RECT)> {
        let wa = self.work_area_at((r.left + r.right) / 2, r.top + 1)?;
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let px = |dip: f32| (dip * wa.scale()).round() as i32;
        let strip_h = self
            .fences
            .get(&id)?
            .strip_rect()
            .map(|s| s.bottom - s.top)?;
        let (left, strip) = match side {
            HorizontalAnchor::Left => (wa.left, wa.left),
            HorizontalAnchor::Right => (wa.right - w, wa.right - px(DOCK_STRIP_W)),
        };
        let gap = px(DOCK_GAP);
        let others: Vec<RECT> = (self.fences.iter())
            .filter(|(fid, _)| **fid != id && self.share_a_desktop(id, **fid))
            .filter_map(|(_, w)| match w.strip_rect() {
                Some(s) => Some(s),
                None if self.state.overlap_allowed()
                    || !desktop::is_visible(w.hwnd())
                    || crate::anchor::is_desktop_fence(w.hwnd()) =>
                {
                    None
                }
                None => Some(w.resting_rect()),
            })
            .filter(|o| o.left < strip + px(DOCK_STRIP_W) && o.right > strip)
            .collect();
        let covers = |top: i32| -> i32 {
            let over = |o: &RECT| (top + strip_h).min(o.bottom) - top.max(o.top);
            others.iter().map(|o| over(o).max(0)).sum()
        };
        let top = std::iter::once(r.top)
            .chain((others.iter()).flat_map(|o| [o.bottom + gap, o.top - gap - strip_h]))
            .map(|top| top.min(wa.bottom - strip_h).max(wa.top))
            .min_by_key(|&top| (covers(top), (top - r.top).abs()))?;
        let to = RECT {
            left,
            top,
            right: left + w,
            bottom: top + h,
        };
        Some((to, area_rect(&wa)))
    }

    /// Strips of one edge that lie on each other (a longer name, a smaller screen, another
    /// monitor's fences) move apart, the lower ones down as far as there is room. Then what
    /// notices the pointer at the edge follows them.
    pub(super) fn arrange_strips(&mut self) {
        let mut strips: Vec<(FenceId, RECT, RECT, i32)> = (self.state.host_fences().iter())
            .filter(|f| f.dock.is_some())
            .filter_map(|f| {
                let r = self.open_rect(f.id)?;
                let wa = self.work_area_at((r.left + r.right) / 2, r.top + 1)?;
                let strip = self.fences.get(&f.id)?.strip_rect()?;
                let gap = (DOCK_GAP * wa.scale()).round() as i32;
                Some((f.id, strip, area_rect(&wa), gap))
            })
            .collect();
        strips.sort_by_key(|(_, s, ..)| (s.left, s.top));
        let old: Vec<i32> = strips.iter().map(|(_, s, ..)| s.top).collect();
        let meet = |a: &(FenceId, RECT, RECT, i32), b: &(FenceId, RECT, RECT, i32)| {
            a.1.left < b.1.right && b.1.left < a.1.right && self.share_a_desktop(a.0, b.0)
        };
        let shift = |s: &mut RECT, by: i32| (s.top, s.bottom) = (s.top + by, s.bottom + by);
        for i in 0..strips.len() {
            let above = (0..i).filter(|&j| meet(&strips[i], &strips[j]));
            let from = above.map(|j| strips[j].1.bottom + strips[j].3).max();
            let by = from.map_or(0, |y| (y - strips[i].1.top).max(0));
            shift(&mut strips[i].1, by);
        }
        for i in (0..strips.len()).rev() {
            let below = (i + 1..strips.len()).filter(|&j| meet(&strips[i], &strips[j]));
            let to = below.map(|j| strips[j].1.top - strips[j].3).min();
            let to = to.unwrap_or(i32::MAX).min(strips[i].2.bottom);
            let by = (to - strips[i].1.bottom).min(0);
            shift(&mut strips[i].1, by);
        }
        for ((id, s, work, _), old) in strips.iter().zip(old) {
            if s.top == old {
                continue;
            }
            let (Some(w), Some(r)) = (self.fences.get(id), self.open_rect(*id)) else {
                continue;
            };
            w.move_strip(s.top, *work, false);
            let (rolled, h) = (w.is_rolled(), w.expanded_height_px());
            let to = RECT {
                top: s.top,
                bottom: s.top + r.bottom - r.top,
                ..r
            };
            self.record_bounds(*id, to, rolled, h, "strips moved apart");
        }
        self.sync_dock_edges();
    }

    /// Keep docked strips in front, including while a hover temporarily opens the fence. One that
    /// was opened by hand there stays until another window comes to the front; where a program
    /// fills the screen none does.
    pub(super) fn sync_rolled_front(&self) {
        let mut anchor = self.anchor.borrow_mut();
        let Some(anchor) = anchor.as_mut() else {
            return;
        };
        let front = desktop::foreground_window();
        let mut windows: Vec<_> = self
            .state
            .fences()
            .iter()
            .filter(|f| f.tab_host.is_none() && f.keep_rolled_above_windows)
            .filter_map(|f| {
                let w = self.fences.get(&f.id)?;
                let r = self.state.fence_px_rect(f);
                let docked = f.dock.is_some()
                    || self
                        .work_area_at((r.left + r.right) / 2, r.top)
                        .is_some_and(|area| r.top == area.top);
                let opened_here = w.hwnd() == front && anchor.keeps_in_front(front);
                (docked && (w.rests_rolled() || w.hover_expanded() || opened_here))
                    .then(|| (w.hwnd(), r.left, r.top))
            })
            .collect();
        if !windows.is_empty() {
            // The window in front goes full screen without a word to us (F11, a film).
            window::set_timer(self.control.hwnd(), TIMER_DOCK_EDGES, FILLED_LOOK_MS);
        }
        windows.retain(|&(_, x, y)| !self.edge_is_filled(x, y));
        windows.sort_unstable_by_key(|(hwnd, ..)| hwnd.0 as isize);
        anchor.set_rolled_front(windows.into_iter().map(|(hwnd, ..)| hwnd).collect());
    }

    /// What notices the pointer at the edge lies over each strip whose fence opens above other
    /// windows (悬停展开时显示在窗口前面).
    pub(super) fn sync_dock_edges(&mut self) {
        let roll_up = &self.state.config.settings.roll_up;
        let hovers = roll_up.hover_peek && !roll_up.click_to_expand;
        let want: HashMap<FenceId, RECT> = (self.state.host_fences().iter())
            .filter(|f| hovers && f.raise_on_hover)
            .filter_map(|f| {
                let mut r = self.fences.get(&f.id)?.strip_rect()?;
                match f.dock? {
                    HorizontalAnchor::Left => r.right = r.left + EDGE_PX,
                    HorizontalAnchor::Right => r.left = r.right - EDGE_PX,
                }
                Some((f.id, r))
            })
            .collect();
        self.dock_edges.retain(|id, (r, _)| want.get(id) == Some(r));
        for (id, r) in want {
            let Some(w) = (self.fences.get(&id)).filter(|_| !self.dock_edges.contains_key(&id))
            else {
                continue;
            };
            let queue = self.queue.clone();
            let tell = move |e| {
                if e == EdgeEvent::Rested {
                    queue.push(Command::DockEdgeRested(id));
                }
            };
            // (At the right edge people throw the pointer to the window's scroll bar.)
            let least = if w.dock() == Some(HorizontalAnchor::Right) {
                250
            } else {
                0
            };
            let wait = self.ctx.behavior.dock_rest_ms().max(least);
            match EdgeStrip::create(r, wait, tell, w.drop_handler(&self.ctx)) {
                Ok(edge) => {
                    self.dock_edges.insert(id, (r, edge));
                }
                Err(error) => tracing::warn!(%error, "nothing notices the pointer at the edge"),
            }
        }
        self.show_dock_edges();
    }

    /// Out of the way of a program that fills the screen, and of a fence that is not shown.
    pub(super) fn show_dock_edges(&self) {
        for (id, (r, edge)) in &self.dock_edges {
            let shown = (self.fences.get(id)).is_some_and(|w| desktop::is_visible(w.hwnd()));
            edge.show(shown && !self.edge_is_filled(r.left, r.top));
        }
        self.sync_rolled_front();
    }

    fn edge_is_filled(&self, x: i32, y: i32) -> bool {
        monitors::query(monitors::monitor_from_point(x, y))
            .is_some_and(|m| filled_by_a_program(&m.bounds))
    }

    pub(super) fn dock_edge_rested(&mut self, id: FenceId) {
        if let (Some(w), Some((r, _))) = (self.fences.get(&id), self.dock_edges.get(&id))
            && !self.edge_is_filled(r.left, r.top)
        {
            w.open_from_edge();
        }
    }

    /// The other docked fences of the edge that the one in `hwnd` is docked at: they come above
    /// the windows with it.
    pub(super) fn strips_beside(&self, hwnd: HWND) -> Vec<HWND> {
        let place = |w: &FenceWindow| w.strip_rect().map(|s| s.left);
        let Some(here) = (self.fences.values())
            .find(|w| w.hwnd() == hwnd)
            .and_then(place)
        else {
            return Vec::new();
        };
        (self.fences.values())
            .filter(|w| w.hwnd() != hwnd && place(w) == Some(here))
            .map(|w| w.hwnd())
            .filter(|h| desktop::is_visible(*h))
            .collect()
    }
}
