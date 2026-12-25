//! Fence windows and geometry: create / sync / resync windows, bounds, cell snap, auto height,
//! display changes, monitors, new-fence placement, roll, title rename, hwnd lookup.

use super::*;

/// How long after a right-click on the desktop new icons of 「桌面」 still go under it: time to
/// pick 新建 › 文本文档 or 粘贴 in Windows' menu; a file that comes later is not from it.
pub(super) const MENU_PLACE_FOR: Duration = Duration::from_secs(30);

#[cfg(debug_assertions)]
thread_local! {
    /// `--test-script` `monitors`: stands in for the connected monitors.
    pub(super) static TEST_MONITORS: std::cell::RefCell<Option<Vec<WorkArea>>> =
        const { std::cell::RefCell::new(None) };
}

/// One log line per monitor, at startup and after every display change. `rotation`: the
/// degrees Windows turns the picture by for a monitor set to portrait or upside down (feedback
/// #80: a portrait monitor that went black with a second fence on it, and no line told a
/// turned monitor from one whose own mode is taller than wide); left out when Windows'
/// display configuration does not list the monitor.
pub(super) fn log_monitors(areas: &[WorkArea]) {
    let targets = monitors::display_targets();
    for w in areas {
        let rotation = (targets.iter())
            .find(|t| t.gdi_name == w.gdi_name)
            .map(|t| t.rotation);
        tracing::info!(
            name = %w.device_path,
            dpi = w.dpi,
            origin = ?(w.mon_left, w.mon_top),
            size = ?(w.mon_right - w.mon_left, w.mon_bottom - w.mon_top),
            work = ?(w.left, w.top, w.right, w.bottom),
            rotation,
            "monitor"
        );
    }
}

pub(super) fn work_areas() -> Vec<WorkArea> {
    #[cfg(debug_assertions)]
    if let Some(areas) = TEST_MONITORS.with_borrow(Clone::clone) {
        return areas;
    }
    let targets = monitors::display_targets();
    // The primary monitor first: the first-run column and every "no monitor matched" fallback
    // take `first()`, and Windows enumerates in display-number order.
    let mut found = monitors::enumerate();
    found.sort_by_key(|m| !m.primary);
    found
        .into_iter()
        .map(|m| WorkArea {
            device_path: monitor_id(
                &m.device_name,
                targets.iter().find(|t| t.gdi_name == m.device_name),
            ),
            gdi_name: m.device_name.clone(),
            left: m.work_area.left,
            top: m.work_area.top,
            right: m.work_area.right,
            bottom: m.work_area.bottom,
            dpi: m.dpi,
            mon_left: m.bounds.left,
            mon_top: m.bounds.top,
            mon_right: m.bounds.right,
            mon_bottom: m.bounds.bottom,
        })
        .collect()
}

/// Whether the monitors `known` (the state's work areas) are the screens Windows has now
/// ([`pecofence_core::geometry::same_screens`]): false from a display change until
/// `on_display_changed` has placed the fences for it. One read of the monitors.
pub(super) fn monitors_as_known(known: &[WorkArea]) -> bool {
    #[cfg(debug_assertions)]
    if let Some(areas) = TEST_MONITORS.with_borrow(Clone::clone) {
        let rect = |w: &WorkArea| (w.mon_left, w.mon_top, w.mon_right, w.mon_bottom);
        let now: Vec<_> = (areas.iter().map(|w| (w.gdi_name.clone(), rect(w), w.dpi))).collect();
        return pecofence_core::geometry::same_screens(known, &now);
    }
    let rect = |r: RECT| (r.left, r.top, r.right, r.bottom);
    let now: Vec<_> = (monitors::enumerate().into_iter())
        .map(|m| (m.device_name, rect(m.bounds), m.dpi))
        .collect();
    pecofence_core::geometry::same_screens(known, &now)
}

/// See [`WorkArea::device_path`].
fn monitor_id(gdi_name: &str, target: Option<&monitors::DisplayTarget>) -> String {
    match target {
        Some(t) if !t.instance.is_empty() => t.instance.clone(),
        Some(monitors::DisplayTarget {
            model: Some(model),
            connector: (tech, index),
            ..
        }) => format!("{model}#{tech}.{index}"),
        _ => gdi_name.to_string(),
    }
}

impl App {
    /// A fence the user dragged came to rest on another monitor than it stood on: one line
    /// with what a report about that monitor's picture needs (feedback #80: 「monitor goes
    /// black when dragging a 2nd fence to it」, whose log held nothing of the drags, since a
    /// user's own move is not logged): both monitors by their place in the list of the
    /// `monitor` lines, how far Windows turns the new one, how many fence windows stand on it
    /// now, whether Peek is on, and how many of PecoFence's own visible windows are as large
    /// as that monitor's work area (Peek's dimming is one such window per monitor; any other
    /// would cover the monitor).
    pub(super) fn log_monitor_crossing(&self, from: &RECT, to: &RECT) {
        let areas = &self.state.work_areas;
        let on = |r: &RECT| {
            let (x, y) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
            (areas.iter()).position(|w| {
                x >= w.mon_left && x < w.mon_right && y >= w.mon_top && y < w.mon_bottom
            })
        };
        let (Some(monitor_from), Some(monitor_to)) = (on(from), on(to)) else {
            return;
        };
        if monitor_from == monitor_to {
            return;
        }
        let area = &areas[monitor_to];
        let rotation = (monitors::display_targets().iter())
            .find(|t| t.gdi_name == area.gdi_name)
            .map(|t| t.rotation);
        let fences_there = (self.fences.values())
            .filter(|w| on(&window::window_rect(w.hwnd())) == Some(monitor_to))
            .count();
        let own = desktop::window_pid(self.control.hwnd());
        let covering = (desktop::top_level_windows().into_iter())
            .filter(|&h| desktop::window_pid(h) == own && desktop::is_visible(h))
            .filter(|&h| {
                let r = window::window_rect(h);
                r.left <= area.left
                    && r.top <= area.top
                    && r.right >= area.right
                    && r.bottom >= area.bottom
            })
            .count();
        tracing::info!(
            monitor_from,
            monitor_to,
            rotation,
            fences_there,
            peek = self.peek.is_some(),
            covering,
            "fence dragged onto another monitor"
        );
    }

    /// Creates/destroys/updates fence windows to match the state.
    pub(super) fn sync_fence_windows(&mut self) {
        // Portal folders are re-read by their watchers / on_fs_changed / startup, not here:
        // enumerating every portal (shell display names per entry) made a tab tear-off take
        // hundreds of milliseconds before the new window appeared.
        self.ensure_portal_watchers();
        self.state.normalize_tabs();
        // Only host fences own a window; fences hosted as tabs live inside their host's. An
        // empty fence set to 为空时自动隐藏 has none until something lands in it, and an inbox
        // hidden beside the Windows icons none until they are hidden again.
        let hidden = self.state.hidden_fences();
        let mut hosts = self.state.host_fences();
        hosts.retain(|f| !hidden.contains(&f.id));
        let ids: Vec<FenceId> = hosts.iter().map(|f| f.id).collect();
        let gone: Vec<FenceId> = self
            .fences
            .iter()
            .filter(|(id, w)| !ids.contains(id) || !desktop::is_window(w.hwnd()))
            .map(|(id, _)| *id)
            .collect();
        for id in gone {
            self.docking.remove(&id);
            if let Some(w) = self.fences.remove(&id) {
                self.retire_window(w);
            }
        }
        for fence in hosts {
            let active = self.state.active_tab_of(fence.id);
            let shown = self.state.fence(active).cloned().unwrap_or(fence.clone());
            let items = self.item_views(&shown);
            let tabs = self.tab_views(fence.id);
            // A merge, a tear-off or a delete may show another fence in a window that stays.
            self.end_inputs_before_switch(fence.id, active);
            if let Some(w) = self.fences.get(&fence.id) {
                w.set_tabs(tabs, active);
                w.set_group_by_date(shown.view.group_by_date);
                w.set_items(items);
                // The window may have been kept across a layout switch (same FenceId, other
                // per-fence view flags): push every persisted flag, not just items/title.
                self.apply_fence_view(fence.id);
                continue;
            }
            let px = self.state.fence_px_rect(&fence);
            let rect = RECT {
                left: px.left,
                top: px.top,
                right: px.right,
                bottom: px.bottom,
            };
            match FenceWindow::create(
                &self.ctx,
                fence.id,
                &fence.title,
                shown.kind == FenceKind::Inbox,
                fence.rolled_up,
                fence.opens_upward(),
                fence.bottom_anchored,
                shown.view.icon_size,
                shown.view.label_lines,
                fence.view.auto_height,
                rect,
                self.state.fence_expanded_px(&fence),
                items,
            ) {
                Ok(w) => {
                    w.set_compact_align(fence.geometry.anchor.horizontal());
                    w.set_tabs(tabs, active);
                    // A fence of another virtual desktop is created hidden and stays so.
                    w.set_off_desktop(!self.on_current_desktop(fence.id));
                    self.fences.insert(fence.id, w);
                    self.apply_fence_view(fence.id);
                }
                Err(e) => tracing::error!(title = %fence.title, error = %e, "fence window failed"),
            }
        }
        self.sync_dock_edges();
        // A window kept across a merge or a layout switch may now belong to other desktops.
        self.apply_desktop_visibility("windows synced");
    }

    /// The window a fence is shown in (its own, or its tab host's).
    pub(super) fn window_for(&self, fence: FenceId) -> Option<&FenceWindow> {
        self.fences.get(&self.state.host_of(fence))
    }

    /// After tabs/fences were added, removed, merged or split: create/destroy windows, put new
    /// ones into the desktop z-band and show them.
    pub(super) fn resync_windows(&mut self) {
        // A start that waits for its reads makes every window itself when they are in.
        if self.start_waits_for_reads() {
            tracing::debug!("fence windows left to the start, which waits for its reads");
            return;
        }
        let before: Vec<HWND> = self.fences.values().map(|w| w.hwnd()).collect();
        self.sync_fence_windows();
        // A deleted script fence (or one switched off) ends its streaming script now.
        self.sync_streams();
        self.show_rows_without_window();
        self.restore_window_order();
        if let Some(a) = self.anchor.borrow_mut().as_mut() {
            a.reanchor("windows resynced");
        }
        let mut shown = false;
        for (id, w) in &self.fences {
            if !before.contains(&w.hwnd()) {
                // The fences are hidden (a double-click on the desktop, 「隐藏所有栅栏」,
                // 「临时显示 Windows 桌面」): a window that comes meanwhile waits with them. It
                // used to show alone (a fence with 「为空时自动隐藏」 that got a file, say). A
                // fence the user makes shows them all (`show_new_fence`).
                let held = self
                    .anchor
                    .borrow()
                    .as_ref()
                    .is_some_and(|a| a.quick_hides(w.hwnd(), self.windows_desktop));
                if held {
                    tracing::debug!(fence = %id, "new window while the fences are hidden: it stays hidden with them");
                    continue;
                }
                w.show(true);
                shown = true;
            }
        }
        if shown && let Some(a) = self.anchor.borrow_mut().as_mut() {
            a.reanchor("new windows shown");
        }
        // A fence that came (shown just now) or went changes the cells the desktop-arranged
        // 「桌面」 fence may use.
        self.arrange_desktop_fence();
        self.push_settings_state();
        // A merge, a tear-off or a delete changes which plugin shows: each hears `show` or
        // `hide`, the size of the window it is in now, and its text colour.
        self.sync_light();
    }

    /// Shows a fence the user just made (tray menu, a box drawn on the desktop, the command
    /// line, a new note, tool, folder or smart fence). When the fences are hidden, they all
    /// come back with it: the new one used to show alone, with the tray menu still offering
    /// 「显示所有栅栏」.
    pub(super) fn show_new_fence(&mut self, id: FenceId) {
        let hidden = self
            .anchor
            .borrow()
            .as_ref()
            .is_some_and(|a| a.fences_hidden());
        if let Some(w) = self.fences.get(&id) {
            w.show(true);
        }
        if hidden {
            tracing::info!(fence = %id, "a fence was made while the fences were hidden: they all show again");
            self.toggle_all_fences("a fence was made");
        }
    }

    pub(super) fn refresh_fence(&mut self, id: FenceId) {
        let host = self.state.host_of(id);
        let active = self.state.active_tab_of(host);
        // The fence shows another folder, which has a view or order of its own (feedback
        // #131): its items arrive in that view, as a tab's do.
        let folder_view = self.state.take_folder_view_changed(id);
        self.end_inputs_before_switch(host, active);
        if let Some(w) = self.fences.get(&host) {
            let switching = w.active_fence() != active || folder_view;
            w.set_tabs(self.tab_views(host), active);
            if active == id
                && let Some(f) = self.state.fence(id)
            {
                // Grouping first: the layout glide must target the new sections.
                w.set_group_by_date(f.view.group_by_date);
                if switching {
                    // After `set_tabs`, whose content swap draws the outgoing items once more.
                    w.set_incoming_tab_view(GridSpec::of(&f.view));
                }
                w.set_items(self.item_views(f));
                w.set_sort_indicator(self.state.shown_sort(f), f.view.reverse);
            }
        }
        // 自由摆放: the window takes the saved cells again (a new sort order clears them).
        if self
            .state
            .fence(host)
            .is_some_and(|f| f.is_loose_area() && f.free_placement)
        {
            self.arrange_desktop_fence();
        }
        self.apply_portal_deco(host);
        self.apply_auto_height(host);
        self.sync_hidden_fences();
        if folder_view {
            // The settings page shows the view and order of the folder shown now.
            self.push_settings_state();
        }
    }

    /// 为空时自动隐藏: a fence's window goes with its last item and comes back with the next
    /// one (or when the flag is switched off). Also when the inbox's hiding beside the Windows
    /// icons starts or ends.
    pub(super) fn sync_hidden_fences(&mut self) {
        let hidden = self.state.hidden_fences();
        let changed: Vec<FenceId> = self
            .state
            .host_fences()
            .iter()
            .map(|f| f.id)
            .filter(|id| self.fences.contains_key(id) == hidden.contains(id))
            .collect();
        if changed.is_empty() {
            return;
        }
        // A loose area that goes with its last icon while it has the keyboard (its icons
        // were deleted): 「桌面」 takes it, so the Ctrl+Z that brings them back is heard. It
        // went to Windows' desktop.
        let front = desktop::foreground_window();
        let had_keys = (changed.iter().filter_map(|id| self.fences.get(id)))
            .any(|w| w.hwnd() == front && w.is_desktop_arranged());
        self.resync_windows();
        // While it had no window, another fence may have grown or moved over its spot.
        for id in changed {
            if self.fences.contains_key(&id) {
                self.move_out_of_overlap(id);
            }
        }
        // (Claimed as after a rectangle drawn on the desktop: the window of 「桌面」 is its icons
        // only, and `give_keyboard` takes the bare desktop between them for a window over it.)
        let inbox = self.state.inbox_id().filter(|_| had_keys);
        if let Some(w) = inbox.and_then(|id| self.fences.get(&id)) {
            let got = window::claim_foreground(w.hwnd());
            tracing::debug!(
                got,
                "the loose area in front went with its last icon: 「桌面」 takes the keyboard"
            );
        }
    }

    /// Pushes the persisted per-fence flags (lock, expand upward, quick-hide exclusion,
    /// appearance override, title on hover) into the window and the anchor. No geometry: the
    /// window keeps its rect.
    pub(super) fn apply_fence_appearance(&mut self, id: FenceId) {
        let id = self.state.host_of(id);
        let Some(f) = self.state.fence(id).cloned() else {
            return;
        };
        let Some(w) = self.fences.get(&id) else {
            return;
        };
        w.set_locked(f.locked);
        // The flag only: a window rolled up at rest is where its saved rect says (the callers
        // that change it place the window from the state afterwards).
        w.set_expand_upward(f.opens_upward());
        // (No longer docked, its window is still the strip until it has opened: `dock_arrived`.
        // Taken for an ordinary one before, it stayed as narrow as the strip.)
        let opens = f.dock.is_none() && self.docking.contains(&id);
        if w.dock() != f.dock && !opens {
            w.set_dock(&self.ctx, f.dock);
            // Its strip, or its place beside the strips.
            if f.dock.is_some() {
                self.place_from_state(&f);
            }
        }
        let (bd, op) = f
            .appearance
            .as_ref()
            .map(|a| (a.backdrop.map(backdrop_mode_for), a.opacity.unwrap_or(1.0)))
            .unwrap_or((None, 1.0));
        w.set_appearance(bd, op);
        w.set_title_on_hover(f.appearance.as_ref().and_then(|a| a.title_on_hover));
        w.set_title_hidden(f.appearance.as_ref().is_some_and(|a| a.title_hidden));
        w.set_transparent_on_hover(
            f.appearance
                .as_ref()
                .is_some_and(|a| a.transparent_on_hover),
        );
        w.set_style(fence_style_for(&f));
        // 文字大小 belongs to the content: the note or script shown, which may be a tab.
        let shown = self.state.fence(self.state.active_tab_of(id));
        w.set_text_size(shown.map_or(1, text_size_index));
        if let Some(a) = self.anchor.borrow_mut().as_mut() {
            a.set_quick_hide_excluded(w.hwnd(), f.exclude_from_quick_hide);
        }
    }

    /// Pushes every persisted per-fence view flag (icon size, auto height, lock/appearance,
    /// rolled state) into an existing window and re-applies auto height. This is the one place
    /// that makes a window agree with its `Fence`, whatever path changed the state (startup,
    /// layout switch, display change, tabs, restore). The saved rectangle is kept: whole cells
    /// are only re-taken by the explicit changes (`apply_cell_snap`), so fences the user lined
    /// up stay lined up.
    pub(super) fn apply_fence_view(&mut self, id: FenceId) {
        // Geometry-ish flags (rolled, auto height, lock, appearance) belong to the host window;
        // content flags (icon size, layout, sort) to the tab being shown.
        let id = self.state.host_of(id);
        let Some(f) = self.state.fence(id).cloned() else {
            return;
        };
        let shown = self
            .state
            .fence(self.state.active_tab_of(id))
            .cloned()
            .unwrap_or_else(|| f.clone());
        {
            let Some(w) = self.fences.get(&id) else {
                return;
            };
            w.set_grid(GridSpec::of(&shown.view));
            w.set_is_inbox(shown.kind == FenceKind::Inbox);
            w.set_column_widths(
                shown
                    .view
                    .column_widths
                    .unwrap_or(crate::layout::DetailColumns::DEFAULT_WIDTHS),
            );
            w.set_columns_visible(shown.view.columns_visible.unwrap_or([true; 3]));
            w.set_group_by_date(shown.view.group_by_date);
            w.set_sort_indicator(self.state.shown_sort(&shown), shown.view.reverse);
            w.set_auto_height(f.view.auto_height);
            if w.is_rolled() != f.rolled_up {
                w.set_rolled(f.rolled_up);
            }
        }
        self.push_tool_view(id);
        self.apply_fence_appearance(id); // locked + backdrop/opacity + quick-hide exclusion
        self.apply_portal_deco(id);
        self.apply_auto_height(id);
        self.arrange_desktop_fence();
    }

    pub(super) fn refresh_all(&mut self) {
        let ids: Vec<FenceId> = self.fences.keys().copied().collect();
        for id in ids {
            let active = self.state.active_tab_of(id);
            if let Some(f) = self.state.fence(active)
                && let Some(w) = self.fences.get(&id)
            {
                // A fence the change did not touch keeps its view: no redraw, and its hover,
                // press and type-ahead stay (asked before `set_tabs`, which may switch tabs).
                let items = self.item_views(f);
                let switching = w.active_fence() != active;
                let unchanged = !switching && w.shows_items(&items);
                if switching {
                    self.end_inputs_before_switch(id, active);
                }
                w.set_tabs(self.tab_views(id), active);
                w.set_group_by_date(f.view.group_by_date);
                if !unchanged {
                    w.set_items(items);
                }
                if switching {
                    // The window shows another fence from here on (a delete of the tab shown,
                    // an undo): its note, clock, rows or page, or none of them for icons.
                    self.push_tool_view(id);
                }
            }
            self.apply_auto_height(id);
        }
        self.sync_hidden_fences();
        self.arrange_desktop_fence();
        // Cut items that were moved away (Explorer pasted them) stop being dimmed.
        let before = self.cut_items.len();
        self.cut_items.retain(|id| self.state.item(*id).is_some());
        if self.cut_items.len() != before {
            self.push_cut_items();
        }
    }

    /// 「调整大小时按整行整列对齐」 (`snapping.sizeToCells`, Fences' "sized to even
    /// multiples of icons"): the width becomes whole icon columns and a fixed height whole rows.
    /// Interactive resizing snaps in WM_SIZING; this applies the same rule to the explicit
    /// changes of the cell size (icon size, spacing, layout, label lines). Other sizes still
    /// show whole icons (the columns share the rest, the rows leave it empty), so loading, DPI
    /// changes, tabs and switching the setting on keep the saved rectangle. Off, sizes are free.
    pub(super) fn apply_cell_snap(&mut self, id: FenceId) {
        if self.snap_held {
            return;
        }
        let id = self.state.host_of(id);
        let Some(f) = self.state.fence(id).cloned() else {
            return;
        };
        let Some(w) = self.fences.get(&id) else {
            return;
        };
        if w.is_desktop_arranged() {
            return;
        }
        let scale = monitors::dpi_for_window(w.hwnd()).max(96) as f32 / 96.0;
        let Some(steps) = self.grid_steps(id, scale) else {
            return;
        };
        // A roll in flight owns the window's size for its 167 to 333 ms: rows taken from a
        // passing height would be saved as the expanded height.
        if steps.cells && w.rolling() {
            tracing::info!(%id, "cell snap skipped: a roll is in flight");
            return;
        }
        let r = w.rect();
        // Collapsed to its left tab column, the window is as wide as the column.
        // (A docked one keeps its width: it lies flush with the edge of the screen.)
        if !steps.cells || w.collapsed_expanded_width_px().is_some() || w.dock().is_some() {
            return;
        }
        let mut width = r.right - r.left;
        let mut left = r.left;
        if let Some((cell, pad)) = steps.cols {
            let cols = ((width as f32 - pad) / cell).round().max(1.0);
            width = (pad + cols * cell).round() as i32;
            // Rounding up never pushes a fence past the work-area edge or onto a neighbour:
            // shift it left, else round down.
            let (cx, cy) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
            if let Some(wa) = self.work_area_at(cx, cy)
                && left + width > wa.right
            {
                left = (wa.right - width).max(wa.left);
            }
            let grown = RECT {
                left,
                top: r.top,
                right: left + width,
                bottom: r.bottom,
            };
            let gap = self.gap_px(w.hwnd());
            if width > r.right - r.left
                && self.other_fence_rects(id).iter().any(|o| {
                    crate::layout::clearance::overlaps(&grown, o, gap)
                        && !crate::layout::clearance::overlaps(&r, o, gap)
                })
            {
                left = r.left;
                width = steps.floor_width(r.right - r.left);
            }
        }
        // Rolled fences keep their title-only height; auto-height ones get an exact row count.
        let rolled = w.is_rolled();
        // Open only as far as the fences below leave room (`capped_full_height_px`): the window
        // is as tall as that room and stays so. The rows are counted for the full height, the
        // one that is saved and that the fence opens to again; taken from the window, the room's
        // height would be saved as the fence's own.
        let capped = (!rolled && !f.view.auto_height)
            .then(|| w.capped_full_height_px())
            .flatten();
        let full = capped
            .map(|h| {
                let rows = ((h as f32 - steps.fixed) / steps.row).round().max(1.0);
                (steps.fixed + rows * steps.row).round() as i32
            })
            // Whole rows that come out no taller than the window: the usual way below.
            .filter(|&h| h > r.bottom - r.top);
        let mut bottom = r.bottom;
        if !rolled && !f.view.auto_height && full.is_none() {
            let h = (r.bottom - r.top) as f32;
            let rows = ((h - steps.fixed) / steps.row).round().max(1.0);
            // A fence that grows downward stops at the fence below, one that grows upward (its
            // title row at the bottom) at the fence above.
            let limit = self
                .growth_limit_below(id, &r)
                .or_else(|| self.growth_limit_above(id, &r));
            let h = (steps.fixed + rows * steps.row).round() as i32;
            bottom = r.top + steps.height_up_to(h, &r, limit, w.row_at_bottom());
        }
        if (left, width, bottom) == (r.left, r.right - r.left, r.bottom)
            && full.is_none_or(|h| Some(h) == capped)
        {
            return;
        }
        // A fence whose title row is at its bottom keeps that edge: the rows come and go at
        // the top.
        let (top, bottom) = if w.row_at_bottom() {
            (r.bottom - (bottom - r.top), r.bottom)
        } else {
            (r.top, bottom)
        };
        let rect = RECT {
            left,
            top,
            right: left + width,
            bottom,
        };
        w.set_bounds(rect);
        let expanded = if rolled {
            w.expanded_height_px()
        } else if let Some(h) = full {
            tracing::debug!(
                %id,
                window_h = rect.bottom - rect.top,
                full_h = h,
                "cell snap: held short by the fences below, whole rows for the full height only"
            );
            w.set_expanded_height_px(h);
            h
        } else {
            let h = rect.bottom - rect.top;
            w.apply_height(h, false);
            h
        };
        self.record_bounds(id, rect, rolled, expanded, "cell snap");
        self.schedule_save();
    }

    /// 像桌面一样排列 (`Fence::desktop_layout`): hands each loose area (「桌面」, and the fence
    /// of another monitor's loose icons, feedback #283) the work area of its monitor and the
    /// other fences' rects; it lays its icons out down the columns around them and lies under
    /// every other fence. One area per monitor, 「桌面」 first: a second one there shows as a
    /// fence, as all do while 「桌面」 is a fence. Called whenever a fence moves, resizes, comes
    /// or goes, and when the items change.
    pub(super) fn arrange_desktop_fence(&mut self) {
        let areas = self.state.loose_areas();
        let (mut spread, mut monitors): (Vec<FenceId>, Vec<(i32, i32)>) = Default::default();
        let mut plain = Vec::new();
        let mut all: Vec<_> = (self.state.fences().iter())
            .filter(|f| f.is_loose_area())
            .collect();
        all.sort_by_key(|f| f.kind != FenceKind::Inbox);
        for f in all {
            // One of another virtual desktop stays as it is until that desktop shows.
            let Some(w) = self
                .fences
                .get(&f.id)
                .filter(|_| self.on_current_desktop(f.id))
            else {
                continue;
            };
            let r = w.rect();
            let monitor = self
                .work_area_at((r.left + r.right) / 2, (r.top + r.bottom) / 2)
                .map(|wa| (wa.left, wa.top));
            // A 「桌面」 that holds tabs stays a fence (its tab strip has nowhere to go).
            let on = areas.contains(&f.id) && self.state.tabs_of(f.id).len() <= 1;
            match monitor.filter(|m| on && !monitors.contains(m)) {
                Some(m) => {
                    spread.push(f.id);
                    monitors.push(m);
                }
                None => plain.push(f.id),
            }
        }
        for id in plain {
            let Some(w) = self.fences.get(&id).filter(|w| w.is_desktop_arranged()) else {
                continue;
            };
            w.set_desktop_area(None);
            // Back where the fence was before (its saved rect was kept meanwhile), out of the
            // way of fences moved there since.
            if let Some(f) = self.state.fence(id).cloned() {
                self.place_from_state(&f);
                self.move_out_of_overlap(id);
            }
        }
        for id in &spread {
            self.arrange_loose_area(*id, &spread);
        }
        if let Some(a) = self.anchor.borrow_mut().as_mut() {
            a.lower_desktop_fence();
        }
    }

    /// [`Self::arrange_desktop_fence`] for one loose area; `spread`: all of them.
    fn arrange_loose_area(&mut self, id: FenceId, spread: &[FenceId]) {
        let Some(w) = self.fences.get(&id) else {
            return;
        };
        let r = w.rect();
        let Some(wa) = self.work_area_at((r.left + r.right) / 2, (r.top + r.bottom) / 2) else {
            return;
        };
        let work = RECT {
            left: wa.left,
            top: wa.top,
            right: wa.right,
            bottom: wa.bottom,
        };
        // Where the other fences rest: one hover-peeking open over the icons does not move them.
        // Windows not shown yet count too (startup creates them hidden), so the first arrange
        // is already the right one; a fence with no window (为空时自动隐藏) takes no cells, nor
        // one of another virtual desktop.
        // A fence that only a hover expansion pushed out of its way counts where it rests as
        // well: it is back there in a moment. Counted where the push left it, the icons it
        // passed over went to other cells, and with 自由摆放 they stayed there for good, for a
        // pointer that had only rested on a title.
        let pushed = self.ctx.behavior.pushed.borrow().clone();
        let peeks = |h: &HWND| {
            self.fences
                .values()
                .any(|w| w.hwnd() == *h && w.hover_expanded())
        };
        let by_a_peek = |p: &crate::fence_window::Pushed| {
            p.by.iter().any(peeks)
                && p.by
                    .iter()
                    .all(|h| peeks(h) || pushed.iter().any(|q| q.hwnd == *h))
        };
        let mut kept = 0;
        let covered: Vec<RECT> = self
            .fences
            .iter()
            .filter(|(fid, _)| !spread.contains(fid) && self.on_current_desktop(**fid))
            // A docked fence opens over the icons, and its strip lies in the margin of the first
            // or last column: counted, it would send them to other cells for good.
            .filter(|(_, o)| o.dock().is_none())
            .map(|(_, o)| {
                let r = o.resting_rect();
                let hwnd = o.hwnd();
                match pushed.iter().find(|p| p.is_at(hwnd, &r) && by_a_peek(p)) {
                    Some(p) => {
                        kept += 1;
                        RECT {
                            top: r.top - p.dy,
                            bottom: r.bottom - p.dy,
                            ..r
                        }
                    }
                    None => r,
                }
            })
            .collect();
        if kept > 0 {
            tracing::debug!(
                fences = kept,
                "desktop icons keep their cells under fences a hover expansion pushed"
            );
        }
        // 自由摆放: the cells the icons were saved at on these monitors (not while a folder
        // opened inside 「桌面」 is shown: its entries stand down the columns).
        let mut free = self
            .state
            .fence(id)
            .filter(|f| f.free_placement && self.state.portal_path(id).is_none())
            .map(|f| f.desktop_cells.clone());
        // None saved yet: the places Windows' own desktop has the icons of 「桌面」 at (#204).
        let windows = match self.state.inbox_id() == Some(id) {
            true => self.windows_places_for(id, &mut free),
            false => None,
        };
        let Some(w) = self.fences.get(&id) else {
            return;
        };
        // The right-click's point, for the area of its monitor.
        let here = |pt: &POINT| {
            pt.x >= work.left && pt.x < work.right && pt.y >= work.top && pt.y < work.bottom
        };
        // A right-click on the desktop a moment ago: its 新建 or 粘贴 put the next new icons
        // under it (#238). Not once the icons lost their saved cells (a sort lines them up
        // again): that click was not for them. An empty 「桌面」 lost none, it had none.
        let had_cells = match free.as_ref().is_some_and(|cells| !cells.is_empty()) {
            true => !self.desktop_had_cells.insert(id),
            false => self.desktop_had_cells.remove(&id),
        };
        if had_cells
            && free.as_ref().is_some_and(|cells| cells.is_empty())
            && self.desktop_menu_at.take_if(|(_, pt)| here(pt)).is_some()
        {
            tracing::debug!("desktop menu's click dropped: the icons are placed anew");
        }
        let menu_at = self
            .desktop_menu_at
            .filter(|(until, pt)| Instant::now() < *until && here(pt))
            .map(|(_, pt)| (pt.x, pt.y));
        w.set_desktop_area(Some(crate::fence_window::DesktopArea {
            work,
            covered,
            free,
            windows,
            menu_at,
        }));
    }

    /// The loose area for icons let go, or made by the desktop's menu, at screen point `pt`
    /// of the bare desktop (feedback #283, #285): 「桌面」 while it is a fence; arranged like
    /// the desktop, the area of that monitor, and on a monitor that has none a new one, a
    /// fence 「桌面 2」 that shows its icons loose there and has no window while it is empty.
    pub(super) fn loose_area_at(&mut self, pt: (i32, i32)) -> Option<FenceId> {
        let inbox = self.state.inbox_id()?;
        let areas = self.state.loose_areas();
        let (Some(wa), false) = (self.work_area_at(pt.0, pt.1), areas.is_empty()) else {
            return Some(inbox);
        };
        let on_wa = |r: RECT| {
            let (x, y) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
            x >= wa.left && x < wa.right && y >= wa.top && y < wa.bottom
        };
        // Where each stands: its window, or the place it is saved at while it has none.
        let here = areas
            .iter()
            .copied()
            .filter(|id| self.on_current_desktop(*id));
        let there = { here }.find(|id| {
            let saved = self.state.fence(*id).map(|f| self.state.fence_px_rect(f));
            let place = (self.fences.get(id).map(|w| w.rect())).or(saved.map(|px| RECT {
                left: px.left,
                top: px.top,
                right: px.right,
                bottom: px.bottom,
            }));
            place.is_some_and(on_wa)
        });
        if there.is_some() {
            return there;
        }
        let title = format!("{} {}", pecofence_core::i18n::text("桌面"), areas.len() + 1);
        let rect = self.place_new_fence(4, 300.0, pt.0, pt.1, None);
        let free = self.state.fence(inbox).is_some_and(|f| f.free_placement);
        let Some(id) = self.state.new_fence(&title, rect) else {
            return Some(inbox);
        };
        // Its icons stand loose like 「桌面」's: the look kept for new fences (新栅栏也用这些设置)
        // is not for them.
        if self.state.config.settings.new_fences.is_some() {
            let view = self.state.fence(inbox).map(|f| f.view.clone());
            if let (Some(view), Some(f)) = (view, self.state.fence_mut(id)) {
                (f.view, f.appearance) = (view, None);
            }
        }
        self.state.set_desktop_layout(id, true);
        self.state.set_free_placement(id, free);
        self.state.set_hide_when_empty(id, true);
        tracing::info!(%id, title, ?pt, monitor = ?(wa.left, wa.top), "a loose area for that monitor's desktop icons");
        Some(id)
    }

    pub(super) fn apply_auto_height(&mut self, id: FenceId) {
        self.fit_auto_height(id, false);
    }

    /// The icons of an auto-height fence made room for dragged icons of another fence, or that
    /// room closed (`DropRoomResized`): the window follows, and nothing is recorded or saved.
    /// The height with a room is a look during a drag. The fence's size stays the one it had,
    /// until a drop into the room makes that height its own (`drop_room_height`).
    pub(super) fn follow_drop_room(&mut self, id: FenceId) {
        self.fit_auto_height(id, true);
    }

    /// `room`: for `follow_drop_room`; else the fence's own height, recorded and saved.
    fn fit_auto_height(&mut self, id: FenceId, room: bool) {
        let id = self.state.host_of(id);
        let Some(w) = self.fences.get(&id) else {
            return;
        };
        // The icons stand apart for a drag: the height is the room's business until it closes
        // or the dragged icons land (`follow_drop_room`).
        if !room && w.has_drop_room() {
            tracing::debug!(fence = %id, "auto height waits: the icons make room for a drag");
            return;
        }
        // Filtered by typing: the fence keeps its height for that while. It would shrink and grow
        // at every letter, and the fences below with it.
        if !room
            && self
                .typed_filter
                .is_some_and(|f| self.state.host_of(f) == id)
        {
            tracing::debug!(fence = %id, "auto height waits: the fence is filtered by typing");
            return;
        }
        // Another layout is being shown (a display change, a snapshot restore, an import): the
        // window still stands where the old one had it, or is on its way to its new place, and
        // a rect saved now would go into the new layout. A fence put on the other monitor went
        // back to where the one-monitor layout had it every time that monitor came back
        // (feedback #194); a restored fence stayed where it had been moved. It is fitted once
        // placed, and at the end of a glide: the bounds a restore's glide reports
        // (`FenceBoundsChanged`), `GlideEnded` after a display change's.
        if self.placing_layout || w.move_pending() {
            tracing::debug!(fence = %id, syncing = self.placing_layout, "auto height waits: the fence is not at its new place yet");
            return;
        }
        // A zoomed fence shows its items at another scale for a moment (`fence_window/zoom.rs`):
        // its height is measured again on the next pass after the zoom, never at the zoom's.
        if w.zoom_busy() {
            tracing::debug!(fence = %id, "auto height waits: the fence is zoomed");
            return;
        }
        // A rolled fence follows its tabs: collapsed to the left tab column, or back to a title
        // row at its expanded width.
        if let Some(rect) = w.settle_rolled_size() {
            let expanded = w.expanded_height_px();
            self.record_bounds(id, rect, true, expanded, "rolled size");
            if self.docked_at(id).is_some() {
                self.arrange_strips();
            }
            self.schedule_save();
        }
        let Some(w) = self.fences.get(&id) else {
            return;
        };
        // A fence without auto height still grows once to show a new left tab column (taken
        // on every pass, so a request left by an auto-height fence does not fire later).
        let rail = w.take_rail_growth_px();
        let Some(mut h) = w.auto_height_px().or(rail) else {
            return;
        };
        let r = w.rect();
        // With pushNeighbors on the fences below make room, as for 适应内容大小 (feedback #208:
        // a tab with more icons stopped at the fence below); off, growing stops short of it and
        // the rest of the items scroll. One whose title row is at its bottom keeps that edge
        // and stops short of a fence above instead (while it is expanded, the push pass has
        // lifted those out of its way already).
        let push = self.pushes_now(id);
        if !push && let Some(limit) = self.growth_limit_below(id, &r) {
            h = h.min(limit.max(r.bottom) - r.top);
        }
        if let Some(limit) = self.growth_limit_above(id, &r) {
            h = h.min(r.bottom - limit.min(r.top));
        }
        // The height it has, or the one its height animation ends at: a room for dragged icons
        // that opens and closes within one frame asks for the old height while the window
        // still has it, and the animation towards the room's height would go on.
        let heading = (w.animation_end_height_px()).map_or(r.bottom - r.top, |(end, _)| end);
        if room {
            let open = w.has_drop_room();
            self.drop_room_height = open.then_some(id);
            tracing::debug!(
                fence = %id,
                open,
                from = heading,
                to = h,
                "auto height follows a room for dragged icons: the window only, nothing is saved"
            );
            if heading != h {
                w.apply_height(h, true);
            }
            return;
        }
        // The window took this height for a room and the dragged icons landed in it: it is
        // the fence's own height now, and was never recorded.
        let unrecorded = self.drop_room_height == Some(id);
        if unrecorded {
            self.drop_room_height = None;
        }
        if heading == h && !unrecorded {
            return;
        }
        // is_rolled() = rolled_up || peeking: during a hover peek this keeps f.rolled_up = true
        // (only the expanded height is recorded), so an auto-height pass can never persist a
        // transient peek as "expanded".
        let rolled = w.is_rolled();
        let rect = if heading == h {
            r
        } else {
            w.apply_height(h, true)
        };
        self.record_bounds(id, rect, rolled, h, "auto height");
        self.schedule_save();
    }

    pub(super) fn on_display_changed(&mut self) {
        self.end_peek_now();
        let before: HashMap<FenceId, RECT> =
            self.fences.iter().map(|(id, w)| (*id, w.rect())).collect();
        let from_layout = self.state.layout;
        let fresh = work_areas();
        // The same monitors at the same places and scales: only a work area moved (the taskbar
        // hid itself or came back).
        let same_monitors = fresh.len() == self.state.work_areas.len()
            && fresh.iter().zip(&self.state.work_areas).all(|(a, b)| {
                a.device_path == b.device_path
                    && a.dpi == b.dpi
                    && (a.mon_left, a.mon_top, a.mon_right, a.mon_bottom)
                        == (b.mon_left, b.mon_top, b.mon_right, b.mon_bottom)
            });
        self.state.work_areas = fresh;
        let layouts = self.state.config.layouts.len();
        self.state.ensure_layout();
        log_monitors(&self.state.work_areas);
        tracing::info!(
            monitors = self.state.work_areas.len(),
            new_setup = self.state.config.layouts.len() > layouts,
            layout = self.state.layout,
            from_layout,
            fences_to_place = self.state.unplaced.len(),
            "display changed"
        );
        let unplaced = self.state.unplaced.clone();
        // The rooms the push pass kept for the fences (`Behavior::expand_room`) are the old
        // screen's. Auto height below fitted a fence to the room it had there: back from a
        // smaller screen, where another fence stood under it, an auto-height fence was saved
        // shorter than its rows (2560 x 1440 at 125 % to 1280 x 800 and back: 255 px for 307;
        // found with GitHub #340). Without one a fence has the work area, as at a start; the
        // pass at the end (`settle_unplaced`) keeps the rooms of these places.
        self.ctx.behavior.expand_room.borrow_mut().clear();
        // A different monitor set may select a different layout: sync windows first. Their
        // auto height waits for their new places (see `apply_auto_height`).
        self.placing_layout = true;
        self.docking.clear();
        self.sync_fence_windows();
        self.placing_layout = false;
        // 允许栅栏重叠: this layout's own stack.
        if self.restore_window_order()
            && let Some(a) = self.anchor.borrow_mut().as_mut()
        {
            a.reanchor("layout's window order");
        }
        // Fences that only move (the taskbar hid itself or came back) glide to their new places
        // once all of them are placed, instead of jumping. Not on other monitors or at another
        // resolution, nor while a push holds: the push pass below reads where the windows stand.
        // Windows had put the fences of a monitor that went away onto the ones of the other,
        // those were pushed out of the way for that moment, and one was saved at a new place.
        let glide = same_monitors && self.ctx.behavior.pushed.borrow().is_empty();
        for w in self.fences.values() {
            w.defer_moves(glide);
        }
        for fence in self.state.fences().to_vec() {
            if self.fences.contains_key(&fence.id) {
                // State, not the window: sync_fence_windows has just made the window agree, and
                // a fence rolled in the old layout but expanded in the new one needs px.height().
                self.place_from_state(&fence);
            }
        }
        // Now at their new places and scales, the fences with auto height fit their items
        // there (one only gliding to its place keeps the height these monitors saved).
        for id in self.fences.keys().copied().collect::<Vec<_>>() {
            self.apply_auto_height(id);
        }
        // Fences new to these monitors (or whose monitor is gone) move out of the others' way;
        // the rest stay where this layout saved them. Then, as at startup, no two stay on top of
        // each other (a layout saved with an overlap by an older version gets pulled apart too).
        self.settle_unplaced(true);
        self.log_placement(&before, &unplaced, from_layout);
        for w in self.fences.values() {
            w.repaint_shadow();
        }
        // Wallpaper regions moved with the monitors: rebuild the backdrops unconditionally.
        // With the same monitors the wallpaper behind the fences is the one they have: built
        // again (0.15 s without a graphics card) it would only hold the fences back before
        // they glide; each one takes its new part of it as it moves.
        tracing::debug!(same_monitors, "display change: backdrops");
        self.refresh_visuals(!same_monitors);
        // 像桌面一样排列: the new work area (and the fences placed again on it).
        self.arrange_desktop_fence();
        // Everything above has read the new places: now the windows travel there.
        for w in self.fences.values() {
            w.defer_moves(false);
        }
    }

    /// One line per fence after a display change: where its window was (`from`), where the
    /// layout has it (`want`), where its window is now (`to`: a WM_DPICHANGED during the move
    /// may have resized it), its monitor and why it is there: the spot it has (its monitor is
    /// as it was), the spot these monitors saved (giving way where a fence that stayed stands
    /// there now), the same layout as before, or no spot here (kept from the other layout,
    /// then moved out of the others' way).
    fn log_placement(
        &mut self,
        before: &HashMap<FenceId, RECT>,
        unplaced: &[FenceId],
        from_layout: usize,
    ) {
        let edges = |r: RECT| (r.left, r.top, r.right, r.bottom);
        let mut summary = DisplayChangeSummary {
            monitors: self.state.work_areas.len(),
            layout: self.state.layout,
            ..DisplayChangeSummary::default()
        };
        for fence in self.state.host_fences() {
            let Some(w) = self.fences.get(&fence.id) else {
                continue;
            };
            let to = w.rect();
            let want = self.state.fence_px_rect(&fence);
            let from = before.get(&fence.id).copied();
            let (cx, cy) = ((to.left + to.right) / 2, (to.top + to.bottom) / 2);
            let monitor = self.state.work_areas.iter().position(|a| {
                cx >= a.mon_left && cx < a.mon_right && cy >= a.mon_top && cy < a.mon_bottom
            });
            let dpi = monitor.map(|i| self.state.work_areas[i].dpi);
            let reason = if self.state.stayed.contains(&fence.id) {
                "its monitor is as it was"
            } else if self.state.gives_way.contains(&fence.id) {
                "saved for these monitors, gives way to the fences that stayed"
            } else if unplaced.contains(&fence.id) {
                "no spot on these monitors"
            } else if from_layout == self.state.layout {
                "same layout"
            } else {
                "saved for these monitors"
            };
            summary.placed += 1;
            if from != Some(to) {
                summary.moved += 1;
            }
            tracing::info!(
                id = %fence.id,
                from = ?from.map(edges),
                want = ?(want.left, want.top, want.right, want.bottom),
                to = ?edges(to),
                // Rolled up, the window is the title row of `want`; arranged like the desktop,
                // it covers the monitor's icon columns instead.
                rolled = w.is_rolled(),
                desktop_layout = w.is_desktop_arranged(),
                monitor,
                dpi,
                reason,
                "fence placed on display change"
            );
        }
        self.last_display_change = Some((Instant::now(), summary));
    }

    /// 「显示/隐藏所有栅栏」 from the tray menu, a command or the CLI; `reason` names which.
    pub fn toggle_all_fences(&mut self, reason: &'static str) {
        // 「显示所有栅栏」 while 「临时显示 Windows 桌面」 is on ends it (the icons go again).
        if self.windows_desktop {
            self.set_windows_desktop(false, "fences shown");
            return;
        }
        self.end_peek_now();
        self.end_rename_before_hide(reason);
        if let Some(a) = self.anchor.borrow_mut().as_mut() {
            a.toggle_fences_hidden_by(reason);
        }
    }

    /// The fences are about to hide by a menu, a shortcut or the command line (no click took
    /// the keyboard away): an open name box of an icon or a fence ends first and keeps what
    /// was typed, as a click elsewhere ends it, and the filter box closes. The box stayed alone on the wallpaper where
    /// the icon had been, and Enter there still renamed the file.
    pub(super) fn end_rename_before_hide(&mut self, reason: &'static str) {
        let hidden = self
            .anchor
            .borrow()
            .as_ref()
            .is_some_and(|a| a.fences_hidden());
        if !hidden && crate::rename::active_target().is_some() {
            tracing::debug!(reason, "the fences hide: the open name box ends first");
            crate::rename::end_active(true);
            crate::rename::close_leaving();
        }
        if !hidden {
            crate::filter_box::close();
        }
    }

    /// Human label for a monitor: "显示器 1 (2560×1440)".
    pub(super) fn monitor_labels(&self) -> Vec<(String, String)> {
        self.state
            .work_areas
            .iter()
            .enumerate()
            .map(|(i, w)| {
                (
                    w.device_path.clone(),
                    pecofence_core::i18n::format(
                        "显示器 {0} ({1}×{2})",
                        &[
                            format!("{}", i + 1),
                            format!("{}", w.mon_right - w.mon_left),
                            format!("{}", w.mon_bottom - w.mon_top),
                        ],
                    ),
                )
            })
            .collect()
    }

    pub(super) fn swap_monitors(&mut self, a: &str, b: &str) {
        let n = self.state.swap_monitors(a, b);
        if n == 0 {
            self.settings_toast(pecofence_core::i18n::text("这两个显示器上没有栅栏"));
            return;
        }
        self.end_peek_now();
        self.relayout_from_state();
        self.schedule_save();
        self.settings_toast(&pecofence_core::i18n::format(
            "已在两个显示器之间交换 {0} 个栅栏",
            &[n.to_string()],
        ));
    }

    /// Puts `fence`'s window where the state has it: the saved rect, and rolled up its title row
    /// at the saved end of it, ready to open to its full height. The window takes the saved roll
    /// state and height at once, ending a roll or hover expansion still running toward the other
    /// state: one finishing later would roll the fence back up and record that, as after a
    /// `fence roll` just before a snapshot restore (feedback #76).
    pub(super) fn place_from_state(&self, fence: &pecofence_core::Fence) {
        let Some(w) = self.fences.get(&fence.id) else {
            return;
        };
        let px = self.state.fence_px_rect(fence);
        let rect = RECT {
            left: px.left,
            top: px.top,
            right: px.right,
            bottom: px.bottom,
        };
        w.set_row_at_bottom(fence.bottom_anchored);
        w.set_compact_align(fence.geometry.anchor.horizontal());
        w.restore_geometry(rect, fence.rolled_up, self.state.fence_expanded_px(fence));
    }

    /// A restore or an import: a fence that only moved (open before and after, the
    /// same size) travels to its saved place (`FenceWindow::glide_to`, 167 ms decelerate)
    /// instead of jumping there, as the fences that come back fade in and the ones that go
    /// fade out. False: the caller places it at once (animations off, rolled up, another
    /// size, hidden, or already there).
    fn glide_from_state(&self, fence: &pecofence_core::Fence) -> bool {
        let Some(w) = self.fences.get(&fence.id) else {
            return false;
        };
        if fence.rolled_up || w.is_rolled() || w.is_desktop_arranged() || fence.dock.is_some() {
            return false;
        }
        let px = self.state.fence_px_rect(fence);
        let to = RECT {
            left: px.left,
            top: px.top,
            right: px.right,
            bottom: px.bottom,
        };
        w.set_row_at_bottom(fence.bottom_anchored);
        w.set_compact_align(fence.geometry.anchor.horizontal());
        let glides = w.glide_to(to);
        if glides {
            tracing::debug!(fence = %fence.id, "restored fence glides to its saved place");
        }
        glides
    }

    /// Re-applies every fence's saved geometry to its window (after a swap / restore / import).
    pub(super) fn relayout_from_state(&mut self) {
        self.relayout(false);
    }

    /// [`Self::relayout_from_state`] for a snapshot restore or an import, which the
    /// user watches: the fences that only moved glide to their places (`glide_from_state`).
    pub(super) fn relayout_from_state_gliding(&mut self) {
        self.relayout(true);
    }

    fn relayout(&mut self, glide: bool) {
        self.clear_undo("layout replaced");
        self.state.ensure_layout();
        // Restored or imported fences may name virtual desktops that are gone.
        self.follow_desktops_after("fences replaced");
        // The windows still stand where the layout before had them: auto height waits until
        // each is placed below (see `apply_auto_height`).
        self.placing_layout = true;
        self.docking.clear();
        self.resync_windows();
        self.placing_layout = false;
        for fence in self.state.host_fences() {
            if self.fences.contains_key(&fence.id) && !(glide && self.glide_from_state(&fence)) {
                self.place_from_state(&fence);
            }
            self.apply_fence_view(fence.id);
        }
        self.settle_unplaced(false);
        self.refresh_all();
        // Smart fences of an imported file, a snapshot or another monitor layout search now.
        self.run_all_smart("layout replaced");
        self.push_settings_state();
    }

    pub(super) fn fence_of_hwnd(&self, hwnd: HWND) -> Option<FenceId> {
        self.fences
            .iter()
            .find(|(_, w)| w.hwnd() == hwnd)
            .map(|(id, _)| *id)
    }

    /// 「悬停展开时显示在窗口前面」 of the fence in `hwnd` applies now: the option is on, rolled
    /// fences open by a hover (not by a click), and the pointer's hover opened this one. Any
    /// rolled fence, wherever it stands: until 0.5.6 only one docked at the top of the screen.
    pub(super) fn can_raise_hover_front(&self, hwnd: HWND) -> bool {
        let roll_up = &self.state.config.settings.roll_up;
        roll_up.hover_peek
            && !roll_up.click_to_expand
            && self.fences.iter().any(|(id, window)| {
                window.hwnd() == hwnd
                    && self.state.fence(*id).is_some_and(|f| f.raise_on_hover)
                    // (A file dragged to the edge of the screen opens a docked fence there.)
                    && (window.hover_expanded_by_pointer()
                        || window.dock().is_some() && window.hover_expanded())
            })
    }

    /// The view button of `fence`'s title row (GitHub #310): icons become a list, a list or
    /// details become icons; the button never selects 详细信息. The same change as the fence
    /// menu's 视图 rows and the settings page make.
    pub(super) fn toggle_view(&mut self, fence: FenceId) {
        let Some(f) = self.state.fence(fence) else {
            return;
        };
        let to = crate::fence_window::view_after_click(f.view.layout);
        let _ = self.apply_fence_prop(fence, super::fence_options::FenceProp::Layout(to));
        // An open settings page shows the fence's view too.
        self.push_settings_state();
    }

    /// Shows `fence`'s grid (icon size, label lines, spacing, alignment, layout) in its window,
    /// when it is the tab on show.
    pub(super) fn show_grid(&self, fence: FenceId) {
        if let Some(w) = self.window_for(fence)
            && w.active_fence() == fence
            && let Some(f) = self.state.fence(fence)
        {
            w.set_grid(GridSpec::of(&f.view));
        }
    }

    /// Menu, Ctrl+wheel, settings page and CLI: one place that changes a fence's icon size and
    /// everything derived from it (window redraw, cell snap, height fit, auto height, save).
    /// Back at the size it started from, the fence gets the height it had then (not the fitted
    /// one), so larger and back again leaves it as it was, unless the user sized it meanwhile.
    pub(super) fn apply_icon_size(&mut self, fence: FenceId, size: u32) {
        let host = self.state.host_of(fence);
        let scrolled = self.fence_scrolls(fence);
        let old_size = self.state.fence(fence).map(|f| f.view.icon_size);
        let rest_h = self
            .fences
            .get(&host)
            .filter(|w| !w.is_rolled())
            .map(|w| w.expanded_height_px());
        // Sized by hand since the last step: its height is the user's now.
        if self
            .icon_size_heights
            .get(&host)
            .is_some_and(|&(_, _, _, applied)| rest_h != Some(applied))
        {
            self.icon_size_heights.remove(&host);
        }
        // (A tool has no rows to come back to: asked of the fence the window shows, as the
        // host may be a tool whose window shows a tab of icons.)
        let shows_tool =
            (self.state.fence(self.state.active_tab_of(host))).is_some_and(|f| f.tool.is_some());
        let fits =
            self.state.fence(host).is_some_and(|f| !f.view.auto_height) && !shows_tool && !scrolled;
        if let (true, Some(old_size), Some(h)) = (fits, old_size, rest_h)
            && old_size != size
            && !self.icon_size_heights.contains_key(&host)
        {
            self.icon_size_heights.insert(host, (fence, old_size, h, h));
        }
        self.state.set_icon_size(fence, size);
        self.show_grid(fence);
        // The old size's extractions still queued would delay the new size's.
        self.drop_unneeded_icon_requests();
        self.apply_cell_snap(fence);
        match self.icon_size_heights.get(&host).copied() {
            Some((tab, start, h, _)) if tab == fence && start == size => {
                self.icon_size_heights.remove(&host);
                if let Some(w) = self.fences.get(&host).filter(|w| !w.is_rolled()) {
                    let rect = w.apply_height(h, true);
                    tracing::info!(%fence, size, h, "icon size back where it started: so is the height");
                    self.record_bounds(host, rect, false, h, "icon size back");
                }
            }
            _ => {
                self.fit_height_after_cells(fence, scrolled);
            }
        }
        // The height this step left, which the next step expects to find.
        if let Some(applied) = self.fences.get(&host).map(|w| w.expanded_height_px())
            && let Some(e) = self.icon_size_heights.get_mut(&host)
        {
            e.3 = applied;
        }
        self.apply_auto_height(fence);
        // The grid chose the scroll place for the height the fence had; it has another now.
        if let Some(w) = self.window_for(fence)
            && w.active_fence() == fence
        {
            w.keep_selection_in_view();
        }
        self.schedule_save();
    }

    /// Ctrl+wheel: 32 → 48 → 64 → 96, stopping at the ends. A size between them (from the
    /// settings slider or the CLI) steps to the next preset. See `ctrl_wheel_resizes` for a
    /// locked fence.
    pub(super) fn step_icon_size(&mut self, fence: FenceId, larger: bool) {
        let host = self.state.host_of(fence);
        let arranged = self
            .fences
            .get(&host)
            .is_some_and(|w| w.is_desktop_arranged());
        let locked = self.state.fence(host).is_some_and(|h| h.locked);
        if !ctrl_wheel_resizes(locked, arranged) {
            return;
        }
        let Some(cur) = self.state.fence(fence).map(|f| f.view.icon_size) else {
            return;
        };
        if let Some(next) = crate::layout::step_icon_preset(cur, larger) {
            self.apply_icon_size(fence, next);
            self.push_settings_state();
        }
    }

    pub(super) fn begin_rename(&mut self, fence: FenceId) {
        self.open_strip_now(fence);
        // Inline rename lands with the FocusSession task; until then use the tray notification
        // to explain. Kept as a queue command so the UI is already wired.
        if let Some(w) = self.window_for(fence) {
            w.set_title_renaming(true);
            crate::rename::begin_inline_rename(
                w.hwnd(),
                fence,
                self.state
                    .fence(fence)
                    .map(|f| f.title.clone())
                    .unwrap_or_default(),
                w.rail_row_screen_rect(fence),
                w.title_text_place(fence),
                self.queue.clone(),
                w.box_look(self.theme_mode),
            );
        }
    }

    /// "快速添加" from the settings page: a template's fence beside the inbox plus its rule,
    /// applied to the desktop right away. A template added before just gets shown.
    pub(super) fn add_template(&mut self, template: pecofence_core::rules::Template) {
        // The inbox may be a tab: its window is the host's.
        let inbox = self.state.inbox_id().map(|id| self.state.host_of(id));
        let centre = |r: RECT| ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
        let (x, y) = inbox
            .and_then(|id| self.fences.get(&id))
            .map(|w| centre(w.rect()))
            .or_else(|| {
                self.state
                    .work_areas
                    .first()
                    .map(|w| ((w.left + w.right) / 2, (w.top + w.bottom) / 2))
            })
            .unwrap_or((0, 0));
        if self.state.fence_limit_reached() {
            self.settings_toast(&fence_limit_text());
            return;
        }
        let rect = self.place_new_fence(3, 200.0, x, y, inbox);
        match self.state.add_template(template, rect) {
            Ok(id) => {
                self.resync_windows();
                if let Some(w) = self.fences.get(&id) {
                    w.show(true);
                }
                let (moved, _) = self.apply_rules_now();
                self.push_settings_state();
                self.settings_toast(&pecofence_core::i18n::format(
                    "已添加“{0}”，整理了 {1} 个项目",
                    &[template.title(), moved.to_string()],
                ));
            }
            Err(existing) => {
                self.settings_toast(&pecofence_core::i18n::format(
                    "“{0}”已存在",
                    &[template.title()],
                ));
                if let Some(id) = existing {
                    self.post_show_fence(id);
                }
            }
        }
    }

    /// Creates a virtual fence at `rect` (physical px); `title` defaults to the localized
    /// "新栅栏". Returns the new id (None when there is no monitor to place it on).
    pub(super) fn create_fence_at(&mut self, rect: RECT, title: Option<&str>) -> Option<FenceId> {
        let title = title
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| pecofence_core::i18n::text("新栅栏"));
        if !self.fence_room_or_notice() {
            return None;
        }
        let id = self.state.new_fence(title, rect)?;
        self.resync_windows();
        self.show_new_fence(id);
        self.schedule_save();
        Some(id)
    }

    /// 「桌面」's "+N" mark was clicked: the icons that found no cell on the screen go into a new
    /// fence at the bottom right of that screen, together with the icons the new fence stands
    /// on (they would find no cell either). One Ctrl+Z puts them all back and takes the fence
    /// away; the fence's name box opens as for any new fence.
    pub(super) fn spill_to_new_fence(&mut self, items: Vec<ItemId>) {
        // The loose area whose mark it was: the one that holds these icons.
        let first = items.first().copied();
        let holds =
            (self.state.fences().iter()).find(|f| first.is_some_and(|i| f.contains_item(i)));
        let area = holds.map(|f| f.id);
        let Some(inbox) = area.or(self.state.inbox_id()) else {
            return;
        };
        let Some(r) = self.fences.get(&inbox).map(|w| w.rect()) else {
            return;
        };
        let Some(wa) = self.work_area_at((r.left + r.right) / 2, (r.top + r.bottom) / 2) else {
            return;
        };
        if items.is_empty() {
            return;
        }
        let rect = self.place_new_fence(4, 300.0, wa.right - 1, wa.bottom - 1, None);
        let Some(id) = self.create_fence_at(rect, None) else {
            return;
        };
        let asked = items.len();
        let mut taken = items;
        let mut moved = self.move_items_unrecorded(&taken, id);
        // The cells under the new fence are gone: the icons that stood there are left out now.
        self.arrange_desktop_fence();
        let under = self
            .fences
            .get(&inbox)
            .map(|w| w.left_out_items())
            .unwrap_or_default();
        if !under.is_empty() {
            moved += self.move_items_unrecorded(&under, id);
            taken.extend(under.iter().copied());
            self.arrange_desktop_fence();
        }
        tracing::info!(
            fence = %id,
            asked,
            under = under.len(),
            moved,
            ?rect,
            "icons without a cell on the desktop put into a new fence"
        );
        self.note_spill_fence_for_undo(id, taken);
        let after_fade = self
            .fences
            .get(&id)
            .is_some_and(|w| w.rename_after_fade_in());
        if !after_fade {
            self.begin_rename(id);
        }
        self.schedule_save();
    }

    /// A fence made from a menu: its title opens for editing, as Explorer's 新建文件夹 does.
    pub(super) fn create_fence_with_rename(&mut self, rect: RECT) {
        if let Some(id) = self.create_fence_at(rect, None) {
            self.note_new_fence_for_undo(id);
            // The name box opens once the fence has faded in (at once without a fade).
            let after_fade = self
                .fences
                .get(&id)
                .is_some_and(|w| w.rename_after_fade_in());
            tracing::debug!(fence = %id, after_fade, "new fence: name box");
            if !after_fade {
                self.begin_rename(id);
            }
            self.offer_roll_tip_after_name(after_fade);
        }
    }

    /// A fence just made has faded in (`Command::BeginFenceRename`): its name box opens if
    /// the user still sees the fence. One that was hidden meanwhile (quick hide, another
    /// virtual desktop) or that another window covers now (a Peek that ended, a window the
    /// user went to) gets none: the box is topmost and would open over whatever is there. The
    /// fence keeps its name; 「重命名」 in its menu edits it later.
    pub(super) fn begin_rename_after_fade(&mut self, fence: FenceId) {
        let seen = self.window_for(fence).is_some_and(|w| w.title_on_screen());
        tracing::info!(%fence, seen, "new fence faded in: name box");
        if seen {
            self.begin_rename(fence);
        }
        self.roll_tip_after_fade();
    }

    /// False (with a tray notice) when the layout already holds `MAX_FENCES`.
    pub(super) fn fence_room_or_notice(&self) -> bool {
        if !self.state.fence_limit_reached() {
            return true;
        }
        tracing::warn!("fence limit reached; new fence refused");
        if let Some(t) = &self.tray {
            t.show_info("PecoFence", &fence_limit_text(), true);
        }
        false
    }

    /// `fence`'s window takes the keyboard (see `Command::FocusFence`). A name box or a note
    /// editor that is open now keeps it: taking the foreground from it would close it. A fence under another
    /// program's window does not take it either (see `fence_in_sight`).
    pub(super) fn give_keyboard(&mut self, fence: FenceId, why: &'static str) {
        if crate::rename::active_target().is_some() {
            tracing::debug!(%fence, why, "keyboard stays with the open name box");
            return;
        }
        if crate::note_edit::is_open() {
            // The click that closed one note's editor opened another's.
            tracing::debug!(%fence, why, "keyboard stays with the open note editor");
            return;
        }
        let Some(w) = self.window_for(fence) else {
            return;
        };
        // A fence of ours on its way out over it is no other program in the way: the window
        // that has just merged into this one fades out where it was dropped. Let go right
        // over the target, it kept the keyboard from it, and the Ctrl+Z that takes the merge
        // back went to Windows' desktop.
        let over = window_over_title(w);
        let leaving = self.dying.iter().any(|d| d.hwnd() == over);
        if over != w.hwnd() && !leaving {
            tracing::debug!(%fence, why, "keyboard stays: another window covers the fence");
            return;
        }
        let mut got = w.take_keyboard();
        // Explorer's desktop has the foreground and this process was not where the last input
        // went (files of another program let go beside the fence: the desktop took the drop),
        // so Windows refuses the plain switch. The foreground is claimed, as after a
        // rectangle drawn on the desktop (`window::claim_foreground`), and the fence takes
        // the keyboard: Delete and F2 then act on what was dropped, as after a drop on the
        // fence itself.
        if !got && self.peek.is_none() && self.desktop_in_front(desktop::foreground_window()) {
            let claimed = window::claim_foreground(w.hwnd());
            got = claimed && w.take_keyboard();
            tracing::info!(%fence, why, claimed, got, "the desktop has the foreground: the fence claims it for the keyboard");
        }
        if leaving {
            tracing::info!(%fence, why, got, "fence takes the keyboard under a fence that is leaving");
        }
        tracing::debug!(%fence, why, got, "fence takes the keyboard");
    }

    /// An icon's name box has closed. `keyboard`: it closed with the keyboard in it (Enter,
    /// Esc), and holds the icon's fence and where the icon is on screen (`item_probe`). That
    /// fence then takes the keyboard, as after a fence's name box (`give_keyboard`), so a
    /// second F2 or the arrow keys go on in it (#184): Windows gives the keyboard back to the
    /// fence only when the fence had it before the box opened. It stays where it is while
    /// another box of ours is open, during a Peek (the dimmer hands the keys to the fences),
    /// and when the fence does not show at the icon: another window covers it there, it
    /// rolled up or was hidden, or another tab is on show.
    /// Then every fence's selection colour follows the window that really is in front: a
    /// fence stays "active" while its name box has the keyboard, and Windows tells it nothing
    /// when the box closes because the user went elsewhere.
    pub(super) fn after_item_name_box(
        &mut self,
        keyboard: Option<(FenceId, Option<(i32, i32)>)>,
        why: &'static str,
    ) {
        if let Some((fence, probe)) = keyboard
            && let Some(w) = self.window_for(fence)
        {
            let stays = if crate::rename::active_target().is_some() {
                Some("another name box is open")
            } else if crate::note_edit::is_open() {
                Some("a note editor is open")
            } else if crate::filter_box::active_fence().is_some() {
                Some("a filter box is open")
            } else if self.peek.is_some() {
                Some("a Peek is on")
            } else if !probe.is_some_and(|(x, y)| {
                desktop::root_ancestor(desktop::window_from_point(x, y)) == w.hwnd()
            }) {
                Some("the fence does not show at the icon")
            } else {
                None
            };
            match stays {
                Some(reason) => {
                    tracing::debug!(%fence, why, reason, "keyboard stays after an icon's name box")
                }
                None => {
                    let got = w.take_keyboard();
                    tracing::debug!(%fence, why, got, "fence takes the keyboard after an icon's name box");
                }
            }
        }
        self.reconcile_fence_activation();
    }

    /// The middle of what shows of `item`'s cell in `fence`'s window (screen px), where
    /// `after_item_name_box` looks for the fence. The middle of the title row, where
    /// `fence_in_sight` looks, is no part of 「桌面」 arranged like the desktop: its window is
    /// cut to its icons' cells.
    pub(super) fn item_probe(&self, fence: FenceId, item: ItemId) -> Option<(i32, i32)> {
        let w = self.window_for(fence)?;
        visible_cell_probe(w.item_cell_rect(item)?, w.rect())
    }

    /// The fence window nearest to `gone` (the rect of a window that was just deleted) takes
    /// the keyboard, so the Ctrl+Z the delete notice suggests reaches PecoFence at once
    /// instead of the taskbar or the desktop. 「桌面」 arranged like the desktop spans the
    /// screen, so it comes after every fence with a plate.
    pub(super) fn keyboard_to_nearest_fence(&mut self, gone: RECT) {
        let centre = |r: &RECT| ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
        let (gx, gy) = centre(&gone);
        let nearest = self
            .fences
            .iter()
            .filter(|(_, w)| desktop::is_visible(w.hwnd()) && fence_in_sight(w))
            .min_by_key(|(_, w)| {
                let (x, y) = centre(&w.rect());
                let far = i64::from(x - gx).pow(2) + i64::from(y - gy).pow(2);
                (w.is_desktop_arranged(), far)
            })
            .map(|(id, _)| *id);
        match nearest {
            Some(id) => self.give_keyboard(id, "fence deleted from its menu"),
            None => tracing::debug!("no fence left to take the keyboard after the delete"),
        }
    }

    /// The fence menu's 删除栅栏: asks first when icons or rules would go with the fence.
    pub(super) fn delete_fence_from_menu(&mut self, fence: FenceId) {
        if let Some(prompt) = self.delete_fence_prompt(fence) {
            let owner = self
                .window_for(fence)
                .map(|w| w.hwnd())
                .unwrap_or(self.control.hwnd());
            if !window::confirm(owner, &prompt, pecofence_core::i18n::text("删除栅栏")) {
                return;
            }
        }
        // As the CLI does: a snapshot first, so the fence can come back after a restart too; a
        // list full of the user's own snapshots gets none. A deleted note keeps its text and
        // a script fence its script while a snapshot holds the fence (`prune_notes`), so the
        // snapshot carries no texts of its own: restoring it must not take the other notes
        // back to what they said now.
        let title = self
            .state
            .fence(fence)
            .map(|f| f.title.clone())
            .unwrap_or_default();
        if super::settings::snapshot_room(&mut self.state.config.snapshots, None) {
            self.state
                .save_snapshot(pecofence_core::i18n::text("删除栅栏前"));
        } else {
            tracing::info!("no room for the snapshot before a fence delete");
        }
        // Where its window is, before the window goes (a tab's window stays).
        let gone = self.window_for(fence).map(|w| w.rect());
        self.note_icons_return_to_desktop(fence);
        self.read_places_for_icons_of(fence);
        let Some(deleted) = self.state.delete_fence_keeping(fence) else {
            return;
        };
        self.note_deleted_for_undo(deleted);
        self.after_fence_deleted(fence);
        self.offer_undo_delete(fence, &title);
        if let Some(gone) = gone {
            self.keyboard_to_nearest_fence(gone);
        }
    }

    /// What deleting `fence` takes with it, as a question; None when nothing would be lost (no
    /// icons of its own, no rule pointing at it). A folder portal's items are the folder's
    /// files and stay on disk, so only its rules count.
    pub(super) fn delete_fence_prompt(&self, fence: FenceId) -> Option<String> {
        use pecofence_core::i18n;
        let f = self.state.fence(fence)?;
        let icons = if f.kind == FenceKind::FolderPortal {
            0
        } else {
            self.state.own_item_count(f)
        };
        let rules = self
            .state
            .config
            .rules
            .list
            .iter()
            .filter(|r| r.target == Target::Fence(fence))
            .count();
        // 便签与待办: a note with text asks too, since the text goes with it.
        let note_text = self
            .state
            .note_text(fence)
            .is_some_and(|t| !t.trim().is_empty());
        if icons == 0 && rules == 0 && !note_text {
            return None;
        }
        let mut text = i18n::format("要删除栅栏“{0}”吗？", std::slice::from_ref(&f.title));
        if icons > 0 {
            let inbox = self
                .state
                .inbox_id()
                .and_then(|id| self.state.fence(id))
                .map(|f| f.title.clone())
                .unwrap_or_default();
            text.push_str("\n\n");
            text.push_str(&i18n::format(
                "其中的 {0} 个图标会回到“{1}”栅栏，文件本身不受影响。",
                &[icons.to_string(), inbox],
            ));
        }
        if rules > 0 {
            text.push_str("\n\n");
            text.push_str(&i18n::format(
                "指向它的 {0} 条规则也会一并删除。",
                &[rules.to_string()],
            ));
        }
        if note_text {
            text.push_str("\n\n");
            text.push_str(i18n::text("便签里的文字会一起删除。"));
        }
        Some(text)
    }

    /// Deletes a fence (or a tab); a deleted host's next tab takes its place and keeps the rest.
    pub(super) fn delete_fence(&mut self, fence: FenceId) {
        // A note that is typed in (deleted from the command line): its text is saved while
        // there is a note to save it for, so that a restored snapshot has it.
        if crate::note_edit::open_for() == Some(fence) {
            crate::note_edit::end_active(true);
            if let Some(text) = crate::note_edit::take_committed(fence) {
                self.note_edited(fence, &text);
            }
        }
        self.note_icons_return_to_desktop(fence);
        self.read_places_for_icons_of(fence);
        if self.state.delete_fence(fence) {
            self.after_fence_deleted(fence);
        }
    }

    fn read_places_for_icons_of(&mut self, fence: FenceId) {
        let f = self.state.fence(fence).filter(|f| f.holds_items());
        let back = f.map_or_else(Vec::new, |f| self.state.own_item_ids(f));
        self.windows_places_for_returning(back);
    }

    /// `fence` is about to be deleted and its icons go back to 「桌面」. Arranged like the
    /// desktop, 「桌面」 lets them arrive from where they stood in the fence, as an icon dropped
    /// on the desktop arrives from the pointer (`FenceWindow::note_desktop_landing`). They
    /// used to fade in at their places while the fence faded out somewhere else, and nothing
    /// on screen said that these were the fence's icons. An icon that is not in view in the
    /// fence (scrolled away, rolled up, another tab) starts from the middle of its window.
    fn note_icons_return_to_desktop(&self, fence: FenceId) {
        let (Some(f), Some(inbox)) = (self.state.fence(fence), self.state.inbox_id()) else {
            return;
        };
        let (Some(from), Some(to)) = (self.window_for(fence), self.fences.get(&inbox)) else {
            return;
        };
        if fence == inbox || !f.holds_items() || f.items.is_empty() || !to.is_desktop_arranged() {
            return;
        }
        let r = from.rect();
        let middle = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
        // The middle of an icon's cell is about 12 px above its name.
        let centres: Vec<(ItemId, (i32, i32))> = f
            .items
            .iter()
            .map(|rec| {
                let at = from
                    .item_label_rect(rec.item_id)
                    .filter(|l| l.left >= r.left && l.right <= r.right)
                    .filter(|l| l.top >= r.top && l.bottom <= r.bottom)
                    .map_or(middle, |l| ((l.left + l.right) / 2, l.top - 12));
                (rec.item_id, at)
            })
            .collect();
        tracing::debug!(
            %fence,
            icons = centres.len(),
            "fence deleted: its icons arrive at the desktop from where they stood"
        );
        to.note_desktop_landing(&crate::commands::DesktopDrop {
            cursor: middle,
            centres,
            picture_dy: 0,
            bare: false,
        });
    }

    fn after_fence_deleted(&mut self, fence: FenceId) {
        if let Some(w) = self.fences.remove(&fence) {
            self.retire_window(w);
        }
        self.resync_windows();
        self.refresh_all();
        self.schedule_save();
    }

    /// Fences "dock to the top of the screen": the fence moves flush against the top of its
    /// work area, rolls up and expands on hover — a pull-down shelf. Its title row is the top
    /// of it from now on (with 向上展开 there is no room above it either, so it opens downward).
    pub(super) fn dock_to_top(&mut self, fence: FenceId) {
        self.leave_side_dock(fence);
        let Some(w) = self.fences.get(&fence) else {
            return;
        };
        w.set_row_at_bottom(false);
        let r = w.rect();
        let Some(wa) = self.work_area_at((r.left + r.right) / 2, (r.top + r.bottom) / 2) else {
            return;
        };
        let h = r.bottom - r.top;
        let rect = RECT {
            left: r
                .left
                .clamp(wa.left, (wa.right - (r.right - r.left)).max(wa.left)),
            top: wa.top,
            right: r
                .left
                .clamp(wa.left, (wa.right - (r.right - r.left)).max(wa.left))
                + (r.right - r.left),
            bottom: wa.top + h,
        };
        // It glides to the top edge while it rolls up (167 ms both); it used to stand there
        // in the next frame.
        let glides = w.glide_to(rect);
        tracing::debug!(%fence, glides, from = ?(r.left, r.top), to = ?(rect.left, rect.top), "dock to top");
        if !glides {
            w.set_bounds(rect);
        }
        let expanded = if w.is_rolled() {
            w.expanded_height_px()
        } else {
            h
        };
        let rolled = w.is_rolled();
        self.record_bounds(fence, rect, rolled, expanded, "dock to top");
        if !rolled {
            self.toggle_roll(fence);
        }
        self.schedule_save();
    }

    pub(super) fn new_fence_near(&mut self, x: i32, y: i32) {
        let rect = self.place_new_fence(3, 200.0, x, y, None);
        self.create_fence_with_rename(rect);
    }

    /// Work area (device px) containing the point, else the primary one.
    pub(super) fn work_area_at(&self, x: i32, y: i32) -> Option<WorkArea> {
        self.state
            .work_areas
            .iter()
            .find(|w| x >= w.left && x < w.right && y >= w.top && y < w.bottom)
            .or(self.state.work_areas.first())
            .cloned()
    }

    /// Picks a screen rectangle `cols` icon columns wide and `h_dip` tall for a new fence that
    /// does not overlap any existing fence: beside `near` (right, left, below, above; without
    /// one, the fence under the point) the snapping gap away, then centred on the point, then
    /// the free spot nearest to it, finally centred on the point over what is there. Result
    /// is clamped into the work area. The width is taken from the grid metrics, so a new
    /// fence shows exactly `cols` columns.
    pub(super) fn place_new_fence(
        &self,
        cols: u32,
        h_dip: f32,
        x: i32,
        y: i32,
        near: Option<FenceId>,
    ) -> RECT {
        let view = self.state.config.settings.new_fence_view();
        let w_dip = crate::layout::GridMetrics::for_icon_size(view.icon_size, view.label_lines)
            .with_spacing(view.spacing)
            .width_for_columns(cols);
        self.place_new_fence_dip(w_dip, h_dip, x, y, near)
    }

    /// Does `r` lie inside `work` without overlapping an existing fence window (gap/2 slack)?
    pub(super) fn rect_free(&self, r: &RECT, work: &WorkArea) -> bool {
        let fits = r.left >= work.left
            && r.top >= work.top
            && r.right <= work.right
            && r.bottom <= work.bottom;
        let gap = crate::fence_window::snap_gap_px(
            settings::snap_gap_dip(&self.state.config.settings.snapping),
            work.scale(),
        );
        fits && !self.overlaps_fence(r, gap)
    }

    /// 「桌面」 arranged like the desktop is no obstacle (its window spans its icons, often the
    /// whole screen, and the icons make way for a fence).
    pub(super) fn overlaps_fence(&self, r: &RECT, gap: i32) -> bool {
        self.fences.values().any(|f| {
            if f.is_desktop_arranged() {
                return false;
            }
            let o = f.footprint_rect();
            r.left < o.right - gap / 2
                && r.right > o.left + gap / 2
                && r.top < o.bottom - gap / 2
                && r.bottom > o.top + gap / 2
        })
    }

    /// `place_new_fence` for an explicit DIP size.
    pub(super) fn place_new_fence_dip(
        &self,
        w_dip: f32,
        h_dip: f32,
        x: i32,
        y: i32,
        near: Option<FenceId>,
    ) -> RECT {
        let Some(work) = self.work_area_at(x, y) else {
            return RECT {
                left: x,
                top: y,
                right: x + w_dip as i32,
                bottom: y + h_dip as i32,
            };
        };
        let scale = work.scale();
        let (w, h) = ((w_dip * scale) as i32, (h_dip * scale) as i32);
        // One gap on the desktop: the snapping gap (`snapping.gapPx`), the one fences dragged
        // together keep.
        let gap = crate::fence_window::snap_gap_px(
            settings::snap_gap_dip(&self.state.config.settings.snapping),
            scale,
        );
        let at = |left: i32, top: i32| RECT {
            left,
            top,
            right: left + w,
            bottom: top + h,
        };
        // A menu opened on a fence that names no source (a tool, a smart fence): that fence.
        let near = near.or_else(|| {
            self.fences
                .iter()
                .find(|(_, f)| {
                    let r = f.footprint_rect();
                    !f.is_desktop_arranged()
                        && pecofence_platform::desktop::is_visible(f.hwnd())
                        && (r.left..r.right).contains(&x)
                        && (r.top..r.bottom).contains(&y)
                })
                .map(|(id, _)| *id)
        });
        let mut candidates = Vec::new();
        if let Some(src) = near
            .and_then(|id| self.fences.get(&id))
            .map(|f| f.footprint_rect())
        {
            candidates.push(at(src.right + gap, src.top));
            candidates.push(at(src.left - gap - w, src.top));
            candidates.push(at(src.left, src.bottom + gap));
            candidates.push(at(src.left, src.top - gap - h));
        }
        candidates.push(at(x - w / 2, y - h / 2));
        if let Some(r) = candidates.iter().find(|r| self.rect_free(r, &work)) {
            tracing::debug!(?near, gap, at = ?(r.left, r.top), "new fence placed: first free candidate");
            return *r;
        }
        // The free spot nearest to the point: a gap from a fence or the work area's edge, in
        // line with one of its edges, as a fence let go on another one lands.
        let others: Vec<RECT> = self
            .fences
            .values()
            .filter(|f| !f.is_desktop_arranged())
            .map(|f| f.footprint_rect())
            .collect();
        let area = RECT {
            left: work.left,
            top: work.top,
            right: work.right,
            bottom: work.bottom,
        };
        let centred = at(x - w / 2, y - h / 2);
        if let Some(r) = crate::layout::clearance::nearest_free(&centred, &others, &area, gap) {
            tracing::debug!(?near, gap, at = ?(r.left, r.top), "new fence placed: nearest free spot");
            return r;
        }
        tracing::debug!(
            ?near,
            gap,
            "new fence placed: no free spot, centred on the point"
        );
        // Everything is covered: centre on the point, clamped into the work area.
        let left = (x - w / 2).clamp(work.left, (work.right - w).max(work.left));
        let top = (y - h / 2).clamp(work.top, (work.bottom - h).max(work.top));
        at(left, top)
    }

    /// A place for a new fence of `w_dip` x `h_dip` that the window `win` does not cover (the
    /// settings window, whose page made the fence): on the window's monitor, beside the window
    /// on the side with more room, level with its top. When a fence is there or the work area
    /// ends before it, the spots one gap apart from that one are compared (from a gap inside
    /// the work area's left and top edges, as the scan of `place_new_fence_dip`): off every
    /// fence first, then the one the window covers least, then the nearest. When each of those
    /// is on a fence: the free spot whose title row the window leaves clear, covered least (the
    /// fence shows its title beside the window and lies on no other fence). None when there is
    /// none either: it is placed as a fence from a menu is.
    pub(super) fn place_clear_of(&self, w_dip: f32, h_dip: f32, win: RECT) -> Option<RECT> {
        let work = self.work_area_at((win.left + win.right) / 2, (win.top + win.bottom) / 2)?;
        let scale = work.scale();
        let (w, h) = ((w_dip * scale) as i32, (h_dip * scale) as i32);
        let gap = ((12.0 * scale) as i32).max(1);
        // To other fences: the snapping gap, as everywhere a new fence is placed.
        let fence_gap = crate::fence_window::snap_gap_px(
            settings::snap_gap_dip(&self.state.config.settings.snapping),
            scale,
        );
        let right_side = work.right - win.right >= win.left - work.left;
        let (want_left, want_top) = if right_side {
            (win.right + gap, win.top)
        } else {
            (win.left - gap - w, win.top)
        };
        // 「桌面」 arranged like the desktop is no obstacle (see `overlaps_fence`): its window
        // spans its icons, often the whole screen, and every spot counted as on a fence.
        let fences: Vec<RECT> = self
            .fences
            .values()
            .filter(|f| !f.is_desktop_arranged())
            .map(|f| f.footprint_rect())
            .collect();
        // (on a fence, px the window covers, px from the wanted spot): the smallest wins.
        let mut best: Option<((bool, i64, i32), RECT)> = None;
        // Off every fence with its title row (about 40 DIPs) clear of the window, any part of
        // the rest covered: (px covered, px from the wanted spot).
        let mut free: Option<((i64, i32), RECT)> = None;
        let title = (40.0 * scale) as i32;
        let (first_left, first_top) = (work.left + gap, work.top + gap);
        let mut top = first_top + (want_top - first_top).rem_euclid(gap);
        while top + h <= work.bottom {
            let mut left = first_left + (want_left - first_left).rem_euclid(gap);
            while left + w <= work.right {
                let (right, bottom) = (left + w, top + h);
                let covered = i64::from((right.min(win.right) - left.max(win.left)).max(0))
                    * i64::from((bottom.min(win.bottom) - top.max(win.top)).max(0));
                // The snapping gap to every fence.
                let on_fence = fences.iter().any(|o| {
                    left < o.right + fence_gap
                        && right > o.left - fence_gap
                        && top < o.bottom + fence_gap
                        && bottom > o.top - fence_gap
                });
                let far = (left - want_left).abs() + (top - want_top).abs();
                let rect = RECT {
                    left,
                    top,
                    right,
                    bottom,
                };
                let key = (on_fence, covered, far);
                if covered * 2 < i64::from(w) * i64::from(h) && best.is_none_or(|(b, _)| key < b) {
                    best = Some((key, rect));
                }
                let title_clear = top + title <= win.top
                    || top >= win.bottom
                    || right <= win.left
                    || left >= win.right;
                if !on_fence && title_clear && free.is_none_or(|(b, _)| (covered, far) < b) {
                    free = Some(((covered, far), rect));
                }
                left += gap;
            }
            top += gap;
        }
        let window = (win.left, win.top, win.right, win.bottom);
        let work = (work.left, work.top, work.right, work.bottom);
        let mostly_clear = best.is_some_and(|((on_fence, ..), _)| !on_fence);
        let picked = match best {
            Some(((false, covered, far), r)) => Some((covered, far, r)),
            _ => free.map(|((covered, far), r)| (covered, far, r)),
        };
        let Some((covered, far, r)) = picked else {
            tracing::info!(
                ?window,
                ?work,
                size = ?(w, h),
                fences = fences.len(),
                "new fence from the settings page: no free spot its window leaves mostly clear or with its title row clear, placed as from a menu"
            );
            return None;
        };
        let reason = match (mostly_clear, covered, far) {
            (true, 0, 0) => "beside the window",
            (true, 0, _) => "the nearest free spot the window leaves clear",
            (true, ..) => "no free spot clear of the window: the one it covers least",
            (false, ..) => {
                "every spot the window leaves mostly clear is on a fence: the free one with its title row clear, covered least"
            }
        };
        tracing::info!(
            ?window,
            ?work,
            size = ?(w, h),
            fences = fences.len(),
            want_at = ?(want_left, want_top),
            side = if right_side { "right" } else { "left" },
            rect = ?(r.left, r.top, r.right, r.bottom),
            covered_px = covered,
            reason,
            "new fence from the settings page placed clear of its window"
        );
        Some(r)
    }

    /// Rolls up an open fence and expands a rolled one. A roll still in flight counts as the
    /// state it rolls to (`is_rolled`), so a click during it turns it round.
    pub(super) fn toggle_roll(&mut self, fence: FenceId) {
        let fence = self.state.host_of(fence);
        if let Some(w) = self.fences.get(&fence) {
            let rolled = !w.is_rolled();
            tracing::info!(%fence, rolled, rolling = w.rolling(), "roll toggled");
            self.set_roll(fence, rolled);
        }
    }

    /// Rolls up / expands the host window to an explicit state. Unlike [`Self::toggle_roll`]
    /// this does not read the window's animated flag, so two quick requests (the CLI) cannot
    /// undo each other while the 167 ms roll animation is still running.
    pub(super) fn set_roll(&mut self, fence: FenceId, rolled: bool) {
        let fence = self.state.host_of(fence);
        self.end_docking(fence);
        // 像桌面一样排列 has no title row to roll up to.
        if self
            .fences
            .get(&fence)
            .is_some_and(|w| w.is_desktop_arranged())
        {
            return;
        }
        // With pushNeighbors on the fences below make room instead.
        if !rolled
            && !self.state.config.settings.roll_up.push_neighbors
            && self.fences.get(&fence).is_some_and(|w| w.is_rolled())
        {
            self.open_without_push(fence);
        }
        if let Some(w) = self.fences.get(&fence) {
            // A docked fence opens over what is there.
            if !rolled && w.dock().is_some() {
                w.raise_while_open();
            }
            w.set_rolled(rolled);
            if let Some(f) = self.state.fence_mut(fence) {
                f.rolled_up = rolled;
            }
            self.state.mark_dirty();
            self.schedule_save();
        }
    }
}

pub(super) fn fence_limit_text() -> String {
    pecofence_core::i18n::format(
        "最多只能有 {0} 个栅栏（含标签页），请先删除或合并一些。",
        &[pecofence_core::config_store::MAX_FENCES.to_string()],
    )
}

/// The fence shows at the middle of its title row: no other program's window lies over it
/// there. A name box can float over such a window (a fence made from the tray menu or the
/// settings page while a program covers the desktop). The fence under it stays out of the
/// keyboard's way: taking the foreground would bring it up over that program.
fn fence_in_sight(w: &FenceWindow) -> bool {
    window_over_title(w) == w.hwnd()
}

/// The top-level window at the middle of the fence's title row: the fence itself when it shows
/// there.
fn window_over_title(w: &FenceWindow) -> HWND {
    let r = w.rect();
    let dpi = monitors::dpi_for_window(w.hwnd()).max(96) as i32;
    let y = r.top + w.title_row_top_px() + 12 * dpi / 96;
    let at = desktop::window_from_point((r.left + r.right) / 2, y);
    desktop::root_ancestor(at)
}

/// Midpoint of `cell` clipped to `bounds`, or `None` when the intersection is empty.
pub(super) fn visible_cell_probe(cell: RECT, bounds: RECT) -> Option<(i32, i32)> {
    let left = cell.left.max(bounds.left);
    let top = cell.top.max(bounds.top);
    let right = cell.right.min(bounds.right);
    let bottom = cell.bottom.min(bounds.bottom);
    if left >= right || top >= bottom {
        return None;
    }
    let x = left + ((i64::from(right) - i64::from(left)) / 2) as i32;
    let y = top + ((i64::from(bottom) - i64::from(top)) / 2) as i32;
    Some((x, y))
}

/// Whether Ctrl+wheel changes the icon size. A locked fence keeps its size: a stray Ctrl+wheel
/// would otherwise resize a fence locked against resizing. 像桌面一样排列 places its window
/// itself and has no lock, so its icons change size as the Windows desktop's do.
pub(super) fn ctrl_wheel_resizes(locked: bool, desktop_arranged: bool) -> bool {
    desktop_arranged || !locked
}
