//! WM_MOUSEMOVE: marquee, scrollbar drag, remote and tab drags, item drag → OLE, column drag, pressed-button tracking, hover / tip / peek.

use super::*;

pub(super) fn on_mousemove(
    h: &HandlerCtx,
    hwnd: HWND,
    wparam: usize,
    lparam: isize,
) -> Option<isize> {
    let HandlerCtx {
        view,
        queue,
        behavior,
        menu_open,
        in_size_move,
        ..
    } = h;
    let x = msg::lo_i16(lparam);
    let y = msg::hi_i16(lparam);
    // A click-to-expand title press captured the mouse: past the drag threshold it moves the
    // fence, however far the first move went (it may already be off the title row).
    let pt = window::client_to_screen(hwnd, pecofence_platform::POINT { x, y });
    if super::nc::drag_click_pending(h, hwnd, (pt.x, pt.y)) {
        return Some(0);
    }
    let mut guard = view.borrow_mut();
    let Some(v) = guard.as_mut() else {
        return Some(0);
    };
    // Every fence but a folder fence already known to be gone: a smart fence's searched
    // folders are looked at too (the app knows which fence has any).
    if !v.mouse_inside && !(v.is_portal && v.portal_missing) {
        queue.push(Command::PortalPointerIn(v.active));
    }
    v.note_pointer_move();
    // The held thumb of a plugin's region moves the region's content with the pointer.
    if let Some((row, grab, sideways)) = v.region_drag {
        v.region_drag_to(row, grab, sideways, x as i32, y as i32);
        return Some(0);
    }
    // A held slider of a script fence follows the pointer, wherever it goes.
    if v.slider_drag.is_some() {
        let cmd = v.slider_drag_move(x as i32);
        drop(guard);
        if let Some(cmd) = cmd {
            queue.push(cmd);
        }
        return Some(0);
    }
    // A press on a locked fence that turns into a drag: the lock glyph pulses.
    v.note_lock_drag((pt.x, pt.y));
    v.forget_arrow_click((pt.x, pt.y));
    v.forget_view_rest((pt.x, pt.y));
    if v.marquee.is_some() {
        // Pointer outside the item area: auto-scroll per frame while the
        // button is down (`marquee_autoscroll` in `tick`).
        let (top, bottom) = v.marquee_band_px();
        let outside = y < top || y > bottom;
        if let Some(m) = v.marquee.as_mut() {
            m.cur = (x, y);
            m.pointer = (x, y);
            if !outside {
                m.auto_last = None;
            } else if m.auto_last.is_none() {
                m.auto_last = Some(Instant::now());
            }
        }
        v.update_marquee_selection();
        // The band and the selection are drawn on the content surface only, once per frame by
        // `tick` rather than once per mouse message (a 1000 Hz mouse would otherwise redraw
        // the content many times per displayed frame).
        v.content_busy = true;
        v.frames.request();
        return Some(0);
    }
    if let Some(sd) = v.scroll_drag.as_ref() {
        let (start_y, start_scroll) = (sd.start_y_px, sd.start_scroll);
        if let Some(g) = v.scrollbar_geometry()
            && g.track_h > g.thumb_h
        {
            let dy = (y - start_y) as f32 / v.scale();
            // Direct manipulation: the thumb drives the offset, no glide;
            // every drag frame lands on a whole device pixel (Explorer
            // tracks the thumb in integer positions).
            v.scroll_anim = None;
            let next = snap_offset(
                start_scroll + dy * (g.content_h - g.view_h) / (g.track_h - g.thumb_h),
                v.scale(),
            );
            if (next - v.scroll_y).abs() > 0.01 {
                v.dismiss_rename_for_scroll();
            }
            v.scroll_y = next;
            v.note_user_scroll();
        }
        // Keep the hot zone current so a release with the pointer off
        // the bar starts the contract delay at once.
        let hit = v.scrollbar_hit(x, y).map(|(h, _)| h);
        v.set_scrollbar_pointer(hit);
        v.note_scroll_activity();
        // Drawn once per frame by `tick` (see the marquee arm above).
        v.content_busy = true;
        v.frames.request();
        return Some(0);
    }
    if v.page_repeat.is_some() {
        // Holding the track / an arrow: only the hot zone and the button
        // states matter (the repeat timer hit-tests the pointer itself).
        let hit = v.scrollbar_hit(x, y).map(|(h, _)| h);
        v.set_scrollbar_pointer(hit);
        return Some(0);
    }
    if v.remote_drag.is_some() && window::key_down(msg::VK_ESCAPE) {
        // Esc pressed while the focus session went elsewhere: cancel here.
        let cancel = v.cancel_tab_or_remote_drag();
        drop(guard);
        if let Some(c) = cancel {
            finish_drag_cancel(c, &h.view, queue, &h.behavior);
        }
        return Some(0);
    }
    if let Some(drag) = v.remote_drag.as_mut() {
        let pt = window::cursor_pos();
        let point = (pt.x, pt.y);
        drag.track_pointer(point, window::drag_threshold());
        if drag.pending_pointer.is_some() {
            // The window follows the pointer at once, as in Windows' own move loop (once per
            // frame it trailed it by up to a frame and more); what it shows of the wallpaper
            // is redrawn on the next frame (`Behavior::defer_backdrop`).
            drop(guard);
            behavior.defer_backdrop.set(true);
            flush_window_drag(view, hwnd, Instant::now(), None);
            behavior.defer_backdrop.set(false);
        }
        return Some(0);
    }
    if v.locked && v.tab_drag.is_some() {
        // 「锁定位置和大小」 holds the tabs too (feedback #143): the pressed tab of a locked fence
        // stays in its slot and in its fence. The lock glyph's pulse and the pointer's sign came
        // from `note_lock_drag` above; the tab's menu still splits a tab out. Let go over the
        // tab it is a click, anywhere else nothing (a rolled-up fence opened after a refused
        // drag).
        if let Some(p) = v.pressed {
            let inside = v.press_hit(p, x, y);
            if inside != v.press_inside {
                v.press_inside = inside;
                v.redraw_for_press(p);
            }
        }
        return Some(0);
    }
    if let Some(td) = v.tab_drag.as_ref() {
        // A dragged tab is the drag handle: it keeps its pressed look while
        // it follows the pointer along the strip (TabView), so press_inside
        // is not tracked for PressTarget::Tab; tear-off clears it below.
        let far = (TAB_DETACH_DIP * v.scale()) as i32;
        let (sx, sy) = td.start;
        let index = td.index;
        let (w_px, h_px) = v.chrome_panel.size_px();
        // Leaving the title row vertically (or the window sideways) tears the
        // tab off; moving along the strip reorders it. A left tab column is
        // left sideways, or through the window's top or bottom edge.
        let torn = if v.tabs_on_rail() {
            (x - sx).abs() > far || y < 0 || y >= h_px
        } else {
            (y - sy).abs() > far || x < 0 || x >= w_px
        };
        if torn {
            let tab = v.tabs.get(index).map(|t| t.id);
            v.tab_drag = None;
            v.tab_slide.clear();
            v.tab_settle = None;
            v.tab_hover = None;
            v.pressed = None;
            v.press_inside = false;
            v.hide_tip();
            let _ = v.redraw_chrome_only();
            if let Some(tab) = tab {
                // Keep the capture: once the App has created the new
                // window it calls begin_remote_drag and this window keeps
                // moving it with the cursor until the button is released.
                v.detach_pending = true;
                v.detach_cancelled = false;
                let pt = window::cursor_pos();
                tracing::debug!(?hwnd, "tab torn off; waiting for the new window");
                queue.push(Command::DetachTab {
                    tab,
                    x: pt.x,
                    y: pt.y,
                    from_drag: true,
                });
            }
            return Some(0);
        }
        // Inside the system drag threshold the press is still a click: the
        // pill stays in its slot (the SwitchTab pushed on button-down glides
        // the active pill exactly as a click does) and nothing is redrawn.
        if !td.moved {
            let (tx, ty) = window::drag_threshold();
            if (x - sx).abs() <= tx && (y - sy).abs() <= ty {
                return Some(0);
            }
        }
        // The pill rides under the pointer (TabView / Edge); once its
        // centre passes a neighbour's centre the two swap and the neighbour
        // slides into the vacated slot (167 ms point-to-point). One slot per
        // step, repeated so a fast sweep can cross several neighbours in one
        // message; `tab_reorder_step` is stable for any pair of widths.
        let now = Instant::now();
        let pointer_x = v.tab_axis(x, y);
        if let Some(td) = v.tab_drag.as_mut() {
            td.moved = true;
            td.pointer_x = pointer_x;
        }
        // A drag that started on the tab's up button: the press is the tab's now.
        if v.pressed == Some(PressTarget::Up) {
            v.pressed = Some(PressTarget::Tab(index));
            v.up_hovered = false;
        }
        v.reorder_dragged_tab(now);
        // The chrome is rasterised once per frame by `tick`, not once per
        // mouse message (a 1000 Hz mouse would otherwise redraw it 16 times
        // per displayed frame on top of the slide tweens' own draw).
        v.chrome_busy = true;
        v.frames.request();
        return Some(0);
    }
    // A right-button press on an icon that leaves the drag threshold becomes the shell drag the
    // left button starts (feedback #121): File Explorer, the desktop and folders show their
    // 移动到当前位置 / 复制到当前位置 menu at the drop. A press on anything else stays a press.
    let mut right_drag = false;
    if v.drag.is_none()
        && let Some((sx, sy)) = v.rbutton_press
        && let Some(item) = v.hit_item(sx, sy)
    {
        let (tx, ty) = window::drag_threshold();
        if (x - sx).abs() > tx || (y - sy).abs() > ty {
            tracing::debug!(item, "right-button drag of an icon starts");
            v.rbutton_press = None;
            right_drag = true;
            v.drag = Some(DragState {
                start: (sx, sy),
                item,
                collapse_on_up: false,
                was_sole_selected: false,
                deselect_on_up: false,
                open_on_up: false,
            });
        }
    }
    if let Some(d) = v.drag.as_ref() {
        let (tx, ty) = window::drag_threshold();
        let (sx, sy) = d.start;
        let item = d.item;
        if (x - sx).abs() <= tx && (y - sy).abs() <= ty {
            // Inside the drag threshold the press is still a click: the
            // pressed fill follows the pointer like a button's (a tab being
            // dragged keeps its look instead, see the tab_drag arm above).
            let p = PressTarget::Item(item);
            let inside = v.press_hit(p, x, y);
            if v.pressed == Some(p) && inside != v.press_inside {
                v.press_inside = inside;
                v.redraw_for_press(p);
            }
            return Some(0);
        }
        // 列表 / 详细信息: a drag that began on the empty part of a row draws a selection
        // rectangle, as in File Explorer's details view; the file is dragged by its icon,
        // its name or the text of another column. The whole row dragged the file, so in a
        // fence full of rows a rectangle had nowhere to begin (feedback #218).
        // The icons view the same (feedback #279, #291): a drag that began beside the icon,
        // beside or under the name, or between the rows, draws a rectangle; the icon is
        // dragged by itself (4 DIPs around it count) and by its name. The press itself still
        // selects the icon, wherever in the cell it lands.
        if !right_drag && !v.on_item_content(item, sx, sy) {
            let ctrl = wparam & msg::MK_CONTROL as usize != 0;
            let shift = wparam & msg::MK_SHIFT as usize != 0;
            let (mode, mut base) = if ctrl {
                (MarqueeMode::Toggle, v.selected.clone())
            } else if shift {
                (MarqueeMode::Add, v.selected.clone())
            } else {
                (MarqueeMode::Replace, HashSet::new())
            };
            // The Ctrl press itself selected the row: the rectangle toggles it from what it
            // was before.
            if ctrl && !d.deselect_on_up {
                base.remove(&item);
            }
            tracing::info!(
                item,
                ctrl,
                shift,
                icons_view = v.layout == ViewLayout::Icons,
                "drag from the empty part of a row: a selection rectangle begins"
            );
            v.drag = None;
            v.pressed = None;
            v.press_inside = false;
            v.cancel_pending_rename();
            v.hide_tip();
            v.marquee = Some(MarqueeState {
                start: (sx, sy),
                start_scroll: v.scroll_y,
                cur: (x, y),
                pointer: (x, y),
                auto_last: None,
                base,
                mode,
            });
            v.update_marquee_selection();
            v.content_busy = true;
            v.frames.request();
            return Some(0);
        }
        // Threshold crossed: hand the selection to an OLE drag carrying the
        // shell's own data object, so Explorer, the Recycle Bin, other
        // programs and our other fences all receive real files (with the
        // shell drag image and Move / Copy / Link cursors).
        let begun = Instant::now();
        v.drag = None;
        v.pressed = None;
        v.press_inside = false;
        v.cancel_pending_rename();
        v.hide_tip();
        drag_selection(&mut v.selected, item);
        let ids = v.selected_ids();
        // A Recycle Bin dragged together with files would empty the CF_HDROP for every target.
        let paths = pecofence_platform::shell::paths_for_shell(v.selected_paths());
        let from = v.active;
        let from_portal = v.is_portal;
        v.ole_drag = true;
        v.ole_drag_press = (sx, sy);
        let offsets = v.drag_offsets();
        let (rows, picture_dy) = v.dragged_picture();
        let prepared = begun.elapsed();
        let _ = v.redraw();
        let redrawn = begun.elapsed() - prepared;
        drop(guard);
        // ReleaseCapture sends WM_CAPTURECHANGED synchronously: no borrow held.
        window::release_capture();
        let refs: Vec<&Path> = paths.iter().map(|p| p.as_path()).collect();
        // Explorer's desktop (24H2's Progman, or one showing its icons) takes a drop on its
        // empty space as a move into the folder the files already are in ("The source and
        // destination file names are the same", and our thread waits until that dialog
        // closes), or for This PC and the Recycle Bin as "create a shortcut here". Released
        // there without Ctrl / Alt, the drag ends in the drop source instead and the items go
        // back to the inbox. A Windows icon that takes the drop (a folder) still gets it; a
        // portal's files really move to the desktop.
        // During a Peek the release also ends the Peek when the files go to another program's
        // window (#238): that window may ask a question while our thread waits in the drop.
        let skipped = std::rc::Rc::new(std::cell::Cell::new(false));
        // What the keys asked for when the button came up: it stands in for the effect of a
        // target that goes on working in the background and answers later.
        let asked = std::rc::Rc::new(std::cell::Cell::new(DropEffect::Move));
        // The window under the pointer at the release: the drop's target may keep the drag
        // going long after it (a question to answer), and by then the pointer is elsewhere.
        let released_over: std::rc::Rc<std::cell::RefCell<Option<(String, bool)>>> =
            std::rc::Rc::default();
        let peeking = behavior.floating.get();
        let skip_drop = (!from_portal || peeking || !right_drag).then(|| -> dragdrop::SkipDrop {
            let skipped = skipped.clone();
            let asked = asked.clone();
            let released_over = released_over.clone();
            let behavior = behavior.clone();
            let queue = queue.clone();
            Box::new(move |keys| {
                let (hit, class, on_desktop) = window_under_cursor();
                asked.set(dragdrop::modifier_effect(keys, true));
                *released_over.borrow_mut() = Some((class.clone(), on_desktop));
                // A folder fence's files let go on the bare desktop with the left button end
                // here too: PecoFence moves them itself, so they land where they were let go
                // and Ctrl+Z brings them back (Explorer's own drop put them in the first free
                // cell, filed them by the rules, and left nothing to undo). A right-button
                // drag from a folder fence still gets Explorer's menu.
                let skip = (!from_portal || !right_drag)
                    && on_desktop
                    && dragdrop::modifier_effect(keys, true) == DropEffect::Move
                    && !pecofence_platform::shell_icons::desktop_icon_drop_target(hit);
                skipped.set(skip);
                if behavior.floating.get() && !on_desktop && !class.starts_with("PecoFence.") {
                    tracing::info!(%class, "drag out during the peek: let go over another window");
                    queue.push_now(Command::PeekDropElsewhere);
                }
                skip
            })
        });
        // Held over the strip of desktop beside a fence that takes the icons (they go into it,
        // `App::fence_beside`): the drag picture names that fence. Explorer's desktop is the
        // target there and wrote 「移动到 桌面」.
        let describe = (!from_portal || !right_drag).then(|| -> dragdrop::DescribeDrag {
            let behavior = behavior.clone();
            let queue = queue.clone();
            let named: std::cell::RefCell<Option<String>> = std::cell::RefCell::new(None);
            Box::new(move |_effect| {
                let beside = (|| {
                    let (hit, _, on_desktop) = window_under_cursor();
                    if !on_desktop
                        || window::key_down_async(msg::VK_CONTROL)
                        || window::key_down_async(msg::VK_MENU)
                    {
                        return None;
                    }
                    let c = window::cursor_pos();
                    let pt = (c.x, c.y);
                    let asked = behavior.drag_beside.borrow().clone();
                    let answer = match asked {
                        Some((at, title)) if at == pt => title,
                        _ => {
                            queue.push_now(Command::DragOverDesktop { pt });
                            let answer = behavior.drag_beside.borrow().clone();
                            // The App was busy: no answer for this point yet.
                            answer.filter(|(at, _)| *at == pt).and_then(|(_, t)| t)
                        }
                    };
                    let title = answer?;
                    (!pecofence_platform::shell_icons::desktop_icon_drop_target(hit))
                        .then_some(title)
                })();
                if *named.borrow() != beside {
                    tracing::debug!(
                        fence = ?beside,
                        "icons held over the desktop beside a fence: the drag picture names {}",
                        if beside.is_some() { "that fence" } else { "the target under the pointer again" }
                    );
                    named.replace(beside.clone());
                }
                beside.map(|title| {
                    let (image, message, insert) =
                        super::super::dnd::drop_description(DropEffect::Move, title);
                    (image, message.to_string(), insert)
                })
            })
        });
        let mut drag_returned: Option<Instant> = None;
        let before_data = Instant::now();
        let effect = match dragdrop::data_object_for_paths(&refs) {
            Ok(obj) => {
                // File Explorer may copy, move and ask its questions on a thread of its own, as
                // for a drag out of one of its windows: the fences stay usable meanwhile.
                let obj = dragdrop::background_capable(obj);
                let data = before_data.elapsed();
                INTERNAL_DRAG.with(|s| {
                    *s.borrow_mut() = Some(InternalDrag {
                        from,
                        items: ids.clone(),
                        paths: paths.clone(),
                        offsets: offsets.clone(),
                        rows,
                        in_place: false,
                    })
                });
                // Nested message loop until the button is released.
                crate::peek::set_drag_click_through(true);
                queue.push(Command::PeekDragStarted);
                // Many desktop icons on their way out of a fence: Windows' desktop must not see
                // the drag (see `DragShield`).
                let desktop_window = (h.anchor.try_borrow().ok())
                    .and_then(|a| a.as_ref().and_then(|a| a.host()))
                    .map(|host| host.host);
                let shield = (!from_portal && !right_drag && paths.len() >= SHIELD_FROM)
                    .then(|| DragShield::raise(desktop_window))
                    .flatten();
                // The strip just outside a fence's edge is the bare desktop for the drag: no
                // grab frame stands there until it has ended.
                crate::shadow::set_drag(crate::shadow::DRAG_OURS, true);
                // Where the time between the pointer's move past the threshold and Windows'
                // drag loop goes (the fences draw nothing meanwhile).
                let ms = crate::share_log::millis;
                tracing::debug!(
                    icons = paths.len(),
                    prepare_ms = ms(prepared),
                    redraw_ms = ms(redrawn),
                    data_ms = ms(data),
                    total_ms = ms(begun.elapsed()),
                    "drag out begins: our work before Windows' drag loop"
                );
                let mut outcome =
                    dragdrop::do_drag_drop(hwnd, &obj, dragdrop::ALL_EFFECTS, skip_drop, describe);
                crate::shadow::set_drag(crate::shadow::DRAG_OURS, false);
                if shield.as_ref().is_some_and(|s| s.refused.get()) {
                    outcome.dropped = false;
                }
                drop(shield);
                if outcome.dropped
                    && outcome.effect == DropEffect::None
                    && dragdrop::background_started(&obj)
                {
                    // The target tells the effect when it is done (`EndOperation`, only logged):
                    // here it is what the keys asked for. Nothing below takes that for a fact
                    // about the files: it asks for a re-read of the desktop and the folder
                    // fences, and gives a copy on the bare desktop its place. A file the user
                    // skips or cancels in the target's question stays in its fence; one that
                    // moves leaves when the folder watcher reports it.
                    outcome.effect = asked.get();
                    tracing::info!(
                        effect = ?outcome.effect,
                        "drag out: the target works on in the background; the effect the keys asked for is taken"
                    );
                }
                drag_returned = Some(Instant::now());
                INTERNAL_DRAG.with(|s| *s.borrow_mut() = None);
                Some(outcome)
            }
            Err(e) => {
                tracing::warn!(error = %e, "shell data object for drag failed");
                None
            }
        };
        // Where it landed: where the button came up (#238: after a question of the target the
        // pointer is where its answer was clicked, perhaps on the desktop), else resolved now,
        // before re-borrowing: WindowFromPoint sends WM_NCHITTEST to our own windows
        // synchronously. The Peek dimmer stays see-through until then, so it is not the answer.
        let released = released_over.borrow_mut().take();
        let (class, on_desktop) = released.unwrap_or_else(|| {
            let (_, class, on_desktop) = window_under_cursor();
            (class, on_desktop)
        });
        crate::peek::set_drag_click_through(false);
        if effect.is_some() {
            // Dropped on another program's window: a Peek is done, that window is where the
            // user goes on.
            let elsewhere = effect.as_ref().is_some_and(|r| r.dropped)
                && !on_desktop
                && !class.starts_with("PecoFence.");
            queue.push(Command::PeekDragEnded { elsewhere });
        }
        let mut guard = view.borrow_mut();
        let Some(v) = guard.as_mut() else {
            return Some(0);
        };
        v.ole_drag = false;
        if effect.as_ref().is_some_and(|r| r.dropped) {
            v.dragged_out = Some(Instant::now());
        }
        v.drag_scroll = None;
        if v.snap_scroll() {
            let _ = v.redraw_content();
        }
        v.apply_drop_feedback(None);
        window::set_standard_cursor(StandardCursor::Arrow);
        // Info level on purpose: one line per drag, and it is the first thing needed when a
        // user reports "the icon took a while to land".
        tracing::info!(
            outcome = ?effect.as_ref().map(|r| (r.dropped, r.effect)),
            on_desktop,
            %class,
            from_portal,
            right_drag,
            "drag-out finished"
        );
        match effect {
            // Esc / right button: Explorer cancels outright, so do we.
            Some(r) if !r.dropped => {}
            // Bare desktop (`skip_drop` ended the drag there, or a hidden
            // ListView accepted nothing, so the effect is None): keep
            // "back to the inbox". A Ctrl / Alt drop
            // means duplicate, not relocate. A portal's files let go there with the left
            // button go the same way (the App moves the files to the desktop); with Ctrl,
            // Alt or the right button Explorer took them, and the desktop watcher files
            // them. A right-button drop on one of Windows'
            // own desktop icons ended in Explorer's menu: 取消 there (effect None) leaves the
            // icons in their fence.
            Some(r)
                if on_desktop
                    && (!from_portal || skipped.get())
                    && matches!(r.effect, DropEffect::None | DropEffect::Move)
                    && (!right_drag || skipped.get()) =>
            {
                // Where the icons landed, for a 「桌面」 that places them freely (自由摆放).
                let c = window::cursor_pos();
                let at = DesktopDrop {
                    cursor: (c.x, c.y),
                    centres: offsets
                        .iter()
                        .map(|(id, by)| (*id, landing((c.x, c.y), *by, rows)))
                        .collect(),
                    picture_dy,
                    bare: true,
                };
                queue.push(Command::MoveItemsToInbox {
                    items: ids,
                    at: Some(at),
                });
            }
            Some(r)
                if matches!(r.effect, DropEffect::Move | DropEffect::Copy)
                    && class != anchor::FENCE_CLASS =>
            {
                if on_desktop && r.effect == DropEffect::Copy {
                    queue.push(Command::NewDesktopIconsAt {
                        pt: window::cursor_pos(),
                        guessed: false,
                    });
                }
                queue.push(Command::DragOutFinished);
            }
            // Alt on the bare desktop: Explorer makes a shortcut there.
            Some(r) if on_desktop && r.effect == DropEffect::Link => {
                queue.push(Command::NewDesktopIconsAt {
                    pt: window::cursor_pos(),
                    guessed: false,
                });
            }
            _ => {}
        }
        let _ = v.redraw();
        // Everything between DoDragDrop's return and here runs before the first frame of the
        // drop's layout motion can be shown.
        if let Some(t) = drag_returned {
            let spent = t.elapsed();
            if spent > Duration::from_millis(8) {
                tracing::info!(
                    ms = crate::share_log::millis(spent),
                    "slow drag-out post work"
                );
            }
        }
        return Some(0);
    }
    if let Some(cd) = v.col_drag.as_ref() {
        // Divider sits on the column's left edge: dragging right shrinks it.
        let dx = (x - cd.start_x_px) as f32 / v.scale();
        // No wider than the name column has room for: every column stays, the divider stops.
        let (col, w) = (cd.col, (cd.start_w - dx).min(cd.max_w));
        v.set_column_width(col, w);
        window::set_standard_cursor(StandardCursor::SizeWE);
        // Drawn once per frame by `tick` (see the marquee arm above).
        v.content_busy = true;
        v.frames.request();
        return Some(0);
    }
    // A press in a note: on a to-do it becomes a drag once the pointer leaves the drag
    // threshold, and the line follows the pointer.
    if v.todo_drag.is_some() && !window::key_down(msg::VK_LBUTTON) {
        // The release went elsewhere (the capture was lost meanwhile). The button itself is
        // asked: the move the app sends itself after a scroll, for the hover under a pointer
        // at rest, carries no button.
        tracing::debug!("to-do press: the button is up without a release here");
        let _ = v.end_todo_drag(false);
    }
    if v.todo_drag.is_some() {
        // A press with Alt in an editor that closed: the capture may be gone.
        let recapture = window::get_capture() != hwnd;
        match v.todo_drag_move(x, y) {
            Some(true) => {
                // The fence takes the keyboard, so that Esc puts the line back. Taking it
                // can cost the mouse capture, and a lost capture ends a drag: the drag is
                // held out of the view meanwhile.
                let held = v.todo_drag.take();
                drop(guard);
                focus_session(view, hwnd);
                window::set_capture(hwnd);
                window::set_standard_cursor(StandardCursor::Arrow);
                if let Some(v) = view.borrow_mut().as_mut() {
                    v.todo_drag = held;
                }
                return Some(0);
            }
            // Following the pointer, or still a click: the text has nothing to track.
            Some(false) | None => {
                if recapture {
                    drop(guard);
                    window::set_capture(hwnd);
                }
                return Some(0);
            }
        }
    }
    // A press on a plugin row with a drag that leaves the drag threshold: PecoFence drags out
    // what the row carries, and its plugin hears `dragend`.
    if let Some(PressTarget::ScriptRow(t)) = v.pressed
        && let Some((row, _)) = v.script_resolve(&t)
        && let Some(r) = v.script.as_ref().and_then(|s| s.rows.get(row))
        && let Some(drag) = r.drag.clone()
    {
        let (tx, ty) = window::drag_threshold();
        let (sx, sy) = v.press_origin;
        if (x - sx).abs() > tx || (y - sy).abs() > ty {
            let (fence, id) = (v.active, r.id.clone());
            v.pressed = None;
            v.press_inside = false;
            (v.script_hover, v.script_node) = (None, None);
            v.hide_tip();
            let _ = v.redraw_content();
            drop(guard);
            // ReleaseCapture sends WM_CAPTURECHANGED synchronously: no borrow held.
            window::release_capture();
            let dropped = row_drag_out(hwnd, &drag);
            queue.push(Command::PluginDragEnded {
                fence,
                row: id,
                dropped,
            });
            return Some(0);
        }
    }
    // A press on a row that can be put in order (`draggable`), past the drag threshold: the row
    // is dragged inside its fence, and a line shows where it would go.
    if let Some(PressTarget::ScriptRow(t)) = v.pressed
        && let Some((row, _)) = v.script_resolve(&t)
    {
        let draggable =
            (v.script.as_ref().and_then(|s| s.rows.get(row))).is_some_and(|r| r.draggable);
        if v.reorder.is_none() && draggable {
            let (tx, ty) = window::drag_threshold();
            let (sx, sy) = v.press_origin;
            if (x - sx).abs() > tx || (y - sy).abs() > ty {
                tracing::debug!(fence = %v.active, row, "plugin row: dragged among its siblings");
                v.reorder = Some((None, std::time::Instant::now()));
                v.hide_tip();
                window::set_timer(hwnd, TIMER_REORDER, 30);
            }
        }
        if v.reorder.is_some() {
            v.reorder_moved(row, x, y);
            return Some(0);
        }
    }
    // A release-fired button is held: track whether the pointer is still
    // over it (Win32 button semantics: pressed fill and hover fill both go
    // when the pointer leaves, both return with it); no tip updates
    // meanwhile.
    if let Some(p) = v.pressed
        && matches!(
            p,
            PressTarget::Up
                | PressTarget::Chevron
                | PressTarget::View
                | PressTarget::Header(_)
                | PressTarget::NoteBox(_)
                | PressTarget::NoteLink(..)
                | PressTarget::ScriptRow(..)
        )
    {
        if p == PressTarget::Chevron || p == PressTarget::View {
            // The chevron box (and the view button beside it) sits where the title row used
            // to be grabbed: a press that turns into a drag still moves the fence (the
            // click-to-expand press does the same in WM_NCMOUSEMOVE).
            let (tx, ty) = window::drag_threshold();
            let (sx, sy) = v.press_origin;
            if (x - sx).abs() > tx || (y - sy).abs() > ty {
                v.pressed = None;
                v.press_inside = false;
                v.chevron_hovered = false;
                v.view_hovered = false;
                let _ = v.redraw_chrome_only();
                drop(guard);
                // ReleaseCapture sends WM_CAPTURECHANGED synchronously.
                window::release_capture();
                let pt = window::cursor_pos();
                window::send_message(
                    hwnd,
                    msg::WM_SYSCOMMAND,
                    SC_MOVE_CAPTION,
                    msg::make_lparam(pt.x, pt.y),
                );
                return Some(0);
            }
        }
        let inside = v.press_hit(p, x, y);
        if inside != v.press_inside {
            v.press_inside = inside;
            match p {
                PressTarget::Up => v.up_hovered = inside,
                PressTarget::Chevron => v.chevron_hovered = inside,
                PressTarget::View => v.view_hovered = inside,
                PressTarget::Header(c) => v.header_hover = inside.then_some(c),
                PressTarget::NoteBox(l) => v.note_box_hover = inside.then_some(l),
                PressTarget::NoteLink(l, s) => v.note_link_hover = inside.then_some((l, s)),
                PressTarget::ScriptRow(t) => {
                    v.script_hover = v.script_resolve(&t).filter(|_| inside);
                    // Off the pressed row, no row is under the pointer either.
                    v.script_node = v.script_node.filter(|_| inside);
                }
                _ => {}
            }
            v.redraw_for_press(p);
        }
        return Some(0);
    }
    // Title-row controls (chrome surface) and content hovers (content
    // surface) are resolved together so each surface is redrawn at most
    // once, and only when its own state changed.
    let up = v.up_button_at(x, y);
    let chev = v.chevron_at(x, y);
    let view_button = v.view_button_at(x, y);
    let tab = v.tab_at(x, y);
    let tab_came = tab != v.tab_hover;
    let chrome_changed = (std::mem::replace(&mut v.up_hovered, up) != up)
        | (std::mem::replace(&mut v.chevron_hovered, chev) != chev)
        | (std::mem::replace(&mut v.view_hovered, view_button) != view_button)
        | (std::mem::replace(&mut v.tab_hover, tab) != tab);
    let on_control = up || chev || view_button || tab.is_some();
    // With 「鼠标悬停时切换标签页」 on, resting on another tab switches to it after the hover
    // delay of 「悬停等待时间」 (the one a rolled fence waits); moving onto a different tab restarts
    // the wait. Once a hover has switched a tab, the next ones follow the pointer after
    // `TAB_HOVER_NEXT_MS`, as Windows' menus and tips do.
    v.note_tab_strip_pointer(tab);
    let may_switch = tab.filter(|&i| v.hover_may_switch(i, x, y));
    if tab_came
        && may_switch.is_none()
        && let Some(i) = tab
        && i != v.active_index()
        && behavior.switch_tab_on_hover.get()
    {
        tracing::info!(
            fence = %v.fence_id,
            tab = i,
            active = v.active_index(),
            scroll = v.tab_scroll.get(),
            brought = v.hover_held.is_some(),
            "tab hover: a switch would scroll another tab under the pointer, or a scroll brought this one there: it takes a click or the wheel"
        );
    }
    let switch_to = hover_switch_target(
        may_switch,
        v.active_index(),
        v.tabs.len(),
        behavior.switch_tab_on_hover.get(),
        // Nor while a note's editor or a plugin's text box is open (the tab is typed in).
        v.title_renaming || v.note_edit.is_some() || v.box_edit.is_some(),
    );
    if switch_to != v.tab_hover_switch {
        v.tab_hover_switch = switch_to;
        if let Some(i) = switch_to {
            let quick = v.tab_hover_quick;
            let delay_ms = tab_hover_wait_ms(behavior.hover_open_ms(), quick);
            tracing::debug!(tab = i, delay_ms, quick, "tab hover switch armed");
            window::set_timer(hwnd, TIMER_TAB_HOVER, delay_ms);
        } else {
            window::kill_timer(hwnd, TIMER_TAB_HOVER);
        }
    }
    // The divider's SizeWE cursor is set by WM_SETCURSOR before this message.
    let divider = v.divider_hit(x, y);
    // The scrollbar's hot zone wins over the item under it. Nothing
    // changes visually at this instant: the thumb widens after the WinUI
    // 0.4 s expand delay (set_scrollbar_zone arms it).
    let sb_hit = v.scrollbar_hit(x, y).map(|(h, _)| h);
    let sb_hot = v.set_scrollbar_pointer(sb_hit);
    let hit = if sb_hot || on_control {
        None
    } else {
        v.hit_item(x, y)
    };
    // Infotip: re-arm when the pointer settles on something else (fed the
    // same filtered hit as the hover, so no tip over the scrollbar strip). Items get none
    // while Explorer's "Show pop-up description" is off, as on the desktop.
    let script_row = if sb_hot || on_control {
        None
    } else {
        v.script_row_at(x, y)
    };
    // The row the pointer is on itself: its tip and `hover: "event"` go by it (in a container
    // the click, and with it the plate, may be a row's further up).
    let script_node = script_row.and_then(|_| v.script_node_at(x, y));
    // A note's check box under the pointer lights up, also while the note is edited: a
    // click ticks it then too.
    let note_box = if sb_hot || on_control {
        None
    } else {
        v.note_box_at(x, y)
    };
    // A web address in a note is underlined under the pointer.
    let note_link = if sb_hot || on_control {
        None
    } else {
        v.note_link_at(x, y)
    };
    if let Some(cmd) = v.plugin_hover_moved(v.script_node, script_node) {
        queue.push(cmd);
    }
    v.script_node = script_node;
    let script_changed = (std::mem::replace(&mut v.script_hover, script_row) != script_row)
        | (std::mem::replace(&mut v.note_box_hover, note_box) != note_box)
        | (std::mem::replace(&mut v.note_link_hover, note_link) != note_link)
        | v.hover_empty_action((!sb_hot && !on_control).then_some((x, y)))
        | v.hover_spill_mark((!sb_hot && !on_control).then_some((x, y)));
    // The arrow says what a click on it does, as the buttons of a window's title bar do.
    let tip = if chev {
        Some(TipTarget::Chevron)
    } else if view_button {
        Some(TipTarget::ViewButton)
    } else if v.spill_hover {
        Some(TipTarget::Spill)
    } else {
        v.tip_target_at(x, y, hit.filter(|_| behavior.info_tips.get()))
            .or(script_node.map(|(row, cell)| TipTarget::ScriptRow(v.script_target(row, cell))))
    };
    v.update_tip_target(tip, x, y);
    let header = if divider.is_some() || on_control {
        None
    } else {
        v.header_hit(x, y)
    };
    let header_changed = std::mem::replace(&mut v.header_hover, header) != header;
    // Client-area pointer inside the title row (a control's box) still
    // counts as hovering the row, so the pill / chevron do not drop; a
    // left tab column is the title bar.
    let in_title = if v.tabs_on_rail() {
        x < v.content_x
    } else {
        v.row_holds_y(y)
    };
    let (item_changed, title_changed) = v.set_hover(hit, in_title);
    // Explorer's single-click open: resting on an item selects it after the hover time;
    // moving onto another item restarts the wait. A rest on the title row (a tab, a button of
    // the row) gives the fence the keyboard after the same wait.
    if (item_changed || title_changed) && behavior.single_click.get() {
        if hit.is_some() || in_title {
            window::set_timer(hwnd, TIMER_HOVER_SELECT, Tooltip::hover_delay_ms());
        } else {
            window::kill_timer(hwnd, TIMER_HOVER_SELECT);
        }
    }
    if chrome_changed || title_changed {
        let _ = v.redraw_chrome_only();
    }
    if (item_changed || header_changed || script_changed) && !v.rolled_up {
        let _ = v.redraw_content();
    }
    // Hovering the title row of a rolled fence opens the peek, whether the
    // pointer is on the caption (WM_NCMOUSEMOVE) or on one of the row's
    // client-area controls (chevron box, tabs) handled here.
    if in_title
        && v.rolled_up
        && !v.peeking
        && !v.peek_blocked
        && v.roll_anim.is_none()
        && behavior.hover_peek.get()
        && !behavior.click_to_expand.get()
        && !in_size_move.get()
        && !menu_open.get()
    {
        arm_peek_open(h, hwnd, v.dock.is_some());
    }
    behavior.note_rolled_title_pointer(in_title && (v.rolled_up || v.peeking));
    if v.peeking {
        window::kill_timer(hwnd, TIMER_PEEK_CLOSE);
    }
    window::track_mouse_leave(hwnd);
    Some(0)
}

/// The window under the pointer, the class of its top-level window and whether that is the
/// desktop. WindowFromPoint sends WM_NCHITTEST to our own windows synchronously: no borrow held.
fn window_under_cursor() -> (HWND, String, bool) {
    let pt = window::cursor_pos();
    let hit = desktop::window_from_point(pt.x, pt.y);
    let class = desktop::class_name(desktop::root_ancestor(hit));
    let on_desktop = matches!(
        class.as_str(),
        "Progman" | "WorkerW" | "SHELLDLL_DefView" | "SysListView32" | SHIELD_CLASS
    );
    (hit, class, on_desktop)
}

/// The class of the drag shield's window: under the pointer it counts as the desktop.
const SHIELD_CLASS: &str = "PecoFence.DragShield";
/// From this many dragged icons on the shield is up; fewer go on as before.
const SHIELD_FROM: usize = 20;
/// The shield's own timer while it is out of the way for Ctrl or Alt: it looks this often
/// whether both keys are up again (`ShieldTarget::steps_aside`).
const TIMER_SHIELD_BACK: usize = 1;
const SHIELD_BACK_MS: u32 = 50;

/// An unseen window over all monitors, directly above the desktop's window and under every
/// other window, up while many desktop icons are dragged out of a fence. A drag that comes
/// over Windows' desktop waits for it, and Windows' desktop may not answer for a long time:
/// it takes in the files that were just put there (21 to 81 s for 2,000), and the drag stood
/// still that long, the icons in their fence after the button was up (15 to 70 s with 2,000
/// icons, 1.5 to 16 s with 1,000, in the stress round of 2026-11-27, whose files were new).
/// With a desktop that answers, the same drag takes 0.1 to 0.2 s (2026-12-08). The release
/// over the bare desktop ends in the drop source anyway (`skip_drop`), so nothing is lost
/// when the drag meets this window there instead. Only while PecoFence shows the desktop's
/// icons (Windows' own hidden): shown, one of them may be what the drop is for.
///
/// Its place is counted from the desktop's window (`shield_to_its_place`), not from the
/// bottom of all windows. Windows keeps the desktop's window below a window sent to the
/// bottom only until it has shown the desktop once (Win+D): while the desktop is shown, and
/// afterwards until a program's window has come to the front, a shield at the bottom lay
/// under the desktop's window, and the drag met Windows' desktop after all (57 and 67 s for
/// 2,000 icons on test PCs where an earlier test had pressed Win+D).
struct DragShield {
    // Revoked before the window goes.
    _target: dragdrop::DropTargetRegistration,
    _window: std::rc::Rc<pecofence_platform::window::Window>,
    /// A drop with Ctrl or Alt held reached the shield: the drag counts as cancelled (the
    /// source would take "dropped on the desktop, no effect" for a move of the icons).
    refused: std::rc::Rc<std::cell::Cell<bool>>,
}

struct ShieldTarget {
    window: std::rc::Rc<pecofence_platform::window::Window>,
    /// A drop came with Ctrl or Alt held (see `DragShield::refused`).
    refused: std::rc::Rc<std::cell::Cell<bool>>,
}

impl ShieldTarget {
    /// The keys ask for a copy or a shortcut: that is Windows' desktop's to make (copies with
    /// its own names, "- Shortcut" links). The shield goes out of the way while a key is
    /// held, and the desktop under it meets the drag as it does with fewer icons. Its timer
    /// brings it back when both keys are up: a Ctrl touched once left the rest of the drag
    /// to Windows' desktop, and a plain move of 2,000 icons waited its ten seconds again.
    fn steps_aside(&self, key_state: u32) -> bool {
        if dragdrop::modifier_effect(key_state, true) == DropEffect::Move {
            return false;
        }
        tracing::info!(
            key_state,
            "drag shield: Ctrl or Alt is held, it goes out of the way and Windows' desktop takes the drag"
        );
        self.window.hide();
        self.window.set_timer(TIMER_SHIELD_BACK, SHIELD_BACK_MS);
        true
    }
}

impl dragdrop::DropHandler for ShieldTarget {
    fn drag_enter(
        &mut self,
        _data: &pecofence_platform::dragdrop::IDataObject,
        key_state: u32,
        _pt: dragdrop::DragPoint,
        _allowed: u32,
    ) -> DropEffect {
        if self.steps_aside(key_state) {
            return DropEffect::None;
        }
        DropEffect::Move
    }

    fn drag_over(&mut self, key_state: u32, _pt: dragdrop::DragPoint, _allowed: u32) -> DropEffect {
        if self.steps_aside(key_state) {
            return DropEffect::None;
        }
        DropEffect::Move
    }

    fn drag_leave(&mut self) {}

    /// The release of a plain move ends in the drop source before it gets here. A drop that
    /// still comes with Ctrl or Alt held (pressed with the release, before the shield could
    /// step aside) is refused: nothing is copied, and the source moves nothing either.
    fn drop(
        &mut self,
        _data: &pecofence_platform::dragdrop::IDataObject,
        key_state: u32,
        _pt: dragdrop::DragPoint,
        _allowed: u32,
    ) -> DropEffect {
        let refused = dragdrop::modifier_effect(key_state, true) != DropEffect::Move;
        self.refused.set(refused);
        tracing::info!(refused, "drag shield: a drop came to it, nothing done");
        DropEffect::None
    }
}

impl DragShield {
    fn raise(desktop_window: Option<HWND>) -> Option<Self> {
        use pecofence_platform::window::{
            ClassOptions, WindowBuilder, WindowClass, ZOrder, style, swp,
        };
        thread_local! {
            static CLASS: std::cell::OnceCell<Option<WindowClass>> =
                const { std::cell::OnceCell::new() };
        }
        if !pecofence_platform::shell_icons::desktop_icons_hidden() {
            tracing::debug!("drag shield not raised: Windows shows its own desktop icons");
            return None;
        }
        let monitors = pecofence_platform::monitors::enumerate();
        let left = monitors.iter().map(|m| m.bounds.left).min()?;
        let top = monitors.iter().map(|m| m.bounds.top).min()?;
        let right = monitors.iter().map(|m| m.bounds.right).max()?;
        let bottom = monitors.iter().map(|m| m.bounds.bottom).max()?;
        let made = CLASS.with(|c| {
            let class = c
                .get_or_init(|| WindowClass::register(SHIELD_CLASS, ClassOptions::default()).ok())
                .as_ref()?;
            WindowBuilder::new(class)
                .title("PecoFence drag shield")
                .style(style::POPUP)
                .ex_style(
                    style::EX_NOREDIRECTIONBITMAP | style::EX_NOACTIVATE | style::EX_TOOLWINDOW,
                )
                .bounds(left, top, right - left, bottom - top)
                .create(Box::new(
                    move |hwnd, message, wparam, _lparam| match message {
                        msg::WM_MOUSEACTIVATE => Some(msg::MA_NOACTIVATE),
                        msg::WM_TIMER if wparam == TIMER_SHIELD_BACK => {
                            if !window::key_down_async(msg::VK_CONTROL)
                                && !window::key_down_async(msg::VK_MENU)
                            {
                                window::kill_timer(hwnd, TIMER_SHIELD_BACK);
                                shield_to_its_place(hwnd, desktop_window);
                                desktop::show_no_activate(hwnd);
                                tracing::info!(
                                    "drag shield: Ctrl and Alt are up, it is back under the drag"
                                );
                            }
                            Some(0)
                        }
                        _ => None,
                    },
                ))
                .ok()
        });
        let window = std::rc::Rc::new(made?);
        let refused = std::rc::Rc::new(std::cell::Cell::new(false));
        let target = dragdrop::DropTargetRegistration::register(
            window.hwnd(),
            Box::new(ShieldTarget {
                window: window.clone(),
                refused: refused.clone(),
            }),
        )
        .ok()?;
        // Under every window there is but the desktop's: the fences and other programs'
        // windows get the drag as before, the shield only where the bare desktop would.
        let shown = window.set_bounds_z(
            left,
            top,
            right - left,
            bottom - top,
            ZOrder::Bottom,
            swp::SHOWWINDOW,
        );
        let above_desktop = shield_to_its_place(window.hwnd(), desktop_window);
        tracing::debug!(
            left,
            top,
            width = right - left,
            height = bottom - top,
            shown = shown.is_ok(),
            above_desktop,
            "drag shield raised: Windows' desktop does not see this drag (above_desktop: it stands above the desktop's window; false: under it, the desktop meets the drag)"
        );
        crate::anchor::set_drag_shield(Some(window.hwnd()));
        Some(Self {
            _target: target,
            _window: window,
            refused,
        })
    }
}

impl Drop for DragShield {
    fn drop(&mut self) {
        crate::anchor::set_drag_shield(None);
    }
}

/// Puts the shield directly above the desktop's window, as the fences are put there
/// (`desktop::insert_above`), or at the bottom of all windows when that window is not known.
/// True when the shield then stands above the desktop's window.
fn shield_to_its_place(shield: HWND, desktop_window: Option<HWND>) -> bool {
    let Some(host) = desktop_window else {
        let _ = desktop::send_to_bottom(shield);
        return false;
    };
    if let Err(error) = desktop::insert_above(shield, host) {
        tracing::warn!(%error, "drag shield: not placed above the desktop's window");
    }
    let windows = desktop::top_level_windows();
    let at = |w: HWND| windows.iter().position(|&x| x == w);
    matches!((at(shield), at(host)), (Some(shield), Some(host)) if shield < host)
}

/// Drags out what a plugin row carries: its data file (a copy, never a move: the file stays
/// in the plugin's folder) when it really is a data file in its folder, its text, or its link.
/// True when a target took it. (Many programs move a dragged text into theirs unless told
/// otherwise, and take none that may only be copied: a move is allowed. Nothing is taken away
/// here, whatever they answer.)
fn row_drag_out(hwnd: HWND, drag: &RowDrag) -> bool {
    const COPY: u32 = 1;
    const MOVE: u32 = 2;
    const LINK: u32 = 4;
    let (data, allowed, kind) = match drag {
        RowDrag::File { path, root } => {
            let Some(real) = row_file(path, root) else {
                tracing::info!(
                    "plugin row drag refused: its file is not there, not a data file, or not in its folder (a link out)"
                );
                return false;
            };
            (dragdrop::data_object_for_paths(&[&real]), COPY, "file")
        }
        RowDrag::Text(t) => {
            let data = dragdrop::data_object_for_text(t, false);
            (data, COPY | MOVE, "text")
        }
        RowDrag::Url(u) => {
            let data = dragdrop::data_object_for_text(u, true);
            (data, COPY | MOVE | LINK, "link")
        }
    };
    let data = match data {
        Ok(data) => data,
        Err(e) => {
            tracing::warn!(kind, error = %e, "plugin row drag: no data object");
            return false;
        }
    };
    crate::peek::set_drag_click_through(true);
    ROW_DRAG.with(|r| r.set(true));
    crate::shadow::set_drag(crate::shadow::DRAG_OURS, true);
    let outcome = dragdrop::do_drag_drop(hwnd, &data, allowed, None, None);
    crate::shadow::set_drag(crate::shadow::DRAG_OURS, false);
    ROW_DRAG.with(|r| r.set(false));
    crate::peek::set_drag_click_through(false);
    let (_, class, on_desktop) = window_under_cursor();
    tracing::info!(kind, dropped = outcome.dropped, effect = ?outcome.effect, %class, on_desktop, "a drag out of a plugin row ended");
    outcome.dropped && outcome.effect != DropEffect::None
}

/// Drags the file of a row of the Peek's search list out. A file from the whole computer goes
/// as one dragged out of a File Explorer window; the icon of a fence's row as that icon
/// dragged out of its fence, so another fence takes it over and the bare desktop puts it back
/// into 「桌面」. Runs Windows' drag loop: no borrow is held and the capture is released.
pub(crate) fn found_file_drag_out(
    hwnd: HWND,
    queue: &CommandQueue,
    file: &crate::peek_search::FoundFile,
) {
    let data = match dragdrop::data_object_for_paths(&[&file.path]) {
        Ok(data) => dragdrop::background_capable(data),
        Err(e) => {
            tracing::warn!(error = %e, "search row drag: no data object");
            return;
        }
    };
    let icon = file.icon;
    INTERNAL_DRAG.with(|s| {
        *s.borrow_mut() = icon.map(|(from, item)| InternalDrag {
            from,
            items: vec![item],
            paths: vec![file.path.clone()],
            offsets: vec![(item, (0, 0))],
            rows: false,
            in_place: false,
        })
    });
    crate::peek::set_drag_click_through(true);
    queue.push(Command::PeekDragStarted);
    crate::shadow::set_drag(crate::shadow::DRAG_OURS, true);
    // As for a drag out of a fence (`on_mousemove`): a fence's icon let go on the bare desktop
    // is PecoFence's to place, and a release over another program's window ends the Peek before
    // that window can ask a question.
    let released: std::rc::Rc<std::cell::RefCell<Option<(String, bool)>>> = Default::default();
    let asked = std::rc::Rc::new(std::cell::Cell::new(DropEffect::Move));
    let skip_drop: dragdrop::SkipDrop = {
        let (released, asked, queue) = (released.clone(), asked.clone(), queue.clone());
        Box::new(move |keys| {
            let (hit, class, on_desktop) = window_under_cursor();
            asked.set(dragdrop::modifier_effect(keys, true));
            *released.borrow_mut() = Some((class.clone(), on_desktop));
            if !on_desktop && !class.starts_with("PecoFence.") {
                queue.push_now(Command::PeekDropElsewhere);
            }
            icon.is_some()
                && on_desktop
                && asked.get() == DropEffect::Move
                && !pecofence_platform::shell_icons::desktop_icon_drop_target(hit)
        })
    };
    // A program's entry of the Start menu stays there: the drop gets a copy of the shortcut.
    let of_start_menu =
        (file.path.to_string_lossy().to_lowercase()).contains(r"\microsoft\windows\start menu\");
    const COPY_OR_LINK: u32 = 1 | 4;
    let allowed = if of_start_menu {
        COPY_OR_LINK
    } else {
        dragdrop::ALL_EFFECTS
    };
    let outcome = dragdrop::do_drag_drop(hwnd, &data, allowed, Some(skip_drop), None);
    crate::shadow::set_drag(crate::shadow::DRAG_OURS, false);
    INTERNAL_DRAG.with(|s| *s.borrow_mut() = None);
    let released = released.borrow_mut().take();
    let (class, on_desktop) = released.unwrap_or_else(|| {
        let (_, class, on_desktop) = window_under_cursor();
        (class, on_desktop)
    });
    crate::peek::set_drag_click_through(false);
    let elsewhere = outcome.dropped && !on_desktop && !class.starts_with("PecoFence.");
    // A target that works on in the background tells no effect: what the keys asked for.
    let mut effect = outcome.effect;
    if outcome.dropped && effect == DropEffect::None && dragdrop::background_started(&data) {
        effect = asked.get();
    }
    tracing::info!(
        dropped = outcome.dropped,
        ?effect,
        on_desktop,
        %class,
        from_fence = icon.is_some(),
        "a drag out of the search list ended"
    );
    queue.push(Command::PeekDragEnded { elsewhere });
    if !outcome.dropped {
        return;
    }
    let pt = window::cursor_pos();
    match icon {
        Some((_, item)) if on_desktop && matches!(effect, DropEffect::None | DropEffect::Move) => {
            queue.push(Command::MoveItemsToInbox {
                items: vec![item],
                at: Some(DesktopDrop {
                    cursor: (pt.x, pt.y),
                    centres: vec![(item, (pt.x, pt.y))],
                    picture_dy: 0,
                    bare: true,
                }),
            });
        }
        _ if on_desktop && effect != DropEffect::None => {
            queue.push(Command::NewDesktopIconsAt { pt, guessed: false });
            queue.push(Command::DragOutFinished);
        }
        _ if class != anchor::FENCE_CLASS => queue.push(Command::DragOutFinished),
        _ => {}
    }
    // The list names the fence each icon is in now.
    if !elsewhere && crate::peek_search::is_open() {
        queue.push(Command::PeekSearchChanged);
    }
}
