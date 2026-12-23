//! Latest-pointer window movement: applied on each mouse move (the backdrop catches up on the
//! next compositor tick), on the tick for what a mouse move left, and on the release.
use super::*;

pub(super) fn passed_drag_threshold(
    start: (i32, i32),
    point: (i32, i32),
    threshold: (i32, i32),
) -> bool {
    point.0.abs_diff(start.0) > threshold.0 as u32 || point.1.abs_diff(start.1) > threshold.1 as u32
}

/// A grab offset measured at `from_dpi`, for a window now at `to_dpi`: a drag onto a monitor
/// with another scale resizes the window (WM_DPICHANGED), so the cursor keeps holding the same
/// point of it only if the offset scales too. Unknown DPI (0) leaves it as it is.
pub(super) fn grab_offset_for_dpi(offset: (i32, i32), from_dpi: u32, to_dpi: u32) -> (i32, i32) {
    if from_dpi == 0 || to_dpi == 0 || from_dpi == to_dpi {
        return offset;
    }
    let k = to_dpi as f32 / from_dpi as f32;
    (
        (offset.0 as f32 * k).round() as i32,
        (offset.1 as f32 * k).round() as i32,
    )
}

impl RemoteDrag {
    /// Keep only the newest sample. Mouse-up uses this too, so a fast gesture that
    /// finishes before the frame callback still reaches its final position.
    pub(super) fn track_pointer(&mut self, point: (i32, i32), threshold: (i32, i32)) {
        if point == self.last_pointer {
            return;
        }
        self.last_pointer = point;
        self.requests += 1;
        if !self.started && passed_drag_threshold(self.press, point, threshold) {
            self.started = true;
        }
        if self.started {
            self.pending_pointer = Some(point);
        }
    }
}

/// HWND placement and its wallpaper update run together after the frame signal.
/// A final release point is supplied by WM_LBUTTONUP, never sampled from a cursor
/// that may already have moved on while the release waited in the message queue.
pub(super) fn flush_window_drag(
    view: &ViewCell,
    controller: HWND,
    now: Instant,
    release: Option<(i32, i32)>,
) -> bool {
    let (
        target_hwnd,
        point,
        press,
        offset,
        snapping,
        override_height,
        behavior,
        radius,
        group,
        hang,
        anchor,
        own_caption,
    ) = {
        let mut guard = view.borrow_mut();
        let Some(v) = guard.as_mut() else {
            return false;
        };
        let height = v
            .roll_anim
            .as_ref()
            .map(|a| a.height.value_at(now).round() as i32);
        // The room a rolled-up fence opens into (the landing outline keeps it on screen).
        let hang = v
            .remote_drag
            .as_ref()
            .filter(|d| d.hwnd == controller)
            .map_or_else(Default::default, |d| {
                v.open_hang_px(&window::window_rect(d.hwnd))
            });
        let modifier_changed = v.behavior.hosted_drag.get().modifier_changed(controller);
        let Some(drag) = v.remote_drag.as_mut() else {
            return false;
        };
        if let Some(point) = release {
            drag.track_pointer(point, window::drag_threshold());
        }
        if !drag.started {
            return false;
        }
        let Some(point) = drag
            .pending_pointer
            .take()
            .or_else(|| modifier_changed.then_some(drag.last_pointer))
        else {
            return false;
        };
        (
            drag.hwnd,
            point,
            drag.press,
            grab_offset_for_dpi(
                drag.offset,
                drag.offset_dpi,
                monitors::dpi_for_window(drag.hwnd),
            ),
            v.behavior.snapping.get(),
            (drag.hwnd == controller).then_some(height).flatten(),
            v.behavior.clone(),
            v.theme.corner_radius,
            match &drag.origin {
                WindowDragOrigin::Caption { rect, .. } if !drag.group.is_empty() => {
                    Some((*rect, drag.group.clone()))
                }
                _ => None,
            },
            hang,
            v.anchor.clone(),
            drag.hwnd == controller && matches!(drag.origin, WindowDragOrigin::Caption { .. }),
        )
    };
    let began = Instant::now();
    let old = window::window_rect(target_hwnd);
    let mut rect = RECT {
        left: point.0 - offset.0,
        top: point.1 - offset.1,
        right: point.0 - offset.0 + old.right - old.left,
        bottom: point.1 - offset.1 + override_height.unwrap_or(old.bottom - old.top),
    };
    behavior
        .hosted_drag
        .set(hosted::DragState::moving(controller, press, point));
    let raw = rect;
    let mut feedback = if group.is_some() {
        TitleDragTarget::default()
    } else if own_caption {
        title_drag_target(view, &behavior, &anchor, target_hwnd, point, false)
    } else {
        TitleDragTarget {
            tabs: merge_target_at(target_hwnd, point),
            ..Default::default()
        }
    };
    let enter_panel_target = own_caption && feedback.takes_panel(&behavior, target_hwnd);
    let mut hosted = if own_caption && group.is_none() && !enter_panel_target {
        snap_hosted_drag(view, &behavior, target_hwnd, point, &mut rect)
    } else {
        None
    };
    let response = if own_caption {
        let (start, members) = group.as_ref().map_or((old, &[][..]), |(start, members)| {
            (*start, members.as_slice())
        });
        resolve_drag_contacts(&behavior, target_hwnd, raw, start, members, point)
    } else {
        super::collision::DragResponse::default()
    };
    if let Some(feedback) = &mut hosted {
        response.follow_hosted(
            &behavior,
            target_hwnd,
            point,
            raw,
            &mut rect,
            &mut feedback.lines,
        );
    } else if !enter_panel_target {
        response.correct(&mut rect);
    }
    feedback.contact = response.touching.is_some();
    let target = feedback.tabs.map_or(0, |h| h.0 as isize);
    let target_done = Instant::now();
    let mut guides = Vec::new();
    let mut placed = Vec::new();
    let mut group_measure = None;
    if let Some((start, members)) = &group {
        let windows = other_windows(&behavior, target_hwnd, members);
        let others: Vec<_> = windows.iter().copied().map(window::window_rect).collect();
        let snap = if behavior.snapping.get() && !snap_paused() {
            Some(behavior.magnets.plan(
                target_hwnd,
                monitors::dpi_for_window(target_hwnd),
                members,
                windows.into_iter(),
            ))
        } else {
            behavior.magnets.reset();
            None
        };
        let bounds;
        (placed, guides, bounds) = place_group(
            &mut rect,
            start,
            members,
            &others,
            work_area_under,
            snap,
            response.axes(),
        );
        group_measure = Some((bounds, others));
    } else if snapping
        && target == 0
        && feedback.group().is_none()
        && hosted.is_none()
        && !snap_paused()
    {
        let before = rect;
        guides = snap_rect(
            &behavior,
            &mut rect,
            target_hwnd,
            monitors::dpi_for_window(target_hwnd),
        );
        response.free_snap(before, &mut rect, &mut guides);
    } else {
        behavior.magnets.reset();
    }
    let snap_done = Instant::now();
    let (queue, requests, applied) = {
        let mut guard = view.borrow_mut();
        let Some(v) = guard.as_mut() else {
            return false;
        };
        let Some(drag) = v.remote_drag.as_mut().filter(|d| d.hwnd == target_hwnd) else {
            return false;
        };
        drag.merge_target = target;
        if rect != old {
            drag.applied += 1;
        }
        drag.moved_once = true;
        let (requests, applied, own) = (drag.requests, drag.applied, drag.hwnd == v.hwnd);
        // As in the system's move loop (`nc::on_moving`): a fence dragged by its own title
        // shows through while the drop would make it a tab. (Liquid Glass drags come this way.)
        v.merge_carry(own && target != 0);
        (v.queue.clone(), requests, applied)
    };
    let moved = rect != old;
    if moved {
        let _ = window::set_window_bounds(
            target_hwnd,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
        );
    }
    if release.is_none() {
        queue_caption_preview(&behavior, &queue, target_hwnd, point, &feedback);
    }
    match &group {
        Some((_, members)) => {
            move_members(members, &placed);
            if let Some((bounds, others)) = group_measure {
                show_distances(
                    &behavior,
                    target_hwnd,
                    bounds,
                    &others,
                    work_area_under(&bounds),
                    None,
                    &guides,
                );
            }
        }
        None if let Some(feedback) = hosted.as_ref() => {
            hide_drop_outline(&behavior);
            show_hosted_guides(&behavior, target_hwnd, rect, feedback, None);
        }
        None => update_drag_feedback(
            &behavior,
            target_hwnd,
            &rect,
            hang,
            feedback,
            &guides,
            radius,
        ),
    }
    tracing::trace!(target: "pecofence::drag_frame", requests, applied, finish = release.is_some(),
        members = placed.len(),
        target_us = target_done.duration_since(began).as_micros(),
        snap_us = snap_done.duration_since(target_done).as_micros(),
        move_us = snap_done.elapsed().as_micros(), "window drag frame");
    moved && target_hwnd == controller
}
