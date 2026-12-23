//! Non-client / title-row / sizing / moving / geometry messages.

use super::*;

// Keep DWM materials in their "active" state even though we never activate.
pub(super) fn on_ncactivate_acrylic(
    _h: &HandlerCtx,
    hwnd: HWND,
    _wparam: usize,
    _lparam: isize,
) -> Option<isize> {
    Some(window::def_window_proc(hwnd, msg::WM_NCACTIVATE, 1, -1))
}

pub(super) fn on_windowposchanging(
    h: &HandlerCtx,
    hwnd: HWND,
    _wparam: usize,
    lparam: isize,
) -> Option<isize> {
    if !anchor::is_anchoring() {
        // SAFETY: lparam is the WINDOWPOS of the message being processed.
        unsafe { window::windowpos_deny_zorder_change(lparam) };
    } else if let Ok(mut guard) = h.view.try_borrow_mut()
        && let Some(v) = guard.as_mut()
        && v.vis_fade.is_some()
    {
        // Counted for the fade's debug line.
        v.fade_trace.zorder_moves += 1;
    }
    // Prepare the new sampling transform before the HWND moves. The following WM_MOVE
    // finds the same rectangle and only moves the shadow. Resizes remain in WM_SIZE,
    // after the composition surfaces and their rounded clip have the new dimensions.
    if let Ok(mut guard) = h.view.try_borrow_mut()
        && let Some(v) = guard.as_mut()
        && v.theme.liquid_glass
        // SAFETY: this is the WINDOWPOS of the message; fences are top-level windows.
        && let Some(next) = unsafe {
            window::windowpos_move_rect(lparam, window::window_rect(hwnd))
        }
    {
        if h.behavior.defer_backdrop.get() {
            // A title drag moves the window on every mouse move: the next frame redraws the
            // glass for where it is then (`FenceWindow::on_frame`).
            v.backdrop_stale = true;
            v.frames.request();
            return None;
        }
        let started = Instant::now();
        let old_ink = v.material_foreground().text_primary;
        if v.update_backdrop_at(next) {
            if old_ink != v.material_foreground().text_primary || v.row_metrics().is_some() {
                let _ = v.redraw();
            } else {
                let _ = v.redraw_chrome_only();
            }
            tracing::trace!(
                us = started.elapsed().as_micros(),
                "GPU glass move preparation"
            );
        }
    }
    None
}

pub(super) fn on_nchittest(
    h: &HandlerCtx,
    hwnd: HWND,
    _wparam: usize,
    lparam: isize,
) -> Option<isize> {
    let HandlerCtx { view, .. } = h;
    let x = msg::lo_i16(lparam);
    let y = msg::hi_i16(lparam);
    // The Start menu in front: this fence takes the press that may follow as an ordinary window.
    if anchor::follow_shell_flyout(&[hwnd]) > 0 {
        let front = desktop::foreground_window();
        tracing::info!(
            fence = %h.fence_id,
            no_activate = desktop::ex_style(hwnd) & style::EX_NOACTIVATE != 0,
            front_class = %desktop::class_name(front),
            front_band = desktop::window_band(front),
            button_down = window::primary_button_down_async(),
            "hit test: the fence's no-activate style follows the window in front"
        );
    }
    // WindowFromPoint & friends send WM_NCHITTEST synchronously while another
    // arm may hold the borrow: degrade to HTCLIENT instead of panicking.
    let Ok(guard) = view.try_borrow() else {
        return Some(msg::HTCLIENT);
    };
    let Some(v) = guard.as_ref() else {
        return Some(msg::HTCLIENT);
    };
    let mut rect = window::window_rect(hwnd);
    // A height animation in a window that keeps its size: below the part that shows, a fence
    // that opens is already there (the press is on it), one that rolls up is gone, and
    // nothing takes the press for those 150 to 350 ms.
    if let Some((shown, shrinks)) = v.behavior.step_height(hwnd) {
        if y >= rect.top + shown && y < rect.bottom {
            return Some(if shrinks {
                msg::HTNOWHERE
            } else {
                msg::HTCLIENT
            });
        }
        rect.bottom = rect.top + shown;
    }
    let hit = hit_code(v, &rect, x, y, v.locked);
    // The roll animation owns the window bounds until it lands.
    if v.roll_anim.is_some() && (msg::HTLEFT..=msg::HTBOTTOMRIGHT).contains(&hit) {
        return Some(msg::HTCLIENT);
    }
    Some(hit)
}

/// What WM_NCHITTEST answers for the screen point (`x`, `y`) of the fence at `rect`. `locked` is
/// the fence's lock (no resize edges, the title only takes clicks); it is a parameter so that a
/// press on a locked fence can ask what the point would do without the lock (`lock_refuses`).
pub(super) fn hit_code(v: &FenceViewState, rect: &RECT, x: i32, y: i32, locked: bool) -> isize {
    let scale = v.scale();
    let border = (RESIZE_BORDER_DIP * scale).round() as i32;
    // Beside a left tab column there is no title row: the column is the title bar. A fence
    // with 「不显示」 has none while it is open (`row_gone`).
    let title_h = if v.tabs_on_rail() { 0 } else { v.row_h_px() };
    let left = x - rect.left;
    let top = y - rect.top;
    let right = rect.right - x;
    let bottom = rect.bottom - y;
    let w = rect.right - rect.left;
    let h = rect.bottom - rect.top;
    if left < 0 || top < 0 || left >= w || top >= h {
        return msg::HTNOWHERE;
    }
    // 像桌面一样排列: no title row or resize edges; the icons take every click.
    if v.bare() {
        return msg::HTCLIENT;
    }
    let rolled = v.rolled_up;
    // Tab headers and the title bar's buttons take clicks (switch / drag out,
    // up, roll); the rest of the title row moves the window, and so does the
    // free part of a left tab column. A fence collapsed to its column has no
    // resize edges.
    let in_rail = left < v.content_x;
    let on_control = v.tab_at(left, top).is_some()
        || v.up_button_at(left, top)
        || v.chevron_at(left, top)
        || v.filter_tag_clear_at(left, top);
    let clear_of_edges = if in_rail {
        rolled || (left >= border && bottom > border)
    } else {
        top < title_h && left >= border && right > border
    };
    if on_control && clear_of_edges {
        return msg::HTCLIENT;
    }
    if locked {
        // Locked: no resize edges; the title still takes clicks/menus.
        return if top < title_h || in_rail {
            msg::HTCAPTION
        } else {
            msg::HTCLIENT
        };
    }
    if rolled && (v.tabs_on_rail() || v.compact_collapsed) {
        // Collapsed to the column, or a title row as wide as it needs
        // (`rollUp.compactRolled`): it only moves.
        return msg::HTCAPTION;
    }
    if rolled {
        // Title-only (Fences): only the width resizes; the rest of the strip,
        // corners included, moves the window.
        return if left < border {
            msg::HTLEFT
        } else if right <= border {
            msg::HTRIGHT
        } else {
            msg::HTCAPTION
        };
    }
    // The overlay scrollbar's 12 DIP strip lies under the right resize border: while the
    // content scrolls, the bar takes the pointer in the content area and the border keeps only
    // the outermost few DIPs there. (`scroll_max` lays the content out: asked only near the
    // right edge.)
    let right_border = if right <= border
        && top >= title_h.max(border)
        && !in_rail
        && bottom > border
        && v.scroll_max() > 0.0
    {
        (SCROLLBAR_RESIZE_BORDER_DIP * scale).round() as i32
    } else {
        border
    };
    let corner = (RESIZE_CORNER_DIP * scale).round() as i32;
    match resize_edge_at(
        (left, top, right, bottom),
        (w, h),
        border,
        right_border,
        corner,
    ) {
        // Without a title row the top edge is what moves the fence (GitHub #283: the place
        // of the row did, and that place is the icons' now); the other edges and all four
        // corners size it as before.
        Some(msg::HTTOP) if v.row_gone() => msg::HTCAPTION,
        Some(code) => code,
        None if top < title_h || in_rail => msg::HTCAPTION,
        None => msg::HTCLIENT,
    }
}

/// A press at the screen point (`x`, `y`) of a locked fence lands where the fence would move
/// or resize without the lock: a drag from there is one the lock refuses (`lock_press`).
pub(super) fn lock_refuses(v: &FenceViewState, rect: &RECT, x: i32, y: i32) -> bool {
    v.locked
        && matches!(
            hit_code(v, rect, x, y, false),
            msg::HTCAPTION
                | msg::HTLEFT
                | msg::HTRIGHT
                | msg::HTTOP
                | msg::HTBOTTOM
                | msg::HTTOPLEFT
                | msg::HTTOPRIGHT
                | msg::HTBOTTOMLEFT
                | msg::HTBOTTOMRIGHT
        )
}

pub(super) fn on_ncmousemove(
    h: &HandlerCtx,
    hwnd: HWND,
    wparam: usize,
    lparam: isize,
) -> Option<isize> {
    let HandlerCtx {
        view,
        behavior,
        menu_open,
        in_size_move,
        ..
    } = h;
    let mut guard = view.borrow_mut();
    if let Some(v) = guard.as_mut() {
        v.note_pointer_move();
        // A title press on a locked fence that turns into a drag: the lock glyph pulses.
        v.note_lock_drag((msg::lo_i16(lparam), msg::hi_i16(lparam)));
        v.forget_arrow_click((msg::lo_i16(lparam), msg::hi_i16(lparam)));
        // Beside a left tab column the column is the title bar (the only caption area there).
        let top = window::window_rect(hwnd).top;
        let is_title = wparam as isize == msg::HTCAPTION
            && (v.tabs_on_rail() || msg::hi_i16(lparam) - top < v.row_h_px());
        let (item, title) = v.set_hover(None, is_title);
        if title {
            let _ = v.redraw_chrome_only();
        }
        // Explorer's single-click open: a rest on the title gives the fence the keyboard after
        // the hover time (`on_timer_hover_select`), so F2 there reaches it.
        if title && is_title && behavior.single_click.get() {
            window::set_timer(hwnd, TIMER_HOVER_SELECT, Tooltip::hover_delay_ms());
        }
        // The Task View glyph of a single title lies on the caption: its infotip (the desktops
        // the fence shows on) is armed here, as is a cut filter tag's (the whole filter);
        // elsewhere on the caption no infotip shows.
        let pt = window::screen_to_client(
            hwnd,
            pecofence_platform::POINT {
                x: msg::lo_i16(lparam),
                y: msg::hi_i16(lparam),
            },
        );
        let tip = if v.title_row_unseen() {
            // 鼠标移入时保持透明 with the title row folded away: nothing of the row is drawn,
            // so nothing in it has an infotip.
            None
        } else if v.desktop_glyph_at(pt.x, pt.y) {
            Some(TipTarget::Desktops)
        } else if v.lock_glyph_at(pt.x, pt.y) {
            Some(TipTarget::Lock)
        } else if v.cut_filter_tag_at(pt.x, pt.y) {
            Some(TipTarget::FilterTag)
        } else if v.count_tip.is_some() && v.count_capsule_at(pt.x, pt.y) {
            Some(TipTarget::Count)
        } else {
            // A title cut short with an ellipsis: the caption shows all of it, as a cut tab
            // caption does. A rolled-up fence that the resting pointer is about to expand
            // shows none: the tip would come up over the icons as they appear.
            let expands = v.rolled_up && !v.behavior.click_to_expand.get();
            (is_title && !expands && v.lone_title_cut()).then_some(TipTarget::Title)
        };
        v.update_tip_target(tip, pt.x, pt.y);
        if item && !v.rolled_up {
            let _ = v.redraw_content();
        }
        // Click-to-expand pressed and now moving: hand the drag to the
        // system move loop (the press itself was swallowed).
        if v.click_pending.is_some() {
            drop(guard);
            drag_click_pending(h, hwnd, (msg::lo_i16(lparam), msg::hi_i16(lparam)));
            return Some(0);
        }
        if v.rolled_up
            && !v.peeking
            && !v.peek_blocked
            && v.roll_anim.is_none()
            && behavior.hover_peek.get()
            && !behavior.click_to_expand.get()
            && !in_size_move.get()
            && !menu_open.get()
        {
            arm_peek_open(h, hwnd);
        }
        behavior.note_rolled_title_pointer(v.rolled_up || v.peeking);
        if v.peeking {
            window::kill_timer(hwnd, TIMER_PEEK_CLOSE);
        }
        window::track_mouse_leave_nc(hwnd);
    }
    None
}

pub(super) fn on_ncmouseleave(
    h: &HandlerCtx,
    hwnd: HWND,
    _wparam: usize,
    _lparam: isize,
) -> Option<isize> {
    let HandlerCtx {
        view, peek_armed, ..
    } = h;
    // Leaving the title into the content is not leaving the window; leaving
    // onto a menu / an overlapping fence is, even while the cursor is still
    // inside our RECT. Hit-test before the borrow: WindowFromPoint sends
    // WM_NCHITTEST synchronously.
    let pt = window::cursor_pos();
    let inside = desktop::root_ancestor(desktop::window_from_point(pt.x, pt.y)) == hwnd;
    if !inside {
        // Still over our own client area (the chevron box, a tab): the
        // pending hover-peek keeps counting; WM_MOUSEMOVE takes over.
        window::kill_timer(hwnd, TIMER_PEEK_OPEN);
        peek_armed.set(false);
        note_peek_passed(h);
    }
    // A press on the title row pairs only with a release there: once the pointer has left the
    // non-client area (into the chevron, a tab, another window) the release goes elsewhere,
    // and a later release on the title must not act on the old press.
    h.ncrbutton_press.set(false);
    // A click-to-expand press holds the mouse captured until its release or drag: leaving the
    // row then is part of that drag.
    let captured = window::get_capture() == hwnd;
    let mut guard = view.borrow_mut();
    if let Some(v) = guard.as_mut() {
        if !captured {
            v.click_pending = None;
        }
        if !inside {
            v.set_mouse_inside(false);
            v.lift_peek_block("the pointer left the title row");
        }
        // Off the Task View glyph's or the filter tag's caption spot: its infotip goes
        // (WM_MOUSEMOVE decides over the client area).
        if matches!(
            v.tip_target,
            Some(
                TipTarget::Desktops
                    | TipTarget::FilterTag
                    | TipTarget::Lock
                    | TipTarget::Title
                    | TipTarget::Count
            )
        ) {
            v.hide_tip();
        }
        // Onto a control of the title row (a tab, the chevron box): still the row. This
        // message can come after the WM_MOUSEMOVE there, which already counted the row as
        // hovered, and clearing it hid the chevron until the pointer moved again.
        let c = window::screen_to_client(hwnd, pt);
        if (v.rolled_up || v.peeking) && !(inside && v.title_row_at(c.x, c.y)) {
            h.behavior.note_rolled_title_pointer(false);
        }
        if v.title_hover && !(inside && v.title_row_at(c.x, c.y)) {
            v.title_hover = false;
            let _ = v.redraw_chrome_only();
        }
        if v.peeking {
            window::set_timer(hwnd, TIMER_PEEK_CLOSE, PEEK_CLOSE_MS);
        }
    }
    None
}

pub(super) fn on_nclbuttondown(
    h: &HandlerCtx,
    hwnd: HWND,
    wparam: usize,
    lparam: isize,
) -> Option<isize> {
    let HandlerCtx {
        view,
        queue,
        behavior,
        peek_armed,
        ..
    } = h;
    // A zoomed fence stays where the zoom put it: no title drag, no edge resize, so the
    // rect it goes back to is still the one it came from (`fence_window/zoom.rs`).
    if view.borrow().as_ref().is_some_and(|v| v.zoom_busy()) {
        return Some(0);
    }
    // Title press (drag start / click): raise above the other fences once the
    // modal move loop returns. A pending hover-peek must not open inside that
    // loop (SC_MOVE caption press or SC_SIZE edge press alike).
    window::kill_timer(hwnd, TIMER_PEEK_OPEN);
    peek_armed.set(false);
    behavior.roll_quick.set(false);
    if let Some(v) = view.borrow_mut().as_mut() {
        v.suppress_dblclk = false;
        v.hide_tip_now("press on the title row");
        v.cancel_pending_rename();
    }
    queue.push(Command::RaiseFence(hwnd));
    if wparam as isize == msg::HTCAPTION {
        let start = (msg::lo_i16(lparam), msg::hi_i16(lparam));
        let rect = window::window_rect(hwnd);
        let custom = {
            let mut guard = view.borrow_mut();
            if let Some(v) = guard.as_mut() {
                if v.locked {
                    // No drag, but with 「单击标题时展开」 a click on the title still expands it,
                    // or rolls it up again (the drag handed over on a move is refused by
                    // WM_SYSCOMMAND, which pulses the lock glyph). Without it, a move past the
                    // drag threshold with the button held pulses the glyph (`note_lock_drag`).
                    v.lock_refused = false;
                    v.lock_press = (!behavior.click_to_expand.get()).then_some(LockPress {
                        at: start,
                        leave_only: false,
                    });
                    if behavior.click_to_expand.get() {
                        v.click_pending = Some(start);
                        drop(guard);
                        window::set_capture(hwnd);
                    }
                    return Some(0);
                }
                if v.theme.liquid_glass {
                    v.height_step_dropped();
                    v.height_anim = None;
                    v.glide = None;
                    v.remote_drag = Some(RemoteDrag {
                        hwnd,
                        fence: v.fence_id,
                        offset: (start.0 - rect.left, start.1 - rect.top),
                        offset_dpi: monitors::dpi_for_window(hwnd),
                        merge_target: 0,
                        moved_once: false,
                        // 「单击标题时展开」: a click without a drag expands a rolled fence and
                        // rolls an open one up again.
                        origin: WindowDragOrigin::Caption {
                            rect,
                            click_expand: behavior.click_to_expand.get(),
                        },
                        group: group_members(behavior, hwnd),
                        press: start,
                        last_pointer: start,
                        pending_pointer: None,
                        started: false,
                        requests: 0,
                        applied: 0,
                    });
                    true
                } else {
                    false
                }
            } else {
                false
            }
        };
        if custom {
            focus_session(view, hwnd);
            window::set_capture(hwnd);
            return Some(0);
        }
    }
    // A title or edge press takes the keyboard like a content click (and the Glass drag above):
    // Ctrl+Z after a move or resize, Delete and F2 reach this fence, not the window in front.
    focus_session(view, hwnd);
    if wparam as isize == msg::HTCAPTION && behavior.click_to_expand.get() {
        // Swallow the press: a release without a drag expands a rolled fence and rolls an open
        // one up again; a drag hands over to SC_MOVE. The mouse is captured, so a first move
        // that already leaves the title row still arrives (WM_MOUSEMOVE, WM_LBUTTONUP).
        let mut guard = view.borrow_mut();
        if let Some(v) = guard.as_mut() {
            v.click_pending = Some((msg::lo_i16(lparam), msg::hi_i16(lparam)));
            drop(guard);
            window::set_capture(hwnd);
            return Some(0);
        }
    }
    None
}

/// Click-to-expand (`click_pending`, the swallowed title press): the pointer moved to `pt`
/// (screen px) with the button held. Past the drag threshold the press becomes a title drag
/// in the system move loop, grabbed at the press point, so the fence follows the pointer from
/// the first step however far that one went. True while a press was pending.
pub(super) fn drag_click_pending(h: &HandlerCtx, hwnd: HWND, pt: (i32, i32)) -> bool {
    let start = {
        let mut guard = h.view.borrow_mut();
        let Some(v) = guard.as_mut() else {
            return false;
        };
        let Some((px, py)) = v.click_pending else {
            return false;
        };
        if !window::key_down(msg::VK_LBUTTON) {
            // The release went elsewhere: no click, no drag.
            v.click_pending = None;
            drop(guard);
            window::release_capture();
            return true;
        }
        let (tx, ty) = window::drag_threshold();
        if (pt.0 - px).abs() <= tx && (pt.1 - py).abs() <= ty {
            return true;
        }
        v.click_pending = None;
        (px, py)
    };
    tracing::info!(
        fence = %h.fence_id,
        moved = ?(pt.0 - start.0, pt.1 - start.1),
        "click-to-expand press became a title drag"
    );
    // ReleaseCapture sends WM_CAPTURECHANGED synchronously: no borrow held.
    window::release_capture();
    window::send_message(
        hwnd,
        msg::WM_SYSCOMMAND,
        SC_MOVE_CAPTION,
        msg::make_lparam(start.0, start.1),
    );
    true
}

/// Click-to-expand: the swallowed title press was released without a drag (wherever the
/// pointer is: the press captured the mouse). The click toggles the roll. True when a press
/// was pending.
pub(super) fn release_click_pending(h: &HandlerCtx, hwnd: HWND) -> bool {
    let pending = h.view.borrow_mut().as_mut().is_some_and(|v| {
        let e = v.click_pending.take().is_some();
        if e {
            // The next press may arrive as WM_NCLBUTTONDBLCLK; it must not toggle the fence
            // again (this click already did).
            v.suppress_dblclk = true;
        }
        e
    });
    if !pending {
        return false;
    }
    if window::get_capture() == hwnd {
        window::release_capture();
    }
    tracing::info!(fence = %h.fence_id, "title clicked: click-to-expand toggles the roll");
    h.queue.push(Command::ToggleRollUp(h.fence_id));
    // A title click ends the desktop selection, as a click elsewhere would.
    if !h.behavior.selection.borrow().is_empty() {
        h.queue.push(Command::ClearFenceSelection);
    }
    true
}

pub(super) fn on_nclbuttonup(
    h: &HandlerCtx,
    hwnd: HWND,
    _wparam: usize,
    _lparam: isize,
) -> Option<isize> {
    if release_click_pending(h, hwnd) {
        return Some(0);
    }
    None
}

pub(super) fn on_nclbuttondblclk(
    h: &HandlerCtx,
    _hwnd: HWND,
    wparam: usize,
    _lparam: isize,
) -> Option<isize> {
    let HandlerCtx { view, queue, .. } = h;
    let fence_id = h.fence_id;
    // A zoomed fence stays where the zoom put it: no title drag, no edge resize, so the
    // rect it goes back to is still the one it came from (`fence_window/zoom.rs`).
    if view.borrow().as_ref().is_some_and(|v| v.zoom_busy()) {
        return Some(0);
    }
    // The bottom edge, as Windows' edges stretch a window: the height that shows every icon
    // (适应内容大小). DefWindowProc would stretch the fence to the screen's height instead.
    if wparam as isize == msg::HTBOTTOM {
        queue.push(Command::FitToContent(fence_id));
        return Some(0);
    }
    if wparam as isize == msg::HTCAPTION {
        let suppressed = view
            .borrow_mut()
            .as_mut()
            .is_some_and(|v| std::mem::take(&mut v.suppress_dblclk));
        if suppressed {
            // Second half of a double-click on a title that the first click
            // already expanded (click-to-expand): same click, nothing to do.
            return Some(0);
        }
        let was_peeking = view.borrow_mut().as_mut().map(|v| {
            let p = v.peeking;
            v.peeking = false;
            p
        });
        if was_peeking == Some(true) {
            // Already expanded by peek: commit the expanded state.
            queue.push(Command::CommitExpanded(fence_id));
        } else {
            queue.push(Command::ToggleRollUp(fence_id));
        }
        return Some(0);
    }
    None
}

// A right press in the non-client area (WM_NCRBUTTONDOWN, or WM_NCRBUTTONDBLCLK for the second
// press of a double-click) is remembered so the release pairs with it (`ncrbutton_press`);
// DefWindowProc still sees it.
pub(super) fn on_ncrbuttondown(
    h: &HandlerCtx,
    _hwnd: HWND,
    _wparam: usize,
    _lparam: isize,
) -> Option<isize> {
    h.ncrbutton_press.set(true);
    h.behavior.roll_quick.set(false);
    None
}

pub(super) fn on_ncrbuttonup(
    h: &HandlerCtx,
    hwnd: HWND,
    wparam: usize,
    lparam: isize,
) -> Option<isize> {
    let HandlerCtx {
        view,
        queue,
        peek_armed,
        ..
    } = h;
    let fence_id = h.fence_id;
    // The right button that cancelled a tab tear-off or an item drag is released over
    // whichever fence is under the pointer (the torn-off one, still fading out, sits with
    // its title row under it): no press here, no menu.
    if !h.ncrbutton_press.replace(false) {
        return Some(0);
    }
    // The ring that sizes the fence (6 DIPs wide, the top of the title row too) opens the
    // fence menu like the title: a right-click there did nothing.
    let hit = wparam as isize;
    let border = (msg::HTLEFT..=msg::HTBOTTOMRIGHT).contains(&hit);
    if border {
        tracing::debug!(hit, "fence menu from a right-click on the sizing border");
    }
    if hit == msg::HTCAPTION || border {
        // The peek must not open under the TrackPopupMenuEx loop.
        window::kill_timer(hwnd, TIMER_PEEK_OPEN);
        peek_armed.set(false);
        let fence = view
            .try_borrow()
            .ok()
            .and_then(|g| g.as_ref().map(|v| v.active))
            .unwrap_or(fence_id);
        queue.push(Command::FenceMenu {
            fence,
            x: msg::lo_i16(lparam),
            y: msg::hi_i16(lparam),
        });
        return Some(0);
    }
    None
}

/// `WM_SIZE`'s wparam for a window that was minimized.
const SIZE_MINIMIZED: usize = 1;

pub(super) fn on_size(h: &HandlerCtx, hwnd: HWND, wparam: usize, lparam: isize) -> Option<isize> {
    // A fence has no minimize box and no taskbar button, yet another program can minimize it
    // (one that puts every window away; Windows' own Show desktop and Win+M leave a tool
    // window alone). It then stayed a title-sized stub in the lower left corner of the desktop
    // with nothing to bring it back (feedback #254). Nothing is laid out for the stub: the
    // fence restores itself once this message is done (`misc::on_app_unminimize`).
    if wparam == SIZE_MINIMIZED {
        window::post_message(hwnd, WM_APP_UNMINIMIZE, 0, 0);
        return Some(0);
    }
    let HandlerCtx {
        view, in_size_move, ..
    } = h;
    let started = Instant::now();
    let w = msg::lo_i16(lparam);
    let h = msg::hi_i16(lparam);
    let mut guard = view.borrow_mut();
    if let Some(v) = guard.as_mut() {
        // A window created during early logon may have reported 96 DPI
        // before the display settled; re-read it on every size change. Not while the app
        // places the window: it has set the scale of the monitor the window goes to
        // (`restore_geometry`), and Windows reports the old one for the window until the
        // WM_DPICHANGED that follows. Taking it here set the scale three times for one scale
        // change (new, old, new), dropping every icon and label each time.
        let dpi_changed = !v.placing && v.apply_dpi(monitors::dpi_for_window(hwnd));
        v.note_edge_top();
        v.update_backdrop();
        let crop_done = Instant::now();
        // The parts of an animated step's draw, for the `resize stages` line.
        let (mut clip_us, mut surface_us) = (0, 0);
        let drawn = if v.height_animating() && v.behavior.step_height(hwnd).is_some() {
            // The animation's one resize: the frame draws its steps (`height_step_draw`).
            Ok(())
        } else if v.height_animating() {
            FenceViewState::trace_height_step(v.fence_id, w, h);
            // Frame-clock resize: the content surface is frozen at its
            // expanded size; only the chrome (backdrop, rim) follows.
            let clipped = v.update_shape_clip(w, h);
            clip_us = crop_done.elapsed().as_micros();
            let resized = clipped.and_then(|_| v.chrome_panel.resize(w, h));
            surface_us = crop_done.elapsed().as_micros() - clip_us;
            resized.and_then(|_| v.draw_chrome_panel())
        } else {
            // The cell grid is re-laid out for the new width: an edge the user drags glides
            // the icons to their new cells when the column count changes; any other resize
            // snaps (old origins would glide to the wrong places).
            let old_cw = v.content_size_px().0;
            let dragged = in_size_move.get() && !dpi_changed;
            v.layout_panels(w, h).and_then(|_| {
                v.reflow_items(old_cw, dragged);
                v.redraw()
            })
        };
        if let Err(e) = drawn {
            tracing::error!(error = %e, "fence resize/redraw failed");
        }
        let draw_done = Instant::now();
        v.hosted_parent_resized();
        // (In the one resize of an animation that sizes the window once this gives the shadow's
        // window its size for the animation in the same breath: Windows then looks once for
        // the window under the pointer, where a resize now and a new shadow size a draw later
        // made it look twice, and the frame after waited behind the second look as well.)
        v.update_shadow();
        if tracing::enabled!(target: "pecofence::frame_shape", tracing::Level::TRACE)
            && v.theme.liquid_glass
        {
            let r = window::window_rect(hwnd);
            let origin = window::screen_to_client(
                hwnd,
                pecofence_platform::POINT {
                    x: r.left,
                    y: r.top,
                },
            );
            if let Ok((clip, radius)) = v.motion.rounded_clip_bounds(&v.root) {
                tracing::trace!(
                    target: "pecofence::frame_shape",
                    title = %v.title,
                    window_w = r.right - r.left, window_h = r.bottom - r.top,
                    client_w = w, client_h = h,
                    inset_x = -origin.x, inset_y = -origin.y,
                    chrome_w = v.chrome_panel.size_px().0,
                    chrome_h = v.chrome_panel.size_px().1,
                    clip_w = clip.x, clip_h = clip.y,
                    radius_x = radius.x, radius_y = radius.y,
                    peeking = v.peeking,
                    "shape frame"
                );
            }
        }
        tracing::trace!(
            target: "pecofence::render_timing",
            w, h,
            crop_us = crop_done.duration_since(started).as_micros(),
            draw_us = draw_done.duration_since(crop_done).as_micros(),
            // Of `draw_us` in a step of a height animation: the rounded clip and the
            // chrome surface's new size; the rest is the chrome's redraw (`surface draw`).
            clip_us,
            surface_us,
            shadow_us = draw_done.elapsed().as_micros(),
            animating = v.height_animating(),
            "resize stages"
        );
    }
    tracing::trace!(w, h, us = started.elapsed().as_micros(), "WM_SIZE frame");
    Some(0)
}

pub(super) fn on_move(
    h: &HandlerCtx,
    _hwnd: HWND,
    _wparam: usize,
    _lparam: isize,
) -> Option<isize> {
    let HandlerCtx { view, .. } = h;
    let mut guard = view.borrow_mut();
    if let Some(v) = guard.as_mut() {
        if h.behavior.defer_backdrop.get() {
            // Moved by a title drag on a mouse move: the next frame redraws the backdrop.
            v.backdrop_stale = true;
            v.frames.request();
        } else {
            v.refresh_backdrop();
        }
        v.sync_edge_top();
        v.update_shadow();
    }
    Some(0)
}

pub(super) fn on_entersizemove(
    h: &HandlerCtx,
    hwnd: HWND,
    _wparam: usize,
    _lparam: isize,
) -> Option<isize> {
    let HandlerCtx {
        view,
        peek_armed,
        in_size_move,
        rect_at_enter,
        move_start,
        grab_offset,
        merge_target,
        ..
    } = h;
    in_size_move.set(true);
    TITLE_MIN_LOGGED.set(false);
    // The user owns the rect now: an auto-height settle must not fight it, nor a glide to
    // the spot of the last drop.
    if let Ok(mut guard) = view.try_borrow_mut()
        && let Some(v) = guard.as_mut()
    {
        v.height_step_dropped();
        v.height_anim = None;
        v.glide = None;
    }
    let (r, pt) = (window::window_rect(hwnd), window::cursor_pos());
    let caption = move_start.take();
    let (start_x, start_y) = caption.unwrap_or((pt.x, pt.y));
    h.move_cancelled.set(false);
    // Esc cancels a title drag, but the system move loop hears the keyboard only while this
    // window has the focus, which a title press never grants: for the length of the drag Esc
    // is a hotkey (WM_HOTKEY reaches `cancel_move`; `on_moving` reads the right button).
    if caption.is_some() {
        hotkey::register(hwnd, HOTKEY_MOVE_ESC, 0, msg::VK_ESCAPE);
        // A right press from before the drag is not one that cancels it.
        let _ = window::secondary_button_pressed_async();
    }
    h.last_sizing.set(None);
    window::set_timer(hwnd, TIMER_MOVE_RBUTTON, 30);
    // A title drag (not a resize) of a selected fence takes the rest of the selection along.
    *h.group.borrow_mut() = if caption.is_some() {
        group_members(&h.behavior, hwnd)
    } else {
        Vec::new()
    };
    // The push pass leaves the windows of the loop where the user puts them.
    *h.behavior.size_move.borrow_mut() = Some(SizeMove {
        hwnd,
        moving: caption.is_some(),
        group: h.group.borrow().iter().map(|m| m.hwnd).collect(),
    });
    // A title drag that begins while the fence rolls: the system loop moves the rectangle it
    // took at the press, with the passing height the window had then, and went back to that
    // height on every move, also after the roll had landed. The fence stayed that short, the
    // height was saved as its own, and with 向上展开 on the taskbar its title row could end
    // under the taskbar (the state GitHub #262 reports). `on_moving` takes the window's own
    // size for such a loop.
    let rolling = view
        .try_borrow()
        .is_ok_and(|g| g.as_ref().is_some_and(|v| v.roll_anim.is_some()));
    h.roll_in_move.set(rolling && caption.is_some());
    if h.roll_in_move.get() {
        tracing::info!(
            fence = %h.fence_id,
            rect = ?(r.left, r.top, r.right - r.left, r.bottom - r.top),
            "title drag began while the fence rolls: it keeps the size the roll gives it"
        );
    }
    if caption.is_none() {
        hosted::begin_group_resize(&h.behavior, hwnd);
    }
    rect_at_enter.set(r);
    grab_offset.set((start_x - r.left, start_y - r.top));
    h.grab_dpi.set(monitors::dpi_for_window(hwnd));
    h.movings.set(0);
    tracing::debug!(
        caption = caption.is_some(),
        start = ?(start_x, start_y),
        cursor = ?(pt.x, pt.y),
        rect = ?(r.left, r.top, r.right - r.left, r.bottom - r.top),
        "move loop entered"
    );
    merge_target.set(0);
    window::kill_timer(hwnd, TIMER_PEEK_OPEN);
    window::kill_timer(hwnd, TIMER_PEEK_CLOSE);
    peek_armed.set(false);
    None
}

pub(super) fn on_exitsizemove(
    h: &HandlerCtx,
    hwnd: HWND,
    _wparam: usize,
    _lparam: isize,
) -> Option<isize> {
    let HandlerCtx {
        view,
        queue,
        in_size_move,
        rect_at_enter,
        merge_target,
        ..
    } = h;
    let fence_id = h.fence_id;
    in_size_move.set(false);
    h.last_sizing.set(None);
    hotkey::unregister(hwnd, HOTKEY_MOVE_ESC);
    window::kill_timer(hwnd, TIMER_MOVE_RBUTTON);
    // A title drag, not a resize. (Comparing sizes would call a move onto a monitor with
    // another scale a resize: WM_DPICHANGED rescales the window inside the loop.)
    let moved = h
        .behavior
        .size_move
        .replace(None)
        .is_some_and(|m| m.moving && m.hwnd == hwnd);
    let rebound = super::super::collision::rebound_position(&h.behavior, hwnd);
    hide_drag_feedback(&h.behavior);
    if let Ok(mut guard) = view.try_borrow_mut()
        && let Some(v) = guard.as_mut()
    {
        v.merge_carry(false);
    }
    let rect = window::window_rect(hwnd);
    let at_enter = rect_at_enter.get();
    // Cancelled while the pointer was over a monitor with another scale, the move loop can
    // leave the window on that monitor's DPI although it is back on its own (a group drag
    // gets a WM_DPICHANGED for the pointer's monitor after the put-back); its next move would
    // then scale it once more. A 1 px move and back, as the app's own placement, makes
    // Windows take the DPI of the monitor it is on, the rect kept.
    if h.move_cancelled.get() {
        let dpi = monitors::query(monitors::monitor_from_window(hwnd)).map(|m| m.dpi);
        if dpi.is_some_and(|d| d != monitors::dpi_for_window(hwnd)) {
            let mut nudged = at_enter;
            nudged.left += 1;
            nudged.right += 1;
            super::put_back(view, hwnd, nudged);
            super::put_back(view, hwnd, at_enter);
        }
    }
    // Esc in the system move loop restores the rect but leaves the cursor
    // where it is (possibly on another fence's title): never merge then.
    let esc = window::key_down(msg::VK_ESCAPE) || h.move_cancelled.get();
    hosted::end_group_resize(&h.behavior, hwnd, !moved && !esc && rect != at_enter, queue);
    let cursor = window::cursor_pos();
    let entry = h
        .behavior
        .widget_windows
        .borrow()
        .get(&(hwnd.0 as isize))
        .copied();
    let widget = entry.filter(|entry| entry.widget || entry.movable);
    tracing::debug!(
        moved,
        esc,
        movings = h.movings.get(),
        rect = ?(rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top),
        at_enter = ?(at_enter.left, at_enter.top),
        cursor = ?(cursor.x, cursor.y),
        "move loop ended"
    );
    let group = std::mem::take(&mut *h.group.borrow_mut());
    let offset = h.grab_offset.get();
    let dragged = rect != at_enter
        || (h.movings.get() > 0
            && window_drag::passed_drag_threshold(
                (at_enter.left + offset.0, at_enter.top + offset.1),
                (cursor.x, cursor.y),
                window::drag_threshold(),
            ));
    let intent =
        if moved && dragged && !esc && group.is_empty() && !window::primary_button_down_async() {
            title_drag_target(
                view,
                &h.behavior,
                &h.anchor,
                hwnd,
                (cursor.x, cursor.y),
                true,
            )
        } else {
            TitleDragTarget::default()
        };
    let cancelled = esc || (rect == at_enter && !intent.has_receiver());
    let merge_into = intent.tabs;
    if !group.is_empty() && cancelled {
        restore_members(&group);
        if rect == at_enter && !esc {
            // A title click without a drag: the selection ends, as a click elsewhere would.
            queue.push(Command::ClearFenceSelection);
        }
    }
    let hinted = merge_target.replace(0) != 0;
    let peeking = {
        let mut guard = view.borrow_mut();
        match guard.as_mut() {
            Some(v) => {
                // Record the user's height, but never a transient
                // mid-animation one (it would be persisted as expanded_h).
                if !v.rolled_up && !v.height_animating() {
                    // Open only as far as the fences below leave room (`capped_h_px`): a move
                    // keeps the full height; a new height is the user's own.
                    let h = rect.bottom - rect.top;
                    if v.capped_h_px != Some(h) {
                        v.expanded_h_px = h;
                        v.capped_h_px = None;
                    }
                }
                // A clock logs the text size the resize ended with.
                if v.clock.is_some() && !v.rolled_up {
                    let _ = v.redraw_clock();
                }
                if !moved {
                    tracing::debug!(
                        fence = %fence_id,
                        shadow_cost_us = v.shadow_cost.as_micros() as u64,
                        shadow_interval_ms = shadow_interval_ms(v.shadow_cost) as u64,
                        "size loop ended: how often the shadow followed the dragged edge"
                    );
                }
                v.peeking
            }
            None => false,
        }
    };
    if !moved
        && !cancelled
        && let Some((slot, dpi)) = entry.and_then(|entry| entry.panel_slot)
    {
        queue.push(Command::ResizeHostedPanel {
            fence: fence_id,
            rect,
            before: at_enter,
            slot,
            dpi,
        });
        return Some(0);
    }
    if moved
        && !cancelled
        && group.is_empty()
        && !window::primary_button_down_async()
        && !intent.has_receiver()
        && finish_hosted_drag(&h.behavior, hwnd, fence_id, (cursor.x, cursor.y), queue)
    {
        h.behavior.release_push(hwnd);
        if hinted {
            queue.push(Command::MergeHint {
                target: HWND::default(),
                at: (cursor.x, cursor.y),
            });
        }
        return Some(0);
    }
    if let Some(widget) = widget.filter(|_| group.is_empty() && merge_into.is_none()) {
        let at = (cursor.x, cursor.y);
        if moved && !cancelled {
            let target = if window::primary_button_down_async() {
                widget.hosted.then_some(WidgetDropTarget::Blocked)
            } else {
                intent.drop
            };
            match target {
                None | Some(WidgetDropTarget::Desktop) if !widget.hosted => {}
                None | Some(WidgetDropTarget::Blocked) => {
                    super::put_back(view, hwnd, cancelled_rect(h, hwnd));
                    queue.push(Command::RepositionWidgets);
                    super::leave_if_pointer_gone(hwnd);
                    return Some(0);
                }
                Some(target) => {
                    h.behavior.release_push(hwnd);
                    queue.push(Command::DropWidget {
                        widget: fence_id,
                        target,
                        at,
                        start: Some(cancelled_rect(h, hwnd)),
                    });
                    return Some(0);
                }
            }
        }
        if widget.hosted {
            queue.push(Command::RepositionWidgets);
            return Some(0);
        }
    }
    if moved && !cancelled {
        // Moved: where it was dropped is where it rests.
        h.behavior.release_push(hwnd);
    }
    queue_bounds_changed(queue, &h.behavior, fence_id, hwnd);
    if widget.is_some_and(|entry| entry.widget) && !moved && !cancelled {
        queue.push(Command::RememberWidgetResize(fence_id));
    }
    if let Some(into) = merge_into {
        let pt = window::cursor_pos();
        queue.push(Command::MergeFence {
            fence: fence_id,
            into,
            at: (pt.x, pt.y),
        });
    } else if moved && !cancelled {
        queue.push(Command::FenceDropped {
            fence: fence_id,
            rebound,
        });
        commit_members(queue, &h.behavior, &group);
    }
    // After the merge, which reads the slot the gap sits at: without the gap the pills move
    // (and a scrolled strip moves back to its active tab), so the pointer would point at
    // another slot.
    if hinted {
        queue.push(Command::MergeHint {
            target: HWND(std::ptr::null_mut()),
            at: (0, 0),
        });
    }
    if peeking {
        // The close timer was cancelled on WM_ENTERSIZEMOVE; its arm
        // re-checks the cursor and re-arms while it is still inside.
        window::set_timer(hwnd, TIMER_PEEK_CLOSE, PEEK_CLOSE_MS);
    }
    if cancelled {
        // Put back under a pointer that stayed elsewhere (Esc over another fence's title).
        super::leave_if_pointer_gone(hwnd);
    }
    Some(0)
}

pub(super) fn on_syscommand(
    h: &HandlerCtx,
    hwnd: HWND,
    wparam: usize,
    lparam: isize,
) -> Option<isize> {
    let HandlerCtx { view, .. } = h;
    let cmd = (wparam & 0xFFF0) as u32;
    let (locked, rolling) = view
        .try_borrow()
        .ok()
        .and_then(|g| g.as_ref().map(|v| (v.locked, v.roll_anim.is_some())))
        .unwrap_or_default();
    if locked && (cmd == msg::SC_MOVE || cmd == msg::SC_SIZE) {
        // Refused: the lock glyph pulses so the fence reads as locked, not as stuck.
        if let Ok(mut guard) = view.try_borrow_mut()
            && let Some(v) = guard.as_mut()
        {
            v.pulse_lock("move or size command on a locked fence");
        }
        return Some(0);
    }
    // An edge hit just before the animation started may already have queued SC_SIZE.
    if cmd == msg::SC_SIZE && rolling {
        return Some(0);
    }
    if cmd == msg::SC_SIZE && (1..=8).contains(&(wparam & 0xf)) {
        h.behavior.begin_resize_guides(hwnd, wparam & 0xf);
    }
    if cmd == msg::SC_MOVE || cmd == msg::SC_SIZE {
        h.move_start
            .set((wparam == SC_MOVE_CAPTION).then(|| (msg::lo_i16(lparam), msg::hi_i16(lparam))));
    }
    None
}

thread_local! {
    /// The size loop in progress has logged that the title's minimum width holds the edge
    /// (WM_SIZING comes with every mouse move).
    static TITLE_MIN_LOGGED: Cell<bool> = const { Cell::new(false) };
}

impl FenceViewState {
    pub(in crate::fence_window) fn resize_metrics(&self) -> (Option<Cells>, Cells, i32, i32) {
        let scale = self.scale();
        let metrics = self.grid_metrics();
        // Above the rows: the title row, nothing beside a left tab column.
        let title_h = self.head_px();
        let slack = FIT_SLACK_PX as f32;
        // Rows (List / Details): rows below the title (+ fixed header), free width.
        let (cols, rows, min_w) = match self.row_metrics() {
            Some(rm) => (
                None,
                Cells {
                    fixed: title_h as f32 + (rm.header_h + rm.pad_y * 2.0) * scale + slack,
                    step: (rm.row_h * scale).max(1.0),
                },
                1,
            ),
            None => {
                // A left tab column sits before the first column.
                let cols = Cells {
                    fixed: metrics.pad_x * 2.0 * scale + self.content_x as f32,
                    step: (metrics.cell_w * scale).max(1.0),
                };
                (
                    Some(cols),
                    Cells {
                        fixed: title_h as f32 + metrics.pad_y * 2.0 * scale + slack,
                        step: (metrics.cell_h * scale).max(1.0),
                    },
                    (cols.fixed + cols.step).round() as i32,
                )
            }
        };
        // A single title keeps room for the start of the name (two characters and the ellipsis)
        // beside what else sits in its row (its glyphs, a smart fence's count capsule, the
        // chevron): at one icon column wide the title row showed only 「…」. A tab strip scrolls
        // and a left tab column has its own width.
        let title_min = if self.title_row_strip() || self.tabs_on_rail() {
            0
        } else {
            (self.chrome.lone_title_min_width(
                &self.title,
                self.title_count.as_deref(),
                self.style.title_size,
                self.deco,
            ) * scale)
                .ceil() as i32
        };
        (cols, rows, min_w, title_min)
    }

    fn resize_rules(&self, cells: bool) -> (SizeRules, i32, i32) {
        let (cols, rows, columns_min, title_min) = self.resize_metrics();
        let scale = self.scale();
        let min_w = columns_min.max(title_min);
        // "按时间分组" interleaves header bands with the rows: no whole-row rhythm to keep.
        let grouped = self.group_by_date && {
            let (cw, _) = self.content_size_px();
            self.layout(cw as f32 / scale).is_grouped()
        };
        let rules = SizeRules {
            cols: cols.filter(|_| cells),
            rows: (cells && !grouped).then_some(rows),
            min_w,
            min_h: (rows.fixed + rows.step).round() as i32,
            rolled_h: self.rolled_up.then(|| self.rolled_h_px()),
            // A tool fence has no rows of icons to fit.
            fit_h: (!self.rolled_up && !self.shows_tool()).then(|| self.fitting_height_px()),
        };
        (rules, columns_min, title_min)
    }
}

pub(super) fn on_sizing(h: &HandlerCtx, hwnd: HWND, wparam: usize, lparam: isize) -> Option<isize> {
    let HandlerCtx { view, behavior, .. } = h;
    // 「调整大小时按整行整列对齐」 (snapping.sizeToCells, Fences' "sized to even multiples of
    // icons"): the width takes whole icon columns and the height whole rows, except where an
    // edge lines up with another fence (the columns then share the rest of the width, the rest
    // of the height stays empty under the whole rows). Off, sizes are free (one column / one
    // row at least).
    let cells = behavior.size_to_cells.get() && !snap_paused();
    let guard = view.try_borrow().ok()?;
    let v = guard.as_ref()?;
    let (mut rules, columns_min, title_min) = v.resize_rules(cells);
    if let Some(min) = behavior
        .widget_canvases
        .borrow()
        .get(&(hwnd.0 as isize))
        .and_then(|c| c.group_minimum())
    {
        rules.min_w = rules.min_w.max(min[0]);
        rules.min_h = rules.min_h.max(min[1]);
    }
    drop(guard);
    // SAFETY: lParam is the RECT* being sized for this message.
    let rect = unsafe { &mut *(lparam as *mut RECT) };
    h.last_sizing.set(Some((wparam, *rect)));
    // Keyboard and scripted sizing can start without a mouse SC_SIZE grip.
    // If the first proposal keeps the current size there is no layout pass
    // to initialise the group's insets. Also replace stale axes on grip changes.
    let grip = Some((hwnd, wparam));
    if behavior.group_resize_grip.replace(grip) != grip {
        behavior.refresh_group_margins();
    }
    behavior.hosted_drag.set(hosted::DragState::sample(hwnd));
    let mut edges = SizingEdges::from_wmsz(wparam);
    if rules.rolled_h.is_some() {
        edges.top = false;
        edges.bottom = false;
    }
    if let Some(guides) = resize_hosted(behavior, hwnd, rect, h.rect_at_enter.get(), edges, &rules)
    {
        show_hosted_guides(behavior, hwnd, *rect, &guides, Some(edges));
        return Some(1);
    }
    // Once per size loop: the title's minimum, not the icon column's, holds the edge.
    let asked_w = rect.right - rect.left;
    if title_min > columns_min && asked_w < title_min && !TITLE_MIN_LOGGED.replace(true) {
        tracing::debug!(
            fence = %h.fence_id,
            asked_w,
            columns_min,
            title_min,
            "sizing: the width stops where the title still shows the start of its name"
        );
    }
    let windows = other_windows(behavior, hwnd, &[]);
    let others: Vec<_> = windows.iter().copied().map(window::window_rect).collect();
    let work = work_area_under(rect);
    let raw = *rect;
    // Hard stops are the actual edges. A preferred gutter must never become a minimum.
    let plan = (behavior.snapping.get() && !snap_paused()).then(|| {
        behavior.magnets.plan(
            hwnd,
            monitors::dpi_for_window(hwnd),
            &[],
            windows.into_iter(),
        )
    });
    constrain_size(
        rect,
        &window::window_rect(hwnd),
        edges,
        &rules,
        &others,
        plan.as_ref(),
    );
    // A dragged edge stops at the work area (under the taskbar the fence could not be reached,
    // and a restart, which keeps saved rects inside the work area, would move it): the saved
    // rect stays where the window is.
    if let Some(w) = work {
        // A rolled title row keeps its height whichever edge is dragged.
        let vertical = rules.rolled_h.is_none();
        if edges.bottom && vertical {
            rect.bottom = rect.bottom.min(w.bottom).max(rect.top + rules.min_h);
        }
        if edges.top && vertical {
            rect.top = rect.top.max(w.top).min(rect.bottom - rules.min_h);
        }
        if edges.right {
            rect.right = rect.right.min(w.right).max(rect.left + rules.min_w);
        }
        if edges.left {
            rect.left = rect.left.max(w.left).min(rect.right - rules.min_w);
        }
    }
    let mut guides = Vec::new();
    if let Some(plan) = plan {
        guides = plan.resize(raw, rect, edges, &rules, &others, work, false, |r| {
            can_snap(r, raw, &others, work)
                && others
                    .iter()
                    .all(|p| !crate::layout::clearance::overlaps(&r, p, 0))
        });
    } else {
        behavior.magnets.reset();
    }
    show_distances(behavior, hwnd, *rect, &others, work, Some(edges), &guides);
    Some(1)
}

pub(super) fn on_moving(
    h: &HandlerCtx,
    hwnd: HWND,
    _wparam: usize,
    lparam: isize,
) -> Option<isize> {
    let HandlerCtx {
        view,
        queue,
        behavior,
        grab_offset,
        merge_target,
        rect_at_enter,
        ..
    } = h;
    // SAFETY: lParam is the RECT* of the window being dragged for this
    // message.
    let rect = unsafe { &mut *(lparam as *mut RECT) };
    h.movings.set(h.movings.get() + 1);
    // The loop does not pass a right press on to WM_RBUTTONDOWN: read the button itself.
    if !h.move_cancelled.get() && window::secondary_button_pressed_async() {
        cancel_move(h, hwnd);
    }
    if h.move_cancelled.get() {
        // Cancelled (`cancel_move`): the loop keeps asking until the button is released.
        *rect = cancelled_rect(h, hwnd);
        return Some(1);
    }
    let group = h.group.borrow().clone();
    let grab_dpi = h.grab_dpi.get();
    let desktop_widget = behavior
        .widget_windows
        .borrow()
        .get(&(hwnd.0 as isize))
        .is_some_and(|entry| entry.widget);
    // Start from where the cursor says the window is (grab offset kept), not
    // from the previous, possibly snapped, position.
    let pt = window::cursor_pos();
    // The loop's own size, or the window's while a roll changes it (`roll_in_move`).
    let sized = if h.roll_in_move.get() {
        window::window_rect(hwnd)
    } else {
        *rect
    };
    let (width, height) = (sized.right - sized.left, sized.bottom - sized.top);
    let (gx, gy) = grab_offset_for_dpi(grab_offset.get(), grab_dpi, monitors::dpi_for_window(hwnd));
    rect.left = pt.x - gx;
    rect.top = pt.y - gy;
    rect.right = rect.left + width;
    rect.bottom = rect.top + height;
    let start = rect_at_enter.get();
    behavior.hosted_drag.set(hosted::DragState::moving(
        hwnd,
        (
            start.left + grab_offset.get().0,
            start.top + grab_offset.get().1,
        ),
        (pt.x, pt.y),
    ));
    let raw = *rect;
    let mut feedback = if group.is_empty() {
        title_drag_target(view, behavior, &h.anchor, hwnd, (pt.x, pt.y), false)
    } else {
        TitleDragTarget::default()
    };
    let enter_panel_target = feedback.takes_panel(behavior, hwnd);
    if group.is_empty()
        && !enter_panel_target
        && let Some(mut feedback) = snap_hosted_drag(view, behavior, hwnd, (pt.x, pt.y), rect)
    {
        let response = resolve_drag_contacts(
            behavior,
            hwnd,
            raw,
            rect_at_enter.get(),
            &group,
            (pt.x, pt.y),
        );
        response.follow_hosted(behavior, hwnd, (pt.x, pt.y), raw, rect, &mut feedback.lines);
        queue_caption_preview(
            behavior,
            queue,
            hwnd,
            (pt.x, pt.y),
            &TitleDragTarget::default(),
        );
        hide_drop_outline(behavior);
        show_hosted_guides(behavior, hwnd, *rect, &feedback, None);
        if let Ok(mut guard) = view.try_borrow_mut()
            && let Some(v) = guard.as_mut()
        {
            v.merge_carry(false);
        }
        if merge_target.replace(0) != 0 {
            queue.push(Command::MergeHint {
                target: HWND::default(),
                at: (pt.x, pt.y),
            });
        }
        return Some(1);
    }
    let response = resolve_drag_contacts(
        behavior,
        hwnd,
        raw,
        rect_at_enter.get(),
        &group,
        (pt.x, pt.y),
    );
    if !enter_panel_target {
        response.correct(rect);
    }
    if !group.is_empty() {
        let windows = other_windows(behavior, hwnd, &group);
        let others: Vec<_> = windows.iter().copied().map(window::window_rect).collect();
        let snap = if behavior.snapping.get() && !snap_paused() {
            Some(behavior.magnets.plan(
                hwnd,
                monitors::dpi_for_window(hwnd),
                &group,
                windows.into_iter(),
            ))
        } else {
            behavior.magnets.reset();
            None
        };
        let (placed, guides, bounds) = place_group(
            rect,
            &rect_at_enter.get(),
            &group,
            &others,
            work_area_under,
            snap,
            response.axes(),
        );
        move_members(&group, &placed);
        show_distances(
            behavior,
            hwnd,
            bounds,
            &others,
            work_area_under(&bounds),
            None,
            &guides,
        );
        return Some(1);
    }
    feedback.contact = response.touching.is_some();
    let grouping = feedback.group().is_some();
    let merging = feedback.tabs.is_some();
    let target = feedback.tabs.map_or(0, |hwnd| hwnd.0 as isize);
    // Snapping and merging fight: the snap would hold the dragged fence
    // at the target's outer edge while the cursor is already on its title.
    // Follow the cursor freely over a target, and while Alt is held.
    let mut guides = Vec::new();
    if behavior.snapping.get() && !merging && !grouping && !snap_paused() {
        // Use the same capture and release distances as the caption loop.
        let before = *rect;
        guides = snap_rect(behavior, rect, hwnd, monitors::dpi_for_window(hwnd));
        response.free_snap(before, rect, &mut guides);
    } else {
        behavior.magnets.reset();
    }
    let (radius, hang) = view
        .try_borrow()
        .ok()
        .and_then(|g| {
            g.as_ref()
                .map(|v| (v.theme.corner_radius, v.open_hang_px(rect)))
        })
        .unwrap_or((8.0, crate::layout::clearance::OpenHang::default()));
    queue_caption_preview(behavior, queue, hwnd, (pt.x, pt.y), &feedback);
    update_drag_feedback(behavior, hwnd, rect, hang, feedback, &guides, radius);
    // The transparency cue belongs to the tab strip's insertion preview.
    if let Ok(mut guard) = view.try_borrow_mut()
        && let Some(v) = guard.as_mut()
    {
        v.merge_carry(merging);
    }
    if desktop_widget {
        return Some(1);
    }
    // Re-sent while the pointer moves along a target's strip so the
    // insertion gap follows it (cheap: the target ignores an unchanged slot).
    merge_target.set(target);
    Some(1)
}

/// Esc (WM_HOTKEY) or the right button during a title drag in the system move loop: the fence
/// and its group go back to where the press found them and stay there (`on_moving`) until the
/// loop ends with the button's release. Nothing for a resize or a drag cancelled already.
pub(super) fn cancel_move(h: &HandlerCtx, hwnd: HWND) {
    let moving = h
        .behavior
        .size_move
        .borrow()
        .as_ref()
        .is_some_and(|m| m.moving && m.hwnd == hwnd);
    if !moving || h.move_cancelled.replace(true) {
        return;
    }
    hide_drag_feedback(&h.behavior);
    if let Ok(mut guard) = h.view.try_borrow_mut()
        && let Some(v) = guard.as_mut()
    {
        v.merge_carry(false);
    }
    if h.merge_target.replace(0) != 0 {
        h.queue.push(Command::MergeHint {
            target: HWND(std::ptr::null_mut()),
            at: (0, 0),
        });
    }
    let group = h.group.borrow().clone();
    restore_members(&group);
    let back = cancelled_rect(h, hwnd);
    let at = h.rect_at_enter.get();
    tracing::info!(
        fence = %h.fence_id,
        rolled_meanwhile = h.roll_in_move.get(),
        at_press = ?(at.left, at.top, at.right - at.left, at.bottom - at.top),
        back = ?(back.left, back.top, back.right - back.left, back.bottom - back.top),
        "title drag cancelled: the fence goes back"
    );
    super::put_back(&h.view, hwnd, back);
}

/// Where a cancelled title drag puts the window back: the rect the press found it at. A drag
/// that began while the fence rolled (`roll_in_move`) found it at a passing height: the place
/// goes back, the size is the one the roll has given it by now (the edge the roll keeps still
/// stays where it was). With the passing height put back, a fence grabbed while it opened
/// stayed that short for good and the height was saved as its own.
fn cancelled_rect(h: &HandlerCtx, hwnd: HWND) -> RECT {
    let at = h.rect_at_enter.get();
    if !h.roll_in_move.get() {
        return at;
    }
    let now = window::window_rect(hwnd);
    let (w, height) = super::size_after_cancel(
        (at.right - at.left, at.bottom - at.top),
        (now.right - now.left, now.bottom - now.top),
        super::dpi_at(&at),
        monitors::dpi_for_window(hwnd),
    );
    let keeps_bottom = h
        .view
        .try_borrow()
        .is_ok_and(|g| g.as_ref().is_some_and(|v| v.anim_upward));
    let top = if keeps_bottom {
        at.bottom - height
    } else {
        at.top
    };
    RECT {
        left: at.left,
        top,
        right: at.left + w,
        bottom: top + height,
    }
}

/// TIMER_MOVE_RBUTTON: the right button pressed during a title drag cancels it, as in
/// `on_moving`, also while the pointer rests.
pub(super) fn on_timer_move_rbutton(
    h: &HandlerCtx,
    hwnd: HWND,
    _wparam: usize,
    _lparam: isize,
) -> Option<isize> {
    if !h.move_cancelled.get() {
        if h.last_sizing.get().is_none() && window::secondary_button_pressed_async() {
            cancel_move(h, hwnd);
        } else if h.behavior.hosted_drag.get().modifier_changed(hwnd) {
            let current = window::window_rect(hwnd);
            let mut next = current;
            // Route the modifier change through the same proposal as WM_MOVING.
            if let Some((edge, raw)) = h.last_sizing.get() {
                next = raw;
                let _ = on_sizing(h, hwnd, edge, (&mut next as *mut RECT) as isize);
            } else {
                let _ = on_moving(h, hwnd, 0, (&mut next as *mut RECT) as isize);
            }
            if next != current {
                let _ = window::set_window_bounds(
                    hwnd,
                    next.left,
                    next.top,
                    next.right - next.left,
                    next.bottom - next.top,
                );
            }
        }
    }
    Some(0)
}

pub(super) fn on_hotkey_move_esc(
    h: &HandlerCtx,
    hwnd: HWND,
    _wparam: usize,
    _lparam: isize,
) -> Option<isize> {
    cancel_move(h, hwnd);
    Some(0)
}

pub(super) fn on_dpichanged(
    h: &HandlerCtx,
    hwnd: HWND,
    wparam: usize,
    lparam: isize,
) -> Option<isize> {
    let HandlerCtx { view, .. } = h;
    let before = window::window_rect(hwnd);
    let old = view.borrow().as_ref().map(|v| (v.fence_id, v.dpi));
    let new_dpi = msg::lo_u16(wparam);
    // SAFETY: WM_DPICHANGED's lParam points to a RECT owned by the system for the
    // duration of the message.
    let suggested = unsafe { *(lparam as *const RECT) };
    let placing = view.borrow_mut().as_mut().is_some_and(|v| {
        v.apply_dpi(new_dpi as u32);
        v.placing || v.glide.is_some()
    });
    // A drag onto another monitor takes the suggested rect (the same size in DIPs). The app's
    // own placement has sized the window for that monitor already: the suggested rect would
    // scale it once more (a quarter bigger going from a 100 % monitor onto a 125 % one). So
    // has a glide, which keeps the window's size to its end: one crossing a monitor of another
    // scale on its way (back to its monitor after a display change) came out a sixth smaller
    // (feedback #194).
    if !placing {
        let _ = window::set_window_bounds(
            hwnd,
            suggested.left,
            suggested.top,
            suggested.right - suggested.left,
            suggested.bottom - suggested.top,
        );
    }
    // Windows need not send WM_SIZE when the recommended physical size is unchanged.
    // DPI still changes the optical bezel, root clip and content layout in that case.
    if let Some(v) = view.borrow_mut().as_mut() {
        v.update_backdrop();
        let (w, h) = window::window_rect_size(hwnd);
        if let Err(error) = v.layout_panels(w, h).and_then(|_| v.redraw()) {
            tracing::error!(%error, "redraw after DPI change failed");
        }
        v.update_shadow();
    }
    // The rect Windows suggested and the one the window has now: a move by the app onto a
    // monitor of another scale must not be scaled once more.
    let edges = |r: RECT| (r.left, r.top, r.right, r.bottom);
    tracing::info!(
        fence = ?old.map(|(id, _)| id),
        from = ?old.map(|(_, dpi)| dpi),
        to = new_dpi,
        before = ?edges(before),
        suggested = ?edges(suggested),
        after = ?edges(window::window_rect(hwnd)),
        placed = placing,
        "fence WM_DPICHANGED"
    );
    Some(0)
}
