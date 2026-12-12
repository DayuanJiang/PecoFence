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
    desktop::windows_of_class(anchor::FENCE_CLASS)
        .into_iter()
        .find(|&w| {
            if w == me || w == also || !desktop::is_visible(w) {
                return false;
            }
            let r = window::window_rect(w);
            let title_h = (pecofence_render::theme::TITLE_HEIGHT
                * monitors::dpi_for_window(w).max(96) as f32
                / 96.0)
                .round() as i32;
            if point.0 < r.left || point.0 >= r.right || point.1 < r.top || point.1 >= r.bottom {
                return false;
            }
            // A fence with a left tab column has no title row: the column takes the drop.
            // This process's fence windows share its UI thread, so the message is a direct
            // call; another instance's windows (which cannot take a merge anyway) are never
            // sent it, as a hung one would block the drag.
            let rail = if desktop::window_pid(w) == std::process::id() {
                window::send_message(w, WM_APP_TAB_RAIL, 0, 0) as i32
            } else {
                0
            };
            if rail < 0 {
                false
            } else if rail > 0 {
                point.0 < r.left + rail
            } else {
                point.1 < r.top + title_h
            }
        })
}

thread_local! {
    /// Alt was down at the last `snap_paused` of this drag (its release is already masked).
    static ALT_SEEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Alt held while dragging or resizing pauses snapping and its guides. Each time Alt is first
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
    hang: (i32, i32),
    merge: Option<HWND>,
    guides: &[GuideLine],
    radius_dip: f32,
) {
    let dpi = monitors::dpi_for_window(hwnd).max(96);
    if let Some(target) = merge {
        if let Some(preview) = behavior.drop_preview.borrow_mut().as_mut() {
            preview.show_at(window::window_rect(target), dpi, radius_dip, hwnd);
        }
        show_guides(behavior, hwnd, &[]);
        return;
    }
    let obstacles: Vec<_> = other_windows(behavior, hwnd, &[])
        .into_iter()
        .map(|w| (w, window::window_rect(w)))
        .collect();
    let others: Vec<_> = obstacles.iter().map(|(_, r)| *r).collect();
    let (covering, outline) = {
        let covers = others
            .iter()
            .any(|o| crate::layout::clearance::overlaps(rect, o, 0));
        // Each corner of that room in the work area of the monitor it is on (a fence
        // across two monitors stays where it is let go).
        let in_work = |x: i32, y: i32| {
            monitors::query(monitors::monitor_from_point(x, y)).is_some_and(|m| {
                let w = m.work_area;
                x >= w.left && x < w.right && y >= w.top && y < w.bottom
            })
        };
        let (right, bottom) = (rect.right + hang.0, rect.bottom + hang.1);
        let on_screen = in_work(rect.left, rect.top)
            && in_work(right - 1, rect.top)
            && in_work(rect.left, bottom - 1)
            && in_work(right - 1, bottom - 1);
        if covers || !on_screen {
            let spot = work_area_under(rect).and_then(|work| {
                behavior
                    .magnets
                    .landing(hwnd, *rect, hang, &obstacles, work, on_screen, None)
            });
            (spot.is_some(), spot)
        } else {
            (false, None)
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
    if covering {
        show_guides(behavior, hwnd, &[]);
    } else {
        show_distances(
            behavior,
            hwnd,
            *rect,
            &others,
            work_area_under(rect),
            None,
            guides,
        );
    }
}

// A vertical line marks an X alignment and a horizontal line marks Y.
// Use the same active axes as the rulers so an unchanged centre line cannot
// run through the gaps while a fence slides along a row or column.
fn active_alignment_guides(lines: &[GuideLine], axes: SizingEdges) -> Vec<GuideLine> {
    lines
        .iter()
        .copied()
        .filter(|line| {
            if line.vertical {
                axes.left || axes.right
            } else {
                axes.top || axes.bottom
            }
        })
        .collect()
}

pub(super) fn show_distances(
    behavior: &Behavior,
    hwnd: HWND,
    rect: RECT,
    peers: &[RECT],
    bounds: Option<RECT>,
    sizing: Option<SizingEdges>,
    lines: &[GuideLine],
) {
    let axes = sizing.unwrap_or(SizingEdges {
        left: true,
        right: true,
        top: true,
        bottom: true,
    });
    // A resizing group already owns the complete ruler for its contents
    // (refreshed after layout). Never mix in the parent's or monitor's gaps.
    let measures = if behavior.magnets.settings.get().smart.distances {
        let desktop = true;
        super::spacing::panel_measures_with(
            rect,
            peers,
            bounds,
            axes,
            desktop,
            monitors::dpi_for_window(hwnd),
            (
                behavior.snapping.get() && behavior.magnets.equal() && !snap_paused(),
                behavior.magnets.settings.get().smart,
            ),
        )
    } else {
        Vec::new()
    };
    show_guide_feedback(
        behavior,
        hwnd,
        &active_alignment_guides(lines, axes),
        &measures,
    );
}

/// Shows `lines` above `hwnd` (hidden when empty or `snapping.guideLines` is off).
pub(super) fn show_guides(behavior: &Behavior, hwnd: HWND, lines: &[GuideLine]) {
    show_guide_feedback(behavior, hwnd, lines, &[]);
}

pub(super) fn show_guide_feedback(
    behavior: &Behavior,
    hwnd: HWND,
    lines: &[GuideLine],
    spacing: &[crate::drag_guides::SpacingGuide],
) {
    behavior.update_drag_guides(|guides| {
        if !behavior.guide_lines.get() && !behavior.magnets.settings.get().smart.distances {
            guides.hide();
            return;
        }
        let dpi = monitors::dpi_for_window(hwnd).max(96);
        guides.show(
            if behavior.guide_lines.get() {
                lines
            } else {
                &[]
            },
            dpi,
        );
        let stack = behavior
            .fence_views
            .borrow()
            .get(&(hwnd.0 as isize))
            .and_then(|weak| weak.upgrade())
            .and_then(|view| view.try_borrow().ok()?.as_ref().map(|v| v.stack.clone()));
        guides.show_spacing(spacing, stack.as_deref(), dpi);
    });
}
pub(super) fn hide_drag_feedback(behavior: &Behavior) {
    behavior.magnets.reset();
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
pub(super) fn other_fence_rects(
    behavior: &Behavior,
    me: HWND,
    members: &[GroupMember],
) -> Vec<RECT> {
    other_windows(behavior, me, members)
        .into_iter()
        .map(window::window_rect)
        .collect()
}
pub(super) fn other_windows(_behavior: &Behavior, me: HWND, members: &[GroupMember]) -> Vec<HWND> {
    let home = me;
    desktop::windows_of_class(anchor::FENCE_CLASS)
        .into_iter()
        .filter(|&w| {
            w != me
                && w != home
                && !members.iter().any(|m| m.hwnd == w)
                && desktop::is_visible(w)
                && !anchor::is_desktop_fence(w)
        })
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
pub(super) fn snap_rect(
    behavior: &Behavior,
    rect: &mut RECT,
    me: HWND,
    dpi: u32,
) -> Vec<GuideLine> {
    let windows = other_windows(behavior, me, &[]);
    let others: Vec<_> = windows.iter().copied().map(window::window_rect).collect();
    let plan = behavior.magnets.plan(me, dpi, &[], windows.into_iter());
    let work = work_area_under(rect);
    let original = *rect;
    plan.apply(rect, &others, work, false, None, |r| {
        can_snap(r, original, &others, work)
    })
}

pub(super) fn can_snap(r: RECT, original: RECT, others: &[RECT], work: Option<RECT>) -> bool {
    let overlaps = crate::layout::clearance::overlaps;
    others
        .iter()
        .all(|p| !overlaps(&r, p, 0) || overlaps(&original, p, 0))
        && work.is_none_or(|w| {
            r.left >= w.left.min(original.left)
                && r.right <= w.right.max(original.right)
                && r.top >= w.top.min(original.top)
                && r.bottom <= w.bottom.max(original.bottom)
        })
}

#[cfg(test)]
pub(super) fn snap_among(
    rect: &mut RECT,
    others: &[RECT],
    work: Option<&RECT>,
    gap: i32,
    dist: i32,
) -> Vec<GuideLine> {
    let m = magnets::Magnets::default();
    let mut settings = m.settings.get();
    settings.gap_px = gap;
    settings.smart.capture = dist as u8;
    m.settings.set(settings);
    let plan = magnets::Plan {
        magnets: &m,
        owner: 0,
        dpi: 96,
        gaps: vec![[gap; 2]; others.len()],
        equal: false,
    };
    plan.apply(rect, others, work.copied(), false, None, |_| true)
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

pub(super) fn fit_hosted_resize(
    wanted: RECT,
    before: RECT,
    slot: RECT,
    edges: SizingEdges,
    min_w: i32,
    min_h: i32,
) -> RECT {
    let fit = |wanted: (i32, i32),
               before: (i32, i32),
               slot: (i32, i32),
               from_start: bool,
               from_end: bool,
               min: i32| {
        let min = min.max(1);
        if from_start && (slot.0 + min..=slot.1).contains(&before.1) {
            (wanted.0.clamp(slot.0, before.1 - min), before.1)
        } else if from_end && (slot.0..=slot.1 - min).contains(&before.0) {
            (before.0, wanted.1.clamp(before.0 + min, slot.1))
        } else {
            // Keep the whole axis when neither edge can move within this slot.
            before
        }
    };
    let (left, right) = fit(
        (wanted.left, wanted.right),
        (before.left, before.right),
        (slot.left, slot.right),
        edges.left,
        edges.right,
        min_w,
    );
    let (top, bottom) = fit(
        (wanted.top, wanted.bottom),
        (before.top, before.bottom),
        (slot.top, slot.bottom),
        edges.top,
        edges.bottom,
        min_h,
    );
    RECT {
        left,
        top,
        right,
        bottom,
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

/// The physical constraints on an edge are independent of magnetic preferences.
/// Callers omit the cell ladders for an Alt gesture.
pub(super) fn bound_size(rect: &mut RECT, edges: SizingEdges, rules: &SizeRules) {
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    let w = rules
        .cols
        .map_or(width, |c| c.nearest(width))
        .max(rules.min_w);
    let h = rules.rolled_h.unwrap_or_else(|| {
        rules
            .rows
            .map_or(height, |c| c.nearest(height))
            .max(rules.min_h)
    });
    if edges.right {
        rect.right = rect.left + w;
    } else if edges.left {
        rect.left = rect.right - w;
    }
    if edges.top {
        rect.top = rect.bottom - h;
    } else if edges.bottom || rules.rolled_h.is_some() {
        rect.bottom = rect.top + h;
    }
}

/// A cell-sized edge can use a gutter instead of a whole row when it hits a
/// neighbour. A free edge stops at the face, including while holding Alt.
pub(super) fn constrain_size(
    rect: &mut RECT,
    cur: &RECT,
    edges: SizingEdges,
    rules: &SizeRules,
    peers: &[RECT],
    plan: Option<&magnets::Plan<'_>>,
) {
    bound_size(rect, edges, rules);
    let gutters = plan.filter(|p| p.magnets.settings.get().smart.gaps);
    let lim = crate::layout::clearance::sizing_limits_by(peers, cur, rect, |i| {
        let gap = gutters.map_or([0; 2], |p| p.gaps[i]);
        [
            if rules.cols.is_some() { gap[0] } else { 0 },
            if rules.rows.is_some() { gap[1] } else { 0 },
        ]
    });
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
}

#[cfg(test)]
pub(super) fn alignment_guides(
    rect: &RECT,
    others: &[RECT],
    work: Option<&RECT>,
) -> Vec<GuideLine> {
    // Exact matches only. Exercise the same solver as window drags.
    snap_among(&mut { *rect }, others, work, 8, 0)
}

#[cfg(test)]
mod tests {
    use super::SizingEdges;
    use pecofence_platform::RECT;

    #[test]
    fn alignment_lines_follow_the_ruler_axes_on_the_desktop_and_in_panels() {
        use super::{GuideLine, active_alignment_guides, alignment_guides};
        let work = RECT {
            left: 0,
            top: 0,
            right: 1400,
            bottom: 588,
        };
        let panel = RECT {
            left: 500,
            top: 94,
            right: 900,
            bottom: 494,
        };
        let desktop = alignment_guides(&panel, &[], Some(&work));
        // The horizontal centre line crossed the 9 px gap at x=795..804.
        let nested = [
            GuideLine {
                vertical: false,
                at: 294,
                from: 706,
                to: 1061,
            },
            GuideLine {
                vertical: true,
                at: 1061,
                from: 80,
                to: 294,
            },
        ];
        for lines in [&desktop[..], &nested[..]] {
            let x = *lines.iter().find(|g| g.vertical).unwrap();
            let y = *lines.iter().find(|g| !g.vertical).unwrap();
            for grip in 1..=8 {
                let visible = active_alignment_guides(lines, SizingEdges::from_wmsz(grip));
                match grip {
                    1 | 2 => assert_eq!(visible, [x]),
                    3 | 6 => assert_eq!(visible, [y]),
                    _ => assert_eq!(visible, lines),
                }
            }
            let along_row = SizingEdges {
                left: true,
                right: true,
                ..Default::default()
            };
            let along_column = SizingEdges {
                top: true,
                bottom: true,
                ..Default::default()
            };
            assert_eq!(active_alignment_guides(lines, along_row), [x]);
            assert_eq!(active_alignment_guides(lines, along_column), [y]);
            assert!(active_alignment_guides(lines, SizingEdges::default()).is_empty());
        }
    }
}
