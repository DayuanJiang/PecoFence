//! Window-to-window geometry: drag snapping against other fences, the work area and its centre
//! lines, the alignment guides and white outline shown meanwhile, and the drag-to-merge target
//! under the cursor.

use super::*;
use crate::commands::{CaptionPreview, CaptionTarget};
use crate::drag_guides::GuideLine;

pub(super) fn widget_drop_target(
    behavior: &Behavior,
    anchor: &AnchorCell,
    moving_window: Option<HWND>,
    at: (i32, i32),
    release: bool,
) -> WidgetDropTarget {
    widget_target_at(
        behavior,
        anchor,
        moving_window,
        surface_at(moving_window, at, release),
        at,
        release,
    )
}

fn widget_target_at(
    behavior: &Behavior,
    anchor: &AnchorCell,
    moving_window: Option<HWND>,
    hit: Option<HWND>,
    at: (i32, i32),
    release: bool,
) -> WidgetDropTarget {
    let Some(hwnd) = hit.filter(|hwnd| !hwnd.0.is_null() && Some(*hwnd) != moving_window) else {
        return WidgetDropTarget::Blocked;
    };
    if let Some(entry) = behavior.widget_windows.borrow().get(&(hwnd.0 as isize)) {
        return if entry.accepts_widgets {
            WidgetDropTarget::Fence {
                window: hwnd,
                fence: entry.fence,
            }
        } else {
            WidgetDropTarget::Blocked
        };
    }
    let desktop_view = anchor.try_borrow().ok().and_then(|anchor| {
        let anchor = anchor.as_ref()?;
        anchor
            .is_desktop_window(hwnd)
            .then(|| anchor.host().map_or(HWND::default(), |host| host.def_view))
    });
    if desktop_view.is_some_and(|view| {
        !release || pecofence_platform::shell_icons::desktop_point_is_empty(view, at.0, at.1)
    }) {
        WidgetDropTarget::Desktop
    } else {
        WidgetDropTarget::Blocked
    }
}

fn surface_at(moving_window: Option<HWND>, at: (i32, i32), release: bool) -> Option<HWND> {
    surface_under(at, release, |hwnd| Some(hwnd) == moving_window)
}

fn surface_under(at: (i32, i32), release: bool, carried: impl Fn(HWND) -> bool) -> Option<HWND> {
    let native_hit = desktop::root_ancestor(desktop::window_from_point(at.0, at.1));
    let hit = if carried(native_hit) || pass_through(native_hit) {
        // Resolve both phases from the same point in z-order, without hiding
        // the source or allowing a transparent overlay to take the drop.
        surface_beneath(&desktop::top_level_windows(), native_hit, at, carried)
    } else {
        Some(native_hit)
    };
    if release {
        tracing::trace!(
            target: "pecofence::drag_frame",
            ?at, native = ?desktop::class_name(native_hit),
            resolved = ?hit.map(desktop::class_name),
            "resolved fence release surface"
        );
    }
    hit
}

/// Whole-fence grouping uses the body. Leave the tab strip to the existing
/// merge gesture and keep incidental contact at the edges as an ordinary move.
fn grouping_target(
    behavior: &Behavior,
    anchor: &AnchorCell,
    source: HWND,
    hit: Option<HWND>,
    at: (i32, i32),
    release: bool,
) -> Option<WidgetDropTarget> {
    let entry = behavior
        .widget_windows
        .borrow()
        .get(&(source.0 as isize))
        .copied()?;
    if !entry.widget && !entry.movable {
        return None;
    }
    let target = widget_target_at(behavior, anchor, Some(source), hit, at, release);
    if let Some(hwnd) = target.window() {
        if !valid_grouping_window(
            &behavior.widget_windows.borrow(),
            Some(source),
            entry.parent,
            hwnd,
        ) {
            return Some(WidgetDropTarget::Blocked);
        }
        let rect = window::window_rect(hwnd);
        let content = behavior
            .fence_views
            .borrow()
            .get(&(hwnd.0 as isize))
            .and_then(std::rc::Weak::upgrade)
            .and_then(|view| {
                let slot = view.try_borrow().ok()?;
                let view = slot.as_ref()?;
                Some((view.content_x, view.content_y))
            })
            .unwrap_or_default();
        if at.0 < rect.left + content.0 || at.1 < rect.top + content.1 {
            return None;
        }
        if entry.widget {
            return Some(target);
        }
        let scale = monitors::dpi_for_window(hwnd).max(96) as f32 / 96.0;
        let inset = (8.0 * scale).round() as i32;
        if at.0 < rect.left + inset
            || at.0 >= rect.right - inset
            || at.1 < rect.top + inset
            || at.1 >= rect.bottom - inset
        {
            return None;
        }
        return Some(target);
    }
    (entry.widget || entry.hosted).then_some(target)
}

fn valid_grouping_window(
    windows: &std::collections::HashMap<isize, WidgetWindow>,
    source: Option<HWND>,
    origin: Option<HWND>,
    candidate: HWND,
) -> bool {
    if source == Some(candidate)
        || origin == Some(candidate)
        || !windows
            .get(&(candidate.0 as isize))
            .is_some_and(|entry| entry.accepts_widgets)
    {
        return false;
    }
    source.is_none_or(|source| !within_fence(windows, candidate, source))
}

/// Includes the root itself. Bound the walk in case a stale hierarchy contains a cycle.
pub(super) fn within_fence(
    windows: &std::collections::HashMap<isize, WidgetWindow>,
    mut window: HWND,
    root: HWND,
) -> bool {
    for _ in 0..=windows.len() {
        if window == root {
            return true;
        }
        let Some(parent) = windows.get(&(window.0 as isize)).and_then(|w| w.parent) else {
            return false;
        };
        window = parent;
    }
    true
}

#[derive(Default)]
pub(super) struct TitleDragTarget {
    pub tabs: Option<HWND>,
    pub drop: Option<WidgetDropTarget>,
    pub contact: bool,
}

pub(super) fn title_drag_target(
    view: &ViewCell,
    behavior: &Behavior,
    anchor: &AnchorCell,
    source: HWND,
    at: (i32, i32),
    release: bool,
) -> TitleDragTarget {
    let hit = {
        let windows = behavior.widget_windows.borrow();
        // A carried group includes its visible descendants. Look through the whole
        // subtree, while leaving unrelated windows in their normal hit-test order.
        if windows
            .get(&(source.0 as isize))
            .and_then(|w| w.parent)
            .is_some_and(|parent| {
                windows
                    .get(&(parent.0 as isize))
                    .is_none_or(|w| !w.accepts_widgets)
            })
        {
            return TitleDragTarget::default();
        }
        surface_under(at, release, |hwnd| within_fence(&windows, hwnd, source))
    };
    let tabs = title_drag_merge(view, behavior, source, at, hit);
    let drop = if tabs.is_none() {
        grouping_target(behavior, anchor, source, hit, at, release)
    } else {
        None
    };
    TitleDragTarget {
        tabs,
        drop,
        contact: false,
    }
}

impl TitleDragTarget {
    pub(super) fn has_receiver(&self) -> bool {
        self.tabs.is_some() || self.group().is_some()
    }

    /// A live panel can cross its siblings to enter a drop preview. Independent
    /// desktop fences keep their existing contact displacement.
    pub(super) fn takes_panel(&self, behavior: &Behavior, source: HWND) -> bool {
        self.has_receiver()
            && behavior
                .widget_windows
                .borrow()
                .get(&(source.0 as isize))
                .is_some_and(|w| w.panel_slot.is_some())
    }

    pub(super) fn group(&self) -> Option<HWND> {
        self.drop.and_then(WidgetDropTarget::window)
    }
}

pub(super) fn queue_caption_preview(
    behavior: &Behavior,
    queue: &CommandQueue,
    source: HWND,
    at: (i32, i32),
    target: &TitleDragTarget,
) {
    let intent = target
        .tabs
        .map(CaptionTarget::Tabs)
        .or_else(|| {
            target
                .drop
                .filter(|drop| drop.window().is_some())
                .map(CaptionTarget::Nest)
        })
        .map(|target| CaptionPreview { source, target, at });
    if behavior.caption_preview.replace(intent) != intent {
        queue.push(Command::RefreshCaptionPreview);
    }
}

/// A dragged panel or tile can already press into a fence while its grab point
/// is outside. Use the overlap for feedback only. Mouse-up still checks the
/// exact point, including whether a foreign window covers the drop.
fn edge_contact(
    behavior: &Behavior,
    source: Option<HWND>,
    origin: Option<HWND>,
    carried: &RECT,
    at: (i32, i32),
) -> (Option<HWND>, (i32, i32)) {
    let previous = behavior
        .drag_contacts
        .borrow()
        .tile_target
        .filter(|(owner, _)| Some(*owner) == source.or(origin))
        .map(|(_, target)| target);
    let windows = desktop::top_level_windows();
    let mut candidates = {
        let entries = behavior.widget_windows.borrow();
        windows
            .iter()
            .copied()
            .filter(|&hwnd| {
                valid_grouping_window(&entries, source, origin, hwnd) && desktop::is_visible(hwnd)
            })
            .filter_map(|hwnd| {
                let visual = grouping_visual_target(&entries, hwnd);
                let retained = Some(visual) == previous;
                let rect = window::window_rect(hwnd);
                let scale = monitors::dpi_for_window(hwnd).max(96) as f32 / 96.0;
                let reach = if retained { 6.0 } else { 2.0 };
                contact_samples(carried, &rect, at, (reach * scale).round() as i32)
                    .map(|(area, points)| (hwnd, retained, area, points))
            })
            .collect::<Vec<_>>()
    };
    // A distant corner may brush a higher window while most of the dragged
    // surface is pressing into the group. Equal contacts keep their z-order.
    candidates.sort_by_key(|&(_, retained, area, _)| std::cmp::Reverse((retained, area)));
    for (candidate, _, _, points) in candidates {
        for (i, &point) in points.iter().enumerate() {
            if points[..i].contains(&point) {
                continue;
            }
            let hit = desktop::root_ancestor(desktop::window_from_point(point.0, point.1));
            let exposed = if Some(hit) == source {
                widget_surface_behind(&windows, hit, point)
            } else {
                Some(hit)
            };
            if exposed == Some(candidate) {
                return (Some(candidate), point);
            }
        }
    }
    (None, at)
}

fn contact_samples(
    a: &RECT,
    b: &RECT,
    at: (i32, i32),
    reach: i32,
) -> Option<(i64, [(i32, i32); 9])> {
    let (left, top) = (a.left.max(b.left), a.top.max(b.top));
    let (right, bottom) = (a.right.min(b.right), a.bottom.min(b.bottom));
    let (width, height) = (right - left, bottom - top);
    if b.left >= b.right
        || b.top >= b.bottom
        || width < -reach
        || height < -reach
        || (width <= 0 && height <= 0)
    {
        return None;
    }
    let probes = |start: i32, end: i32, low: i32, high: i32, cursor: i32| {
        let midpoint = (start + (end - start) / 2).clamp(low, high - 1);
        let near = cursor.clamp(start, end.saturating_sub(1).max(start));
        let span = (end - start).max(0);
        let first = (start + span / 4).clamp(low, high - 1);
        let last = (end - 1 - span / 4).clamp(low, high - 1);
        // At a thin contact or a small retreat, the exact frame line may
        // consist entirely of transparent pixels. Verify the adjacent painted
        // surface too, within the same reach used to retain the contact.
        let first = if end == high && span <= reach {
            first.min((high - 1 - reach).max(low))
        } else {
            first
        };
        let last = if start == low && span <= reach {
            last.max((low + reach).min(high - 1))
        } else {
            last
        };
        [
            (midpoint + (near.clamp(low, high - 1) - midpoint) / 2),
            first,
            last,
        ]
    };
    let x = probes(left, right, b.left, b.right, at.0);
    let y = probes(top, bottom, b.top, b.bottom, at.1);
    // Probe across the contact. A transparent corner or a narrow intervening
    // surface at one point shouldn't hide the rest of the target's edge.
    let points = std::array::from_fn(|i| (x[i / 3], y[i % 3]));
    Some((i64::from(width.max(0)) * i64::from(height.max(0)), points))
}

fn grouping_visual_target(windows: &HashMap<isize, WidgetWindow>, target: HWND) -> HWND {
    windows
        .get(&(target.0 as isize))
        .filter(|entry| entry.widget)
        .and_then(|entry| entry.parent)
        .unwrap_or(target)
}

pub(super) fn hide_drop_outline(behavior: &Behavior) {
    if let Ok(mut guard) = behavior.drop_preview.try_borrow_mut()
        && let Some(preview) = guard.as_mut()
    {
        preview.hide();
    }
}

/// Windows hit the dragged fence here. Walk from directly beneath it so
/// click-through overlays higher in the stack cannot obscure a group preview.
fn widget_surface_behind(windows: &[HWND], source: HWND, at: (i32, i32)) -> Option<HWND> {
    surface_beneath(windows, source, at, |_| false)
}

pub(super) fn surface_beneath(
    windows: &[HWND],
    source: HWND,
    at: (i32, i32),
    skip: impl Fn(HWND) -> bool,
) -> Option<HWND> {
    let source_index = windows.iter().position(|&window| window == source)?;
    windows[source_index + 1..].iter().copied().find(|&hwnd| {
        if skip(hwnd) || !desktop::is_visible(hwnd) {
            return false;
        }
        let rect = window::window_rect(hwnd);
        if at.0 < rect.left
            || at.0 >= rect.right
            || at.1 < rect.top
            || at.1 >= rect.bottom
            || !desktop::has_visible_surface(hwnd)
        {
            return false;
        }
        !pass_through(hwnd)
            && window::window_region_contains(hwnd, at.0 - rect.left, at.1 - rect.top)
    })
}

pub(super) fn pass_through(hwnd: HWND) -> bool {
    // Some overlays use constant alpha zero without the WS_EX_TRANSPARENT bit.
    // Visible app windows still block a drop, including partially transparent ones.
    let ex = desktop::ex_style(hwnd);
    let click_through = ex & (style::EX_LAYERED | style::EX_TRANSPARENT)
        == (style::EX_LAYERED | style::EX_TRANSPARENT);
    click_through
        || desktop::has_zero_layer_alpha(hwnd, ex)
        || (desktop::window_pid(hwnd) == std::process::id()
            && matches!(
                desktop::class_name(hwnd).as_str(),
                crate::shadow::SHADOW_CLASS
                    | crate::shadow::GRAB_EDGE_CLASS
                    | crate::drop_preview::DROP_PREVIEW_CLASS
                    | crate::drag_guides::DRAG_GUIDE_CLASS
            ))
}

pub(super) fn widget_drop_feedback(
    behavior: &Behavior,
    source: HWND,
    target: Option<HWND>,
    radius: f32,
    at: (i32, i32),
) {
    let carried = behavior
        .drop_preview
        .try_borrow()
        .ok()
        .and_then(|preview| preview.as_ref()?.tile_rect(at));
    let (target, point) = match carried {
        Some(rect) if target.is_none() => edge_contact(behavior, None, Some(source), &rect, at),
        _ => (target, at),
    };
    let receiver =
        target.map(|hwnd| grouping_visual_target(&behavior.widget_windows.borrow(), hwnd));
    // Keep the same edge hysteresis even with no animated tile.
    behavior.drag_contacts.borrow_mut().tile_target = receiver.map(|hwnd| (source, hwnd));
    let pressure = behavior.jelly_enabled().then(|| {
        super::elastic::tile_contact(
            behavior,
            source,
            receiver.or(Some(source)),
            carried,
            radius,
            point,
        );
        super::jelly::contact(source, receiver, Some(source), point, carried, true)
    });
    if let Ok(mut preview) = behavior.drop_preview.try_borrow_mut()
        && let Some(preview) = preview.as_mut()
    {
        if preview.move_tile(at, pressure) {
            return;
        }
        if let Some(hwnd) = target {
            let target_radius = behavior
                .fence_views
                .borrow()
                .get(&(hwnd.0 as isize))
                .and_then(|weak| weak.upgrade())
                .and_then(|view| {
                    view.try_borrow()
                        .ok()?
                        .as_ref()
                        .map(|v| v.theme.corner_radius)
                })
                .unwrap_or(radius);
            preview.show_at(
                window::window_rect(hwnd),
                monitors::dpi_for_window(hwnd),
                target_radius,
                source,
            );
        } else {
            preview.hide();
        }
    }
}

fn title_drag_merge(
    view: &ViewCell,
    behavior: &Behavior,
    source: HWND,
    at: (i32, i32),
    hit: Option<HWND>,
) -> Option<HWND> {
    let widget = behavior
        .widget_windows
        .borrow()
        .get(&(source.0 as isize))
        .is_some_and(|entry| entry.widget);
    let tool = view
        .try_borrow()
        .ok()
        .is_some_and(|guard| guard.as_ref().is_some_and(FenceViewState::shows_tool));
    if widget || tool {
        return None;
    }
    // The same surface owns both the tab strip and body. A different fence's
    // covered title must not take priority over the body visible here.
    let target = hit?;
    if desktop::window_pid(target) != std::process::id()
        || desktop::class_name(target) != anchor::FENCE_CLASS
    {
        return None;
    }
    {
        let windows = behavior.widget_windows.borrow();
        if within_fence(&windows, source, target)
            || windows.get(&(target.0 as isize)).is_some_and(|w| w.widget)
        {
            return None;
        }
    }
    let receiver = behavior
        .fence_views
        .borrow()
        .get(&(target.0 as isize))?
        .upgrade()?;
    let slot = receiver.try_borrow().ok()?;
    let receiver = slot.as_ref()?;
    if receiver.locked || receiver.shows_tool() {
        return None;
    }
    drop(slot);
    point_on_merge_title(target, at).then_some(target)
}

/// Find the tab destination for a tab already being torn out.
pub(super) fn merge_target_at(me: HWND, point: (i32, i32)) -> Option<HWND> {
    desktop::windows_of_class(anchor::FENCE_CLASS)
        .into_iter()
        .find(|&w| w != me && desktop::is_visible(w) && point_on_merge_title(w, point))
}

fn point_on_merge_title(w: HWND, point: (i32, i32)) -> bool {
    let r = window::window_rect(w);
    let title_h =
        (pecofence_render::theme::TITLE_HEIGHT * monitors::dpi_for_window(w).max(96) as f32 / 96.0)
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
/// Apply the same group/tab/placement preview to either title drag loop.
pub(super) fn update_drag_feedback(
    behavior: &Behavior,
    hwnd: HWND,
    rect: &RECT,
    hang: (i32, i32),
    target: TitleDragTarget,
    guides: &[GuideLine],
    radius_dip: f32,
) {
    if target.tabs.is_some() || target.group().is_some() {
        show_guides(behavior, hwnd, &[]);
        return;
    }
    if target.contact {
        hide_drop_outline(behavior);
        show_guides(behavior, hwnd, &[]);
        return;
    }
    let dpi = monitors::dpi_for_window(hwnd).max(96);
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
    let axes = sizing.unwrap_or_else(|| behavior.hosted_drag.get().axes);
    // A resizing group already owns the complete ruler for its contents
    // (refreshed after layout). Never mix in the parent's or monitor's gaps.
    let measures = if behavior.magnets.settings.get().smart.distances
        && !(sizing.is_some() && behavior.has_panel_children(hwnd))
    {
        let desktop = !behavior
            .widget_windows
            .borrow()
            .get(&(hwnd.0 as isize))
            .is_some_and(|w| w.panel_slot.is_some());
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

/// Both the native move loop and captured title drags use this path.
/// The response is complete before the optional visual pass sees it.
pub(super) fn resolve_drag_contacts(
    behavior: &Behavior,
    hwnd: HWND,
    rect: RECT,
    start: RECT,
    members: &[GroupMember],
    point: (i32, i32),
) -> super::collision::DragResponse {
    let response = super::collision::drag_selection(behavior, hwnd, rect, start, members, point);
    super::elastic::show_contacts(behavior, &response);
    response
}

/// Drag or resize over: outline and guides go away (and the next Alt press is masked again).
pub(super) fn hide_drag_feedback(behavior: &Behavior) {
    behavior.magnets.reset();
    behavior.group_resize_grip.set(None);
    behavior.drag_contacts.take();
    super::jelly::clear();
    super::elastic::clear(behavior);
    behavior.hosted_drag.set(Default::default());
    behavior.caption_preview.set(None);
    ALT_SEEN.with(|s| s.set(false));
    hide_drop_outline(behavior);
    if let Ok(mut guides) = behavior.drag_guides.try_borrow_mut()
        && let Some(guides) = guides.as_mut()
    {
        guides.hide();
    }
}

/// Only independent desktop fences can be snap obstacles. A panel follows
/// its group, so its edges must never feed back into the group's own sizing.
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
pub(super) fn other_windows(behavior: &Behavior, me: HWND, members: &[GroupMember]) -> Vec<HWND> {
    let windows = behavior.widget_windows.borrow();
    let mut home = me;
    for _ in 0..windows.len() {
        let Some(parent) = windows.get(&(home.0 as isize)).and_then(|w| w.parent) else {
            break;
        };
        home = parent;
    }
    desktop::windows_of_class(anchor::FENCE_CLASS)
        .into_iter()
        .filter(|&w| {
            w != me
                && w != home
                && !members.iter().any(|m| m.hwnd == w)
                && desktop::is_visible(w)
                && !anchor::is_desktop_fence(w)
                && windows
                    .get(&(w.0 as isize))
                    .is_none_or(|entry| !entry.hosted)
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
    use super::{SizingEdges, contact_samples, fit_hosted_resize};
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

    #[test]
    fn a_carried_subtree_leaves_its_sibling_and_the_siblings_children_targetable() {
        use super::{WidgetWindow, valid_grouping_window, within_fence};
        use pecofence_platform::HWND;
        use std::collections::HashMap;

        let hwnd = |id: usize| HWND(id as _);
        // root > group > {source > carried child, target > nested target}
        let windows: HashMap<_, _> = [
            (1, None),
            (2, Some(1)),
            (3, Some(2)),
            (4, Some(3)),
            (5, Some(2)),
            (6, Some(5)),
        ]
        .into_iter()
        .map(|(id, parent)| {
            (
                id as isize,
                WidgetWindow {
                    fence: pecofence_core::FenceId::nil(),
                    widget: false,
                    movable: true,
                    parent: parent.map(hwnd),
                    accepts_widgets: true,
                    hosted: parent.is_some(),
                    panel_slot: None,
                },
            )
        })
        .collect();
        let source = hwnd(3);
        for id in 1..=6 {
            let candidate = hwnd(id);
            assert_eq!(
                within_fence(&windows, candidate, source),
                matches!(id, 3 | 4)
            );
            assert_eq!(
                within_fence(&windows, source, candidate),
                matches!(id, 1..=3)
            );
            assert_eq!(
                valid_grouping_window(&windows, Some(source), Some(hwnd(2)), candidate),
                matches!(id, 1 | 5 | 6)
            );
        }
    }

    #[test]
    fn a_hosted_resize_keeps_the_fixed_edges_inside_the_slot() {
        let slot = RECT {
            left: 10,
            top: 40,
            right: 410,
            bottom: 240,
        };
        let before = RECT {
            left: 120,
            top: 80,
            right: 340,
            bottom: 180,
        };
        let grow = RECT {
            left: -50,
            top: -20,
            ..before
        };
        assert_eq!(
            fit_hosted_resize(grow, before, slot, SizingEdges::from_wmsz(4), 140, 80),
            RECT {
                left: 10,
                top: 40,
                ..before
            }
        );
        let shrink = RECT {
            right: 135,
            bottom: 85,
            ..before
        };
        assert_eq!(
            fit_hosted_resize(shrink, before, slot, SizingEdges::from_wmsz(8), 140, 80),
            RECT {
                right: 260,
                bottom: 160,
                ..before
            }
        );
    }

    #[test]
    fn a_tight_hosted_slot_cannot_shift_the_fixed_edges() {
        let before = RECT {
            left: 120,
            top: 90,
            right: 340,
            bottom: 280,
        };
        let slot = RECT {
            left: 118,
            top: 145,
            right: 333,
            bottom: 225,
        };
        let wanted = RECT {
            left: 145,
            top: 165,
            right: 301,
            bottom: 215,
        };
        for edge in [1, 3, 4, 6, 7] {
            assert_eq!(
                fit_hosted_resize(wanted, before, slot, SizingEdges::from_wmsz(edge), 140, 100),
                before
            );
        }
    }

    #[test]
    fn the_carried_edge_can_contact_a_group_before_the_pointer_enters_it() {
        let group = RECT {
            left: -400,
            top: 100,
            right: -25,
            bottom: 440,
        };
        let mut carried = RECT {
            left: -60,
            top: 160,
            right: 180,
            bottom: 380,
        };
        let grab = (35, 172);
        let (area, [(x, y), ..]) = contact_samples(&carried, &group, grab, 2).unwrap();
        assert!(x < group.right && x >= carried.left && y >= carried.top && y < group.bottom);
        let other = RECT {
            left: 160,
            top: 250,
            right: 360,
            bottom: 490,
        };
        assert!(area > contact_samples(&carried, &other, grab, 2).unwrap().0);
        carried.left = group.right;
        let (area, points) = contact_samples(&carried, &group, grab, 2).unwrap();
        assert_eq!(area, 0);
        assert_eq!(points[0].0, group.right - 1);
        assert!(points.iter().any(|&(x, _)| x == group.right - 3));
        assert!(points.windows(2).any(|p| p[0].1 != p[1].1));
        carried.left += 5;
        assert!(contact_samples(&carried, &group, grab, 2).is_none());
        assert!(contact_samples(&carried, &group, grab, 6).is_some());
        carried.top = group.bottom;
        assert!(contact_samples(&carried, &group, grab, 6).is_none());
    }
}
