//! Tab strip model on the app side: tab view list, reorder, detach (tear-off), switch.

use super::*;

impl App {
    /// Tab strip of a host window: the host first, then its hosted fences.
    pub(super) fn tab_views(&self, host: FenceId) -> Vec<TabView> {
        // Every tab of a window bound to virtual desktops carries the Task View glyph.
        let window = self.state.fence(self.state.host_of(host));
        let bound = window.is_some_and(|h| !h.virtual_desktops.is_empty());
        // 标签页颜色 on 「跟随色调」 is the tint the settings show for the tab: its window's
        // (feedback #385). A tab that was a tinted fence brings that colour with it.
        let window_tint = window
            .and_then(|h| h.appearance.as_ref())
            .and_then(|a| a.tint_rgb);
        self.state
            .tabs_of(host)
            .into_iter()
            .filter_map(|id| self.state.fence(id))
            .map(|f| TabView {
                id: f.id,
                folder: self.state.portal_path(f.id),
                // A navigated portal's tab names the subfolder actually shown / dropped into.
                title: self.filter_title(f.id, self.state.display_title(f)),
                color: (f.appearance.as_ref())
                    .and_then(|a| a.tab_rgb.or(a.tint_rgb))
                    .or(window_tint),
                title_size: fence_style_for(f).title_size,
                title_color: fence_style_for(f).title_color,
                // A regular fence showing a folder opened in it gets the folder icon too, so its
                // tab has the up arrow that takes it back to its own icons.
                folder_icon: !f.hide_title_icon
                    && (f.kind == FenceKind::FolderPortal || self.state.can_go_up(f.id)),
                up_button: self.state.can_go_up(f.id),
                desktop_icon: bound,
                takes_drops: f.holds_items() || self.state.portal_path(f.id).is_some(),
                tool: f.tool.is_some(),
            })
            .collect()
    }

    /// Tab dragged along the strip / menu 左移 右移: persist the order and redraw the strip.
    pub(super) fn reorder_tab(&mut self, host: FenceId, tab: FenceId, to: usize) {
        let host = self.state.host_of(host);
        if self.state.reorder_tab(host, tab, to) {
            self.refresh_fence(host);
            self.schedule_save();
        }
    }

    /// Splits a tab out into its own window: back at its saved geometry when that still fits
    /// and is free (Fence.geometry is kept while it is a tab), else at its own size beside
    /// its former host / on free space. Torn off by dragging (`from_drag`): the new window
    /// appears under the pointer and keeps following it until the button is released, like a
    /// browser tab; dropping it on another fence's title merges it there. Returns what changed
    /// (Ctrl+Z puts it back), None when the tab stayed.
    pub(super) fn detach_tab(
        &mut self,
        tab: FenceId,
        x: i32,
        y: i32,
        from_drag: bool,
    ) -> Option<pecofence_core::TabDetach> {
        let source = self.state.host_of(tab);
        if from_drag
            && self
                .fences
                .get(&source)
                .is_some_and(|w| w.take_cancelled_detach())
        {
            return None;
        }
        if self.state.tabs_of(source).len() < 2 {
            return None;
        }
        if let Some(window) = self.fences.get(&source) {
            let (rect, rolled, expanded) = (
                window.rect(),
                window.is_rolled(),
                window.expanded_height_px(),
            );
            self.record_bounds(source, rect, rolled, expanded, "tab detach");
        }
        let change = self.state.detach_tab(tab)?;
        let undo = change.clone();
        let host = change.remaining_host;
        let stored = self
            .state
            .fence(tab)
            .map(|f| (self.state.fence_px_rect(f), f.geometry.w, f.geometry.h));
        let rect = match stored {
            Some(_) | None if from_drag => {
                let work = self.work_area_at(x, y);
                let scale = work.as_ref().map(|w| w.scale()).unwrap_or(1.0);
                let (w, h) = match stored {
                    Some((_, w_dip, h_dip)) if w_dip > 0.0 && h_dip > 0.0 => {
                        ((w_dip * scale) as i32, (h_dip * scale) as i32)
                    }
                    _ => {
                        let r = self.place_new_fence(3, 200.0, x, y, Some(host));
                        (r.right - r.left, r.bottom - r.top)
                    }
                };
                let title_h = (self.ctx.theme.borrow().title_height * scale).round() as i32;
                let mut left = x - w / 2;
                let mut top = y - title_h / 2;
                if let Some(work) = &work {
                    left = left.clamp(work.left, (work.right - w).max(work.left));
                    top = top.clamp(work.top, (work.bottom - h).max(work.top));
                }
                RECT {
                    left,
                    top,
                    right: left + w,
                    bottom: top + h,
                }
            }
            Some((px, w_dip, h_dip)) => {
                let r = RECT {
                    left: px.left,
                    top: px.top,
                    right: px.right,
                    bottom: px.bottom,
                };
                let (cx, cy) = px.center();
                // work_area_at also rejects the 1920x1040 fallback fence_px_rect returns when
                // the geometry's monitor is gone (the rect then lies outside every work area).
                let free = self
                    .work_area_at(cx, cy)
                    .is_some_and(|work| self.rect_free(&r, &work));
                if free {
                    r
                } else {
                    self.place_new_fence_dip(w_dip, h_dip, x, y, Some(host))
                }
            }
            None => self.place_new_fence(3, 200.0, x, y, Some(host)),
        };
        let h = rect.bottom - rect.top;
        self.record_bounds(tab, rect, false, h, "tab detach");
        let started = Instant::now();
        self.resync_windows();
        let resynced_ms = started.elapsed().as_millis();
        self.apply_fence_view(host);
        self.apply_fence_view(tab);
        if let Some(w) = self.fences.get(&tab) {
            // The torn-off fence starts with its title row at the top, under the pointer
            // that holds it (the window of a departing host, or a new one made from a state
            // that kept the group's bottom edge, could have it at the bottom): saved so below.
            w.set_row_at_bottom(false);
            // A departing host already owns this HWND; it must move too, even when
            // the mouse was released before the queued detach command ran.
            w.restore_geometry(rect, false, h);
            // Fit at the destination (including its work-area limit). The source
            // window may have had another tab's content/position during resync.
            if let Some(fit) = w.auto_height_px() {
                w.restore_geometry(w.rect(), false, fit);
            }
            let rect = self.ctx.behavior.resting_rect(w.hwnd(), w.rect());
            self.state
                .set_fence_bounds(tab, rect, false, w.expanded_height_px(), false, false);
            self.queue.push(Command::RaiseFence(w.hwnd()));
            tracing::debug!(
                from_drag,
                resynced_ms,
                total_ms = started.elapsed().as_millis(),
                "detach_tab: window created"
            );
            if from_drag && window::key_down(msg::VK_LBUTTON) {
                // The cursor has moved on since DetachTab was queued: put the new window's
                // title centre under it NOW, then let the host (which still holds the mouse
                // capture) drive it from there (see begin_remote_drag).
                let new_hwnd = w.hwnd();
                let r = w.rect();
                let (rw, rh) = (r.right - r.left, r.bottom - r.top);
                let pt = window::cursor_pos();
                let scale = monitors::dpi_for_window(new_hwnd).max(96) as f32 / 96.0;
                let title_h = (self.ctx.theme.borrow().title_height * scale).round() as i32;
                let placed = RECT {
                    left: pt.x - rw / 2,
                    top: pt.y - title_h / 2,
                    right: pt.x - rw / 2 + rw,
                    bottom: pt.y - title_h / 2 + rh,
                };
                w.set_bounds(placed);
                // It is the thing in the hand: at full strength in its first frame. With the
                // entrance fade the tab was nowhere for a frame (gone from the strip, the new
                // window still at opacity 0) while the landing outline already showed.
                w.show_at_once();
                // Keep capture on the original HWND. For a departing host this is
                // also the moving HWND; the handler's logical identity stays valid.
                if let Some(source_w) = self.fences.get(&change.source_host) {
                    source_w.begin_remote_drag(new_hwnd, change);
                    // Deterministic integration coverage while a real mouse drag is held.
                    // Release builds never synthesize input; the message follows the same
                    // Escape/right-button handler as a user's cancellation.
                    #[cfg(debug_assertions)]
                    if pecofence_core::brand::var_os("PECOFENCE_UI_TEST_WINDOWS").is_some()
                        && let Ok(cancel) =
                            pecofence_core::brand::var("PECOFENCE_TEST_CANCEL_DETACH")
                        && matches!(cancel.as_str(), "escape" | "right")
                    {
                        match cancel.as_str() {
                            "escape" => window::post_message(
                                source_w.hwnd(),
                                msg::WM_KEYDOWN,
                                msg::VK_ESCAPE as usize,
                                0,
                            ),
                            "right" => {
                                window::post_message(source_w.hwnd(), msg::WM_RBUTTONDOWN, 0, 0)
                            }
                            _ => {}
                        }
                        tracing::debug!(%cancel, "test cancellation posted after detach");
                    }
                }
            }
        }
        self.schedule_save();
        Some(undo)
    }

    /// Puts a detached tab back where `change` took it from. False when the windows changed
    /// since (a delete, another merge) and nothing was restored.
    pub(super) fn cancel_tab_detach(&mut self, change: pecofence_core::TabDetach) -> bool {
        for window in self.fences.values() {
            window.set_merge_hint(false, (0, 0));
        }
        if !self.state.cancel_tab_detach(&change) {
            return false;
        }
        self.resync_windows();
        self.apply_fence_view(change.source_host);
        if let (Some(fence), Some(window)) = (
            self.state.fence(change.source_host),
            self.fences.get(&change.source_host),
        ) {
            let px = self.state.fence_px_rect(fence);
            window.restore_geometry(
                RECT {
                    left: px.left,
                    top: px.top,
                    right: px.right,
                    bottom: px.bottom,
                },
                fence.rolled_up,
                px.height(),
            );
            self.queue.push(Command::RaiseFence(window.hwnd()));
        }
        self.schedule_save();
        true
    }

    /// The window of `host` is about to be told that it shows `next`: when that is another
    /// fence than it shows now, what is typed into the outgoing one ends first, with its text:
    /// a note's editor (the text is saved by the note's own id), a plugin's text box, a
    /// plugin's name popup, the filter box. A press on another tab ends them by itself; a switch
    /// without a press (the hover switch, a Peek search, the command line, a merge that shows the
    /// fence that joined, a delete) left them open over the content of the next tab.
    pub(super) fn end_inputs_before_switch(&self, host: FenceId, next: FenceId) {
        let Some(w) = self.fences.get(&host) else {
            return;
        };
        let outgoing = w.active_fence();
        if outgoing == next {
            return;
        }
        let note = crate::note_edit::open_for() == Some(outgoing);
        if note {
            crate::note_edit::end_active(true);
        }
        let boxed = w.box_fence() == Some(outgoing);
        if boxed {
            w.box_close("another tab is shown");
        }
        let line = matches!(
            crate::rename::active_target(),
            Some(crate::rename::RenameTarget::PluginLine(f, _)) if f == outgoing
        );
        if line {
            crate::rename::end_active(true);
        }
        // The filter box stands over the title row; a filter typed without Ctrl+F goes with the
        // fence that goes out of sight.
        let filter = crate::filter_box::active_fence() == Some(outgoing);
        if filter {
            crate::filter_box::close();
        }
        if self.typed_filter == Some(outgoing) {
            self.queue.push(Command::ClearFenceFilter(outgoing));
        }
        if note || boxed || line || filter {
            tracing::info!(%host, fence = %outgoing, %next, note, boxed, line, filter, "tab switch: what is typed into the outgoing fence closes first, with its text (note: its note editor; boxed: a plugin's text box; line: a plugin's name popup; filter: its filter box)");
        }
    }

    /// Shows `tab` in its host window: its items, or its tool.
    pub(super) fn switch_tab(&mut self, host: FenceId, tab: FenceId) {
        let host = self.state.host_of(host);
        if !self.state.tabs_of(host).contains(&tab) {
            return;
        }
        self.end_inputs_before_switch(host, tab);
        self.state.set_active_tab(host, tab);
        self.refresh_fence(tab);
        // The host's frame belongs to all tabs. Snapping it to each tab's different row
        // height made repeated Icons/Details switches grow the window and lose scroll.
        self.apply_fence_view(host);
        // Rows that waited for their pictures in the tab that went are shown (the window has
        // one wait, for the fence it shows), and the plugins of both tabs hear `hide` and
        // `show`.
        self.show_rows_without_window();
        self.sync_light();
        if let Some(w) = self.fences.get(&host) {
            w.focus_after_tab_keys();
        }
        self.schedule_save();
    }
}
