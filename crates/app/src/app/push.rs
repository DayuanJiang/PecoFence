//! Push neighbours (`rollUp.pushNeighbors`): while a fence is expanded (a click, a hover peek, or
//! a taller height from the CLI, 适应内容大小, an icon size or 自动高度), the fences stacked below
//! it slide down out of its way, and slide back when it rolls up. Edge drags still stop short
//! of the fence below as it shows. A fence with 向上展开 that opened upward keeps its bottom edge:
//! the fences stacked above it slide up instead, none past the top of the screen. Which way it
//! opens depends on how far they can go (`Behavior::expand_room`, kept here). A fence with
//! 向上展开 is pushed and lifted like any other (feedback #378: it stayed where it was, so of a
//! column of such fences on the taskbar only the top one could open).
//!
//! The layout keeps the resting positions. The pass moves the windows and notes each shift in
//! `Behavior::pushed`; every rectangle the layout records has the shift taken out first
//! ([`App::record_bounds`] here, `queue_bounds_changed` where the windows report one). Which
//! fence sits below which, and the heights they rest at, come from the roll states, so a fence
//! saved expanded pushes the same way after a restart. A shift stands only while the window is
//! still at the top the pass gave it, and a fence the user drags rests where it is dropped.

use super::*;
use crate::fence_window::Pushed;

/// Who may move a fence in this pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    /// Pushed out of the way, also when locked (feedback #52): a push only moves the window
    /// for a while, and the fence keeps its saved place.
    Free,
    /// Stays at its resting place: no spot on these monitors yet.
    Fixed,
    /// Stays where it is: in the user's hands (dragged, or resized when `pushes`), or pushed by
    /// a fence that is being dragged (it makes room again once that fence is dropped).
    Held,
}

#[derive(Debug)]
struct Slot {
    hwnd: HWND,
    id: FenceId,
    left: i32,
    right: i32,
    /// Window top now, and where it rests.
    top: i32,
    base: i32,
    /// Window height now, its title row's and the one it settles at.
    h: i32,
    title_h: i32,
    rest_h: i32,
    gap: i32,
    /// Work area (index, top, bottom) the fence rests on.
    work: Option<(usize, i32, i32)>,
    role: Role,
    /// Fences below it make room for it (not while the user drags it around).
    pushes: bool,
    /// 允许栅栏重叠, a fence that stands open: it makes no room for itself, and when a fence
    /// above pushes it down, the fences under its title row go down by the same amount, so
    /// one that lies on it stays on it and one below it keeps its gap.
    passes: bool,
    /// Its title row is at its bottom edge, which is the one its height keeps (a 向上展开 fence
    /// that opened upward); `base` is its top without the shift of a push, as for every fence.
    upward: bool,
    /// Has 向上展开: it picks its side from the room `rooms` finds above it.
    chooses: bool,
    /// Fences above it make room for it: one that expands upward, or one it lifts (not while
    /// the user drags it around).
    lifts: bool,
    /// Top this pass gives it, and the fences that pushed it there (a held fence keeps the ones
    /// from the last pass).
    y: i32,
    by: Vec<HWND>,
    /// The top the push wanted before the work area stopped it (`y` when nothing stopped it).
    want: i32,
    /// It has no spot of its own here yet (`reflow_pushed_except`): it moves out of the others'
    /// way after this pass.
    settles: bool,
}

impl Slot {
    /// Top of its title row at rest.
    fn row_top(&self) -> i32 {
        if self.upward {
            self.base + self.h - self.title_h
        } else {
            self.base
        }
    }

    /// Top and bottom of the rect it rests at (its title row, or its expanded rect).
    fn rest_top(&self) -> i32 {
        if self.upward {
            self.base + self.h - self.rest_h
        } else {
            self.base
        }
    }

    fn rest_bottom(&self) -> i32 {
        self.rest_top() + self.rest_h
    }
}

/// `f` rests above `g`'s title row, on the same screen, sharing some of its width.
fn rests_above(f: &Slot, g: &Slot) -> bool {
    f.work.map(|w| w.0) == g.work.map(|w| w.0)
        && f.left < g.right
        && g.left < f.right
        && f.rest_bottom() <= g.row_top()
}

/// The gap `f` rests at above `g`, at most `f.gap`: above `g`'s resting rect, or above its title
/// row when `f` rests inside `g`'s resting height (a fence saved expanded over the ones it
/// lifts).
fn up_slack(f: &Slot, g: &Slot) -> i32 {
    let edge = if f.rest_bottom() <= g.rest_top() {
        g.rest_top()
    } else {
        g.row_top()
    };
    (edge - f.rest_bottom()).clamp(0, f.gap)
}

/// Gives every slot its top for the heights the windows have now. A free fence is pushed down
/// just far enough to clear each pushing fence above it on the same screen that overlaps it
/// horizontally, keeping the gap the resting layout had (at most `gap`), so a layout at rest
/// never moves; it stays inside its work area. `enabled == false` rests everything.
fn stack(slots: &mut [Slot], enabled: bool) {
    slots.sort_by_key(|s| (s.base, s.left, s.id));
    for j in 0..slots.len() {
        let b = &slots[j];
        let mut y = match b.role {
            Role::Held => b.top,
            Role::Fixed => b.base,
            Role::Free => b.base,
        };
        let mut binding = None;
        if enabled && b.role == Role::Free {
            for (i, a) in slots[..j].iter().enumerate() {
                // `b` is below `a` when it rests under `a`'s title row. Not a fence that
                // opened upward into the place `a` rests at: that one lifts `a` (below).
                let below = (a.pushes || (a.passes && a.y != a.base))
                    && a.work.map(|w| w.0) == b.work.map(|w| w.0)
                    && a.left < b.right
                    && b.left < a.right
                    && b.base >= a.base + a.title_h
                    && !(b.upward && rests_above(a, b) && a.rest_bottom() > b.base);
                if !below {
                    continue;
                }
                let need = if a.pushes {
                    a.y + a.h + down_slack(a, b)
                } else {
                    b.base + (a.y - a.base)
                };
                if need > y {
                    y = need;
                    binding = Some(i);
                }
            }
            slots[j].want = y;
            if let Some((_, _, bottom)) = slots[j].work {
                y = y.min(bottom - slots[j].h).max(slots[j].base);
            }
        }
        if slots[j].role != Role::Held {
            slots[j].by = match binding {
                Some(i) if y != slots[j].base => std::iter::once(slots[i].hwnd)
                    .chain(slots[i].by.iter().copied())
                    .collect(),
                _ => Vec::new(),
            };
        }
        slots[j].y = y;
    }
    if !enabled {
        return;
    }
    // The other way round for the fences that expand upward: a free fence is lifted just far
    // enough to clear each lifting fence below it, keeping the gap it rests at (at most `gap`),
    // lowest first so the ones above follow it; never past the top of its work area.
    let mut order: Vec<usize> = (0..slots.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(slots[i].row_top()));
    for k in 0..order.len() {
        let j = order[k];
        let f = &slots[j];
        if f.role != Role::Free {
            continue;
        }
        // What goes up: the rect it rests at, or the whole window of a fence that opened
        // upward (its bottom edge is its title row's).
        let span = if f.upward { f.h } else { f.rest_h };
        let mut lift = None;
        for &i in &order[..k] {
            let g = &slots[i];
            if !g.lifts || !rests_above(f, g) {
                continue;
            }
            let need = g.y - up_slack(f, g) - span;
            if need < lift.map_or(f.y, |(y, _)| y) {
                lift = Some((need, i));
            }
        }
        let Some((y, i)) = lift else {
            continue;
        };
        slots[j].want = y;
        let y = slots[j].work.map_or(y, |(_, top, _)| y.max(top));
        slots[j].by = if y != slots[j].base {
            std::iter::once(slots[i].hwnd)
                .chain(slots[i].by.iter().copied())
                .collect()
        } else {
            Vec::new()
        };
        slots[j].y = y;
    }
}

/// How tall each fence with 向上展开 may open upward now, from its bottom edge: up to where the
/// fences resting above it, lifted as far as they can go (each at its resting gap, at most
/// `gap`, under the next, the top one at the top of the work area; held and fixed ones not at
/// all), leave room for it.
fn rooms(slots: &[Slot]) -> Vec<(HWND, i32)> {
    let mut order: Vec<usize> = (0..slots.len()).collect();
    order.sort_by_key(|&i| slots[i].row_top());
    // The highest top each fence can be lifted to.
    let mut floor = vec![0; slots.len()];
    let mut rooms = Vec::new();
    for k in 0..order.len() {
        let j = order[k];
        let s = &slots[j];
        let Some((_, work_top, _)) = s.work else {
            floor[j] = s.rest_top();
            continue;
        };
        let mut reach = work_top;
        for &i in &order[..k] {
            let g = &slots[i];
            if rests_above(g, s) {
                reach = reach.max(floor[i] + g.rest_h + up_slack(g, s));
            }
        }
        floor[j] = match s.role {
            Role::Free => reach,
            Role::Held => s.top,
            _ => s.rest_top(),
        };
        if s.chooses && s.lifts {
            rooms.push((s.hwnd, s.top + s.h - reach));
        }
    }
    rooms
}

/// The gap `b` keeps under `a` when `a` pushes it: the one it rests at, at most `b.gap`, under
/// `a`'s resting rect, or under its title row when `b` rests inside `a`'s resting height (a
/// fence saved expanded over the ones it pushes).
fn down_slack(a: &Slot, b: &Slot) -> i32 {
    let rest_h = if b.base >= a.base + a.rest_h {
        a.rest_h
    } else {
        a.title_h
    };
    (b.base - (a.base + rest_h)).clamp(0, b.gap)
}

/// What an open fence keeps under its title row when the fences below leave it no room
/// (`FenceViewState::bounded_height_px`).
const OPEN_FLOOR_PX: i32 = 40;

/// The highest top each fence can have: its resting one, or lower when the fences resting
/// above it push it and cannot get out of its way. An open fence gives way down to its title
/// row and `OPEN_FLOOR_PX`, no further, so the next fence in a column of open ones stands
/// under that. Measured from its resting top alone, the third fence of such a column was
/// given more room than there was and opened over the title row of the fourth, which could
/// then not be clicked.
fn highest_tops(slots: &[Slot]) -> Vec<i32> {
    let mut order: Vec<usize> = (0..slots.len()).collect();
    order.sort_by_key(|&i| slots[i].base);
    let mut highest: Vec<i32> = slots.iter().map(|s| s.base).collect();
    for k in 0..order.len() {
        let j = order[k];
        let a = &slots[j];
        let Some((work, ..)) = a.work else {
            continue;
        };
        for &i in &order[..k] {
            let b = &slots[i];
            let above = b.pushes
                && b.work.map(|w| w.0) == Some(work)
                && a.left < b.right
                && b.left < a.right
                && a.base >= b.base + b.title_h;
            if above {
                let least = b.rest_h.min(b.title_h + OPEN_FLOOR_PX);
                highest[j] = highest[j].max(highest[i] + least + down_slack(b, a));
            }
        }
    }
    highest
}

/// How tall each fence that pushes may be, from its resting top: down to where the fences
/// resting under its title row, slid down as far as they can go (each at its resting gap under
/// the next, the lowest one at the bottom of the work area; fixed ones not at all), leave room
/// for it. `stack` stops a pushed fence at the bottom of the work area, so a
/// fence taller than this would cover the ones it pushed. The second list: the fences with one
/// in the user's hands under them. That one limits nothing (where it is dropped is settled
/// then), and until it is dropped the fence above keeps the height it has: grown into the
/// room at once, it would cover the dragged fence's place and push it aside at the drop.
fn rooms_below(slots: &[Slot]) -> (Vec<(HWND, i32)>, Vec<HWND>) {
    // Lowest resting place first: a fence's reach comes from the ones resting below it.
    let mut order: Vec<usize> = (0..slots.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(slots[i].base));
    // The lowest top each fence can be pushed to.
    let mut deepest = vec![0; slots.len()];
    let highest = highest_tops(slots);
    let mut rooms = Vec::new();
    let mut waiting = Vec::new();
    for k in 0..order.len() {
        let j = order[k];
        let a = &slots[j];
        let Some((work, _, work_bottom)) = a.work else {
            deepest[j] = a.y;
            continue;
        };
        // The lowest bottom edge the fences below leave to `a`.
        let mut reach = work_bottom;
        let mut limited = false;
        let mut held_below = false;
        for &i in &order[..k] {
            let b = &slots[i];
            let below = b.work.map(|w| w.0) == Some(work)
                && a.left < b.right
                && b.left < a.right
                && b.base >= a.base + a.title_h;
            // One that settles moves out of the way after this pass: like a fence in the user's
            // hands it limits nothing, and the fence above keeps its height until then (fitted
            // to the room above it, that fence got shorter and the one that settles stayed).
            if below && (b.role == Role::Held || b.settles) {
                held_below = true;
            } else if below {
                reach = reach.min(deepest[i] - down_slack(a, b));
                limited = true;
            }
        }
        deepest[j] = match a.role {
            Role::Free if a.upward => (reach - a.h).max(a.base),
            Role::Free => (reach - a.rest_h).max(a.base),
            Role::Held => a.top,
            _ => a.base,
        };
        // From its resting top: a fence that is itself pushed down rises back there as it
        // gets taller (`stack` keeps it inside the work area), as far as the open fences above
        // it can give way (`highest_tops`). Only where a fence below sets the limit, or the
        // fences above keep it lower than it rests (the last of a column of open ones ends at
        // the work area then, under the one above): any other opens as before.
        if a.pushes && (limited || highest[j] > a.base) {
            rooms.push((a.hwnd, reach - highest[j]));
        }
        if a.pushes && held_below {
            waiting.push(a.hwnd);
        }
    }
    (rooms, waiting)
}

impl App {
    /// Lays the fences out for the heights they have now: after every command batch and on
    /// every animation frame (a rectangle read per window; windows move only when their top
    /// changes).
    pub(super) fn reflow_pushed(&mut self) {
        self.reflow_pushed_except(&[]);
    }

    /// [`Self::reflow_pushed`] with the `settling` fences (no spot on these monitors yet) left
    /// at rest and pushing nothing: one that lands inside another fence is then moved out of the
    /// way rather than taken for a fence that one pushes.
    pub(super) fn reflow_pushed_except(&mut self, settling: &[FenceId]) {
        self.reflow_pushed_once(settling, true);
        self.fade_covered_fences();
    }

    /// Fences a fence opened on top of them covers, fully or partly (a hover peek, or a click
    /// open over a gap under one row with pushing off), fade out until it rolls up or moves
    /// off (feedback #207). Fences the push slid out of its way are not covered.
    fn fade_covered_fences(&self) {
        let all: Vec<(&FenceWindow, RECT, bool)> = (self.fences.values())
            .filter(|w| !w.is_desktop_arranged())
            .map(|w| (w, self.ctx.behavior.frame_rect(w.hwnd()), w.opened_on_top()))
            .collect();
        let tops: Vec<(HWND, RECT)> = (all.iter())
            .filter(|(.., on_top)| *on_top)
            .map(|(w, r, _)| (w.hwnd(), *r))
            .collect();
        for &(w, r, on_top) in &all {
            let under = |t: &RECT| {
                t.left < r.right && r.left < t.right && t.top < r.bottom && r.top < t.bottom
            };
            w.set_covered(!on_top && tops.iter().any(|(h, t)| *h != w.hwnd() && under(t)));
        }
    }

    /// One pass; `again`: run a second one when an open fence was fitted to its room without
    /// an animation (its neighbours are laid out for the new height in the same breath).
    fn reflow_pushed_once(&mut self, settling: &[FenceId], again: bool) {
        let enabled = self.state.config.settings.roll_up.push_neighbors;
        if !enabled && self.ctx.behavior.pushed.borrow().is_empty() {
            // An open fence stops short of the fence below (`rooms_without_push`); one held
            // short for the push before it was switched off, or one the fence below no longer
            // limits, has its own height again.
            let below = self.rooms_without_push();
            let held = self.windows_in_hand();
            self.keep_expand_rooms(None, &below);
            for w in self.fences.values().filter(|w| !held.contains(&w.hwnd())) {
                let room = below.iter().find(|(h, _)| *h == w.hwnd());
                w.fit_open_to_room(room.map_or(i32::MAX, |&(_, room)| room));
            }
            return;
        }
        let mut dragged: Vec<HWND> = self
            .fences
            .values()
            .flat_map(|w| w.dragged_windows())
            .collect();
        // The fence a double-click zoomed is held like a dragged one: it neither pushes its
        // neighbours nor is pushed by them, so a zoom never moves another fence
        // (`fence_window/zoom.rs`). The one closing back after another fence took the zoom
        // over is held too: its rect passes over the screen and is not a layout to react to.
        for w in self.fences.values() {
            if w.zoom_busy() {
                dragged.push(w.hwnd());
            }
        }
        let mut sized = None;
        if let Some(sm) = self.ctx.behavior.size_move.borrow().as_ref() {
            if sm.moving {
                dragged.push(sm.hwnd);
                dragged.extend(&sm.group);
            } else {
                sized = Some(sm.hwnd);
            }
        }
        let mut slots: Vec<Slot> = Vec::with_capacity(self.fences.len());
        {
            let pushed = self.ctx.behavior.pushed.borrow();
            for (&id, w) in &self.fences {
                let hwnd = w.hwnd();
                // 像桌面一样排列 lies under the others: it neither pushes nor is pushed.
                if w.is_desktop_arranged() {
                    continue;
                }
                let Some((title_h, rest_h)) = w.resting_heights_px() else {
                    continue;
                };
                // In a frame: the size its animation asked for in this frame (applied with the
                // moves below, in one batch).
                let r = self.ctx.behavior.frame_rect(hwnd);
                let h = r.bottom - r.top;
                if h <= 0 {
                    continue;
                }
                let prev = pushed.iter().find(|p| p.is_at(hwnd, &r));
                let base = prev.map_or(r.top, |p| r.top - p.dy);
                let by = prev.map(|p| p.by.clone()).unwrap_or_default();
                let fence = self.state.fence(id);
                // Opened upward, it keeps the bottom edge where it is: nothing below it has to
                // make room (the ones above do). It is pushed and lifted like any other
                // fence; its top moves as it opens, so its shift is known by its bottom edge
                // (`Pushed::is_at`).
                let chooses = fence.is_some_and(|f| f.expand_upward);
                let upward = w.row_at_bottom();
                let row = if upward { r.bottom - title_h } else { base };
                let (cx, cy) = ((r.left + r.right) / 2, row + title_h / 2);
                let work = self
                    .state
                    .work_areas
                    .iter()
                    .position(|w| cx >= w.left && cx < w.right && cy >= w.top && cy < w.bottom)
                    .map(|i| {
                        let w = &self.state.work_areas[i];
                        (i, w.top, w.bottom)
                    });
                let is_dragged = dragged.contains(&hwnd);
                // A press on the title of a fence that pushes others already counts as a drag:
                // what it pushed stays put rather than sliding back under it.
                let frozen = by.iter().any(|h| dragged.contains(h));
                let settles = settling.contains(&id);
                let role = if is_dragged || frozen || sized == Some(hwnd) {
                    Role::Held
                } else if settles {
                    Role::Fixed
                } else {
                    Role::Free
                };
                // 允许栅栏重叠: only a fence that rests rolled makes room for itself (a hover
                // opens it); one that stands open pushes and lifts nothing.
                let makes_room = !self.state.overlap_allowed() || w.is_rolled();
                slots.push(Slot {
                    hwnd,
                    id,
                    left: r.left,
                    right: r.right,
                    top: r.top,
                    base,
                    h,
                    title_h,
                    rest_h,
                    gap: self.gap_px(hwnd),
                    work,
                    role,
                    pushes: !is_dragged && !settles && !upward && makes_room,
                    passes: !is_dragged && !settles && !upward && !makes_room,
                    upward,
                    chooses,
                    lifts: !is_dragged && !settles && makes_room,
                    y: r.top,
                    by,
                    want: r.top,
                    settles,
                });
            }
        }
        stack(&mut slots, enabled);
        let (below, waiting) = if enabled {
            rooms_below(&slots)
        } else {
            (self.rooms_without_push(), Vec::new())
        };
        self.keep_expand_rooms(enabled.then(|| rooms(&slots)), &below);
        // No borrow held: SetWindowPos runs the fences' handlers synchronously.
        let prev = std::mem::take(&mut *self.ctx.behavior.pushed.borrow_mut());
        let id_of = |hwnd: HWND| slots.iter().find(|s| s.hwnd == hwnd).map(|s| s.id);
        let mut next = Vec::new();
        let mut moved = false;
        for s in &slots {
            if s.y != s.top {
                let pos = window::WindowPos {
                    hwnd: s.hwnd,
                    x: s.left,
                    y: s.y,
                    size: None,
                };
                // In a frame it moves in the frame's batch, with the fence that pushes it.
                if !self.ctx.behavior.defer_position(pos) {
                    let _ = window::move_window_to(s.hwnd, s.left, s.y);
                }
                moved = true;
            }
            if s.y == s.base {
                continue;
            }
            let was = prev.iter().find(|p| p.hwnd == s.hwnd);
            // Stopped by the work-area edge short of the room the push wanted for it.
            let blocked = s.role == Role::Free && s.want != s.y;
            let pusher = s.by.first().and_then(|&h| id_of(h));
            // One line when a push starts and when the work area stops it, never per frame.
            if was.is_none() {
                tracing::info!(id = %s.id, pushed_by = ?pusher, from = s.base, to = s.y, "fence pushed");
            }
            if blocked && !was.is_some_and(|p| p.blocked) {
                tracing::info!(id = %s.id, pushed_by = ?pusher, want_top = s.want, got_top = s.y, short_px = (s.want - s.y).abs(), "pushed fence stopped at the edge of the work area");
            }
            next.push(Pushed {
                hwnd: s.hwnd,
                top: s.y,
                bottom: s.upward.then_some(s.y + s.h),
                dy: s.y - s.base,
                by: s.by.clone(),
                blocked,
                max_dy: was.map_or(0, |p| p.max_dy).max((s.y - s.base).abs()),
            });
        }
        for p in &prev {
            if !next.iter().any(|n| n.hwnd == p.hwnd)
                && let Some(id) = id_of(p.hwnd)
            {
                tracing::info!(%id, largest_shift = p.max_dy, "pushed fence back at its place");
            }
        }
        *self.ctx.behavior.pushed.borrow_mut() = next;
        // An open fence stays inside the room the fences below leave it (one saved open over
        // them at a restart, a fence below that got taller), and one held short opens further
        // when they make room, in full when none is left under it. Not while it is in the
        // user's hands, nor while a fence under it is. A window that changed height without an
        // animation is laid out for it at once.
        let mut refit = false;
        // 允许栅栏重叠: a fence that stands open is held short by none; one that was (the
        // switch just went on) takes its height again.
        let free = self.state.overlap_allowed();
        for s in slots.iter().filter(|s| {
            (s.pushes || (free && !s.upward)) && s.role != Role::Held && !waiting.contains(&s.hwnd)
        }) {
            let room = below
                .iter()
                .find(|(h, _)| *h == s.hwnd)
                .map_or(i32::MAX, |&(_, room)| room);
            if let Some(w) = self.fences.get(&s.id)
                && w.fit_open_to_room(room)
            {
                refit = true;
            }
        }
        if refit && again {
            self.reflow_pushed_once(settling, false);
            return;
        }
        // 像桌面一样排列: the loose icons flow around the fences where the push left them. While
        // an animation pushes fences frame by frame they wait for the end of the run: arranged
        // every frame, the desktop fence was re-cut each time a sliding fence crossed a cell,
        // 11 to 19 ms frames on a PC without a GPU.
        if moved {
            if self.frame_prev.is_some() {
                self.desktop_arrange_after_frames = true;
            } else {
                self.arrange_desktop_fence();
            }
        }
    }

    /// `Behavior::expand_room` for the windows with 向上展开: the room above the bottom edge
    /// (`lifted`: the push pass's, the fences there sliding up; None: up to the next fence
    /// above) and below the top edge (to the bottom of the work area, the fences there sliding
    /// down; with pushNeighbors off, to the next fence below).
    /// `below`: the push pass's room below the top edge of each fence that pushes
    /// (`rooms_below`); those fences are kept too, whether they have 向上展开 or not.
    fn keep_expand_rooms(&self, lifted: Option<Vec<(HWND, i32)>>, below: &[(HWND, i32)]) {
        let mut rooms = Vec::new();
        for (&id, w) in &self.fences {
            let room_below = below.iter().find(|(h, _)| *h == w.hwnd()).map(|&(_, b)| b);
            let upward = self.state.fence(id).is_some_and(|f| f.expand_upward);
            if !upward && room_below.is_none() {
                continue;
            }
            let r = self.ctx.behavior.frame_rect(w.hwnd());
            let Some(wa) = self.work_area_at((r.left + r.right) / 2, (r.top + r.bottom) / 2) else {
                continue;
            };
            let room = match &lifted {
                Some(lifted) => (
                    lifted
                        .iter()
                        .find(|(h, _)| *h == w.hwnd())
                        .map_or(r.bottom - wa.top, |&(_, above)| above),
                    room_below.unwrap_or(wa.bottom - r.top),
                ),
                None => {
                    // 允许栅栏重叠: no fence in the way, the work area alone bounds it.
                    let others = if self.state.overlap_allowed() {
                        Vec::new()
                    } else {
                        self.other_fence_rects(id)
                    };
                    let gap = self.gap_px(w.hwnd());
                    let top = crate::layout::clearance::limit_above(&others, &r, gap)
                        .map_or(wa.top, |t| t.max(wa.top));
                    let bottom = crate::layout::clearance::limit_below(&others, &r, gap)
                        .map_or(wa.bottom, |b| b.min(wa.bottom));
                    (r.bottom - top, room_below.unwrap_or(bottom - r.top))
                }
            };
            rooms.push((w.hwnd(), room.0, room.1));
        }
        *self.ctx.behavior.expand_room.borrow_mut() = rooms;
    }

    /// Records host `id` at `rect`, a window rectangle, without the push shift (see the module
    /// docs): every path that saves a fence window's geometry goes through here. A 向上展开 fence
    /// rolled up at rest has its saved rect laid out around its title row on the screen
    /// (`AppState::set_fence_bounds`); the window's row then sits at that end of it.
    /// `by`: what moved it (`user` for the user's own drag or resize; `overlap` moves log
    /// their own line); a saved rect that changed for any other reason goes to the log, since
    /// "my fences moved by themselves" reports need it.
    pub(super) fn record_bounds(
        &mut self,
        id: FenceId,
        rect: RECT,
        rolled: bool,
        expanded: i32,
        by: &'static str,
    ) {
        let logged = by != "user" && by != "overlap";
        let saved = |s: &crate::state::AppState| {
            s.fence(id).map(|f| {
                let r = s.fence_px_rect(f);
                (r.left, r.top, r.right, r.bottom)
            })
        };
        let before = logged.then(|| saved(&self.state)).flatten();
        self.record_bounds_quietly(id, rect, rolled, expanded);
        if let Some(from) = before
            && let Some(to) = saved(&self.state)
            && from != to
        {
            tracing::info!(%id, ?from, ?to, by, "fence rect saved");
        }
    }

    fn record_bounds_quietly(&mut self, id: FenceId, rect: RECT, rolled: bool, expanded: i32) {
        // The monitors changed and the pass that places the fences for them has not run yet
        // (`on_display_changed` waits DISPLAY_SETTLE_MS, longer while changes keep coming).
        // Windows 10 has moved and resized the windows for the new screen by then (the rect of
        // its WM_DPICHANGED: sizes by the ratio of the scales, places by that of the
        // resolutions), while the layout and the work areas here are still the old monitors'.
        // A rect saved now puts the window's place on the new screen into their layout, and
        // back on them the fence stays that small and there (GitHub #340: 2560 x 1440 at 125 %
        // to 1920 x 1080 at 100 % and back, an auto-height fence whose folder changed in that
        // second: four fifths as wide, at x 19 for 24). The pass places every fence from the
        // layout of the monitors there are.
        if !super::fences::monitors_as_known(&self.state.work_areas) {
            tracing::info!(
                %id,
                window = ?(rect.left, rect.top, rect.right, rect.bottom),
                "fence rect not saved: the monitors changed and the fences are not placed for them yet"
            );
            return;
        }
        // 像桌面一样排列 places that window itself: its saved rect stays the fence's own, for
        // when the option goes off.
        if self
            .fences
            .get(&id)
            .is_some_and(|w| w.is_desktop_arranged())
        {
            self.arrange_desktop_fence();
            return;
        }
        let (rect, row_bottom, choose, compact_align) = match self.fences.get(&id) {
            Some(w) => {
                let mut rect = self.ctx.behavior.resting_rect(w.hwnd(), rect);
                // Open, but a roll or height animation is still in flight (a move, a snap or a
                // save in those few frames): the height it ends at, never a passing one.
                if !rolled && let Some((h, upward)) = w.animation_end_height_px() {
                    if upward {
                        rect.top = rect.bottom - h;
                    } else {
                        rect.bottom = rect.top + h;
                    }
                }
                // Open only as far as the fences below leave room: the saved rect keeps the
                // full height, which the fence opens to again once there is room.
                if !rolled
                    && !w.row_at_bottom()
                    && let Some(full) = w.capped_full_height_px()
                {
                    rect.bottom = rect.top + full;
                }
                // Collapsed to its left tab column or compacted to its title row: reconstruct the
                // expanded horizontal span on its anchored side (a no-op if `rect` is already the
                // expanded rect, as from the CLI or undo).
                let mut compact_align = None;
                if rolled && let Some((ew, cur_align)) = w.collapsed_expanded_span_px() {
                    if rect.right - rect.left < ew {
                        let align = if w.is_compact_collapsed() {
                            let chosen = self
                                .work_area_at(
                                    (rect.left + rect.right) / 2,
                                    (rect.top + rect.bottom) / 2,
                                )
                                .map_or(cur_align, |wa| {
                                    pecofence_core::geometry::horizontal_anchor(
                                        pecofence_core::geometry::PxRect {
                                            left: rect.left,
                                            top: rect.top,
                                            right: rect.right,
                                            bottom: rect.bottom,
                                        },
                                        &wa,
                                    )
                                });
                            compact_align = Some(chosen);
                            chosen
                        } else {
                            cur_align
                        };
                        let (left, right) =
                            crate::fence_window::expanded_span_for_width(align, &rect, ew);
                        rect.left = left;
                        rect.right = right;
                    }
                }
                let choose = rolled
                    && w.rolled_at_rest()
                    && self.state.fence(id).is_some_and(|f| f.expand_upward);
                (rect, w.row_at_bottom(), choose, compact_align)
            }
            None => (rect, false, false, None),
        };
        let row_bottom = self
            .state
            .set_fence_bounds(id, rect, rolled, expanded, row_bottom, choose);
        if let Some(w) = self.fences.get(&id) {
            if choose {
                w.set_row_at_bottom(row_bottom);
            }
            if let Some(align) = compact_align {
                w.set_compact_align(align);
            } else if !rolled
                && let Some(align) = self.state.fence(id).map(|f| f.geometry.anchor.horizontal())
            {
                w.set_compact_align(align);
            }
        }
        // Wherever a fence now rests (a drag, the CLI, a snap, a push, auto height), the loose
        // icons flow around it.
        self.arrange_desktop_fence();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TITLE: i32 = 36;

    fn hwnd(n: u128) -> HWND {
        HWND((0x1000 + n as usize) as *mut _)
    }

    /// A 240 px wide fence at (`x`, `y`) that is `h` tall now and rests at `rest_h`.
    fn slot(n: u128, x: i32, y: i32, h: i32, rest_h: i32) -> Slot {
        Slot {
            hwnd: hwnd(n),
            id: FenceId::from_u128(n),
            left: x,
            right: x + 240,
            top: y,
            base: y,
            h,
            title_h: TITLE,
            rest_h,
            gap: 8,
            work: Some((0, 0, 1000)),
            role: Role::Free,
            pushes: true,
            passes: false,
            upward: false,
            chooses: false,
            lifts: true,
            y,
            by: Vec::new(),
            want: y,
            settles: false,
        }
    }

    /// A fence that expands upward whose title row rests at `row` and that is `h` tall now
    /// (its bottom edge stays at `row` + the title row), resting at `rest_h`.
    fn upward(n: u128, x: i32, row: i32, h: i32, rest_h: i32) -> Slot {
        let top = row + TITLE - h;
        Slot {
            upward: true,
            chooses: true,
            pushes: false,
            ..slot(n, x, top, h, rest_h)
        }
    }

    fn room(slots: &[Slot], n: u128) -> Option<i32> {
        rooms(slots)
            .into_iter()
            .find(|(h, _)| *h == hwnd(n))
            .map(|(_, r)| r)
    }

    fn ys(slots: &[Slot], ids: &[u128]) -> Vec<i32> {
        ids.iter()
            .map(|n| {
                slots
                    .iter()
                    .find(|s| s.id == FenceId::from_u128(*n))
                    .unwrap()
                    .y
            })
            .collect()
    }

    fn get(slots: &mut [Slot], n: u128) -> &mut Slot {
        slots
            .iter_mut()
            .find(|s| s.id == FenceId::from_u128(n))
            .unwrap()
    }

    /// holdout2-fixes case 38 at 1600 x 852 with the first-run column: a fence saved expanded
    /// (16..454) pushes Upper, saved at 420 inside it, down to 462; Upper's real window then
    /// pushes Lower to 462 + 250 + 8 = 720, which the work area (bottom 852) stops at
    /// 852 - 150 = 702, 10 px inside Upper. The pass marks that shortfall (`want`) for the log.
    #[test]
    fn a_push_the_work_area_stops_is_marked() {
        let mut s = vec![
            slot(1, 88, 16, 438, 438),
            slot(2, 0, 420, 250, 250),
            slot(3, 0, 500, 150, 150),
        ];
        for f in &mut s {
            f.work = Some((0, 0, 852));
        }
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2, 3]), vec![16, 462, 702]);
        let wants: Vec<i32> = [1, 2, 3]
            .iter()
            .map(|&n| {
                s.iter()
                    .find(|f| f.id == FenceId::from_u128(n))
                    .unwrap()
                    .want
            })
            .collect();
        // Upper got all it needed; Lower was stopped 18 px short.
        assert_eq!(wants, vec![16, 462, 720]);
        // With room below, nothing is stopped.
        for f in &mut s {
            f.work = Some((0, 0, 1000));
            f.y = f.base;
        }
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2, 3]), vec![16, 462, 720]);
    }

    fn room_below(slots: &[Slot], n: u128) -> Option<i32> {
        rooms_below(slots)
            .0
            .into_iter()
            .find(|(h, _)| *h == hwnd(n))
            .map(|(_, r)| r)
    }

    /// The fence a pushed one cannot clear (R1): Pusher's title row at 440 opens to 300 px,
    /// Pushed (280 px) rests 12 px under the row, the work area ends at 852. Pushed can go
    /// down to 572, so Pusher has 124 px: at that height the two sit 8 px apart and nothing
    /// overlaps.
    #[test]
    fn an_open_fence_gets_the_room_the_pushed_fence_leaves() {
        let mut s = vec![slot(1, 0, 440, TITLE, 300), slot(2, 0, 488, 280, 280)];
        for f in &mut s {
            f.work = Some((0, 0, 852));
        }
        assert_eq!(room_below(&s, 1), Some(124));
        // The fence at the bottom of the stack has no fence under it: its room ends at the work
        // area, from where the open fence above lets it rise to (that one keeps 76 px): more
        // than its 280, so it is not held short.
        assert_eq!(room_below(&s, 2), Some(852 - (440 + 76 + 8)));
        // Open to that room, the push fits.
        get(&mut s, 1).h = 124;
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2]), vec![440, 572]);
        assert_eq!(get(&mut s, 2).want, 572);
        // On a taller screen Pushed clears the full height and nothing is held short.
        for f in &mut s {
            f.work = Some((0, 0, 1200));
        }
        assert!(room_below(&s, 1).unwrap() >= 300);
    }

    /// The chain of `a_push_the_work_area_stops_is_marked`: Lower stops 18 px short, so the
    /// expanded fence gets 18 px less than its 438.
    #[test]
    fn the_room_counts_every_fence_down_the_stack() {
        let mut s = vec![
            slot(1, 88, 16, 438, 438),
            slot(2, 0, 420, 250, 250),
            slot(3, 0, 500, 150, 150),
        ];
        for f in &mut s {
            f.work = Some((0, 0, 852));
        }
        assert_eq!(room_below(&s, 1), Some(420));
        get(&mut s, 1).h = 420;
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2, 3]), vec![16, 444, 702]);
    }

    /// A fence in the user's hands limits nothing (it is settled where it is dropped), one that
    /// stays put (it has no spot of its own yet) stops the fence above it, and a column at rest
    /// keeps every height.
    #[test]
    fn held_and_fixed_fences_below() {
        let mut s = vec![slot(1, 0, 100, TITLE, 300), slot(2, 0, 144, 200, 200)];
        get(&mut s, 2).role = Role::Held;
        assert_eq!(room_below(&s, 1), None);
        // Until it is dropped, the fence above waits at the height it has.
        assert_eq!(rooms_below(&s).1, vec![hwnd(1)]);
        get(&mut s, 2).role = Role::Fixed;
        assert_eq!(room_below(&s, 1), Some(36));
        assert!(rooms_below(&s).1.is_empty());
        // Three open fences 12 px apart, the last one ending at the work area's bottom.
        let s = vec![
            slot(1, 0, 164, 188, 188),
            slot(2, 0, 364, 188, 188),
            slot(3, 0, 564, 436, 436),
        ];
        assert!(room_below(&s, 1).unwrap() >= 188);
        assert!(room_below(&s, 2).unwrap() >= 188);
    }

    #[test]
    fn resting_stack_does_not_move() {
        // Three rolled fences 10 px apart, one 4 px under them, and an expanded one with a
        // fence 4 px under its bottom.
        let mut s = vec![
            slot(1, 0, 100, TITLE, TITLE),
            slot(2, 0, 146, TITLE, TITLE),
            slot(3, 0, 192, TITLE, TITLE),
            slot(4, 0, 232, TITLE, TITLE),
            slot(5, 300, 100, 300, 300),
            slot(6, 300, 404, TITLE, TITLE),
        ];
        stack(&mut s, true);
        assert_eq!(
            ys(&s, &[1, 2, 3, 4, 5, 6]),
            vec![100, 146, 192, 232, 100, 404]
        );
    }

    #[test]
    fn peek_pushes_the_ones_below_and_they_come_back() {
        // A hover peek: rolled at rest, 150 px tall now.
        let mut s = vec![
            slot(1, 0, 100, 150, TITLE),
            slot(2, 0, 146, TITLE, TITLE),
            slot(3, 0, 192, TITLE, TITLE),
        ];
        stack(&mut s, true);
        // 100 + 150 + the 8 px gap (10 px at rest, at most 8), then 36 + 8 further down.
        assert_eq!(ys(&s, &[1, 2, 3]), vec![100, 258, 302]);
        assert_eq!(get(&mut s, 3).by, vec![hwnd(2), hwnd(1)]);
        get(&mut s, 1).h = TITLE;
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2, 3]), vec![100, 146, 192]);
    }

    /// 允许栅栏重叠: a fence that stands open pushes nothing, so the fence let go on its body
    /// stays there. A rolled fence above them that a hover opens pushes the open one down, and
    /// the fence on it and the fence below it go down by the same amount; all come back.
    #[test]
    fn with_allow_overlap_an_open_fence_pushes_nothing_and_passes_a_push_on() {
        let open = |n, y, h| Slot {
            pushes: false,
            lifts: false,
            passes: true,
            ..slot(n, 0, y, h, h)
        };
        // 1 rolled at 100; 2 open at 146 (300 tall); 3 lies on 2's body; 4 below 2.
        let mut s = vec![
            slot(1, 0, 100, TITLE, TITLE),
            open(2, 146, 300),
            slot(3, 0, 250, TITLE, TITLE),
            slot(4, 0, 454, TITLE, TITLE),
        ];
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2, 3, 4]), vec![100, 146, 250, 454]);
        // The hover opens 1 to 150 px: 2 goes to 258 (112 down), 3 and 4 with it.
        get(&mut s, 1).h = 150;
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2, 3, 4]), vec![100, 258, 362, 566]);
        get(&mut s, 1).h = TITLE;
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2, 3, 4]), vec![100, 146, 250, 454]);
        // An open fence that is taller for a while (a room for dragged icons) moves none.
        get(&mut s, 2).h = 400;
        stack(&mut s, true);
        assert_eq!(ys(&s, &[3, 4]), vec![250, 454]);
    }

    #[test]
    fn a_fence_saved_expanded_keeps_pushing() {
        // Expanded for good (rests at 300): the fence under its title row stays pushed, with
        // the same gap a peek gives it, so the layout looks the same after a restart.
        let mut s = vec![slot(1, 0, 100, 300, 300), slot(2, 0, 146, TITLE, TITLE)];
        stack(&mut s, true);
        assert_eq!(ys(&s, &[2]), vec![408]);
        // Rolling it up brings the fence back.
        get(&mut s, 1).h = TITLE;
        get(&mut s, 1).rest_h = TITLE;
        stack(&mut s, true);
        assert_eq!(ys(&s, &[2]), vec![146]);
    }

    #[test]
    fn only_overlapping_columns_below_on_the_same_screen_are_pushed() {
        let mut s = vec![
            slot(1, 0, 100, 300, TITLE),
            slot(2, 500, 146, TITLE, TITLE), // other column
            slot(3, 0, 20, TITLE, TITLE),    // above
            slot(4, 0, 160, TITLE, TITLE),   // another screen
        ];
        get(&mut s, 4).work = Some((1, 0, 1000));
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2, 3, 4]), vec![100, 146, 20, 160]);
    }

    #[test]
    fn a_big_gap_absorbs_the_growth() {
        let mut s = vec![slot(1, 0, 100, 150, TITLE), slot(2, 0, 400, TITLE, TITLE)];
        stack(&mut s, true);
        assert_eq!(ys(&s, &[2]), vec![400]);
    }

    #[test]
    fn pushed_fences_stay_inside_the_work_area() {
        let mut s = vec![slot(1, 0, 600, 380, TITLE), slot(2, 0, 646, 200, 200)];
        stack(&mut s, true);
        assert_eq!(ys(&s, &[2]), vec![800]);
    }

    #[test]
    fn a_held_fence_is_not_moved() {
        let mut s = vec![slot(1, 0, 100, 300, TITLE), slot(2, 0, 146, TITLE, TITLE)];
        get(&mut s, 2).role = Role::Held;
        get(&mut s, 2).top = 250;
        stack(&mut s, true);
        assert_eq!(ys(&s, &[2]), vec![250]);
    }

    #[test]
    fn what_a_dragged_fence_pushed_stays_put() {
        // A expanded and pushing B, then pressed on its title: B is held where it is.
        let mut s = vec![slot(1, 0, 100, 300, TITLE), slot(2, 0, 146, TITLE, TITLE)];
        get(&mut s, 1).role = Role::Held;
        get(&mut s, 1).pushes = false;
        let b = get(&mut s, 2);
        b.role = Role::Held;
        b.top = 408;
        b.by = vec![hwnd(1)];
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2]), vec![100, 408]);
        assert_eq!(get(&mut s, 2).by, vec![hwnd(1)]);
    }

    #[test]
    fn a_dragged_fence_pushes_nothing() {
        let mut s = vec![slot(1, 0, 100, 300, TITLE), slot(2, 0, 146, TITLE, TITLE)];
        get(&mut s, 1).role = Role::Held;
        get(&mut s, 1).pushes = false;
        stack(&mut s, true);
        assert_eq!(ys(&s, &[2]), vec![146]);
        // A resized one still does.
        get(&mut s, 1).pushes = true;
        stack(&mut s, true);
        assert_eq!(ys(&s, &[2]), vec![408]);
    }

    #[test]
    fn a_settling_fence_is_neither_pushed_nor_pushes() {
        // A fence from another screen setup lands under the title row of an expanded one: it
        // stays where it landed for the overlap pass to move, and the fence below stays put
        // (pushed along, it would go from 420 to 452).
        let mut s = vec![
            slot(1, 0, 100, 300, 300),
            slot(2, 0, 146, TITLE, TITLE),
            slot(3, 0, 420, TITLE, TITLE),
        ];
        let m = get(&mut s, 2);
        m.role = Role::Fixed;
        m.pushes = false;
        stack(&mut s, true);
        assert_eq!(ys(&s, &[2, 3]), vec![146, 420]);
    }

    /// Feedback #319: a fence that settles lands inside an open one, 200 px under its top. The
    /// open one keeps its height (fitted to those 200 px, it got shorter and the other stayed).
    #[test]
    fn a_settling_fence_leaves_the_one_above_its_height() {
        let mut s = vec![slot(1, 0, 100, 300, 300), slot(2, 0, 300, 200, 200)];
        let m = get(&mut s, 2);
        (m.role, m.pushes, m.lifts) = (Role::Fixed, false, false);
        stack(&mut s, true);
        assert_eq!(rooms_below(&s), (vec![(hwnd(1), 200 - 8)], vec![]));
        get(&mut s, 2).settles = true;
        assert_eq!(rooms_below(&s), (vec![], vec![hwnd(1)]));
    }

    #[test]
    fn an_upward_fence_lifts_the_ones_above_and_they_come_back() {
        // A rolled fence that expands upward rests at 900 (title row 900..936) under two
        // rolled fences 10 px apart; it opens 300 px tall (top 636).
        let mut s = vec![
            slot(1, 0, 808, TITLE, TITLE),
            slot(2, 0, 854, TITLE, TITLE),
            upward(3, 0, 900, TITLE, TITLE),
        ];
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2]), vec![808, 854]);
        *get(&mut s, 3) = upward(3, 0, 900, 300, TITLE);
        stack(&mut s, true);
        // 636 - the 8 px gap (10 at rest, at most 8) - 36, then 8 + 36 further up.
        assert_eq!(ys(&s, &[1, 2, 3]), vec![548, 592, 636]);
        assert_eq!(get(&mut s, 1).by, vec![hwnd(2), hwnd(3)]);
        *get(&mut s, 3) = upward(3, 0, 900, TITLE, TITLE);
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2]), vec![808, 854]);
    }

    #[test]
    fn an_upward_fence_lifts_only_what_rests_above_its_title_row() {
        let mut s = vec![
            slot(1, 500, 800, TITLE, TITLE),  // other column
            slot(2, -200, 960, TITLE, TITLE), // below
            slot(3, 200, 860, 300, 300),      // saved expanded, hangs below the title row
            upward(4, 0, 900, 300, TITLE),
        ];
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2, 3]), vec![800, 960, 860]);
    }

    #[test]
    fn what_cannot_move_up_bounds_the_upward_fence() {
        // Rolled fences at 10 and 56 over a fence that expands upward at 900: they can go up
        // to the top of the work area (0 and 44, 8 px apart), so it may open to 44 + 36 + 8.
        let mut s = vec![
            slot(1, 0, 10, TITLE, TITLE),
            slot(2, 0, 56, TITLE, TITLE),
            upward(3, 0, 900, TITLE, TITLE),
        ];
        assert_eq!(room(&s, 3), Some(936 - 88));
        // Opened that far, they are lifted to the top and no further.
        *get(&mut s, 3) = upward(3, 0, 900, 936 - 88, TITLE);
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2]), vec![0, 44]);
        // Taller still (an explicit height), they stay inside the work area.
        *get(&mut s, 3) = upward(3, 0, 900, 900, TITLE);
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2]), vec![0, 0]);
        // A fence that stays put (here one still settling on a new screen setup) is not
        // lifted: the upward one stops 8 px under it. A locked fence is free and lifted.
        let mut s = vec![
            slot(1, 0, 500, TITLE, TITLE),
            upward(2, 0, 900, TITLE, TITLE),
        ];
        assert_eq!(room(&s, 2), Some(936 - 44));
        get(&mut s, 1).role = Role::Fixed;
        assert_eq!(room(&s, 2), Some(936 - 544));
        // Nothing above: the whole work area.
        assert_eq!(room(&[upward(1, 0, 900, TITLE, TITLE)], 1), Some(936));
    }

    /// A column of four fences whose title rows rest 44 px apart from 408 on a work area that
    /// ends at 852, each 260 px when open (stress round 2026-11-27, fence-05). The first three
    /// are open: each has what the ones above it cannot give up taken off its room, so the
    /// third stops above the fourth's title row. It was given 312 px, opened in full and
    /// covered that row.
    #[test]
    fn a_column_of_open_fences_leaves_the_title_row_below_them_clear() {
        let mut s = vec![
            slot(1, 0, 408, 260, 260),
            slot(2, 0, 452, 260, 260),
            slot(3, 0, 496, 260, 260),
            slot(4, 0, 540, TITLE, TITLE),
        ];
        for f in &mut s {
            f.work = Some((0, 0, 852));
        }
        // The fourth's row can go down to 816; the first two keep 76 px each.
        assert_eq!(highest_tops(&s), vec![408, 492, 576, 660]);
        assert_eq!(room_below(&s, 3), Some(808 - 576));
        // The fourth, with nothing under it: down to the work area from where it can rise to.
        assert_eq!(room_below(&s, 4), Some(852 - 660));
        assert_eq!(room_below(&s, 2), Some(540 - 492));
        assert_eq!(room_below(&s, 1), Some(444 - 408));
        // Fitted to those rooms (76 px at least), nothing overlaps and the row is in sight.
        for (n, h) in [(1, 76), (2, 76), (3, 232)] {
            get(&mut s, n).h = h;
        }
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2, 3, 4]), vec![408, 492, 576, 816]);
        // A rolled fence above takes nothing off: the room is measured from the resting top.
        let mut s = vec![
            slot(1, 0, 408, TITLE, TITLE),
            slot(2, 0, 452, 260, 260),
            slot(3, 0, 496, TITLE, TITLE),
        ];
        for f in &mut s {
            f.work = Some((0, 0, 700));
        }
        // (The open one keeps 76 px, so the rolled one under it can rise to 536.)
        assert_eq!(highest_tops(&s), vec![408, 452, 536]);
        assert_eq!(room_below(&s, 2), Some(700 - 36 - 8 - 452));
    }

    /// Feedback #378: three rolled fences with 向上展开 in a column on the taskbar, 10 px
    /// apart. Each was held where it rested, so the lowest had 38 px of room and only the top
    /// one could open. They are lifted like any other fence, and come back.
    #[test]
    fn a_column_of_upward_fences_opens_one_after_the_other() {
        let column = |h3: i32, h2: i32| {
            vec![
                upward(1, 0, 808, TITLE, TITLE),
                upward(2, 0, 854, h2, TITLE),
                upward(3, 0, 900, h3, TITLE),
            ]
        };
        let mut s = column(TITLE, TITLE);
        // The two above can go up to the top of the work area, 8 px apart.
        assert_eq!(room(&s, 3), Some(936 - 88));
        assert_eq!(room(&s, 2), Some(890 - 44));
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2, 3]), vec![808, 854, 900]);
        // The lowest opens 300 px tall: its top is at 636, the rows above it at 592 and 548.
        let mut s = column(300, TITLE);
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2, 3]), vec![548, 592, 636]);
        assert_eq!(get(&mut s, 1).by, vec![hwnd(2), hwnd(3)]);
        // The middle one opens 200 px tall where the lowest holds it: its bottom edge stays
        // 8 px over the lowest (window 428..628), and the top one goes up with it.
        let mut s = column(300, 200);
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2, 3]), vec![384, 428, 636]);
        // The lowest rolls up: the open one is back over its own row (690..890).
        let mut s = column(TITLE, 200);
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2, 3]), vec![646, 690, 900]);
        let mut s = column(TITLE, TITLE);
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2, 3]), vec![808, 854, 900]);
        // Never past the top of the work area: an explicit height taller than the room.
        let mut s = column(900, TITLE);
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2]), vec![0, 0]);
    }

    /// The other way: a fence that opens downward pushes a fence with 向上展开 under it, rolled
    /// or standing open, as it pushes any other, and it comes back. One that opened upward
    /// into the place the upper fence rests at is not pushed by it: it lifts that fence.
    #[test]
    fn an_upward_fence_is_pushed_down_like_any_other() {
        let mut s = vec![slot(1, 0, 100, 150, TITLE), upward(2, 0, 146, TITLE, TITLE)];
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2]), vec![100, 258]);
        assert_eq!(room_below(&s, 1), Some(1000 - 36 - 8 - 100));
        get(&mut s, 1).h = TITLE;
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2]), vec![100, 146]);
        // Standing open upward (336..536, its row at 500) under a peek of 250 px.
        let mut s = vec![slot(1, 0, 100, 250, TITLE), upward(2, 0, 500, 200, 200)];
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2]), vec![100, 358]);
        get(&mut s, 1).h = TITLE;
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2]), vec![100, 336]);
        // An open fence rests at 100..400; the one under it peeks upward from its row at 600
        // to 336, into that place: the upper one is lifted clear of it and it stays.
        let mut s = vec![slot(1, 0, 100, 300, 300), upward(2, 0, 600, 300, TITLE)];
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2]), vec![28, 336]);
    }

    #[test]
    fn downward_pushes_are_unchanged_next_to_an_upward_fence() {
        // A downward fence peeking at 100 pushes the one under it; the upward fence in the
        // next column is neither pushed nor lifts anything.
        let mut s = vec![
            slot(1, 0, 100, 150, TITLE),
            slot(2, 0, 146, TITLE, TITLE),
            upward(3, 300, 900, TITLE, TITLE),
        ];
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1, 2, 3]), vec![100, 258, 900]);
    }

    #[test]
    fn a_dragged_upward_fence_lifts_nothing() {
        let mut s = vec![slot(1, 0, 600, TITLE, TITLE), upward(2, 0, 900, 300, TITLE)];
        get(&mut s, 2).lifts = false;
        stack(&mut s, true);
        assert_eq!(ys(&s, &[1]), vec![600]);
        assert_eq!(room(&s, 2), None);
    }

    #[test]
    fn disabled_rests_everything() {
        let mut s = vec![slot(1, 0, 100, 150, TITLE), slot(2, 0, 146, TITLE, TITLE)];
        get(&mut s, 2).top = 258;
        stack(&mut s, false);
        assert_eq!(ys(&s, &[2]), vec![146]);
    }
}
