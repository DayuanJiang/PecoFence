//! Keyboard, char, context-menu key and activation / focus messages.

use super::*;
use pecofence_platform::{ime, quicklook, seer};

// Whether a letter typed here filters the fence. 「桌面」 arranged like the desktop keeps
// Explorer's jump by name, and during a Peek the letters are the Peek's search. A fence without
// icons has nothing to look for.
fn quick_search(v: &FenceViewState) -> bool {
    !v.bare()
        && (!v.items.is_empty() || v.filter_active)
        && !v.shows_tool()
        && !v.roll_target()
        && !v.behavior.floating.get()
        && v.renaming.is_none()
        && v.drag.is_none()
        && v.marquee.is_none()
}

// Selection colour follows activation (Explorer: accent only in the active
// view). Our own rename popup, the filter box and a context menu keep the fence "active".
// Another window keeps the selection in grey; a press on the desktop or in
// another fence ends it (`Command::EndItemSelection`).
pub(super) fn on_activate(
    h: &HandlerCtx,
    hwnd: HWND,
    wparam: usize,
    lparam: isize,
) -> Option<isize> {
    let HandlerCtx { view, .. } = h;
    let inactive = wparam & 0xFFFF == 0;
    let other = HWND(lparam as *mut core::ffi::c_void);
    let other_class = if other.0.is_null() {
        String::new()
    } else {
        desktop::class_name(desktop::root_ancestor(other))
    };
    tracing::debug!(
        fence = %h.fence_id,
        inactive,
        other = %other_class,
        "fence activation message: the window on the other side"
    );
    let mut stays = inactive
        && matches!(
            other_class.as_str(),
            "PecoFence.Rename" | "PecoFence.Filter" | "#32768"
        );
    h.queue.push(Command::WatchTypedFilter);
    // A paste, a delete or a move of our own is running: the shell takes the activation for
    // its length and gives it back. The selection keeps its colour; a timer reads the real
    // state when the operation is over (the user may have gone to another program meanwhile).
    if inactive && !stays && crate::fence_window::own_file_op_running() {
        tracing::debug!(
            "activation lost while a file operation of our own runs: the selection keeps its colour"
        );
        window::set_timer(hwnd, TIMER_ACTIVE_SYNC, ACTIVE_SYNC_MS);
        stays = true;
    }
    if !stays
        && let Ok(mut guard) = view.try_borrow_mut()
        && let Some(v) = guard.as_mut()
        && v.set_active(!inactive)
    {
        let _ = v.redraw_content();
    }
    None
}

pub(super) fn on_killfocus(
    h: &HandlerCtx,
    _hwnd: HWND,
    _wparam: usize,
    _lparam: isize,
) -> Option<isize> {
    let HandlerCtx { view, .. } = h;
    if let Ok(mut guard) = view.try_borrow_mut()
        && let Some(v) = guard.as_mut()
        && v.end_focus_mark()
    {
        v.sync_idle_fade(Instant::now());
        if !v.rolled_up {
            let _ = v.redraw_content();
        }
    }
    None
}

// Keyboard during a focus session (plan §5.12): F2 rename, Enter open,
// Delete or Ctrl+D → shell delete (Shift+Delete = permanent), Esc clears the selection,
// Ctrl+C / X / V clipboard, Ctrl+Shift+N new folder, F5 refresh, Ctrl+Tab, Tab to the next
// fence.
pub(super) fn on_keydown(
    h: &HandlerCtx,
    hwnd: HWND,
    wparam: usize,
    lparam: isize,
) -> Option<isize> {
    let HandlerCtx { view, queue, .. } = h;
    let fence_id = h.fence_id;
    let vk = wparam as u32;
    let mut guard = view.borrow_mut();
    let Some(v) = guard.as_mut() else {
        return Some(0);
    };
    v.cancel_pending_rename();
    v.hide_tip_now("key");
    let ids = v.selected_ids();
    let mut release = false;
    let shift = window::key_down(msg::VK_SHIFT);
    let ctrl = window::key_down(msg::VK_CONTROL);
    // Like Peek, move the first composition to the native edit. Replay only when
    // it actually has focus, so a failed popup cannot send a key to another app.
    if vk == ime::VK_PROCESSKEY
        && !ctrl
        && !window::key_down(msg::VK_MENU)
        && !ime::typed_again()
        && quick_search(v)
    {
        let key = ime::key_taken(hwnd, lparam);
        if !crate::peek::typing_key(key) {
            return None;
        }
        let fence = v.active;
        drop(guard);
        ime::cancel_composition(hwnd);
        queue.push_now(Command::TypeFenceFilter(fence, String::new()));
        if crate::filter_box::has_focus(fence) {
            ime::type_again(key, lparam);
        }
        return Some(0);
    }
    // Any other key ends the wait of an earlier Delete for its icons to go (`UserDelete`);
    // Shift, Ctrl and Alt alone may be the start of the next Delete, whose repeats count too.
    let deletes = vk == msg::VK_DELETE || (vk == VK_D && ctrl && !shift);
    if !deletes && !matches!(vk, msg::VK_SHIFT | msg::VK_CONTROL | msg::VK_MENU) {
        v.forget_user_delete("another key was pressed");
    }
    // F2 while the pointer is on the title row and no icon is selected (none to see, in a
    // rolled-up fence): the name box of the fence, or of the tab under the pointer (#184).
    // With Explorer's single-click open, where pointing is selecting, the title the pointer
    // is on comes before an icon selected earlier.
    let pointing = h.behavior.single_click.get();
    if vk == msg::VK_F2 && v.title_hover && (ids.is_empty() || v.roll_target() || pointing) {
        let pt = window::screen_to_client(hwnd, window::cursor_pos());
        let fence = v
            .tab_at(pt.x, pt.y)
            .and_then(|i| v.tabs.get(i))
            .map_or(v.active, |t| t.id);
        tracing::debug!(
            %fence,
            rolled = v.roll_target(),
            selected = ids.len(),
            pointing,
            "F2 on the title row: fence name box"
        );
        queue.push(Command::EditFenceName(fence));
        return Some(0);
    }
    // A rolled-up fence (from the moment it starts to roll up) shows none of its items: a key
    // must not act on a selection nobody can see (Delete sent a hidden file to the Recycle Bin).
    if v.roll_target() && acts_on_items(wparam as u32, ctrl) {
        // The focus mark is on the title row (`title_focus`): Enter opens the fence again, as
        // Enter on a focused button presses it. A held key opens once.
        if vk == msg::VK_RETURN && v.focus_visible && !ctrl {
            if lparam & (1 << 30) == 0 {
                tracing::debug!("Enter on the title row of a rolled-up fence: it opens");
                queue.push(Command::ToggleRollUp(fence_id));
            }
            return Some(0);
        }
        tracing::debug!(
            vk = wparam as u32,
            ctrl,
            selected = ids.len(),
            "key ignored: the fence is rolled up, its items are hidden"
        );
        return Some(0);
    }
    const VK_BACK: u32 = 0x08;
    const VK_TAB: u32 = 0x09;
    const VK_PRIOR: u32 = 0x21;
    const VK_NEXT: u32 = 0x22;
    const VK_END: u32 = 0x23;
    const VK_HOME: u32 = 0x24;
    const VK_LEFT: u32 = 0x25;
    const VK_UP: u32 = 0x26;
    const VK_RIGHT: u32 = 0x27;
    const VK_DOWN: u32 = 0x28;
    const VK_A: u32 = 0x41;
    const VK_C: u32 = 0x43;
    const VK_D: u32 = 0x44;
    const VK_F: u32 = 0x46;
    const VK_N: u32 = 0x4E;
    const VK_V: u32 = 0x56;
    const VK_X: u32 = 0x58;
    const VK_Z: u32 = 0x5A;
    const VK_F5: u32 = 0x74;
    const VK_F6: u32 = 0x75;
    const VK_SPACE: u32 = 0x20;
    // A plugin that hears the keys gets every key PecoFence does not keep for itself here; the
    // character such a key makes is not typed into the fence.
    v.key_to_plugin = false;
    if let Some(cmd) = plugin_key(v, vk, lparam, (ctrl, shift), !ids.is_empty()) {
        v.key_to_plugin = true;
        queue.push(cmd);
        return Some(0);
    }
    // A tool shows (a note, a clock, rows, a page): no icon is on screen, and no key acts on
    // one. The app empties the items of a window that shows a tool; where the icons of the tab
    // shown before are still in the view, Ctrl+A and Delete would delete files nobody sees.
    if v.shows_tool() && !v.items.is_empty() && acts_on_items(vk, ctrl) {
        tracing::debug!(
            vk,
            ctrl,
            items = v.items.len(),
            "key ignored: the fence shows a tool, the icons still in the view are another tab's"
        );
        return Some(0);
    }
    let mode = cursor_mode(shift, ctrl);
    // Navigation keys are swallowed while the scrollbar thumb / track /
    // arrow is held: the direct manipulation owns the offset (Esc below
    // still cancels the press).
    let sb_held = v.scrollbar_pressed();
    match vk {
        VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT | VK_HOME | VK_END if sb_held => {
        }
        // List and details rows stand in one column: Left and Right have nowhere to go and
        // leave the selection alone, as in Explorer's details view (they moved it a row).
        VK_LEFT | VK_RIGHT if v.row_metrics().is_some() => {}
        VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN => {
            let (dx, dy) = match vk {
                VK_LEFT => (-1, 0),
                VK_RIGHT => (1, 0),
                VK_UP => (0, -1),
                _ => (0, 1),
            };
            v.move_cursor(dx, dy, mode);
            if let Some(path) = v.preview_path() {
                seer::switch(path);
                quicklook::switch(path);
            }
            let _ = v.redraw_content();
        }
        VK_SPACE if ctrl => {
            v.toggle_focused();
            let _ = v.redraw_content();
        }
        VK_PRIOR | VK_NEXT if !v.items.is_empty() => {
            v.page_cursor(if vk == VK_PRIOR { -1 } else { 1 }, mode);
            let _ = v.redraw_content();
        }
        VK_HOME | VK_END if !v.items.is_empty() => {
            let target = if vk == VK_HOME { 0 } else { v.items.len() - 1 };
            v.cursor_to(target, mode);
            let _ = v.redraw_content();
        }
        VK_A if ctrl => {
            v.selected = (0..v.items.len()).collect();
            v.focus_visible = v.anchor_index.is_some();
            let _ = v.redraw_content();
        }
        VK_C | VK_X if ctrl => {
            if !ids.is_empty() {
                queue.push(Command::ClipboardVerb {
                    fence: v.active,
                    items: ids,
                    cut: vk == VK_X,
                });
            }
        }
        VK_V if ctrl => queue.push(Command::Paste { fence: v.active }),
        VK_F if ctrl => queue.push(Command::OpenFenceFilter(v.active)),
        // Ctrl+Z undoes the last fence move, resize, icon move or fence delete (app/undo.rs);
        // a held key undoes once.
        VK_Z if ctrl && !shift && lparam & (1 << 30) == 0 => queue.push(Command::Undo),
        VK_N if ctrl && shift => queue.push(Command::NewFolder { fence: v.active }),
        VK_TAB if ctrl && v.tabs.len() > 1 => {
            // Ctrl+Tab / Ctrl+Shift+Tab cycle the tabs (Explorer).
            let tab = v.next_tab(shift);
            queue.push(Command::SwitchTab {
                host: fence_id,
                tab,
            });
        }
        // Tab / Shift+Tab: the keyboard moves to the next / previous fence in reading order
        // (Explorer's Tab between panes). Ctrl+Tab stays with the tabs above.
        VK_TAB if !ctrl => queue.push(Command::FocusNextFence {
            from: hwnd,
            back: shift,
        }),
        VK_F5 => queue.push(Command::RefreshFence(v.active)),
        // F6: to the card on screen (a tip, an offer, the undo card), as F6 goes from pane to
        // pane in Explorer; nothing without a card.
        VK_F6 => queue.push(Command::CardKeys { from: hwnd }),
        k if k == msg::VK_F2 => {
            // Several selected: all of them are renamed, as in Explorer. The box opens on the
            // focused one (the first of them when the focus is on none).
            let focused = v
                .anchor_index
                .filter(|i| v.selected.contains(i))
                .and_then(|i| v.items.get(i))
                .map(|it| it.id);
            if let Some(item) = focused.or_else(|| ids.first().copied()) {
                tracing::debug!(
                    selected = ids.len(),
                    focused = focused.is_some(),
                    "F2 rename"
                );
                queue.push(Command::RenameItem {
                    fence: v.active,
                    item,
                    selection: true,
                });
            }
        }
        // Ctrl+Shift+Enter: Windows' "Run as administrator" for the selected program or batch
        // file, or the target of its shortcut, as in Explorer. A held key asks once.
        k if k == msg::VK_RETURN && ctrl && shift => {
            if lparam & (1 << 30) == 0 && !ids.is_empty() {
                queue.push(Command::RunAsAdmin {
                    fence: v.active,
                    items: ids,
                });
            }
        }
        // During the Peek (the dimmer passed the key on), as Enter in the search box does: the
        // Peek ends and the items open, folders in Explorer (opened inside the fence, a folder
        // would sit behind the windows the Peek uncovered).
        k if k == msg::VK_RETURN && h.behavior.floating.get() && !ids.is_empty() => {
            queue.push(Command::EndPeek("items opened with Enter"));
            if ids.len() > crate::commands::MANY_OPENS {
                queue.push(Command::LaunchItems {
                    items: ids,
                    from: v.active,
                });
            } else {
                for item in ids {
                    queue.push(Command::LaunchItem {
                        item,
                        from: v.active,
                        inside: false,
                    });
                }
            }
        }
        // A held key opens once: the Enter that opened a match from the filter box is still
        // down when the fence has the keyboard again.
        k if k == msg::VK_RETURN => {
            if lparam & (1 << 30) == 0 {
                open_items(v, queue, ids);
            }
        }
        // The keyboard went from the filter box to the icons: Backspace goes back to the text.
        VK_BACK if v.filter_typed => {
            queue.push(Command::TypeFenceFilter(
                v.active,
                crate::commands::BACKSPACE.to_string(),
            ));
        }
        VK_BACK if v.deco.up_button => {
            // Keyboard navigation: the folder it returns to shows the focus ring.
            v.focus_visible = true;
            queue.push(Command::PortalUp(v.active));
        }
        // Ctrl+D deletes to the Recycle Bin, as on the desktop and in Explorer. A held key
        // deletes once: its repeats (bit 30, the key was already down) asked the shell again
        // for the same files (feedback #108).
        k if k == msg::VK_DELETE || (k == VK_D && ctrl && !shift) => {
            if lparam & (1 << 30) != 0 {
                tracing::debug!("delete key repeat ignored");
            } else if v.user_delete.as_ref().is_some_and(|d| {
                !d.expired(Instant::now()) && ids.iter().all(|id| d.ids.contains(id))
            }) {
                // The icons of the last Delete are still here (Windows is deleting them, or
                // the fence has not heard yet): asking again failed, and the failure took
                // the selection from the neighbour that was to get it.
                tracing::debug!(
                    items = ids.len(),
                    "Delete while the same icons are still leaving: this press does nothing"
                );
            } else if !ids.is_empty() {
                // From the keyboard: the neighbour that takes the focus shows the focus ring.
                v.user_delete = Some(UserDelete::new(ids.iter().copied().collect(), true));
                queue.push(Command::DeleteItems {
                    fence: v.active,
                    items: ids,
                    permanent: shift,
                });
            }
        }
        k if k == msg::VK_ESCAPE => {
            // During a tab drag / tear-off Esc only cancels the drag (an OLE
            // drag's Esc leaves the selection alone too).
            if let Some(c) = v.cancel_tab_or_remote_drag() {
                drop(guard);
                finish_drag_cancel(c, &h.view, queue, &h.behavior);
                return Some(0);
            }
            // A to-do dragged in a note goes back to its place.
            if v.todo_drag.as_ref().is_some_and(|d| d.moved) {
                let _ = v.end_todo_drag(false);
                drop(guard);
                window::release_capture();
                return Some(0);
            }
            // A divider drag: the column gets its width back and the selection stays
            // (Explorer).
            if let Some(cd) = v.col_drag.take() {
                v.set_column_width(cd.col, cd.start_w);
                let _ = v.redraw_content();
                drop(guard);
                window::release_capture();
                return Some(0);
            }
            // A filtered fence: Esc clears the filter first and leaves the selection, which
            // the next Esc clears.
            if v.filter_active {
                tracing::debug!(selected = ids.len(), "Esc: filter cleared, selection kept");
                queue.push(Command::ClearFenceFilter(v.active));
            } else if v.items.iter().any(|it| v.cut.contains(&it.id))
                // A paste of the cut that is still running keeps the cut (`cancel_cut`): Esc
                // then clears the selection, as it does without a cut.
                && !crate::fence_window::own_file_op_running()
            {
                // Icons of this fence wait on the clipboard after Ctrl+X: Esc takes the cut
                // back and leaves the selection, as on Explorer's desktop; the next Esc
                // clears the selection.
                tracing::debug!(selected = ids.len(), "Esc: cut taken back, selection kept");
                queue.push(Command::CancelCut);
            } else {
                v.selected.clear();
                v.type_ahead.clear();
                // During a Peek the fence itself is in front after a press on its title (a
                // press on its icons leaves the keyboard with the dimmer, which ends the Peek
                // at Esc): Esc ends the Peek here too. It ended nothing, three times over,
                // after a fence had been moved or rolled by its title during the Peek.
                if h.behavior.floating.get() && lparam & (1 << 30) == 0 {
                    tracing::info!(
                        fence = %h.fence_id,
                        "Esc in a fence that is in front during a Peek: the Peek ends"
                    );
                    queue.push(Command::EndPeek("Esc pressed"));
                }
            }
            seer::close();
            quicklook::close();
            if !h.behavior.selection.borrow().is_empty() {
                queue.push(Command::ClearFenceSelection);
            }
            release = v.end_marquee()
                || v.drag.take().is_some()
                || v.end_scrollbar_press()
                || v.clear_pressed().is_some();
            let _ = v.redraw_content();
        }
        _ => return None,
    }
    drop(guard);
    if release {
        window::release_capture();
    }
    Some(0)
}

// Type-to-select: printable characters accumulate into a prefix (control
// codes — Ctrl+letter, Enter, Esc, Backspace, Tab — were handled as keys).
/// The DOM's name of a key that makes no character.
pub(crate) fn key_name(vk: u32) -> Option<&'static str> {
    const F: [&str; 12] = [
        "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12",
    ];
    Some(match vk {
        0x08 => "Backspace",
        0x09 => "Tab",
        0x0D => "Enter",
        0x1B => "Escape",
        0x21 => "PageUp",
        0x22 => "PageDown",
        0x23 => "End",
        0x24 => "Home",
        0x25 => "ArrowLeft",
        0x26 => "ArrowUp",
        0x27 => "ArrowRight",
        0x28 => "ArrowDown",
        0x2D => "Insert",
        0x2E => "Delete",
        0x70..=0x7B => F[(vk - 0x70) as usize],
        _ => return None,
    })
}

/// The key `vk` as the `keydown` of a plugin that hears the keys in the fence shown, or None:
/// no such plugin, the Peek is up, or the key is PecoFence's own there. PecoFence keeps Esc
/// while something is held (a press, a slider, a row that is dragged), Delete with a
/// selection, Ctrl+F, Ctrl+V, Ctrl+Z, Ctrl+Y, Tab, F5, F6, the menu key and Shift+F10; a
/// modifier or a lock key alone tells nothing. `key` is the character the key makes (Shift and
/// the layout count, Ctrl does not), "Dead" for a dead key, or the DOM's name of the key.
fn plugin_key(
    v: &FenceViewState,
    vk: u32,
    lparam: isize,
    (ctrl, shift): (bool, bool),
    selected: bool,
) -> Option<Command> {
    use pecofence_platform::ime::{KeyText, key_text};
    if !v.script.as_ref().is_some_and(|s| s.keys) || v.peeking {
        return None;
    }
    let held = v.pressed.is_some() || v.slider_drag.is_some() || v.reorder.is_some();
    let kept = match vk {
        0x1B => held,
        0x2E => selected,
        0x46 | 0x56 | 0x59 | 0x5A => ctrl,
        0x09 | 0x74 | 0x75 | 0x5D => true,
        0x79 => shift,
        // Shift, Ctrl, Alt, the Windows keys, Caps Lock, Num Lock, Scroll Lock.
        0x10..=0x12 | 0x5B | 0x5C | 0x14 | 0x90 | 0x91 | 0xA0..=0xA5 => true,
        _ => false,
    };
    if kept {
        return None;
    }
    let key = match (key_name(vk), key_text(vk, lparam)) {
        (Some(name), _) => name.to_string(),
        (None, KeyText::Text(text)) => text,
        (None, KeyText::Dead) => "Dead".to_string(),
        (None, KeyText::None) => return None,
    };
    Some(Command::PluginKey {
        fence: v.active,
        key,
        keys: [ctrl, shift, window::key_down(msg::VK_MENU)],
        repeat: lparam & (1 << 30) != 0,
    })
}

pub(super) fn on_char(h: &HandlerCtx, _hwnd: HWND, wparam: usize, lparam: isize) -> Option<isize> {
    let HandlerCtx { view, .. } = h;
    let code = wparam as u32;
    // The character of a key that went to a plugin is the plugin's key, not typed text.
    if (view.borrow().as_ref()).is_some_and(|v| v.key_to_plugin) {
        return Some(0);
    }
    if code < 0x20 || code == 0x7F {
        return None;
    }
    // Ctrl+Space toggles the focused item (WM_KEYDOWN); not a type-ahead space.
    if code == 0x20 && window::key_down(msg::VK_CONTROL) {
        return Some(0);
    }
    if (0xD800..0xDC00).contains(&code) {
        h.high_surrogate.set(Some(code as u16));
        return Some(0);
    }
    let units = h.high_surrogate.take().into_iter().chain([code as u16]);
    let Some(Ok(ch)) = char::decode_utf16(units).last() else {
        return Some(0);
    };
    let mut guard = view.borrow_mut();
    let Some(v) = guard.as_mut() else {
        return Some(0);
    };
    // Space outside a prefix opens or closes the preview of the focused item in Seer or
    // QuickLook, whichever runs (Seer when both do), as on the desktop and in Explorer (nothing
    // without them); a held Space does not repeat it.
    if ch == ' ' && !v.typing_ahead() && !window::key_down(msg::VK_SHIFT) {
        // On an item that has the keyboard focus but is not selected (Ctrl+arrows went there):
        // Space selects it too, as in Explorer and on the desktop.
        if v.select_focused() {
            tracing::debug!("Space: the focused item was not selected, now it is");
            let _ = v.redraw_content();
            return Some(0);
        }
        if lparam & (1 << 30) == 0
            && let Some(path) = v.preview_path()
            && !seer::toggle(path)
        {
            quicklook::toggle(path);
        }
        return Some(0);
    }
    // (A character comes with Ctrl or Alt down only from AltGr.)
    if quick_search(v) && !ch.is_control() && !ch.is_whitespace() {
        let fence = v.active;
        drop(guard);
        h.queue
            .push_now(Command::TypeFenceFilter(fence, ch.to_string()));
        return Some(0);
    }
    if v.type_ahead_char(ch) {
        let _ = v.redraw_content();
    }
    Some(0)
}

// Alt+Enter = 属性, Alt+Up = portal up, Alt+Left / Alt+Right = back / forward as in Explorer
// (back is up, as the mouse's back button; bit 29 of lParam: Alt was down).
pub(super) fn on_syskeydown(
    h: &HandlerCtx,
    _hwnd: HWND,
    wparam: usize,
    lparam: isize,
) -> Option<isize> {
    let HandlerCtx { view, queue, .. } = h;
    const VK_LEFT: u32 = 0x25;
    const VK_UP: u32 = 0x26;
    const VK_RIGHT: u32 = 0x27;
    let vk = wparam as u32;
    let alt = (lparam >> 29) & 1 == 1;
    if !alt {
        return None;
    }
    let mut guard = view.borrow_mut();
    let v = guard.as_mut()?;
    if vk == msg::VK_RETURN {
        let ids = v.selected_ids();
        // Not for the hidden items of a rolled-up fence (see `acts_on_items`).
        if !ids.is_empty() && !v.roll_target() {
            queue.push(Command::ItemProperties {
                fence: v.active,
                items: ids,
            });
        }
        return Some(0);
    }
    if (vk == VK_UP || vk == VK_LEFT) && v.deco.up_button {
        v.focus_visible = true;
        queue.push(Command::PortalUp(v.active));
        return Some(0);
    }
    // Like the mouse's forward button: the app goes nowhere when no up came before.
    if vk == VK_RIGHT {
        v.focus_visible = true;
        queue.push(Command::PortalForward(v.active));
        return Some(0);
    }
    None
}

// Menu key / Shift+F10: DefWindowProc turns them into WM_CONTEXTMENU with
// lParam = -1 (mouse right-clicks never reach here: WM_RBUTTONUP is consumed).
pub(super) fn on_contextmenu(
    h: &HandlerCtx,
    hwnd: HWND,
    _wparam: usize,
    lparam: isize,
) -> Option<isize> {
    let HandlerCtx { view, queue, .. } = h;
    if lparam != -1 && lparam as u32 != u32::MAX {
        return Some(0);
    }
    let mut guard = view.borrow_mut();
    let Some(v) = guard.as_mut() else {
        return Some(0);
    };
    let ids = v.selected_ids();
    // A rolled-up fence shows no items: the Menu key opens the fence menu there.
    if ids.is_empty() || v.roll_target() {
        // Background menu at the content's top-left.
        let win = window::window_rect(hwnd);
        let pad = (8.0 * v.scale()) as i32;
        queue.push(Command::FenceMenu {
            fence: v.active,
            x: win.left + v.content_x + pad,
            y: win.top + v.content_y + pad,
        });
        return Some(0);
    }
    // Anchor at the focused item's label (Explorer: bottom-left of the item).
    let idx = v
        .anchor_index
        .filter(|i| v.selected.contains(i))
        .or_else(|| v.selected.iter().min().copied())
        .unwrap_or(0);
    // The menu anchors at the label's final position: no glide here.
    v.scroll_into_view(idx, false);
    let _ = v.redraw();
    let item = v.items[idx].id;
    let (x, y) = match v.item_label_rect(item) {
        Some(r) => (r.left, r.bottom),
        None => {
            let p = window::cursor_pos();
            (p.x, p.y)
        }
    };
    // With no room under the name the menu opens beside the icon: Windows slid it up over
    // the icon it is for.
    if let Some(cell) = v.item_cell_rect(item) {
        pecofence_platform::tray::keep_clear_next(cell);
    }
    queue.push(Command::ItemMenu {
        fence: v.active,
        items: ids,
        lead: Some(item),
        x,
        y,
        keys: true,
    });
    Some(0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn keys_without_a_character_have_the_doms_names() {
        let name = super::key_name;
        assert_eq!(
            (name(0x0D), name(0x1B), name(0x08)),
            (Some("Enter"), Some("Escape"), Some("Backspace"))
        );
        assert_eq!(
            (name(0x26), name(0x28)),
            (Some("ArrowUp"), Some("ArrowDown"))
        );
        assert_eq!(
            (name(0x25), name(0x27)),
            (Some("ArrowLeft"), Some("ArrowRight"))
        );
        assert_eq!(
            (name(0x21), name(0x22), name(0x24), name(0x23)),
            (Some("PageUp"), Some("PageDown"), Some("Home"), Some("End"))
        );
        assert_eq!(
            (name(0x2D), name(0x2E), name(0x09)),
            (Some("Insert"), Some("Delete"), Some("Tab"))
        );
        assert_eq!((name(0x70), name(0x7B)), (Some("F1"), Some("F12")));
        // A key that makes a character has none: its character is its `key`.
        assert_eq!((name(0x41), name(0x20), name(0x31)), (None, None, None));
    }
}
