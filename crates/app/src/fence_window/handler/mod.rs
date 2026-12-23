//! Window procedure: `HandlerCtx` (the closure state) and the message dispatch; the per-message bodies live in the child modules.

use super::*;

mod keyboard;
mod misc;
mod mouse;
mod mouse_move;
mod nc;
mod timers;

/// Grants the fence the focus session (SetForegroundWindow) and reconciles the optimistic
/// accent the click already painted: a WS_EX_NOACTIVATE tool window the system refuses to
/// activate never receives WM_ACTIVATE, so without this check its selection would stay in
/// the accent while another window (or another fence) is the active one. Call with no borrow
/// of `view` held: WM_ACTIVATE re-enters the window procedure.
pub(super) fn focus_session(view: &RefCell<Option<FenceViewState>>, hwnd: HWND) {
    // During Peek the dimmer owns the keyboard (Esc ends the peek) and a fence is a
    // WS_EX_NOACTIVATE window the system cannot activate. Asking anyway deactivates the dimmer
    // and hands the foreground to the next window in z-order (the taskbar, then the app below),
    // which ends the peek on the very click that was meant to use the fence. The reconcile below
    // still runs, so the selection shows as inactive and does not stay in the accent afterwards.
    let peeking = view
        .try_borrow()
        .ok()
        .and_then(|g| g.as_ref().map(|v| v.behavior.floating.get()))
        .unwrap_or(false);
    if peeking {
        // The dimmer passes the keys on to this fence instead.
        crate::peek::set_key_fence(hwnd);
        // The search box has the keyboard (a Peek by double Ctrl opens with it, feedback #240)
        // and the user pressed a button here: the keys leave the box for the dimmer. Not for a
        // fence that takes the keys without a press (hover select, Tab): typing goes on.
        const VK_RBUTTON: u32 = 0x02;
        let pressed = window::key_down(msg::VK_LBUTTON) || window::key_down(VK_RBUTTON);
        // The same when no window has the keyboard: this Peek began while the Start menu was in
        // front, which kept the keyboard from the dimmer, and the press has just closed it
        // (`anchor::follow_shell_flyout`).
        if pressed
            && (crate::peek_search::has_keyboard() || desktop::foreground_window().0.is_null())
            && let Ok(guard) = view.try_borrow()
            && let Some(v) = guard.as_ref()
        {
            v.queue.push(Command::PeekKeysToFence);
        }
    } else {
        window::bring_to_front(hwnd);
    }
    if desktop::foreground_window() == hwnd {
        return;
    }
    if let Ok(mut guard) = view.try_borrow_mut()
        && let Some(v) = guard.as_mut()
        && v.set_active(false)
    {
        let _ = v.redraw_content();
    }
}

/// The keyboard is with one of the fences or with Explorer's desktop: one desktop to the user,
/// so a rest of the pointer in single-click mode may move it to the fence under the pointer.
pub(super) fn keyboard_on_desktop() -> bool {
    let front = desktop::root_ancestor(desktop::foreground_window());
    desktop_surface_class(&desktop::class_name(front))
}

/// A fence's window class or one of Explorer's desktop windows.
pub(in crate::fence_window) fn desktop_surface_class(class: &str) -> bool {
    matches!(class, anchor::FENCE_CLASS | "Progman" | "WorkerW")
}

/// Single-click hover-select eligibility: returns `(can_select, needs_take_keyboard)` from the
/// real foreground state so a stale cached `win_active` flag cannot block keyboard claiming or
/// hover-select behind another program.
pub(in crate::fence_window) fn hover_select_mode(
    floating: bool,
    is_foreground: bool,
    note_edit_open: bool,
    desktop_has_keyboard: bool,
) -> (bool, bool) {
    let active = !floating && is_foreground;
    let elsewhere = !active && !note_edit_open && (floating || desktop_has_keyboard);
    (active || elsewhere, elsewhere)
}

/// Opens `ids` as Enter does: a lone folder in a fence that navigates folders opens in place,
/// anything else is launched.
pub(super) fn open_items(v: &FenceViewState, queue: &CommandQueue, ids: Vec<ItemId>) {
    let ids: Vec<_> = ids
        .into_iter()
        .filter(|&id| {
            if v.items
                .iter()
                .any(|item| item.id == id && item.widget.is_some())
            {
                queue.push(Command::OpenWidget(id));
                false
            } else {
                true
            }
        })
        .collect();
    let folder = (v.navigate_folders && ids.len() == 1)
        .then(|| {
            v.items
                .iter()
                .find(|it| it.id == ids[0] && it.is_folder)
                .map(|it| it.path.clone())
        })
        .flatten();
    match folder {
        Some(path) => queue.push(Command::PortalEnter {
            fence: v.active,
            path,
        }),
        None if ids.len() > crate::commands::MANY_OPENS => queue.push(Command::LaunchItems {
            items: ids,
            from: v.active,
        }),
        None => {
            // Several folders cannot all open inside the fence: Explorer gets each.
            let inside = ids.len() == 1;
            for id in ids {
                queue.push(Command::LaunchItem {
                    item: id,
                    from: v.active,
                    inside,
                });
            }
        }
    }
}

/// Second half of a cancelled tab / tear-off drag, with no borrow held: releases the capture
/// (WM_CAPTURECHANGED then finds no drag to commit), takes the drop outline and guides down and
/// hands a torn-off fence back to its host.
pub(super) fn finish_drag_cancel(
    cancel: DragCancel,
    view: &ViewCell,
    queue: &CommandQueue,
    behavior: &Behavior,
) {
    window::release_capture();
    hide_drag_feedback(behavior);
    let clear_hint = |hinted| {
        if hinted {
            queue.push(Command::MergeHint {
                target: HWND(std::ptr::null_mut()),
                at: (0, 0),
            });
        }
    };
    match cancel {
        DragCancel::Remote { change, hinted } => {
            clear_hint(hinted);
            queue.push(Command::CancelDetach { change });
        }
        DragCancel::Window {
            hwnd,
            rect,
            hinted,
            group,
        } => {
            clear_hint(hinted);
            // A roll that landed during the drag has given the fence its size: the place goes
            // back, the size stays (the bottom edge where the roll kept that one still). Put
            // back whole, a fence grabbed while it opened kept the passing height for good.
            let now = window::window_rect(hwnd);
            let (w, height) = size_after_cancel(
                (rect.right - rect.left, rect.bottom - rect.top),
                (now.right - now.left, now.bottom - now.top),
                dpi_at(&rect),
                monitors::dpi_for_window(hwnd),
            );
            let keeps_bottom = view
                .try_borrow()
                .is_ok_and(|g| g.as_ref().is_some_and(|v| v.anim_upward));
            let top = if keeps_bottom {
                rect.bottom - height
            } else {
                rect.top
            };
            let back = RECT {
                left: rect.left,
                top,
                right: rect.left + w,
                bottom: top + height,
            };
            if back != rect {
                tracing::info!(
                    at_press = ?(rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top),
                    back = ?(back.left, back.top, w, height),
                    "title drag cancelled: the fence goes back with the size a roll gave it meanwhile"
                );
            }
            put_back(view, hwnd, back);
            restore_members(&group);
            leave_if_pointer_gone(hwnd);
        }
        DragCancel::Tab => {}
    }
}

fn cancel_widget_drag(h: &HandlerCtx, hwnd: HWND) -> bool {
    let dragged = h
        .view
        .borrow_mut()
        .as_mut()
        .and_then(|v| v.widget_drag.take());
    if dragged.is_none() {
        return false;
    }
    hotkey::unregister(hwnd, HOTKEY_WIDGET_ESC);
    hide_drag_feedback(&h.behavior);
    if window::get_capture() == hwnd {
        window::release_capture();
    }
    true
}

/// The scale (DPI) of the monitor the middle of `rect` is on.
pub(super) fn dpi_at(rect: &RECT) -> u32 {
    let (x, y) = ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);
    monitors::query(monitors::monitor_from_point(x, y)).map_or(0, |m| m.dpi)
}

/// The size a cancelled title drag puts the fence back with. `press`: its size when the drag
/// began, `now`: its size at the cancel. The two differ when a roll landed during the drag
/// (the fence keeps what the roll gave it) and when the fence is on a monitor with another
/// scale by now, where Windows has scaled the window: that is taken out again, and a size
/// within 2 px of the one at the press is that one (the scaling rounds).
pub(super) fn size_after_cancel(
    press: (i32, i32),
    now: (i32, i32),
    dpi_press: u32,
    dpi_now: u32,
) -> (i32, i32) {
    if dpi_press == dpi_now || dpi_press == 0 || dpi_now == 0 {
        return now;
    }
    let back = |v: i32, at_press: i32| {
        let v = (v as f32 * dpi_press as f32 / dpi_now as f32).round() as i32;
        if (v - at_press).abs() <= 2 {
            at_press
        } else {
            v
        }
    };
    (back(now.0, press.0), back(now.1, press.1))
}

/// A title drag held the capture, so no WM_MOUSELEAVE came while the pointer left the window;
/// cancelled, the window goes back to a place the pointer is not at, and it kept its hover look
/// (title plate, chevron) until the pointer passed again. Posts that leave once.
pub(super) fn leave_if_pointer_gone(hwnd: HWND) {
    // WindowFromPoint sends WM_NCHITTEST synchronously: no borrow of a view may be held.
    let pt = window::cursor_pos();
    if desktop::root_ancestor(desktop::window_from_point(pt.x, pt.y)) != hwnd {
        tracing::debug!(?pt, "drag ended off the window; leaving its hover state");
        window::post_message(hwnd, msg::WM_MOUSELEAVE, 0, 0);
    }
}

/// A cancelled title drag puts the window back at `rect`, where the press found it. Taken
/// back onto a monitor with another scale, the window keeps that rect: as with the app's own
/// placement (`FenceViewState::placing`), the rect WM_DPICHANGED suggests would scale it again.
pub(super) fn put_back(view: &ViewCell, hwnd: HWND, rect: RECT) {
    let set_placing = |on: bool| {
        if let Some(v) = view.borrow_mut().as_mut() {
            v.placing = on;
        }
    };
    set_placing(true);
    let _ = window::set_window_bounds(
        hwnd,
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
    );
    set_placing(false);
}

/// Arms the hover expand of the rolled fence under the pointer, or keeps it armed. The first
/// wait (「展开快慢」) counts from the moment the pointer came to the title row, as it always
/// did. The short wait that follows once a hover has opened a rolled fence counts only while
/// the pointer rests, as Windows' own hover does: it begins again when the pointer has left
/// the hover rectangle (`SPI_GETMOUSEHOVERWIDTH` / `HEIGHT`, 4 x 4 px unless changed) around
/// the place it began at. Counted from the pointer's arrival, a pointer on its way to another
/// fence opened every rolled fence it crossed: it is 60 to 90 ms on a 36 px title row at 400
/// to 600 px a second, and the short wait is 50 ms (GitHub #307).
pub(super) fn arm_peek_open(h: &HandlerCtx, hwnd: HWND) {
    let pt = window::cursor_pos();
    if !h.peek_armed.replace(true) {
        let (ms, quick) = h.behavior.peek_open_wait();
        h.peek_rest.set(quick.then_some((pt, ms, 0)));
        window::set_timer(hwnd, TIMER_PEEK_OPEN, ms);
    } else if let Some((at, ms, again)) = h.peek_rest.get() {
        let (w, tall) = pecofence_platform::sysparams::mouse_hover_rect();
        if (pt.x - at.x).abs() * 2 > w || (pt.y - at.y).abs() * 2 > tall {
            h.peek_rest.set(Some((pt, ms, again + 1)));
            window::set_timer(hwnd, TIMER_PEEK_OPEN, ms);
        }
    }
}

/// The pointer left the fence while the short wait was still running (`arm_peek_open`): the
/// log says that it went over the title row without resting.
pub(super) fn note_peek_passed(h: &HandlerCtx) {
    if let Some((_, ms, again)) = h.peek_rest.take()
        && again > 0
    {
        tracing::debug!(
            ms,
            began_again = again,
            "hover expand: the pointer went over the rolled title row without resting; not opened"
        );
    }
}

/// State of one fence window's message handler: what the window-procedure closure used to
/// capture. One instance is moved into the boxed closure; every per-message function receives
/// it as `h`.
pub(super) struct HandlerCtx {
    pub(super) high_surrogate: Cell<Option<u16>>,
    pub(super) fence_id: FenceId,
    pub(super) view: ViewCell,
    pub(super) anchor: AnchorCell,
    pub(super) taskbar_created: u32,
    pub(super) di_getdragimage: u32,
    pub(super) queue: CommandQueue,
    pub(super) behavior: Rc<Behavior>,
    /// True while TIMER_PEEK_OPEN is armed: WM_NCMOUSEMOVE must not keep restarting it.
    pub(super) peek_armed: Cell<bool>,
    /// While the armed wait is the short one, which counts only while the pointer rests
    /// (`arm_peek_open`): where the pointer was when the wait began, the wait in ms, and how
    /// often it began again.
    pub(super) peek_rest: Cell<Option<(pecofence_platform::POINT, u32, u32)>>,
    /// True between WM_ENTERMENULOOP and WM_EXITMENULOOP: one of our own context menus is
    /// up (TrackPopupMenuEx with this window as owner pumps WM_TIMER to us meanwhile). A
    /// hover peek stays expanded under its own popup and no new peek arms.
    pub(super) menu_open: Cell<bool>,
    /// True between WM_ENTERSIZEMOVE and WM_EXITSIZEMOVE: hover-peek must not start/stop while
    /// the modal move/size loop owns the window rect (it dispatches WM_TIMER to us).
    pub(super) in_size_move: Cell<bool>,
    /// Window rect when the modal loop began: an unchanged size at exit = the loop was a
    /// move, and a move that ends over another fence's title merges into it (Fences
    /// drag-to-merge); an unchanged full rect = the move was cancelled (Esc restores it
    /// exactly while the cursor stays where it is) and must not merge.
    pub(super) last_sizing: Cell<Option<(usize, RECT)>>,
    pub(super) rect_at_enter: Cell<RECT>,
    /// Original caption press carried by SC_MOVE. The cursor can already be farther along
    /// the drag by the time Windows enters its modal move loop.
    pub(super) move_start: Cell<Option<(i32, i32)>>,
    /// Esc (WM_HOTKEY) or the right button cancelled the title drag in the system move loop
    /// (`nc::cancel_move`): the fence and its group are back at `rect_at_enter` and stay there
    /// until the loop ends.
    pub(super) move_cancelled: Cell<bool>,
    /// A right press reached this window's title row (WM_NCRBUTTONDOWN): the release that
    /// follows opens the fence menu. A release without it (the right button cancelled a tab
    /// tear-off or an item drag, and the window under the pointer gets the release) opens
    /// none, as `rbutton_press` does for the client area.
    pub(super) ncrbutton_press: Cell<bool>,
    /// Cursor position relative to the window's top-left when the move began. WM_MOVING
    /// rebuilds the rect from it every frame, so a snap displacement never accumulates (the
    /// system would otherwise keep adding mouse deltas to the *snapped* rect and the window
    /// would trail the cursor by the snap distance for the rest of the drag).
    pub(super) grab_offset: Cell<(i32, i32)>,
    /// DPI of the window when `grab_offset` was measured: crossing onto a monitor with another
    /// scale resizes the window (WM_DPICHANGED), and the offset has to scale with it.
    pub(super) grab_dpi: Cell<u32>,
    pub(super) merge_target: Cell<isize>,
    /// Pointer screen point last reported with the merge hint (the target strip opens its
    /// insertion gap at that slot; re-sent only when the slot could have changed).
    /// The other selected fences moving along with this one in the system move loop (a title
    /// drag of a fence in the desktop selection); empty otherwise.
    pub(super) group: RefCell<Vec<GroupMember>>,
    /// WM_MOVING messages of the system move loop in progress (for its debug line at the end).
    pub(super) movings: Cell<u32>,
    /// The title drag in the system move loop began while the fence was rolling: the loop's
    /// rectangle has the height of that moment, so each move takes the window's own size.
    pub(super) roll_in_move: Cell<bool>,
}

impl FenceWindow {
    pub(super) fn make_handler(
        fctx: &FenceContext,
        fence_id: FenceId,
        view: Rc<RefCell<Option<FenceViewState>>>,
    ) -> MessageHandler {
        let ctx = HandlerCtx {
            high_surrogate: Cell::new(None),
            fence_id,
            view,
            anchor: fctx.anchor.clone(),
            taskbar_created: fctx.taskbar_created,
            di_getdragimage: dragdrop::di_getdragimage_msg(),
            queue: fctx.queue.clone(),
            behavior: fctx.behavior.clone(),
            peek_armed: Cell::new(false),
            peek_rest: Cell::new(None),
            menu_open: Cell::new(false),
            in_size_move: Cell::new(false),
            last_sizing: Cell::default(),
            rect_at_enter: Cell::new(RECT::default()),
            move_start: Cell::new(None),
            move_cancelled: Cell::new(false),
            ncrbutton_press: Cell::new(false),
            grab_offset: Cell::new((0, 0)),
            grab_dpi: Cell::new(96),
            merge_target: Cell::new(0isize),
            group: RefCell::new(Vec::new()),
            movings: Cell::new(0),
            roll_in_move: Cell::new(false),
        };
        let trace_test_input = cfg!(debug_assertions)
            && pecofence_core::brand::var_os("PECOFENCE_UI_TEST_WINDOWS").is_some();
        Box::new(
            move |hwnd: HWND, message: u32, wparam: usize, lparam: isize| -> Option<isize> {
                let h = &ctx;
                if trace_test_input
                    && matches!(
                        message,
                        msg::WM_LBUTTONDOWN
                            | msg::WM_LBUTTONUP
                            | msg::WM_NCLBUTTONDOWN
                            | WM_NCLBUTTONUP
                            | msg::WM_ENTERSIZEMOVE
                            | msg::WM_EXITSIZEMOVE
                    )
                {
                    tracing::info!(
                        target: "pecofence::input_audit",
                        ?hwnd, message, wparam, lparam,
                        "native pointer event"
                    );
                }
                if press_ends_selection(&h.behavior, hwnd, message, wparam) {
                    h.queue.push(Command::ClearFenceSelection);
                }
                if is_press(message) {
                    h.queue.push(Command::EndItemSelection { except: hwnd });
                    // During a Peek F6 gave the keyboard to a card, and now a fence is
                    // pressed: the fence cannot take the keyboard itself there (the dimmer
                    // passes the keys on), so the card gives it back to the dimmer.
                    if h.behavior.floating.get() && crate::notice::key_card_up() {
                        tracing::debug!(
                            ?hwnd,
                            "press in a fence during a Peek: the card gives the keyboard back"
                        );
                        h.queue.push(Command::CardKeysBack);
                    }
                    // A click outside an open note editor saves and closes it. The editor
                    // itself only notices when it loses the focus, and a press on a clock or
                    // a script fence moves no focus.
                    if crate::note_edit::is_open()
                        && !mouse::press_in_note_editor(h, message, lparam)
                    {
                        tracing::debug!(?hwnd, message, "a press in a fence ends the note editor");
                        h.queue.push(Command::EndNoteEdit);
                    }
                    // The same for the text box over a script's or a plugin's row: its text
                    // counts, as when the focus goes elsewhere.
                    if matches!(
                        crate::rename::active_target(),
                        Some(crate::rename::RenameTarget::PluginLine(..))
                    ) {
                        tracing::debug!(
                            ?hwnd,
                            message,
                            "a press in a fence ends the open text box"
                        );
                        h.queue.push(Command::EndItemRename { commit: true });
                    }
                    // A press in the fence ends the wait of an earlier Delete for its icons
                    // to go (`UserDelete`): what leaves the fence later moves no focus.
                    if let Ok(mut guard) = h.view.try_borrow_mut()
                        && let Some(v) = guard.as_mut()
                    {
                        v.forget_user_delete("a press in the fence");
                    }
                }
                if matches!(message, msg::WM_LBUTTONDOWN | msg::WM_LBUTTONDBLCLK)
                    || (matches!(message, msg::WM_NCLBUTTONDOWN | msg::WM_NCLBUTTONDBLCLK)
                        && wparam as isize == msg::HTCAPTION)
                {
                    if let Ok(mut guard) = h.view.try_borrow_mut()
                        && let Some(v) = guard.as_mut()
                    {
                        v.elastic_press(true);
                    }
                } else if matches!(
                    message,
                    msg::WM_LBUTTONUP
                        | WM_NCLBUTTONUP
                        | msg::WM_CAPTURECHANGED
                        | msg::WM_CANCELMODE
                ) && let Ok(mut guard) = h.view.try_borrow_mut()
                    && let Some(v) = guard.as_mut()
                {
                    v.elastic_press(false);
                }
                if let Some(done) = mouse::note_edit_mouse(h, hwnd, message, wparam, lparam) {
                    return Some(done);
                }
                if let Some(done) = super::web::on_mouse(h, hwnd, message, wparam, lparam) {
                    return Some(done);
                }
                match message {
                    super::jelly::PRESSURE => {
                        if let Ok(mut guard) = h.view.try_borrow_mut()
                            && let Some(v) = guard.as_mut()
                        {
                            v.jelly_pressure(
                                f32::from_bits(wparam as u32),
                                f32::from_bits(lparam as u32),
                            );
                        }
                        Some(0)
                    }
                    super::jelly::ABSORB => {
                        if let Ok(mut guard) = h.view.try_borrow_mut()
                            && let Some(v) = guard.as_mut()
                        {
                            v.jelly_absorb(wparam, f32::from_bits(lparam as u32));
                        }
                        Some(0)
                    }
                    msg::WM_MOUSEACTIVATE => Some(msg::MA_NOACTIVATE),
                    // Alt+F4 / SC_CLOSE while the fence is the active window: fences are
                    // furniture, they never close (DefWindowProc would DestroyWindow).
                    msg::WM_CLOSE => Some(0),
                    msg::WM_ERASEBKGND => Some(1),
                    msg::WM_NCCALCSIZE => Some(0),
                    // Both materials draw their own frame. With DWM nonclient rendering
                    // disabled, DefWindowProc would otherwise paint a classic square frame.
                    msg::WM_NCPAINT => Some(0),
                    msg::WM_NCACTIVATE if h.behavior.backdrop.get() == BackdropMode::Acrylic => {
                        nc::on_ncactivate_acrylic(h, hwnd, wparam, lparam)
                    }
                    msg::WM_WINDOWPOSCHANGING => nc::on_windowposchanging(h, hwnd, wparam, lparam),
                    msg::WM_NCHITTEST => nc::on_nchittest(h, hwnd, wparam, lparam),
                    msg::WM_SETCURSOR => super::web::on_setcursor(h, lparam)
                        .or_else(|| mouse::on_setcursor(h, hwnd, wparam, lparam)),
                    m if m == h.di_getdragimage && m != 0 => {
                        misc::on_getdragimage(h, hwnd, wparam, lparam)
                    }
                    msg::WM_NCMOUSEMOVE => nc::on_ncmousemove(h, hwnd, wparam, lparam),
                    msg::WM_NCMOUSELEAVE => nc::on_ncmouseleave(h, hwnd, wparam, lparam),
                    msg::WM_ACTIVATE => keyboard::on_activate(h, hwnd, wparam, lparam),
                    msg::WM_KILLFOCUS => keyboard::on_killfocus(h, hwnd, wparam, lparam),
                    msg::WM_NCLBUTTONDOWN => nc::on_nclbuttondown(h, hwnd, wparam, lparam),
                    WM_NCLBUTTONUP => nc::on_nclbuttonup(h, hwnd, wparam, lparam),
                    msg::WM_NCLBUTTONDBLCLK => nc::on_nclbuttondblclk(h, hwnd, wparam, lparam),
                    WM_NCRBUTTONDOWN | WM_NCRBUTTONDBLCLK => {
                        nc::on_ncrbuttondown(h, hwnd, wparam, lparam)
                    }
                    msg::WM_NCRBUTTONUP => nc::on_ncrbuttonup(h, hwnd, wparam, lparam),
                    msg::WM_MOUSEMOVE => mouse_move::on_mousemove(h, hwnd, wparam, lparam),
                    msg::WM_MOUSELEAVE => mouse::on_mouseleave(h, hwnd, wparam, lparam),
                    msg::WM_LBUTTONDOWN => mouse::on_lbuttondown(h, hwnd, wparam, lparam),
                    msg::WM_LBUTTONUP => mouse::on_lbuttonup(h, hwnd, wparam, lparam),
                    msg::WM_CAPTURECHANGED => {
                        super::web::on_capture_changed(h);
                        mouse::on_capturechanged(h, hwnd, wparam, lparam)
                    }
                    msg::WM_TIMER
                        if wparam == crate::web_plugin::TIMER_WEB_SUSPEND
                            || wparam == crate::web_plugin::TIMER_WEB_READY
                            || wparam == crate::web_plugin::TIMER_WEB_INPUT =>
                    {
                        super::web::on_timer(h, wparam)
                    }
                    msg::WM_KEYDOWN => keyboard::on_keydown(h, hwnd, wparam, lparam),
                    msg::WM_CHAR => keyboard::on_char(h, hwnd, wparam, lparam),
                    msg::WM_SYSKEYDOWN => keyboard::on_syskeydown(h, hwnd, wparam, lparam),
                    msg::WM_CONTEXTMENU => keyboard::on_contextmenu(h, hwnd, wparam, lparam),
                    msg::WM_LBUTTONDBLCLK => mouse::on_lbuttondblclk(h, hwnd, wparam, lparam),
                    msg::WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => {
                        mouse::on_rbuttondown(h, hwnd, wparam, lparam)
                    }
                    msg::WM_RBUTTONUP => mouse::on_rbuttonup(h, hwnd, wparam, lparam),
                    msg::WM_MOUSEWHEEL => mouse::on_mousewheel(h, hwnd, wparam, lparam),
                    mouse::WM_XBUTTONDOWN => Some(1),
                    mouse::WM_XBUTTONUP => mouse::on_xbuttonup(h, hwnd, wparam, lparam),
                    msg::WM_SIZE => nc::on_size(h, hwnd, wparam, lparam),
                    msg::WM_MOVE => {
                        super::web::on_moved(h);
                        nc::on_move(h, hwnd, wparam, lparam)
                    }
                    msg::WM_SHOWWINDOW => misc::on_showwindow(h, hwnd, wparam, lparam),
                    WM_APP_SET_VISIBLE => misc::on_app_set_visible(h, hwnd, wparam, lparam),
                    WM_APP_UNMINIMIZE => misc::on_app_unminimize(h, hwnd),
                    WM_APP_TAB_SWAP_DONE => misc::on_app_tab_swap_done(h, hwnd, wparam, lparam),
                    WM_APP_TAB_RAIL => misc::on_app_tab_rail(h, hwnd, wparam, lparam),
                    WM_APP_DESKTOP_SHAPE => misc::on_app_desktop_shape(h, hwnd, wparam, lparam),
                    WM_APP_FADE_DONE => misc::on_app_fade_done(h, hwnd, wparam, lparam),
                    WM_APP_ZOOM_PRESS => timers::on_zoom_press(h, hwnd, lparam),
                    WM_APP_SCRIPT_PICTURE => misc::on_app_script_picture(h),
                    msg::WM_ENTERSIZEMOVE => nc::on_entersizemove(h, hwnd, wparam, lparam),
                    msg::WM_EXITSIZEMOVE => nc::on_exitsizemove(h, hwnd, wparam, lparam),
                    msg::WM_HOTKEY if wparam as i32 == HOTKEY_MOVE_ESC => {
                        nc::on_hotkey_move_esc(h, hwnd, wparam, lparam)
                    }
                    msg::WM_HOTKEY if wparam as i32 == HOTKEY_WIDGET_ESC => {
                        cancel_widget_drag(h, hwnd);
                        Some(0)
                    }
                    msg::WM_TIMER if wparam == TIMER_MOVE_RBUTTON => {
                        nc::on_timer_move_rbutton(h, hwnd, wparam, lparam)
                    }
                    msg::WM_TIMER if wparam == TIMER_RENAME => {
                        timers::on_timer_rename(h, hwnd, wparam, lparam)
                    }
                    msg::WM_TIMER
                        if wparam == TIMER_VISIBILITY_FINISH || wparam == TIMER_CONTENT_FINISH =>
                    {
                        timers::on_timer_composition_finish(h, hwnd, wparam, lparam)
                    }
                    msg::WM_TIMER if wparam == TIMER_TIP => {
                        timers::on_timer_tip(h, hwnd, wparam, lparam)
                    }
                    msg::WM_TIMER if wparam == TIMER_TIP_HIDE => {
                        timers::on_timer_tip_hide(h, hwnd, wparam, lparam)
                    }
                    msg::WM_TIMER if wparam == TIMER_SCROLL_REPEAT => {
                        timers::on_timer_scroll_repeat(h, hwnd, wparam, lparam)
                    }
                    msg::WM_TIMER if wparam == TIMER_SCROLLBAR_EXPAND => {
                        timers::on_timer_scrollbar_expand(h, hwnd, wparam, lparam)
                    }
                    msg::WM_TIMER if wparam == TIMER_SCROLLBAR_CONTRACT => {
                        timers::on_timer_scrollbar_contract(h, hwnd, wparam, lparam)
                    }
                    msg::WM_TIMER if wparam == TIMER_PEEK_OPEN => {
                        timers::on_timer_peek_open(h, hwnd, wparam, lparam)
                    }
                    msg::WM_TIMER if wparam == TIMER_DROP_ROOM => {
                        timers::on_timer_drop_room(h, hwnd)
                    }
                    msg::WM_TIMER if wparam == TIMER_DRAG_PEEK => {
                        timers::on_timer_drag_peek(h, hwnd, wparam, lparam)
                    }
                    msg::WM_TIMER if wparam == TIMER_DRAG_TAB => timers::on_timer_drag_tab(h, hwnd),
                    msg::WM_TIMER if wparam == TIMER_TAB_HOVER => {
                        timers::on_timer_tab_hover(h, hwnd, wparam, lparam)
                    }
                    msg::WM_TIMER if wparam == TIMER_CLOCK => timers::on_timer_clock(h),
                    msg::WM_TIMER if wparam == TIMER_NAME_BOX => timers::on_timer_name_box(h, hwnd),
                    msg::WM_TIMER if wparam == TIMER_ACTIVE_SYNC => {
                        timers::on_timer_active_sync(h, hwnd, false)
                    }
                    msg::WM_TIMER if wparam == TIMER_ACTIVE_SYNC_END => {
                        timers::on_timer_active_sync(h, hwnd, true)
                    }
                    msg::WM_TIMER if wparam == TIMER_HOVER_SELECT => {
                        timers::on_timer_hover_select(h, hwnd, wparam, lparam)
                    }

                    msg::WM_TIMER if wparam == TIMER_SCROLLBAR => {
                        timers::on_timer_scrollbar(h, hwnd, wparam, lparam)
                    }
                    msg::WM_TIMER if wparam == TIMER_FIT_AHEAD => {
                        timers::on_timer_fit_ahead(h, hwnd)
                    }
                    msg::WM_TIMER if wparam == TIMER_SHADOW => {
                        timers::on_timer_shadow(h, hwnd, wparam, lparam)
                    }
                    msg::WM_ENTERMENULOOP => timers::on_entermenuloop(h, hwnd, wparam, lparam),
                    msg::WM_EXITMENULOOP => timers::on_exitmenuloop(h, hwnd, wparam, lparam),
                    msg::WM_TIMER if wparam == TIMER_PEEK_CLOSE => {
                        timers::on_timer_peek_close(h, hwnd, wparam, lparam)
                    }
                    msg::WM_SYSCOMMAND => nc::on_syscommand(h, hwnd, wparam, lparam),
                    msg::WM_SIZING => nc::on_sizing(h, hwnd, wparam, lparam),
                    msg::WM_MOVING => nc::on_moving(h, hwnd, wparam, lparam),
                    msg::WM_DPICHANGED => nc::on_dpichanged(h, hwnd, wparam, lparam),
                    m if m == h.taskbar_created && m != 0 => {
                        misc::on_taskbar_created(h, hwnd, wparam, lparam)
                    }
                    msg::WM_CANCELMODE => misc::on_cancelmode(h, hwnd, wparam, lparam),
                    msg::WM_DESTROY => misc::on_destroy(h, hwnd, wparam, lparam),
                    _ => None,
                }
            },
        )
    }
}
