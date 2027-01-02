//! Tab strip layout, pill slides / settle, tab drag reorder, merge gap, torn-off (remote) drag cancel and the tab-switch content cross-fade.

use super::*;

pub(super) struct TabDrag {
    pub(super) start: (i32, i32),
    /// The pointer left the system drag threshold: until then the press is a click (the pill
    /// stays in its slot, keeps the pressed caption and lets the SwitchTab pill glide play).
    pub(super) moved: bool,
    /// Current strip position of the dragged tab (moves as it passes its neighbours).
    pub(super) index: usize,
    pub(super) start_index: usize,
    /// Pointer x (DIPs) minus the pressed pill's slot x at button-down: the pill rides under
    /// the pointer at `pointer_x - grab_dx` (TabView / Edge), clamped to the strip.
    pub(super) grab_dx: f32,
    pub(super) pointer_x: f32,
}

/// Where a tab pill is painted: `pointer_x - grab_dx` clamped so the pill stays inside the
/// strip (`first_x` = first slot's x, `strip_end` = last slot's right edge).
pub(super) fn dragged_tab_x(
    pointer_x: f32,
    grab_dx: f32,
    w: f32,
    first_x: f32,
    strip_end: f32,
) -> f32 {
    let max = (strip_end - w).max(first_x);
    (pointer_x - grab_dx).clamp(first_x, max)
}

/// One reorder step for the dragged pill at strip `index` (drawn at `x`, `w` wide): the
/// neighbour it should swap with, or None when it stays. The pill moves right once its centre
/// passes the right neighbour's centre and left once it passes the left neighbour's centre —
/// never "the slot the centre is in", which oscillates when a narrow pill crosses a wide one
/// (after that swap the narrow pill's centre would still lie inside the wide neighbour's new
/// slot). Comparing centres is stable for any pair of widths: after a swap the neighbour's
/// centre lands on the far side of the dragged pill, so the reverse test cannot fire until the
/// pointer really comes back.
pub(super) fn tab_reorder_step(
    index: usize,
    x: f32,
    w: f32,
    slots: &[(f32, f32)],
) -> Option<usize> {
    let centre = |(sx, sw): (f32, f32)| sx + sw / 2.0;
    let c = x + w / 2.0;
    if let Some(&right) = slots.get(index + 1)
        && c >= centre(right)
    {
        return Some(index + 1);
    }
    if index > 0
        && let Some(&left) = slots.get(index - 1)
        && c <= centre(left)
    {
        return Some(index - 1);
    }
    None
}

/// Ordering follows the unclipped pill or the pointer crossing a neighbour. The
/// pointer fallback matters when a wide tab is grabbed near its edge: requiring
/// only its centre to cross can demand a pointer outside the window (a tear-off).
pub(super) fn tab_reorder_at_pointer(
    index: usize,
    pointer_x: f32,
    grab_dx: f32,
    slots: &[(f32, f32)],
) -> Option<usize> {
    let (_, width) = *slots.get(index)?;
    tab_reorder_step(index, pointer_x - grab_dx, width, slots)
        .or_else(|| tab_reorder_step(index, pointer_x - width * 0.5, width, slots))
}

/// The tab `notches` whole wheel notches move to from strip index `cur` of `n` tabs: towards
/// the user (negative, like scrolling down) = the next tab to the right, away = the previous.
/// Stops at the ends rather than wrapping (GTK notebooks, browser tab strips), so a touchpad's
/// inertia tail cannot cycle past the last tab.
pub(super) fn wheel_tab_target(cur: usize, n: usize, notches: i32) -> usize {
    let last = n.saturating_sub(1) as i64;
    (cur as i64 - notches as i64).clamp(0, last) as usize
}

/// The tab a pointer resting on strip index `hovered` switches to with
/// `rollUp.switchTabOnHover` (`enabled`): any tab but the active one of a strip with two or
/// more, unless the title is being renamed.
pub(super) fn hover_switch_target(
    hovered: Option<usize>,
    active: usize,
    n: usize,
    enabled: bool,
    renaming: bool,
) -> Option<usize> {
    hovered.filter(|&i| enabled && !renaming && n > 1 && i < n && i != active)
}

/// The wait before the hover switch: the hover delay of 「悬停等待时间」 (`full`), or the short wait
/// once a hover has switched a tab of the strip (`quick`).
pub(super) fn tab_hover_wait_ms(full: u32, quick: bool) -> u32 {
    if quick {
        TAB_HOVER_NEXT_MS.min(full)
    } else {
        full
    }
}

/// What a cancelled drag (Esc / right button) needs done once the borrow is released.
pub(super) enum DragCancel {
    /// A tab drag along the strip: the order was restored in place.
    Tab,
    /// A torn-off window being dragged: the App restores the original group.
    Remote {
        change: Box<pecofence_core::TabDetach>,
        hinted: bool,
    },
    Window {
        hwnd: HWND,
        rect: RECT,
        hinted: bool,
        /// The other fences of a group drag, put back too.
        group: Vec<GroupMember>,
    },
}

pub(super) enum WindowDragOrigin {
    Tab(Box<pecofence_core::TabDetach>),
    Caption { rect: RECT, click_expand: bool },
}

/// The original window keeps capture and moves the detached HWND (which can be itself).
pub(super) struct RemoteDrag {
    pub(super) hwnd: HWND,
    pub(super) fence: FenceId,
    /// Cursor position relative to the dragged window's top-left, in pixels at `offset_dpi`.
    pub(super) offset: (i32, i32),
    pub(super) offset_dpi: u32,
    /// Merge target currently highlighted (0 = none).
    pub(super) merge_target: isize,
    /// Pointer screen point last sent with the hint (the target's insertion gap follows it).
    pub(super) merge_at: (i32, i32),
    pub(super) moved_once: bool,
    /// Only the ownership and geometry changed by this gesture; used when cancelling.
    pub(super) origin: WindowDragOrigin,
    /// A title drag of a fence in the desktop selection: the other selected fences move along.
    pub(super) group: Vec<GroupMember>,
    pub(super) press: (i32, i32),
    pub(super) last_pointer: (i32, i32),
    pub(super) pending_pointer: Option<(i32, i32)>,
    pub(super) started: bool,
    pub(super) requests: u32,
    pub(super) applied: u32,
}

/// WinUI TabView's insertion rule for a tab dragged over a strip: the slot of the pill under
/// `x` (DIPs) when `x` is left of its centre, the next slot when right of it; left of the first
/// pill = 0, past the last (or between pills) = the nearest following slot. `rects` are the
/// strip's (x, w) pills as drawn. When they were laid out around an open insertion gap
/// (`tab_strip_rects` with `gap = Some(g)`), a pointer anywhere in the gap — after pill g-1's
/// centre and before pill g's — keeps slot g, so the gap only moves once the pointer crosses
/// the centre of a real pill: WinUI's hysteresis, and oscillation-free because the pills keep
/// their widths and only the ones between the old and new slot shift.
pub(super) fn merge_slot_for(x: f32, rects: &[(f32, f32)]) -> usize {
    for (i, (tx, tw)) in rects.iter().enumerate() {
        if x < tx + tw / 2.0 {
            return i;
        }
    }
    rects.len()
}

/// Length (DIPs) of a left tab column showing `n` rows at their natural height: the free strip
/// above them, the gaps between them and `bottom` under the last one.
pub(super) fn rail_len_for(n: usize, bottom: f32) -> f32 {
    let n = n as f32;
    RAIL_TOP + n * RAIL_ROW_H + (n - 1.0).max(0.0) * TAB_GAP + bottom
}

/// How far 标题对齐 moves the rows of a left tab column (DIPs) from the top of their room
/// `start..end`: the resting rows (`span` long) centred on the column `len` long or at its end,
/// never into the room's ends, and no further than the rows with a merge gap open (`gapped`
/// long) still fit; back to the top as the fence rolls up (`roll_t` 0 open, 1 rolled).
pub(super) fn rail_align_shift(
    align: pecofence_core::TitleAlign,
    len: f32,
    (start, end): (f32, f32),
    (span, gapped): (f32, f32),
    roll_t: f32,
) -> f32 {
    let at = pecofence_render::fence_chrome::aligned_x(align, len, start, end, span) - start;
    at.min((end - start - gapped).max(0.0)) * (1.0 - roll_t.clamp(0.0, 1.0))
}

/// Lays the tab strip out along the title row: `natural` are the pills' natural widths (DIPs,
/// already clamped), `available` the room between `TAB_LEFT` and the chevron zone. A phantom
/// pill of `TAB_MERGE_GAP_W` at slot `gap` takes part in the proportional shrink and the
/// spacing but is not emitted, so the result has exactly one (x, w) per entry of `natural`.
pub(super) fn tab_strip_rects(
    natural: &[f32],
    gap: Option<usize>,
    available: f32,
) -> Vec<(f32, f32)> {
    tab_strip_rects_with(natural, gap.map(|g| (g, TAB_MERGE_GAP_W)), available)
}

/// `tab_strip_rects` with the phantom gap's slot and length given (the left column opens one
/// row).
pub(super) fn tab_strip_rects_with(
    natural: &[f32],
    gap: Option<(usize, f32)>,
    available: f32,
) -> Vec<(f32, f32)> {
    // (natural width, is the phantom gap)
    let mut natural: Vec<(f32, bool)> = natural.iter().map(|n| (*n, false)).collect();
    if let Some((g, len)) = gap {
        natural.insert(g.min(natural.len()), (len, true));
    }
    let available = available.max(0.0);
    let gap_w = TAB_GAP.min(available / natural.len().max(1) as f32 * 0.2);
    let gaps = gap_w * natural.len().saturating_sub(1) as f32;
    let total: f32 = natural.iter().map(|(n, _)| *n).sum::<f32>() + gaps;
    let factor = if total > available {
        ((available - gaps) / (total - gaps).max(0.001)).max(0.0)
    } else {
        1.0
    };
    let mut x = TAB_LEFT;
    natural
        .iter()
        .filter_map(|(n, phantom)| {
            let w = (n * factor).max(0.0);
            let r = (x, w);
            x += w + gap_w;
            (!phantom).then_some(r)
        })
        .collect()
}

/// A title-row strip whose pills take `span` DIPs leaves room for the rolled item count
/// (`count_w`, with the lock glyph's `lock_w`) before the chevron in a fence `width` DIPs wide.
/// A strip that has to scroll takes that room itself: it then ends where it ends in the open
/// fence, so no tab is cut off half way along the row and shows up only once the fence opens
/// (feedback #221).
pub(super) fn strip_leaves_count_room(span: f32, width: f32, lock_w: f32, count_w: f32) -> bool {
    TAB_LEFT + span + TAB_RIGHT_RESERVE + lock_w + count_w <= width + 0.5
}

/// Where a title-row strip whose pills take `span` DIPs ends when its room ends at `end`: a
/// strip that would leave less than `TAB_HANDLE_W` free ends that much sooner (and scrolls), so
/// a fence whose tabs fill the title row can still be moved by it. The tabs took every press
/// there, and the 8 DIPs before the chevron were all that moved the fence (feedback #286 point
/// 7). A strip that leaves the handle by itself, and a row too narrow for one tab beside the
/// handle, end where they did.
pub(super) fn strip_end_with_handle(end: f32, span: f32) -> f32 {
    let room = end - TAB_LEFT - TAB_HANDLE_W;
    if span > room + 0.5 && room >= TAB_MIN_W {
        end - TAB_HANDLE_W
    } else {
        end
    }
}

/// Length (DIPs) of a strip of pills at their `natural` widths, `TAB_GAP` apart, with the
/// phantom gap (slot, length) of a merge included.
pub(super) fn tab_strip_span(natural: &[f32], gap: Option<(usize, f32)>) -> f32 {
    let n = natural.len() + gap.is_some() as usize;
    natural.iter().sum::<f32>()
        + gap.map_or(0.0, |(_, len)| len)
        + TAB_GAP * n.saturating_sub(1) as f32
}

/// A title-row strip wider than its room: the pills keep their natural widths from `TAB_LEFT`
/// and the strip is moved `scroll` DIPs to the left. One (x, w) per entry of `natural`.
pub(super) fn tab_strip_scrolled(
    natural: &[f32],
    gap: Option<(usize, f32)>,
    scroll: f32,
) -> Vec<(f32, f32)> {
    let mut x = TAB_LEFT - scroll;
    let mut rects = Vec::with_capacity(natural.len());
    for (i, w) in natural.iter().enumerate() {
        if let Some((g, len)) = gap
            && g == i
        {
            x += len + TAB_GAP;
        }
        rects.push((x, *w));
        x += w + TAB_GAP;
    }
    rects
}

/// The scroll offset nearest `scroll` that shows the pill at `x` (DIPs from the strip start,
/// unscrolled), `w` wide, in `room` DIPs with `TAB_SCROLL_MARGIN` beside it, so it stays clear
/// of the fades and a bit of its neighbour shows; centred when the room is too narrow for both
/// margins. Clamped to [0, `max`], where the strip's own ends need no margin.
pub(super) fn scroll_to_show(scroll: f32, x: f32, w: f32, room: f32, max: f32) -> f32 {
    let m = TAB_SCROLL_MARGIN;
    let s = if w + 2.0 * m > room {
        x - (room - w) / 2.0
    } else {
        scroll.max(x + w + m - room).min(x - m)
    };
    s.clamp(0.0, max.max(0.0))
}

/// How far a strip of tabs `widths` long, one after the other, is scrolled in `room` DIPs: from
/// `scroll` just far enough to show the tab `active` whole (`scroll_to_show`), and within its
/// ends. None: no tab is followed (a drag along the strip scrolls it).
pub(super) fn strip_scroll_for(
    widths: &[f32],
    gap: Option<(usize, f32)>,
    scroll: f32,
    room: f32,
    active: Option<usize>,
) -> f32 {
    let max = (tab_strip_span(widths, gap) - room).max(0.0);
    let scroll = scroll.clamp(0.0, max);
    let unscrolled = tab_strip_scrolled(widths, gap, 0.0);
    match active.and_then(|i| unscrolled.get(i)) {
        Some(&(x, w)) => scroll_to_show(scroll, x - TAB_LEFT, w, room, max),
        None => scroll,
    }
}

/// The hover may switch to the tab `i` of a strip that scrolls (`strip_scroll_for`), with the
/// pointer `at` DIPs from its start, unless the switches would run on from tab to tab under a
/// pointer that rests. A switch scrolls the strip: a cut-off tab whose switch would bring another
/// tab under the pointer takes a click or the wheel only, and so does every tab that a scroll has
/// `brought` there, until the pointer leaves it: on its way from the tab just shown to that
/// tab's icons it would switch once more.
pub(super) fn hover_switch_ends_here(
    widths: &[f32],
    (scroll, room): (f32, f32),
    i: usize,
    at: f32,
    brought: bool,
) -> bool {
    let from_start = |scroll| {
        let rects = tab_strip_scrolled(widths, None, scroll).into_iter();
        rects.map(|(x, w)| (x - TAB_LEFT, w))
    };
    let whole = from_start(scroll)
        .nth(i)
        .is_some_and(|(x, w)| x >= -0.5 && x + w <= room + 0.5);
    let to = strip_scroll_for(widths, None, scroll, room, Some(i));
    let after = from_start(to).position(|(x, w)| at >= x && at < x + w);
    !brought && (whole || after.is_none_or(|under| under == i))
}

/// The tab `under` a pointer that rests on the strip takes no hover until the pointer has left
/// it: a switch `scrolled` the strip and brought it there, or the wheel, Ctrl+Tab or a menu now
/// shows another tab, `active`. A hand on the wheel moves the pointer by a pixel, and the hover
/// took each of its switches back (GitHub #374). A pointer that is on another tab than at its
/// last move (`came_to`) is on its way, along the tabs: it comes to that tab now.
pub(super) fn hover_waits(
    scrolled: bool,
    came_to: Option<usize>,
    under: Option<usize>,
    active: usize,
) -> bool {
    scrolled || (under == came_to && under != Some(active))
}

/// The wheel switched a tab while the pointer was on strip index `at_wheel`, and the pointer is
/// on `now`, `moved` pixels from there. The move must not switch the tab while the pointer is
/// still on the same tab, or no further than the `slop` of a hand that shakes (on the line
/// between two tabs, or in the gap there).
pub(super) fn wheel_holds_tab_hover(
    at_wheel: Option<usize>,
    now: Option<usize>,
    moved: (i32, i32),
    slop: (i32, i32),
) -> bool {
    let shaking = moved.0.abs() <= slop.0 && moved.1.abs() <= slop.1;
    shaking || (at_wheel.is_some() && at_wheel == now)
}

impl FenceViewState {
    /// The pointer moved, onto `tab` or off the tabs (None). Keeps the short hover wait while it is
    /// on the tabs and for `TAB_HOVER_NEXT_KEEP` after it left them.
    pub(super) fn note_tab_strip_pointer(&mut self, tab: Option<usize>) {
        // The pointer has left the tab it rested on, and not only because the pills are still
        // sliding there.
        if let Some(((x, y), under)) = self.hover_held {
            let pt = window::cursor_pos();
            let moved = (pt.x - x, pt.y - y);
            if !wheel_holds_tab_hover(under, tab, moved, window::drag_threshold()) {
                self.hover_held = None;
            }
        }
        let on_tab = tab.is_some();
        if !self.tab_hover_quick {
            return;
        }
        match (on_tab, self.tab_strip_left) {
            (true, Some(left)) => {
                self.tab_strip_left = None;
                if left.elapsed() > TAB_HOVER_NEXT_KEEP {
                    tracing::debug!("tab hover: off the tabs too long, the full wait again");
                    self.tab_hover_quick = false;
                }
            }
            (false, None) => self.tab_strip_left = Some(Instant::now()),
            _ => {}
        }
    }

    /// A tab was switched: the one under the pointer now may be one that the pointer did not come
    /// to, or that was just left (`hover_waits`).
    pub(super) fn hold_hover(&mut self, scrolled: bool) {
        let pt = window::cursor_pos();
        let c = window::screen_to_client(self.hwnd, pt);
        let at = self.tab_axis(c.x, c.y);
        let under = (self.tab_rects().iter()).position(|(x, w)| at >= *x && at < x + w);
        if hover_waits(scrolled, self.tab_hover, under, self.active_index()) {
            let on_strip = self.tab_hover.is_some() || under.is_none();
            self.hover_held = on_strip.then_some(((pt.x, pt.y), under));
            tracing::debug!(
                scrolled,
                under,
                active = self.active_index(),
                held = self.hover_held.is_some(),
                "tab hover: the tab under the resting pointer waits until the pointer has left it"
            );
        }
    }

    /// Tab switch, Fluent Direct Exit / Entrance for a content swap: the old content stays on
    /// its panel and fades out (83 ms linear) while a second panel — which every later redraw
    /// addresses — fades in (83 ms) and slides 24 DIP from the side of the new tab (167 ms
    /// decelerate). `dir` = +1 when the new tab lies to the right of the old one. The panel is
    /// drawn once right away so it never shows stale pixels; `set_items` redraws it next. A
    /// switch that lands while the previous swap is still moving continues from the current
    /// state: the half-faded page keeps fading from its current opacity (its slide finishes
    /// under the fade) and the new page starts as usual — nothing pops to rest first. With the
    /// tabs in the left column the page slides from above / below instead.
    pub(super) fn begin_content_swap(&mut self, dir: i8) {
        if self.outgoing.len() >= 2 {
            // Third switch inside 167 ms: the oldest page is (nearly) transparent, park it so
            // live panels stay bounded at one content + two outgoing.
            let oldest = self.outgoing.remove(0);
            self.park_panel(oldest);
        }
        let mut incoming = match self
            .spares
            .pop()
            .map(Ok)
            .unwrap_or_else(|| Panel::new(&self.stack))
        {
            Ok(p) => p,
            Err(e) => {
                tracing::warn!(error = %e, "spare content panel");
                return;
            }
        };
        let (cw, ch) = self.content_panel.size_px();
        if incoming.resize(cw, ch).is_err() {
            return;
        }
        let (left, top) = (self.content_x as f32, self.content_y as f32);
        let slide = dir.signum() as f32 * TAB_SLIDE_DIP * self.scale();
        if self.tabs_on_rail() {
            incoming.visual.set_offset(left, top + slide, 0.0);
        } else {
            incoming.visual.set_offset(left + slide, top, 0.0);
        }
        // Not from 0: the first frame after the click or the key shows the new page.
        incoming.visual.set_opacity(motion::FADE_IN_FIRST);
        incoming.visual.set_visible(true);
        self.content_layer
            .children()
            .insert_at_top(&incoming.visual);
        let outgoing = std::mem::replace(&mut self.content_panel, incoming);
        let (o, n) = (outgoing.visual.clone(), self.content_panel.visual.clone());
        self.outgoing.push(outgoing);
        self.swap_gen += 1;
        self.swap_deadline =
            Some(Instant::now() + Duration::from_millis(COMPOSITION_FINISH_MS as u64));
        window::set_timer(self.hwnd, TIMER_CONTENT_FINISH, COMPOSITION_FINISH_MS);
        let motion = self.motion.clone();
        let done = self.poster(WM_APP_TAB_SWAP_DONE, self.swap_gen);
        let started = motion.batch(
            || {
                motion.fade_to(&o, 0.0, motion::FASTER, Curve::Linear)?;
                motion.fade_to(&n, 1.0, motion::FASTER, Curve::Linear)?;
                motion.move_to(&n, left, top, motion::FAST, Curve::Decelerate)
            },
            done,
        );
        if let Err(e) = started {
            // No completion will come: rest the panels now rather than leaving the new content
            // transparent and offset.
            tracing::warn!(error = %e, "tab swap batch failed; snapping");
            self.finish_content_swap_now();
        }
        let _ = self.redraw_content();
    }

    /// A content swap would be seen: the fence is open and at rest, on screen, animations on.
    pub(super) fn content_swap_shows(&self) -> bool {
        !self.rolled_up
            && !self.height_animating()
            && self.motion.enabled()
            && desktop::is_visible(self.hwnd)
    }

    /// Ends the content swaps at once: every outgoing panel is parked as a spare and the new
    /// panel rests at its final place. Called on completion (of the newest swap; older
    /// batches use the same durations, so they have finished by then), and by anything that
    /// re-lays the panels out or rolls the fence while a swap is still moving.
    pub(super) fn finish_content_swap_now(&mut self) {
        window::kill_timer(self.hwnd, TIMER_CONTENT_FINISH);
        self.swap_deadline = None;
        if self.outgoing.is_empty() {
            return;
        }
        for o in std::mem::take(&mut self.outgoing) {
            self.park_panel(o);
        }
        let n = &self.content_panel.visual;
        let _ = self.motion.stop(n, Prop::Opacity);
        let _ = self.motion.stop(n, Prop::Offset);
        n.set_opacity(1.0);
        n.set_offset(self.content_x as f32, self.content_y as f32, 0.0);
    }

    /// Takes an outgoing panel out of the tree and keeps it (at most two) for the next swap.
    pub(super) fn park_panel(&mut self, mut o: Panel) {
        let _ = self.motion.stop(&o.visual, Prop::Opacity);
        let _ = self.motion.stop(&o.visual, Prop::Offset);
        self.content_layer.children().remove(&o.visual);
        o.visual.set_opacity(1.0);
        o.visual.set_visible(false);
        if self.spares.len() < 2 {
            // Free its pixels until the next swap sizes and draws it again.
            let _ = o.resize(1, 1);
            self.spares.push(o);
        }
    }

    /// Esc / right button while a tab is dragged along the strip or a torn-off window is being
    /// dragged: puts the tab back (the strip slides to its original order) or hands the torn-off
    /// fence back to the App. The caller releases the capture and pushes the commands with no
    /// borrow held. Returns None when neither drag is running.
    pub(super) fn cancel_tab_or_remote_drag(&mut self) -> Option<DragCancel> {
        if self.tab_drag.is_some() {
            let now = Instant::now();
            let prev: Vec<(FenceId, f32)> = self
                .tabs
                .iter()
                .map(|t| t.id)
                .zip(self.tab_draw_xs(now))
                .collect();
            let td = self.tab_drag.take()?;
            if td.index < self.tabs.len() {
                let t = self.tabs.remove(td.index);
                self.tabs.insert(td.start_index.min(self.tabs.len()), t);
            }
            self.pressed = None;
            self.press_inside = false;
            self.tab_hover = None;
            self.hide_tip();
            // The released pill slides from under the pointer back into its original slot along
            // with the neighbours it had displaced.
            self.sync_tab_slides(&prev, now);
            let _ = self.redraw_chrome_only();
            return Some(DragCancel::Tab);
        }
        if self.detach_pending {
            self.detach_pending = false;
            self.detach_cancelled = true;
            return Some(DragCancel::Tab);
        }
        self.merge_carry(false);
        let rd = self.remote_drag.take()?;
        self.detach_pending = false;
        Some(match rd.origin {
            WindowDragOrigin::Tab(change) => DragCancel::Remote {
                change,
                hinted: rd.merge_target != 0,
            },
            WindowDragOrigin::Caption { rect, .. } => DragCancel::Window {
                hwnd: rd.hwnd,
                rect,
                hinted: rd.merge_target != 0,
                group: rd.group,
            },
        })
    }

    /// Tab header rects (x, w) in DIPs along the strip; empty unless there are 2+ tabs. In the
    /// title row x is the window x and the natural width is the caption + 16 padding, clamped
    /// to [48, 160]; in the left column (`tabs_on_rail`) x is the window y and every row is
    /// `RAIL_ROW_H` tall. A title row too narrow for its tabs scrolls (`tab_scroll`); a column
    /// too short shrinks every tab proportionally.
    pub(super) fn tab_rects(&self) -> Vec<(f32, f32)> {
        self.tab_rects_with_gap(self.merge_gap)
    }

    /// `tab_rects` with an explicit insertion gap (`tab_strip_rects`): pure arithmetic over the
    /// cached natural widths, so it is cheap enough for every pointer move of a merge drag.
    pub(super) fn tab_rects_with_gap(&self, gap: Option<usize>) -> Vec<(f32, f32)> {
        if self.tabs.len() < 2 {
            return Vec::new();
        }
        let (start, end) = self.tab_strip_bounds();
        let natural = self.tab_natural_widths();
        if self.tabs_on_rail() {
            // The column fills from its top (标题对齐 may move the rows down, below). A merge
            // opens one row there.
            // Rows at the end of a column that rests at the fence's bottom edge follow that
            // edge while the fence collapses or expands (`rail_end_lift`).
            let lift = self.rail_end_lift();
            let shift = start - TAB_LEFT - lift;
            let room = (end - start).max(0.0);
            // The rows shrink as far as a caption needs (`RAIL_ROW_MIN`). A column still too
            // short for them (the fence cannot grow, or was sized shorter by hand) scrolls
            // like a title row, just far enough to show the active tab whole; squeezed
            // further, the captions ran into each other.
            let least = vec![RAIL_ROW_MIN; natural.len()];
            let phantom = gap.map(|g| (g, RAIL_ROW_MIN));
            let span = tab_strip_span(&least, phantom);
            if span > room + 0.5 {
                let before = self.tab_scroll.get();
                let scroll =
                    strip_scroll_for(&least, phantom, before, room, self.strip_follows_tab());
                if (scroll - before).abs() > 0.5 {
                    tracing::debug!(
                        fence = %self.fence_id,
                        from = before,
                        to = scroll,
                        room,
                        max = span - room,
                        active = self.active_index(),
                        "tab column scroll: active tab kept in view, or the scroll clamped to the room"
                    );
                }
                self.tab_scroll.set(scroll);
                return tab_strip_scrolled(&least, phantom, scroll)
                    .into_iter()
                    .map(|(y, h)| (y + shift, h))
                    .collect();
            }
            self.tab_scroll.set(0.0);
            // 标题对齐 moves the rows along the column as it moves a title row's strip (feedback
            // #192): centred on the column, or at its end. Measured without the merge gap, so
            // opening it never moves the slots under the pointer; a column that collapses takes
            // its rows back to its top as it rolls up.
            let shift = shift
                + match self.behavior.title_align.get() {
                    pecofence_core::TitleAlign::Left => 0.0,
                    align => {
                        let resting = tab_strip_rects_with(&natural, None, room);
                        let span = resting.last().map_or(0.0, |(y, h)| y + h - TAB_LEFT);
                        let gapped = tab_strip_span(&natural, gap.map(|g| (g, RAIL_ROW_H)));
                        let len = self.chrome_panel.size_px().1 as f32 / self.scale();
                        rail_align_shift(
                            align,
                            len,
                            (start, end),
                            (span, gapped),
                            // Rows that follow the bottom edge stay at the column's end.
                            if self.rail_chevron_first() {
                                0.0
                            } else {
                                self.roll_t.value_at(Instant::now())
                            },
                        )
                    }
                };
            return tab_strip_rects_with(&natural, gap.map(|g| (g, RAIL_ROW_H)), room)
                .into_iter()
                .map(|(y, h)| (y + shift, h))
                .collect();
        }
        let available = (end - TAB_LEFT).max(0.0);
        let phantom = gap.map(|g| (g, TAB_MERGE_GAP_W));
        let span = tab_strip_span(&natural, phantom);
        if span > available + 0.5 {
            // Wider than its room: the pills keep their widths and the strip scrolls, just far
            // enough to show the active tab whole, so a wheel notch or Ctrl+Tab brings the next
            // one in. While a tab is dragged along it or a fence over it, only the pointer at
            // its ends scrolls it (`tab_strip_autoscroll`).
            let before = self.tab_scroll.get();
            let scroll = strip_scroll_for(
                &natural,
                phantom,
                before,
                available,
                self.strip_follows_tab(),
            );
            if (scroll - before).abs() > 0.5 {
                tracing::debug!(
                    fence = %self.fence_id,
                    from = before,
                    to = scroll,
                    room = available,
                    max = span - available,
                    active = self.active_index(),
                    "tab strip scroll: active tab kept in view, or the scroll clamped to the room"
                );
            }
            self.tab_scroll.set(scroll);
            return tab_strip_scrolled(&natural, phantom, scroll);
        }
        self.tab_scroll.set(0.0);
        // 标题对齐 moves the strip as a whole. The offset is measured without the merge gap, so
        // opening the gap never shifts the slots under the pointer; the gap squeezes the pills
        // into the room before the chevron zone instead.
        let shift = match self.behavior.title_align.get() {
            pecofence_core::TitleAlign::Left => 0.0,
            align => {
                let resting = tab_strip_rects(&natural, None, available);
                let span = resting.last().map_or(0.0, |(x, w)| x + w - TAB_LEFT);
                let width = self.row_w_px() as f32 / self.scale();
                pecofence_render::fence_chrome::aligned_x(align, width, TAB_LEFT, end, span)
                    - TAB_LEFT
            }
        };
        tab_strip_rects(&natural, gap, available - shift)
            .into_iter()
            .map(|(x, w)| (x + shift, w))
            .collect()
    }

    /// The tab a scrolled strip is kept on: the shown one, or none while a tab is dragged along
    /// the strip or a fence over it.
    fn strip_follows_tab(&self) -> Option<usize> {
        (self.tab_drag.as_ref().is_none_or(|d| !d.moved) && self.merge_gap.is_none())
            .then(|| self.active_index())
    }

    /// Start and end of the strip, in DIPs along it.
    fn tab_strip_bounds(&self) -> (f32, f32) {
        if self.tabs_on_rail() {
            // Under the free strip at the top, above the room the collapse chevron takes (a
            // column the fence is collapsed to has no chevron); the other way round when the
            // chevron sits above the rows.
            let (top, bottom) = self.rail_rooms();
            return (top, (self.rail_len() - bottom).max(top));
        }
        let width = self.row_w_px() as f32 / self.scale();
        // Rolled: the item count sits before the chevron; the strip must end before it. The
        // target state, so the pills slide there during the roll (`start_roll_anim`).
        // With the count and chevron hidden the strip runs on to the right padding, the same
        // end its clip uses; otherwise the next tab lands whole under a resting pointer after
        // each hover switch, and the switches run on to the last tab.
        // A locked fence keeps the lock glyph's slot before the chevron's place clear, with
        // the chevron hidden too, and a row with a tab of icons the view button's place, which
        // the rolled count takes.
        let (lock_w, view_w) = (self.deco.lock_w(), self.row_deco().view_w());
        let reserve = if self.behavior.hide_count_and_chevron.get() {
            if lock_w > 0.0 {
                TAB_RIGHT_RESERVE + lock_w
            } else {
                TAB_LEFT
            }
        } else if self.roll_target() && self.tabs_leave_count_room() {
            TAB_RIGHT_RESERVE
                + lock_w
                + pecofence_render::fence_chrome::header_count_width(
                    width - lock_w,
                    self.tabs.len(),
                    self.deco.title_x(),
                    self.rolled_count_room(),
                )
                .max(view_w)
        } else {
            TAB_RIGHT_RESERVE + lock_w + view_w
        };
        let end = (width - reserve).max(TAB_LEFT);
        // Without the merge gap, so that a fence dragged over the strip does not move its end.
        let span = tab_strip_span(&self.tab_natural_widths(), None);
        (TAB_LEFT, strip_end_with_handle(end, span))
    }

    /// Where a title-row strip that scrolls is cut (DIPs) and how far its pills reach; None
    /// while the strip fits.
    pub(super) fn tab_strip_clip(&self) -> Option<StripClip> {
        if self.tabs_on_rail() {
            // A left tab column that scrolls: the same, down the column.
            let (start, end) = self.tab_strip_bounds();
            let least = vec![RAIL_ROW_MIN; self.tabs.len()];
            let phantom = self.merge_gap.map(|g| (g, RAIL_ROW_MIN));
            let max = tab_strip_span(&least, phantom) - (end - start).max(0.0);
            if max <= 0.5 {
                return None;
            }
            let scroll = self.tab_scroll.get();
            return Some(StripClip {
                left: start,
                right: end,
                rest_right: end,
                content_right: end + max - scroll,
                fade_left: scroll > 0.5,
            });
        }
        if !self.title_row_strip() {
            return None;
        }
        let (start, end) = self.tab_strip_bounds();
        let phantom = self.merge_gap.map(|g| (g, TAB_MERGE_GAP_W));
        let max = tab_strip_span(&self.tab_natural_widths(), phantom) - (end - start).max(0.0);
        if max <= 0.5 {
            return None;
        }
        let scroll = self.tab_scroll.get();
        let width = self.row_w_px() as f32 / self.scale();
        // A strip without a chevron ends at `end` at rest too: the right padding or, in a full
        // row, the handle before it (`strip_end_with_handle`). A locked fence's strip never
        // runs on under the lock glyph's slot.
        let rest_right = if self.behavior.hide_count_and_chevron.get() {
            end
        } else if self.locked {
            (width - TAB_RIGHT_RESERVE - self.deco.lock_w()).max(end)
        } else {
            (width - TAB_LEFT).max(end)
        };
        Some(StripClip {
            left: start,
            right: end,
            rest_right,
            content_right: end + max - scroll,
            fade_left: scroll > 0.5,
        })
    }

    /// Where the rows of the left tab column end (DIPs down the window): the last row's end,
    /// or the end of the part in view when the column scrolls. The chevron and the lock glyph
    /// sit under it.
    pub(super) fn rail_rows_end(&self) -> f32 {
        let end = self
            .tab_rects()
            .iter()
            .map(|(y, h)| y + h)
            .fold(0.0, f32::max);
        self.tab_strip_clip()
            .map_or(end, |clip| end.min(clip.right))
    }

    /// The rolled item count has room beside the tabs (`strip_leaves_count_room`), measured on
    /// the width the fence opens to: the same answer while a row as wide as it needs
    /// (`rollUp.compactRolled`) gets narrower. True without a title-row strip.
    pub(super) fn tabs_leave_count_room(&self) -> bool {
        if !self.title_row_strip() {
            return true;
        }
        strip_leaves_count_room(
            tab_strip_span(&self.tab_natural_widths(), None) + TAB_HANDLE_W,
            self.expanded_w_px as f32 / self.scale(),
            self.deco.lock_w(),
            self.rolled_count_room(),
        )
    }

    /// The tabs stack in a column on the left (标签栏位置 → 左侧, two or more tabs).
    pub(super) fn tabs_on_rail(&self) -> bool {
        self.tabs.len() > 1 && self.behavior.tab_bar.get() == pecofence_core::TabBar::Left
    }

    /// The title row holds the tab strip (two or more tabs along the top) instead of a title.
    pub(super) fn title_row_strip(&self) -> bool {
        self.tabs.len() > 1 && !self.tabs_on_rail()
    }

    /// Width of the tab column in DIPs (0 without one), as measured by `sync_rail`.
    pub(super) fn rail_w(&self) -> f32 {
        if self.tabs_on_rail() {
            self.rail_dip
        } else {
            0.0
        }
    }

    /// The column's width for the current tabs: the longest caption (semibold, as the shown
    /// tab draws it) with its row's insets, a colour dot's and a folder glyph's room, 96 to 160
    /// DIPs and at most 45 % of the expanded fence, so the items keep their room.
    pub(super) fn measure_rail_w(&self) -> f32 {
        if !self.tabs_on_rail() {
            return 0.0;
        }
        let widest = self
            .tabs
            .iter()
            .map(|t| {
                pecofence_render::text::measure_width(
                    &t.title,
                    &self.chrome.tab_format(t.title_size),
                )
            })
            .fold(0.0, f32::max);
        let dot = if self.tabs.iter().any(|t| t.color.is_some()) {
            TAB_RAIL_DOT_ROOM
        } else {
            0.0
        };
        let glyph = pecofence_render::fence_chrome::tab_glyphs_w(
            self.tabs.iter().any(|t| t.folder_icon),
            self.tabs.iter().any(|t| t.desktop_icon),
        );
        let room = TAB_RAIL_TEXT_ROOM + RAIL_ROW_INSET + RAIL_ROW_RIGHT;
        let fence = self.expanded_w_px as f32 / self.scale();
        (widest + dot + glyph + room)
            .clamp(TAB_RAIL_MIN_W, TAB_RAIL_MAX_W)
            .min((fence * 0.45).max(TAB_RAIL_MIN_W))
            .round()
    }

    /// Height above the content of the open fence at rest: the title row, or nothing beside a
    /// left tab column (the column is the fence's title bar) and in a fence without a title
    /// row (`rowless`). What the fence's height is fitted with.
    pub(super) fn open_head_px(&self) -> i32 {
        if self.tabs_on_rail() || self.rowless() {
            0
        } else {
            self.title_h_px()
        }
    }

    /// Height above the content now: `open_head_px`, and the title row of a fence without
    /// one while that row is out over the open fence (its title is being renamed, a fence is
    /// dragged over it to merge, 筛选): the content stands under it for that time.
    pub(super) fn head_px(&self) -> i32 {
        if self.roll_target() {
            self.open_head_px()
        } else if self.rowless() && self.title_visible_target() {
            self.title_h_px()
        } else {
            self.open_head_px() + self.filter_head_px()
        }
    }

    /// Height of the row that 筛选 takes above the content of the open fence where there is no
    /// title row for its box and its tag: beside a left tab column and with 「不显示」. Without
    /// one of its own the box lay over the first tab and the first icons.
    pub(super) fn filter_head_px(&self) -> i32 {
        if self.filter_row() && self.tabs_on_rail() {
            self.rail_row_drop_px() + self.title_h_px()
        } else if self.filter_row() && self.rowless() {
            self.title_h_px()
        } else {
            0
        }
    }

    /// How far under the window's top edge the title row that 筛选 has beside a left tab column
    /// starts: the box, in its middle, stands on one line with the first tab (`RAIL_MIDDLE`).
    pub(super) fn rail_row_drop_px(&self) -> i32 {
        let middle = (pecofence_render::fence_chrome::RAIL_MIDDLE * self.scale()).round() as i32;
        (middle - self.title_h_px() / 2).max(0)
    }

    /// The title row stands along the window's bottom edge and the content above it: a 向上展开
    /// fence that keeps its bottom edge (`row_bottom`: it opened upward), so the row stays
    /// under the pointer while the fence opens and rolls back. A left tab column is the title
    /// bar of its fence and 像桌面一样排列 has no row: nothing changes for them. The switch is
    /// asked as well: a fence saved by 0.5.6 can keep its bottom edge with the switch off.
    pub(super) fn title_below(&self) -> bool {
        self.row_bottom && self.expand_upward && !self.tabs_on_rail() && !self.bare()
    }

    /// y of the title row's top edge in the window (device px), as the chrome was last laid
    /// out: 0, or the row's height above the lower edge (`title_below`). What the painter
    /// shifts the row by and what the row's hit tests subtract.
    pub(super) fn row_top_px(&self) -> i32 {
        row_top_in(
            self.title_below(),
            self.chrome_panel.size_px().1,
            self.title_h_px(),
        )
    }

    /// `y_px` of the window as the title row's hit tests take it, which are written for a row
    /// that starts at y 0.
    pub(super) fn row_y(&self, y_px: i32) -> i32 {
        y_px - self.row_top_px()
    }

    /// `y_px` of the window lies in the title row's lines. Above the window too where the row
    /// is at the top (a captured pointer), as that test always had it.
    pub(super) fn row_holds_y(&self, y_px: i32) -> bool {
        let y = self.row_y(y_px);
        y < self.row_h_px() && (y >= 0 || !self.title_below())
    }

    /// y of the content panel in the window: under the title row, or at the window's top edge
    /// where the row is at the bottom or there is none above the content (`head_px` is the
    /// height the row takes in both places).
    pub(super) fn content_top_px(&self) -> i32 {
        if self.title_below() {
            0
        } else {
            self.head_px()
        }
    }

    /// The window point lies in the title row at the bottom (`title_below`), which the content
    /// panel's frozen surface reaches under while a height animation runs: no content there.
    pub(super) fn in_row_below(&self, y_px: i32) -> bool {
        self.title_below() && y_px >= self.chrome_panel.size_px().1 - self.head_px()
    }

    /// Height of the title row's place in the window now (hit tests): the row's,
    /// or nothing where the window has none (`row_gone`). A left tab column is asked apart.
    pub(super) fn row_h_px(&self) -> i32 {
        if self.strip_shows() {
            // All of the strip answers as the title row of a rolled fence.
            self.chrome_panel.size_px().1
        } else if self.row_gone() {
            0
        } else {
            self.title_h_px()
        }
    }

    /// The content stands where `head_px` says: called where the title row of a fence without
    /// one comes out or goes (`rowless`), and where 「不显示」 or the tabs change. A rolled-up
    /// fence and one whose height is moving are laid out when they land.
    pub(super) fn sync_head(&mut self) {
        let head = self.head_px();
        let (w, h) = self.chrome_panel.size_px();
        // Where the row is at the bottom the content's place says nothing of the row's height:
        // its height does.
        let stands = self.content_y == self.content_top_px()
            && self.content_panel.size_px().1 == (h - head).max(1);
        if stands || self.rolled_up || self.height_animating() {
            return;
        }
        tracing::debug!(
            fence = %self.fence_id,
            from = self.content_y,
            to = head,
            rowless = self.rowless(),
            renaming = self.title_renaming,
            merge_hint = self.merge_hint,
            filter = self.filter_row(),
            "content moves: the title row above it came or went"
        );
        if let Err(e) = self.layout_panels(w, h).and_then(|_| self.redraw()) {
            tracing::error!(error = %e, "layout after the title row changed failed");
        }
    }

    /// Window height (device px) of a rolled fence: its title row, its strip (docked), or (tabs
    /// on the left) the column collapsed to fit every tab, at most the expanded height.
    pub(super) fn rolled_h_px(&self) -> i32 {
        if self.dock.is_some() {
            self.strip_px().1
        } else if self.tabs_on_rail() {
            self.rail_rows_height_px(RAIL_COLLAPSED_BOTTOM)
                .min(self.expanded_h_px)
                .max(self.title_h_px())
        } else {
            self.title_h_px()
        }
    }

    /// Room above the first and under the last row of the left tab column (DIPs): the free
    /// strip and the chevron's room, the other way round when the chevron sits above the rows
    /// (`rail_chevron_first`), and the free strip on both sides once the fence is collapsed to
    /// the column (it has no chevron then).
    fn rail_rooms(&self) -> (f32, f32) {
        if self.column_collapsed {
            (RAIL_TOP, RAIL_COLLAPSED_BOTTOM)
        } else if self.rail_chevron_first() {
            (RAIL_BOTTOM, RAIL_TOP)
        } else {
            (RAIL_TOP, RAIL_BOTTOM)
        }
    }

    /// The column's collapse chevron sits above its rows: the rows stand at the column's end
    /// (标题对齐 → 靠右) and the column rests at the fence's bottom edge (向上展开, opened
    /// upward). Collapsed, that column ends 8 DIPs under its last row; with the chevron's room
    /// (44 DIPs) under the rows of the open column they stood 36 DIPs higher there, and a
    /// pointer that had clicked a tab was on the chevron afterwards (GitHub #269).
    pub(super) fn rail_chevron_first(&self) -> bool {
        self.tabs_on_rail()
            && self.row_bottom
            && self.behavior.title_align.get() == pecofence_core::TitleAlign::Right
    }

    /// How far the rows of such a column (`rail_chevron_first`) stand above their place in
    /// the open column while the fence collapses or expands (DIPs): they are laid out in the
    /// open column (`rail_len`) and the window's top edge is the one that moves, so they stay
    /// with the bottom edge. 0 at rest.
    fn rail_end_lift(&self) -> f32 {
        if !self.rail_chevron_first() {
            return 0.0;
        }
        let h = self.chrome_panel.size_px().1.max(0) as f32 / self.scale();
        (self.rail_len() - h).max(0.0)
    }

    /// Where the first row of a column whose chevron sits above its rows starts (DIPs down the
    /// window), or where the part in view starts when the column scrolls; None for a column
    /// with the chevron under its rows.
    pub(super) fn rail_rows_start(&self) -> Option<f32> {
        if !self.rail_chevron_first() {
            return None;
        }
        let start = self
            .tab_rects()
            .iter()
            .map(|(y, _)| *y)
            .fold(f32::MAX, f32::min);
        Some(
            self.tab_strip_clip()
                .map_or(start, |clip| start.max(clip.left)),
        )
    }

    /// Window width (device px) of a rolled fence: its expanded width, the left column's, or
    /// with `rollUp.compactRolled` the width its title row needs.
    pub(super) fn rolled_w_px(&self) -> i32 {
        if self.dock.is_some() {
            self.strip_px().0
        } else if self.tabs_on_rail() {
            self.rail_px()
        } else if self.compacts() {
            self.compact_w_px()
        } else {
            self.expanded_w_px
        }
    }

    /// The window is narrower than the fence it opens to: collapsed to its left tab column, or
    /// rolled to the width of its title row.
    pub(super) fn narrowed(&self) -> bool {
        self.column_collapsed || self.compact_collapsed || self.strip_shows()
    }

    /// `rollUp.compactRolled` applies: rolled up, the title row (no left tab column) is only as
    /// wide as it needs (GitHub #242).
    pub(super) fn compacts(&self) -> bool {
        self.behavior.compact_rolled.get()
            && !self.tabs_on_rail()
            && self.dock.is_none()
            && !self.compact_hold
    }

    /// Width (device px) of a rolled title row that shows all of it: the name (or the time of a
    /// clock) with its glyphs, or every tab at its natural width and the handle after them
    /// (`strip_end_with_handle`), then the item count, the lock glyph and the chevron where they
    /// show; never wider than the fence opens to.
    pub(super) fn compact_w_px(&self) -> i32 {
        let hide = self.behavior.hide_count_and_chevron.get();
        let count = if hide || !self.shows_rolled_count() {
            0.0
        } else {
            self.rolled_count_room()
        };
        let lock = self.deco.lock_w();
        // The count stands in the view button's place, which is kept without one too.
        let count_or_view = count.max(self.row_deco().view_w());
        let dip = if self.tabs.len() > 1 {
            let span = tab_strip_span(&self.tab_natural_widths(), None);
            let end = if hide && lock == 0.0 {
                TAB_LEFT
            } else {
                TAB_RIGHT_RESERVE + lock + count_or_view
            };
            TAB_LEFT + span + TAB_HANDLE_W + end
        } else {
            // A clock's rolled row shows the time, a plugin's its caption: measured here before
            // a roll-up has started too, so the width does not jump when it lands.
            let title = self
                .caption_when_rolled()
                .unwrap_or_else(|| self.title.clone());
            let row = self.chrome.lone_title_width(
                &title,
                self.title_count.as_deref(),
                self.style.title_size,
                self.deco,
            );
            // A filter that stays has its tag in the row; it carries the count.
            let row = match self.filter_tag_ref() {
                Some(tag) => {
                    let end = self.deco.end_w() + count_or_view;
                    self.chrome.row_with_tag(row, end, tag)
                }
                None => row,
            };
            // The count shows only where the row keeps 64 DIPs for the name and 44 for the
            // chevron beside it (`header_count_width`).
            if count > 0.0 {
                row.max(self.deco.title_x() + 64.0 + 44.0 + lock) + count_or_view
            } else {
                row + count_or_view
            }
        };
        ((dip * self.scale()).ceil() as i32).clamp(1, self.expanded_w_px.max(1))
    }

    /// `rail_w` in device pixels: where the content starts once laid out (`content_x`).
    pub(super) fn rail_px(&self) -> i32 {
        (self.rail_w() * self.scale()).round() as i32
    }

    /// Height of the tab column in DIPs: the window's. While the fence collapses or expands
    /// the content keeps its expanded size, and so do the tab rows (only the chevron under them
    /// follows the moving bottom edge).
    fn rail_len(&self) -> f32 {
        let h = self.chrome_panel.size_px().1;
        let px = if self.roll_anim.is_some() {
            h.max(self.content_size_px().1)
        } else {
            h
        };
        px.max(0) as f32 / self.scale()
    }

    /// Where a client-pixel point lies along the strip, in DIPs (x in the title row, y in the
    /// left column).
    pub(super) fn tab_axis(&self, x_px: i32, y_px: i32) -> f32 {
        let along = if self.tabs_on_rail() { y_px } else { x_px };
        along as f32 / self.scale()
    }

    /// The tab column appeared, went away or changed width (tabs merged or split off, renamed,
    /// 标签栏位置): the column is measured again and the content moves beside it (the title row
    /// goes with the column and comes back without it). Returns whether the content moved; the
    /// caller redraws.
    pub(super) fn sync_rail(&mut self) -> bool {
        self.rail_dip = self.measure_rail_w();
        let (left, top) = (self.rail_px(), self.content_top_px());
        if (left, top) == (self.content_x, self.content_y) {
            return false;
        }
        self.finish_content_swap_now();
        let (w, h) = self.chrome_panel.size_px();
        let (_, ch) = self.content_panel.size_px();
        // At rest the content fills the window beside the column and the row (which can be
        // at the bottom: `title_below`); the frozen surface of a height animation keeps the
        // height it has, less what the row above it took or gave.
        let ch = if self.height_animating() {
            (ch + self.content_y - top).max(1)
        } else {
            (h - self.head_px()).max(1)
        };
        self.content_x = left;
        self.content_y = top;
        let _ = self.resize_content((w - left).max(1), ch);
        self.content_panel
            .visual
            .set_offset(left as f32, top as f32, 0.0);
        // The cells moved and changed width: no glide from the old grid.
        self.snap_item_motion();
        true
    }

    /// Natural pill width per tab (caption + folder glyph + 16 padding, clamped to [48, 160]
    /// DIPs, plus the Peek search badge); in the left column every row is `RAIL_ROW_H` tall.
    /// Measuring a caption builds a DirectWrite layout, so widths are cached by caption: a
    /// reorder, a merge hint or a redraw re-uses them and only a new / renamed caption is
    /// measured. The cache also tracks title size, folder glyph, the theme's control padding
    /// and the badge.
    pub(super) fn tab_natural_widths(&self) -> Vec<f32> {
        if self.tabs_on_rail() {
            return vec![RAIL_ROW_H; self.tabs.len()];
        }
        let mut cache = self.tab_natural_w.borrow_mut();
        let glass = self.theme.liquid_glass;
        let badges: Vec<Option<String>> = self.tabs.iter().map(|t| self.tab_badge(t.id)).collect();
        type Entry = (String, u8, bool, (bool, bool), Option<String>, f32);
        let same = |(c, size, g, icons, badge, _): &Entry, t: &TabView, b: &Option<String>| {
            *c == t.title
                && *size == t.title_size
                && *g == glass
                && *icons == (t.folder_icon, t.desktop_icon)
                && badge == b
        };
        let hit = cache.len() == self.tabs.len()
            && cache
                .iter()
                .zip(&self.tabs)
                .zip(&badges)
                .all(|((e, t), b)| same(e, t, b));
        if !hit {
            let fresh: Vec<_> = self
                .tabs
                .iter()
                .zip(badges)
                .map(|(t, badge)| {
                    let w = cache.iter().find(|e| same(e, t, &badge)).map_or_else(
                        || {
                            (pecofence_render::text::measure_width(
                                &t.title,
                                &self.chrome.tab_format(t.title_size),
                            ) + pecofence_render::fence_chrome::tab_glyphs_w(
                                t.folder_icon,
                                t.desktop_icon,
                            ) + pecofence_render::fence_chrome::tab_text_padding(&self.theme))
                            .clamp(TAB_MIN_W, TAB_MAX_W)
                                + badge
                                    .as_deref()
                                    .map_or(0.0, |b| self.chrome.tab_badge_width(b))
                        },
                        |(_, _, _, _, _, w)| *w,
                    );
                    (
                        t.title.clone(),
                        t.title_size,
                        glass,
                        (t.folder_icon, t.desktop_icon),
                        badge,
                        w,
                    )
                })
                .collect();
            *cache = fresh;
        }
        cache.iter().map(|(_, _, _, _, _, w)| *w).collect()
    }

    /// Peek search: the match count a tab's badge shows (None = no badge).
    pub(super) fn tab_badge(&self, tab: FenceId) -> Option<String> {
        let n = *self.search.as_ref()?.tab_hits.get(&tab)?;
        (n > 0).then(|| n.to_string())
    }

    /// Peek search: a tab without matches dims; every tab is fully drawn otherwise.
    pub(super) fn tab_search_alpha(&self, tab: FenceId) -> f32 {
        match &self.search {
            Some(m) if m.tab_hits.get(&tab).copied().unwrap_or(0) == 0 => SEARCH_TAB_DIM_ALPHA,
            _ => 1.0,
        }
    }

    /// The strip slot a fence dragged over this title at screen point `at` would be inserted
    /// at (WinUI TabView's GetTabInsertionIndex rule, see `merge_slot_for`); `tabs.len()` =
    /// append. A plain title (fewer than two tabs) always appends. Hit-tests the pills where
    /// they are drawn — around the open gap, shifted and shrunk by it — so the gap sits exactly
    /// where the pointer is over the strip and stays put while the pointer is inside it.
    pub(super) fn merge_slot_at(&self, (x_screen, y_screen): (i32, i32)) -> usize {
        // Menu/script merges have no pointer position and append. Handle the sentinel
        // before screen→client subtraction; MIN - positive_left overflows in debug.
        if self.tabs.len() < 2 || x_screen == i32::MIN {
            return self.tabs.len();
        }
        let r = window::window_rect(self.hwnd);
        let along = if self.tabs_on_rail() {
            y_screen.saturating_sub(r.top)
        } else {
            x_screen.saturating_sub(r.left)
        };
        merge_slot_for(along as f32 / self.scale(), &self.tab_rects())
    }

    /// Opens (or closes) the insertion gap at screen point `at` for a drag-to-merge hint; the
    /// neighbours slide aside / back over 167 ms point-to-point (`sync_tab_slides`). Returns
    /// true when the strip changed.
    pub(super) fn set_merge_gap(&mut self, at: Option<(i32, i32)>) -> bool {
        self.merge_pointer = at.filter(|_| self.tabs.len() >= 2);
        if self.merge_pointer.is_some() && self.tab_strip_clip().is_some() {
            // The pointer may rest at an end of a scrolled strip: `tick` scrolls it there.
            self.frames.request();
        }
        let gap = at
            .filter(|_| self.tabs.len() >= 2)
            .map(|p| self.merge_slot_at(p));
        if gap == self.merge_gap {
            return false;
        }
        let now = Instant::now();
        let prev: Vec<(FenceId, f32)> = self
            .tabs
            .iter()
            .map(|t| t.id)
            .zip(self.tab_draw_xs(now))
            .collect();
        self.merge_gap = gap;
        self.sync_tab_slides(&prev, now);
        true
    }

    /// One frame of edge auto-scroll for a scrolled strip: while a tab is dragged along it, or a
    /// fence over it to merge, with the pointer within `TAB_EDGE_ZONE` of an end, the strip
    /// moves that way at `TAB_EDGE_SPEED`; the dragged tab swaps past the tabs coming in, or
    /// the insertion gap follows them. Returns true while it moved.
    pub(super) fn tab_strip_autoscroll(&mut self, now: Instant) -> bool {
        // A left tab column that scrolls follows its active tab only (the wheel, Ctrl+Tab, a
        // click): a drag reorders the rows in view.
        if self.tabs_on_rail() {
            return false;
        }
        let pointer = match (&self.tab_drag, self.merge_pointer) {
            (Some(td), _) if td.moved => Some(td.pointer_x),
            (None, Some((x, _))) if self.merge_gap.is_some() => {
                let r = window::window_rect(self.hwnd);
                Some(x.saturating_sub(r.left) as f32 / self.scale())
            }
            _ => None,
        };
        let dir = match pointer.and_then(|x| Some((x, self.tab_strip_clip()?))) {
            Some((x, clip)) if x < clip.left + TAB_EDGE_ZONE => -1.0,
            Some((x, clip)) if x > clip.right - TAB_EDGE_ZONE => 1.0,
            _ => {
                self.tab_edge_last = None;
                return false;
            }
        };
        let dt = self.tab_edge_last.map_or(0.0, |t| {
            now.saturating_duration_since(t).as_secs_f32().min(0.05)
        });
        self.tab_edge_last = Some(now);
        let before = self.tab_scroll.get();
        self.tab_scroll.set(before + dir * TAB_EDGE_SPEED * dt);
        let _ = self.tab_rects();
        let moved = before - self.tab_scroll.get();
        if moved.abs() < 0.01 {
            // The first frame only starts the clock; at an end the strip stops.
            return dt == 0.0;
        }
        // Pills sliding into new slots ride along with the strip.
        for (_, t) in &mut self.tab_slide {
            t.shift(moved);
        }
        if let Some((_, t)) = &mut self.tab_settle {
            t.shift(moved);
        }
        if self.tab_drag.is_some() {
            self.reorder_dragged_tab(now);
        } else if let Some(p) = self.merge_pointer {
            self.set_merge_gap(Some(p));
        }
        self.chrome_busy = true;
        true
    }

    /// The dragged tab at the pointer swaps with the neighbours it passed: one slot per step,
    /// repeated so a fast sweep can cross several in one message (`tab_reorder_step` is stable
    /// for any pair of widths); they slide into the vacated slots (167 ms point-to-point).
    pub(super) fn reorder_dragged_tab(&mut self, now: Instant) {
        let Some((mut index, pointer_x, grab_dx)) = self
            .tab_drag
            .as_ref()
            .map(|td| (td.index, td.pointer_x, td.grab_dx))
        else {
            return;
        };
        let prev: Vec<(FenceId, f32)> = self
            .tabs
            .iter()
            .map(|t| t.id)
            .zip(self.tab_draw_xs(now))
            .collect();
        let mut reordered = false;
        for _ in 0..self.tabs.len() {
            let rects = self.tab_rects();
            let over = tab_reorder_at_pointer(index, pointer_x, grab_dx, &rects);
            let Some(over) = over.filter(|o| *o < self.tabs.len()) else {
                break;
            };
            let t = self.tabs.remove(index);
            self.tabs.insert(over, t);
            if let Some(td) = self.tab_drag.as_mut() {
                td.index = over;
            }
            index = over;
            reordered = true;
        }
        if reordered {
            self.tab_hover = Some(index);
            self.pressed = Some(PressTarget::Tab(index));
            self.hide_tip();
            self.sync_tab_slides(&prev, now);
        }
    }

    /// The hover may switch to the tab at strip index `i`, which is under the pointer at the
    /// client point (`x_px`, `y_px`): see `hover_switch_ends_here`.
    pub(super) fn hover_may_switch(&self, i: usize, x_px: i32, y_px: i32) -> bool {
        // (The rects bring the scroll up to date with the room.)
        let n = self.tab_rects().len();
        let brought = self.hover_held.is_some();
        let Some(clip) = self.tab_strip_clip() else {
            return !brought;
        };
        let widths = if self.tabs_on_rail() {
            vec![RAIL_ROW_MIN; n]
        } else {
            self.tab_natural_widths()
        };
        let at = self.tab_axis(x_px, y_px) - clip.left;
        let room = (self.tab_scroll.get(), clip.right - clip.left);
        hover_switch_ends_here(&widths, room, i, at, brought)
    }

    /// Tab header under a client-pixel point.
    pub(super) fn tab_at(&self, x_px: i32, y_px: i32) -> Option<usize> {
        if self.strip_shows() {
            return None;
        }
        let on_strip = if self.tabs_on_rail() {
            // The column stays when the fence collapses to it.
            x_px >= 0 && x_px < self.rail_px() && y_px >= 0
        } else {
            let y = self.row_y(y_px);
            y >= 0 && y < self.row_h_px()
        };
        if !on_strip {
            return None;
        }
        let x = self.tab_axis(x_px, y_px);
        let rects = self.tab_rects();
        // The parts of a scrolled strip cut off at its ends are not there to click.
        if let Some(clip) = self.tab_strip_clip()
            && (x < clip.left || x >= clip.right)
        {
            return None;
        }
        let xs = self.tab_draw_xs(Instant::now());
        if let Some(drag) = &self.tab_drag
            && drag.moved
            && drag.index < rects.len()
            && x >= xs[drag.index]
            && x < xs[drag.index] + rects[drag.index].1
        {
            return Some(drag.index);
        }
        (0..rects.len())
            .rev()
            .find(|&i| x >= xs[i] && x < xs[i] + rects[i].1)
    }

    /// Where each tab pill is painted this frame (DIPs): its slot, or the tween sliding it into
    /// its slot, or — for the tab being dragged — the pointer minus the grab offset, clamped to
    /// the strip. Hit-testing (`tab_at`) follows these same painted positions.
    pub(super) fn tab_draw_xs(&self, now: Instant) -> Vec<f32> {
        let rects = self.tab_rects();
        // `rects` is empty for a single tab (no strip), while a slide keyed by id could in
        // principle outlive a shrink: index by `get_mut`, never by position.
        let mut xs: Vec<f32> = rects.iter().map(|(x, _)| *x).collect();
        let index_of = |id: FenceId| self.tabs.iter().position(|t| t.id == id);
        // A finished slide is drawn in its slot: the strip may have moved since it started.
        for (id, t) in self.tab_slide.iter().filter(|(_, t)| !t.is_done(now)) {
            if let Some(x) = index_of(*id).and_then(|i| xs.get_mut(i)) {
                *x = t.value_at(now);
            }
        }
        if let Some((id, t)) = &self.tab_settle
            && !t.is_done(now)
            && let Some(x) = index_of(*id).and_then(|i| xs.get_mut(i))
        {
            *x = t.value_at(now);
        }
        if let Some(td) = &self.tab_drag
            && let Some(x) = self.dragged_tab_x(td, &rects)
            && let Some(slot) = xs.get_mut(td.index)
        {
            *slot = x;
        }
        xs
    }

    /// The dragged pill's painted x (None when the strip is gone, or while the press has not
    /// left the drag threshold: the pill sits in its slot like a clicked tab's).
    pub(super) fn dragged_tab_x(&self, td: &TabDrag, rects: &[(f32, f32)]) -> Option<f32> {
        if !td.moved {
            return None;
        }
        let (_, w) = *rects.get(td.index)?;
        let (first, end) = self.tab_strip_bounds();
        Some(dragged_tab_x(td.pointer_x, td.grab_dx, w, first, end))
    }

    /// After the strip order changed: every tab whose painted x (`prev`, by id) differs from
    /// its new slot slides there over 167 ms point-to-point (TabView / Edge neighbours moving
    /// into the vacated slot); the tab being dragged keeps following the pointer. Snaps when
    /// animations are off. PointToPoint (the plan's layout-motion curve) rather than the
    /// Decelerate its tab row names: a pill moving a full slot is a translation between two
    /// resting places, and Decelerate reads as a snap-then-drift over 60 DIP.
    pub(super) fn sync_tab_slides(&mut self, prev: &[(FenceId, f32)], now: Instant) {
        let rects = self.tab_rects();
        // A pressed tab still within the drag threshold sits in its slot and slides with it.
        let dragged = self.tab_drag.as_ref().filter(|d| d.moved).map(|d| d.index);
        // With a fence that opens or rolls up they move at its pace (展开动画快慢).
        let dur = match self.roll_anim {
            Some(_) => self.behavior.roll_speed.get().time(motion::FAST),
            None => motion::FAST,
        };
        let dur = self.anim_dur(dur);
        let mut live = false;
        for (i, tab) in self.tabs.iter().enumerate() {
            let Some(&(slot, _)) = rects.get(i) else {
                continue;
            };
            let slot_entry = self.tab_slide.iter().position(|(id, _)| *id == tab.id);
            if dragged == Some(i) {
                if let Some(k) = slot_entry {
                    self.tab_slide.remove(k);
                }
                continue;
            }
            let from = prev
                .iter()
                .find(|(id, _)| *id == tab.id)
                .map_or(slot, |(_, x)| *x);
            if (from - slot).abs() < 0.5 {
                if let Some(k) = slot_entry {
                    self.tab_slide.remove(k);
                }
                continue;
            }
            match slot_entry {
                Some(k) => self.tab_slide[k]
                    .1
                    .retarget(slot, dur, Curve::PointToPoint, now),
                None => self.tab_slide.push((
                    tab.id,
                    Tween::new(from, slot, dur, Curve::PointToPoint, now),
                )),
            }
            live = true;
        }
        if let Some((id, _)) = &self.tab_settle
            && self.tab_slide.iter().any(|(sid, _)| sid == id)
        {
            self.tab_settle = None;
        }
        if live {
            self.frames.request();
        }
    }

    /// The dragged pill was released (or the capture lost): it settles from under the pointer
    /// into its slot over 167 ms point-to-point.
    pub(super) fn settle_dragged_tab(&mut self, td: &TabDrag) {
        let rects = self.tab_rects();
        let (Some(from), Some(&(slot, _)), Some(tab)) = (
            self.dragged_tab_x(td, &rects),
            rects.get(td.index),
            self.tabs.get(td.index),
        ) else {
            return;
        };
        let id = tab.id;
        self.tab_slide.retain(|(sid, _)| *sid != id);
        if (from - slot).abs() < 0.5 {
            self.tab_settle = None;
            return;
        }
        let now = Instant::now();
        self.tab_settle = Some((
            id,
            self.motion
                .tween(from, slot, motion::FAST, Curve::PointToPoint, now),
        ));
        self.frames.request();
    }

    /// The tab that Ctrl+Tab (`back`: Ctrl+Shift+Tab) shows next. By keyboard: the new tab shows
    /// where the keyboard is (`focus_after_tab_keys`).
    pub(super) fn next_tab(&mut self, back: bool) -> FenceId {
        let n = self.tabs.len();
        let next = (self.active_index() + if back { n - 1 } else { 1 }) % n;
        self.tab_switch_by_keys = true;
        self.tabs[next].id
    }

    pub(super) fn active_index(&self) -> usize {
        self.tabs
            .iter()
            .position(|t| t.id == self.active)
            .unwrap_or(0)
    }
}
