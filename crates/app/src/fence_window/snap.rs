//! Window-to-window geometry: drag snapping against other fences, the work area and its centre
//! lines, the alignment guides and white outline shown meanwhile, and the drag-to-merge target
//! under the cursor.

use super::*;
use crate::drag_guides::GuideLine;

/// Another fence's window whose title row or left tab column is under the cursor
/// (drag-to-merge target).
pub(super) fn merge_target_under_cursor(me: HWND) -> Option<HWND> {
    merge_target_under_cursor_excluding(me, HWND(std::ptr::null_mut()))
}

pub(super) fn merge_target_under_cursor_excluding(me: HWND, also: HWND) -> Option<HWND> {
    let pt = window::cursor_pos();
    merge_target_at(me, also, (pt.x, pt.y))
}

pub(super) fn merge_target_at(me: HWND, also: HWND, point: (i32, i32)) -> Option<HWND> {
    // From the front: the first fence that holds the point is the one the user sees there, and
    // only its own title row or tab column takes the merge. A fence under it never does: its
    // title row lies covered (under a fence opened over it), and the dragged fence became a tab
    // of a fence that was not in sight.
    let fences: Vec<(HWND, RECT)> = desktop::windows_of_class(anchor::FENCE_CLASS)
        .into_iter()
        .filter(|&w| w != me && w != also && desktop::is_visible(w))
        .map(|w| (w, window::window_rect(w)))
        .collect();
    let rects: Vec<RECT> = fences.iter().map(|(_, r)| *r).collect();
    front_at(&rects, point)
        .map(|i| fences[i])
        .filter(|&(w, r)| {
            let title_h = (pecofence_render::theme::TITLE_HEIGHT
                * monitors::dpi_for_window(w).max(96) as f32
                / 96.0)
                .round() as i32;
            // A fence with a left tab column has no title row: the column takes the drop.
            // This process's fence windows share its UI thread, so the message is a direct
            // call; another instance's windows (which cannot take a merge anyway) are never
            // sent it, as a hung one would block the drag.
            let rail = if desktop::window_pid(w) == std::process::id() {
                window::send_message(w, WM_APP_TAB_RAIL, 0, 0) as i32
            } else {
                0
            };
            if rail == TAB_RAIL_ROW_BELOW {
                // Its title row is along its bottom edge (a 向上展开 fence that opened upward).
                point.1 >= r.bottom - title_h
            } else if rail < 0 {
                false
            } else if rail > 0 {
                point.0 < r.left + rail
            } else {
                point.1 < r.top + title_h
            }
        })
        .map(|(w, _)| w)
}

/// The first of `rects` (front to back) that holds `point`.
pub(super) fn front_at(rects: &[RECT], point: (i32, i32)) -> Option<usize> {
    rects.iter().position(|r| {
        point.0 >= r.left && point.0 < r.right && point.1 >= r.top && point.1 < r.bottom
    })
}

thread_local! {
    /// Alt was down at the last `snap_paused` of this drag (its release is already masked).
    static ALT_SEEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Alt held while dragging or resizing pauses snapping (an edge that the hand puts level with
/// another fence's still gets its guide). Each time Alt is first
/// seen down, an unassigned key is tapped so that releasing Alt does not reach the foreground
/// window (fences never activate) as a lone Alt press, which would open its menu bar.
pub(super) fn snap_paused() -> bool {
    let down = window::key_down_async(msg::VK_MENU);
    if down && !ALT_SEEN.with(|s| s.get()) {
        desktop::mask_alt_release();
    }
    ALT_SEEN.with(|s| s.set(down));
    down
}

/// While `hwnd` is dragged to `rect`: the white outline around the fence it would join as a tab
/// (`merge`), else around the spot it will move to on release (`FenceDropped`): when it covers
/// another fence, or when the room it opens into (`hang` beyond `rect`, a rolled-up fence's
/// expanded rect) is not on the screen. The alignment `guides` show only while neither
/// applies. `radius_dip` is the fences' corner radius.
pub(super) fn update_drag_feedback(
    behavior: &Behavior,
    hwnd: HWND,
    rect: &RECT,
    hang: crate::layout::clearance::OpenHang,
    merge: Option<HWND>,
    guides: &[GuideLine],
    radius_dip: f32,
) {
    let dpi = monitors::dpi_for_window(hwnd).max(96);
    let gap = snap_gap_px(behavior.snap_gap_dip.get(), dpi as f32 / 96.0);
    let (covering, outline) = match merge {
        Some(target) => (true, Some(window::window_rect(target))),
        None => {
            // 允许栅栏重叠: the fence stays where it is let go, so no fence is in its way
            // here either; the outline is left for the way back from off the screen, worked
            // out as the release works it out (`App::move_out_of_overlap`).
            let others = if behavior.allow_overlap.get() {
                Vec::new()
            } else {
                other_fence_rects(hwnd)
            };
            let covers = others
                .iter()
                .any(|o| crate::layout::clearance::overlaps(rect, o, gap));
            // Each corner of that room in the work area of the monitor it is on (a fence
            // across two monitors stays where it is let go).
            let in_work = |x: i32, y: i32| {
                monitors::query(monitors::monitor_from_point(x, y)).is_some_and(|m| {
                    let w = m.work_area;
                    x >= w.left && x < w.right && y >= w.top && y < w.bottom
                })
            };
            let (left, right, bottom) = (
                rect.left - hang.left,
                rect.right + hang.right,
                rect.bottom + hang.below,
            );
            let on_screen = in_work(left, rect.top)
                && in_work(right - 1, rect.top)
                && in_work(left, bottom - 1)
                && in_work(right - 1, bottom - 1);
            if covers || !on_screen {
                let spot = work_area_under(rect).and_then(|work| {
                    crate::layout::clearance::landing_spot(
                        rect, hang, &others, &work, on_screen, gap,
                    )
                });
                (spot.is_some(), spot)
            } else {
                (false, None)
            }
        }
    };
    if let Ok(mut preview) = behavior.drop_preview.try_borrow_mut()
        && let Some(preview) = preview.as_mut()
    {
        match outline {
            Some(r) => preview.show_at(r, dpi, radius_dip, hwnd),
            None => preview.hide(),
        }
    }
    show_guides(behavior, hwnd, if covering { &[] } else { guides });
}

/// Shows `lines` above `hwnd` (hidden when empty or `snapping.guideLines` is off; the lines
/// do not wait for `snapping.enabled`).
pub(super) fn show_guides(behavior: &Behavior, hwnd: HWND, lines: &[GuideLine]) {
    let Ok(mut guides) = behavior.drag_guides.try_borrow_mut() else {
        return;
    };
    let Some(guides) = guides.as_mut() else {
        return;
    };
    if lines.is_empty() || !behavior.guide_lines.get() {
        guides.hide();
    } else {
        guides.show(lines, monitors::dpi_for_window(hwnd).max(96), hwnd);
    }
}

/// Drag or resize over: outline and guides go away (and the next Alt press is masked again).
pub(super) fn hide_drag_feedback(behavior: &Behavior) {
    ALT_SEEN.with(|s| s.set(false));
    if let Ok(mut preview) = behavior.drop_preview.try_borrow_mut()
        && let Some(preview) = preview.as_mut()
    {
        preview.hide();
    }
    if let Ok(mut guides) = behavior.drag_guides.try_borrow_mut()
        && let Some(guides) = guides.as_mut()
    {
        guides.hide();
    }
}

/// Screen rectangles of the other fence windows that are showing.
pub(super) fn other_fence_rects(me: HWND) -> Vec<RECT> {
    desktop::windows_of_class(anchor::FENCE_CLASS)
        .into_iter()
        .filter(|&w| w != me && desktop::is_visible(w) && !anchor::is_desktop_fence(w))
        .map(window::window_rect)
        .collect()
}

/// Work area of the monitor under `rect`'s centre.
pub(super) fn work_area_under(rect: &RECT) -> Option<RECT> {
    let mon =
        monitors::monitor_from_point((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);
    monitors::query(mon).map(|info| info.work_area)
}

/// Snaps `rect` (being dragged) to the other fence windows and the work area of the monitor
/// under its centre; returns the alignment guides of the snapped position.
pub(super) fn snap_rect(rect: &mut RECT, me: HWND, gap: i32, dist: i32) -> Vec<GuideLine> {
    let others = other_fence_rects(me);
    let work = work_area_under(rect);
    snap_among(rect, &others, work.as_ref(), gap, dist);
    alignment_guides(rect, &others, work.as_ref())
}

/// The guides of `rect` where the hand alone put it. A drag that does not snap (snapping
/// switched off, or Alt held) shows its lines all the same: for each edge that is exactly level
/// with another fence's, and for a centre exactly on the work area's centre line (GitHub #269,
/// item 3: without snapping there was nothing to line a fence up by).
pub(super) fn guides_where_it_stands(rect: &RECT, me: HWND) -> Vec<GuideLine> {
    alignment_guides(rect, &other_fence_rects(me), work_area_under(rect).as_ref())
}

/// The guides of a resize: those of `rect` that lie on an edge the pointer drags.
pub(super) fn edge_guides(rect: &RECT, others: &[RECT], edges: SizingEdges) -> Vec<GuideLine> {
    alignment_guides(rect, others, None)
        .into_iter()
        .filter(|g| {
            if g.vertical {
                (edges.right && g.at == rect.right) || (edges.left && g.at == rect.left)
            } else {
                (edges.bottom && g.at == rect.bottom) || (edges.top && g.at == rect.top)
            }
        })
        .collect()
}

/// Moves `rect` by the shortest pull within `dist` on each axis, towards: outer edges a `gap`
/// from a nearby fence's, edges level with any other fence's (same row or column, however far
/// apart, as edge drags already do), the work-area edges (`gap` inside) and the work area's
/// centre lines.
pub(super) fn snap_among(
    rect: &mut RECT,
    others: &[RECT],
    work: Option<&RECT>,
    gap: i32,
    dist: i32,
) {
    let w = rect.right - rect.left;
    let h = rect.bottom - rect.top;
    let mut best_dx: Option<i32> = None;
    let mut best_dy: Option<i32> = None;
    let mut consider_x = |candidate_left: i32| {
        let d = candidate_left - rect.left;
        if d.abs() <= dist && best_dx.is_none_or(|b| d.abs() < b.abs()) {
            best_dx = Some(d);
        }
    };
    let mut consider_y = |candidate_top: i32| {
        let d = candidate_top - rect.top;
        if d.abs() <= dist && best_dy.is_none_or(|b| d.abs() < b.abs()) {
            best_dy = Some(d);
        }
    };
    // Other fences: outer edges a gap apart from a neighbour across from it, same edges with
    // any fence. A neighbour a gap away still counts as across (its gap is part of the reach):
    // a fence dropped 12 px beside another gets the gap and the same top together.
    for o in others {
        let reach = gap + dist;
        let overlap_y = rect.top < o.bottom + reach && rect.bottom > o.top - reach;
        let overlap_x = rect.left < o.right + reach && rect.right > o.left - reach;
        if overlap_y {
            consider_x(o.right + gap); // my left to their right
            consider_x(o.left - gap - w); // my right to their left
        }
        if overlap_x {
            consider_y(o.bottom + gap);
            consider_y(o.top - gap - h);
        }
        consider_x(o.left); // same left
        consider_x(o.right - w); // same right
        consider_y(o.top);
        consider_y(o.bottom - h);
    }
    if let Some(wa) = work {
        consider_x(wa.left + gap);
        consider_x(wa.right - gap - w);
        consider_x((wa.left + wa.right) / 2 - w / 2); // centred on the screen
        consider_y(wa.top + gap);
        consider_y(wa.bottom - gap - h);
        consider_y((wa.top + wa.bottom) / 2 - h / 2);
    }
    if let Some(dx) = best_dx {
        rect.left += dx;
        rect.right += dx;
    }
    if let Some(dy) = best_dy {
        rect.top += dy;
        rect.bottom += dy;
    }
}

/// Which edges a WM_SIZING drag moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct SizingEdges {
    pub left: bool,
    pub right: bool,
    pub top: bool,
    pub bottom: bool,
}

impl SizingEdges {
    /// From WM_SIZING's `wParam` (WMSZ_LEFT = 1 … WMSZ_BOTTOMRIGHT = 8).
    pub fn from_wmsz(wmsz: usize) -> Self {
        Self {
            left: matches!(wmsz, 1 | 4 | 7),
            right: matches!(wmsz, 2 | 5 | 8),
            top: matches!(wmsz, 3..=5),
            bottom: matches!(wmsz, 6..=8),
        }
    }
}

/// Whole-cell sizes along one axis (device px): `fixed + n * step`, n ≥ 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Cells {
    pub fixed: f32,
    pub step: f32,
}

impl Cells {
    fn nearest(self, size: i32) -> i32 {
        let n = ((size as f32 - self.fixed) / self.step).round().max(1.0);
        (self.fixed + n * self.step).round() as i32
    }
}

/// How a fence window may be resized (device px).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct SizeRules {
    /// Whole icon columns / rows (「调整大小时按整行整列对齐」); None = any size.
    pub cols: Option<Cells>,
    pub rows: Option<Cells>,
    pub min_w: i32,
    pub min_h: i32,
    /// Rolled up: exactly this tall (the title bar), whichever edge is dragged.
    pub rolled_h: Option<i32>,
    /// The height that shows every icon (`fitting_height_px`): a dragged top or bottom edge
    /// stops there for a moment, as at another fence's edge (适应内容大小).
    pub fit_h: Option<i32>,
}

/// The other fences a resized edge lines up with and stops at (snapping on).
pub(super) struct Neighbours<'a> {
    pub others: &'a [RECT],
    pub work: Option<&'a RECT>,
    pub gap: i32,
    pub dist: i32,
    /// Alt is not held: edges snap to the alignment targets and guides show.
    pub align: bool,
    /// An edge stops a gap short of a fence beyond it (not with 允许栅栏重叠).
    pub stop: bool,
}

/// WM_SIZING: places the dragged `edges` of `rect` (where the pointer puts them; `cur` is the
/// window now). With `near`, an edge within `dist` of an alignment target goes there, whatever
/// the icon sizes: another fence's edge, a gap outside a fence across from it, the work area's
/// edge a gap inside, or the height that shows every icon (`rules.fit_h`). Otherwise it takes
/// whole cells when `rules` has them. An edge never
/// passes a fence lying beyond it (it stops a gap short). Returns the guides along dragged edges
/// that are level with another fence's edge.
pub(super) fn size_among(
    rect: &mut RECT,
    cur: &RECT,
    edges: SizingEdges,
    rules: &SizeRules,
    near: Option<&Neighbours>,
) -> Vec<GuideLine> {
    let align = near.filter(|n| n.align);
    let dist = align.map_or(0, |n| n.dist);
    let targets = |vertical: bool, max_side: bool, rect: &RECT| {
        align.map_or_else(Vec::new, |n| edge_targets(n, rect, vertical, max_side))
    };
    if edges.right {
        let t = targets(true, true, rect);
        rect.right = place_edge(rect.left, rect.right, 1, rules.cols, rules.min_w, &t, dist);
    } else if edges.left {
        let t = targets(true, false, rect);
        rect.left = place_edge(rect.right, rect.left, -1, rules.cols, rules.min_w, &t, dist);
    }
    if let Some(h) = rules.rolled_h {
        // Keyboard SC_SIZE can still send top / bottom codes to a rolled fence.
        if edges.top {
            rect.top = rect.bottom - h;
        } else {
            rect.bottom = rect.top + h;
        }
    } else if edges.bottom {
        let mut t = targets(false, true, rect);
        if align.is_some()
            && let Some(fit) = rules.fit_h
        {
            t.push(rect.top + fit);
        }
        rect.bottom = place_edge(rect.top, rect.bottom, 1, rules.rows, rules.min_h, &t, dist);
    } else if edges.top {
        let mut t = targets(false, false, rect);
        if align.is_some()
            && let Some(fit) = rules.fit_h
        {
            t.push(rect.bottom - fit);
        }
        rect.top = place_edge(rect.bottom, rect.top, -1, rules.rows, rules.min_h, &t, dist);
    }
    let Some(n) = near else {
        return Vec::new();
    };
    // Exactly a gap short of a fence beyond the edge (fences it already overlaps do not count),
    // not a whole cell short: stacked fences keep even gaps.
    let beyond = if n.stop { n.others } else { &[] };
    let lim = crate::layout::clearance::sizing_limits(beyond, cur, rect, n.gap);
    if edges.right
        && let Some(limit) = lim.right
    {
        rect.right = rect.right.min(limit);
    }
    if edges.left
        && let Some(limit) = lim.left
    {
        rect.left = rect.left.max(limit);
    }
    if rules.rolled_h.is_none() {
        if edges.bottom
            && let Some(limit) = lim.bottom
        {
            rect.bottom = rect.bottom.min(limit);
        }
        if edges.top
            && let Some(limit) = lim.top
        {
            rect.top = rect.top.max(limit);
        }
    }
    edge_guides(rect, n.others, edges)
}

/// Where a dragged edge goes: `anchor` is the opposite edge, `edge` the pointer's, `sign` +1 for
/// a right / bottom edge and -1 for a left / top one. The nearest target within `dist` that
/// leaves at least `min` wins; else whole `cells`, else the pointer (at least `min`).
fn place_edge(
    anchor: i32,
    edge: i32,
    sign: i32,
    cells: Option<Cells>,
    min: i32,
    targets: &[i32],
    dist: i32,
) -> i32 {
    targets
        .iter()
        .copied()
        .filter(|&t| (t - edge).abs() <= dist && (t - anchor) * sign >= min)
        .min_by_key(|&t| (t - edge).abs())
        .unwrap_or_else(|| {
            let size = (edge - anchor) * sign;
            anchor + sign * cells.map_or(size, |c| c.nearest(size)).max(min)
        })
}

/// Alignment targets for a dragged edge of `rect`: a vertical (left / right) edge when
/// `vertical`, the right / bottom one when `max_side`. Every other fence's two edges on that
/// axis; the edge a gap outside a fence across from `rect` (overlapping it on the other axis
/// within `dist`); the work area's edge a gap inside.
fn edge_targets(n: &Neighbours, rect: &RECT, vertical: bool, max_side: bool) -> Vec<i32> {
    let mut targets = Vec::with_capacity(n.others.len() * 3 + 1);
    for o in n.others {
        let (lo, hi, across) = if vertical {
            let across = rect.top < o.bottom + n.dist && rect.bottom > o.top - n.dist;
            (o.left, o.right, across)
        } else {
            let across = rect.left < o.right + n.dist && rect.right > o.left - n.dist;
            (o.top, o.bottom, across)
        };
        targets.extend([lo, hi]);
        if across {
            targets.push(if max_side { lo - n.gap } else { hi + n.gap });
        }
    }
    if let Some(w) = n.work {
        targets.push(match (vertical, max_side) {
            (true, true) => w.right - n.gap,
            (true, false) => w.left + n.gap,
            (false, true) => w.bottom - n.gap,
            (false, false) => w.top + n.gap,
        });
    }
    targets
}

/// Guides for `rect` as placed: each of its edges that lies exactly on an edge of another fence
/// in the same row or column, however far apart (a line spanning both: lining a fence up with
/// one at the other end of the screen, feedback #100), and the work area's centre line through
/// its centre (spanning the work area).
pub(super) fn alignment_guides(
    rect: &RECT,
    others: &[RECT],
    work: Option<&RECT>,
) -> Vec<GuideLine> {
    let mut lines: Vec<GuideLine> = Vec::new();
    let mut add = |vertical: bool, at: i32, from: i32, to: i32| match lines
        .iter_mut()
        .find(|g| g.vertical == vertical && g.at == at)
    {
        Some(g) => {
            g.from = g.from.min(from);
            g.to = g.to.max(to);
        }
        None => lines.push(GuideLine {
            vertical,
            at,
            from,
            to,
        }),
    };
    for o in others {
        let (from, to) = (rect.top.min(o.top), rect.bottom.max(o.bottom));
        for x in [rect.left, rect.right] {
            if x == o.left || x == o.right {
                add(true, x, from, to);
            }
        }
        let (from, to) = (rect.left.min(o.left), rect.right.max(o.right));
        for y in [rect.top, rect.bottom] {
            if y == o.top || y == o.bottom {
                add(false, y, from, to);
            }
        }
    }
    if let Some(wa) = work {
        let (cx, cy) = ((wa.left + wa.right) / 2, (wa.top + wa.bottom) / 2);
        if rect.left == cx - (rect.right - rect.left) / 2 {
            add(true, cx, wa.top, wa.bottom);
        }
        if rect.top == cy - (rect.bottom - rect.top) / 2 {
            add(false, cy, wa.left, wa.right);
        }
    }
    lines
}
