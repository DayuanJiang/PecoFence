//! 像桌面一样排列 (`Fence::desktop_layout`): the 「桌面」 fence draws its icons like the Windows
//! desktop. They stand down columns from the top-left of its monitor's work area, the cells
//! under other fences stay free, and the window covers just the cells its icons take.
//! With 自由摆放 (`Fence::free_placement`) each icon keeps the grid cell it was dropped in
//! instead, as on a Windows desktop with 自动排列图标 off and 将图标与网格对齐 on.

use super::*;

/// Gap (DIPs) between the work-area edges and the first column and row.
const EDGE_DIP: f32 = 4.0;

/// Columns tried at most (a very full desktop runs off the right edge, as Explorer's does).
const MAX_COLUMNS: i32 = 256;

/// Cells (screen px) for `count` items plus one more for a drop after the last: down each
/// column of `work`, then the next column to the right, skipping cells that touch `covered`.
pub(super) fn desktop_cells(
    work: &RECT,
    covered: &[RECT],
    cell: (i32, i32),
    edge: i32,
    count: usize,
) -> Vec<RECT> {
    let (cw, ch) = (cell.0.max(1), cell.1.max(1));
    let rows = ((work.bottom - work.top - edge) / ch).max(1);
    let want = count + 1;
    let mut cells = Vec::with_capacity(want);
    for col in 0..MAX_COLUMNS {
        let left = work.left + edge + col * cw;
        for row in 0..rows {
            let top = work.top + edge + row * ch;
            let r = RECT {
                left,
                top,
                right: left + cw,
                bottom: top + ch,
            };
            if covered
                .iter()
                .any(|c| crate::layout::clearance::overlaps(c, &r, 0))
            {
                continue;
            }
            cells.push(r);
            if cells.len() == want {
                return cells;
            }
        }
    }
    cells
}

/// 自由摆放: the grid of whole cells on the work area (screen px), `edge` in from its top-left
/// corner like the arranged columns, and the cells other fences cover.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct FreeGrid {
    work: RECT,
    cell: (i32, i32),
    edge: i32,
    pub(super) cols: i32,
    pub(super) rows: i32,
    /// Per cell (column by column): under another fence.
    blocked: Vec<bool>,
}

impl FreeGrid {
    pub(super) fn new(work: &RECT, covered: &[RECT], cell: (i32, i32), edge: i32) -> Self {
        let (cw, ch) = (cell.0.max(1), cell.1.max(1));
        let mut grid = Self {
            work: *work,
            cell: (cw, ch),
            edge,
            cols: ((work.right - work.left - edge) / cw).max(1),
            rows: ((work.bottom - work.top - edge) / ch).max(1),
            blocked: Vec::new(),
        };
        let blocked: Vec<bool> = (0..grid.cols)
            .flat_map(|c| (0..grid.rows).map(move |r| (c, r)))
            .map(|c| {
                let r = grid.rect(c);
                covered
                    .iter()
                    .any(|o| crate::layout::clearance::overlaps(o, &r, 0))
            })
            .collect();
        grid.blocked = blocked;
        grid
    }

    /// The cell's rect (screen px). Columns past the right edge are where icons go when every
    /// cell is taken (off the screen, as on a full Windows desktop).
    pub(super) fn rect(&self, (c, r): (i32, i32)) -> RECT {
        let left = self.work.left + self.edge + c * self.cell.0;
        let top = self.work.top + self.edge + r * self.cell.1;
        RECT {
            left,
            top,
            right: left + self.cell.0,
            bottom: top + self.cell.1,
        }
    }

    fn inside(&self, (c, r): (i32, i32)) -> bool {
        (0..self.cols).contains(&c) && (0..self.rows).contains(&r)
    }

    fn blocked(&self, (c, r): (i32, i32)) -> bool {
        self.inside((c, r)) && self.blocked[(c * self.rows + r) as usize]
    }

    fn clamp(&self, (c, r): (i32, i32)) -> (i32, i32) {
        (c.clamp(0, self.cols - 1), r.clamp(0, self.rows - 1))
    }

    /// The cell under a screen point, or the nearest one inside the grid.
    pub(super) fn cell_at(&self, x: i32, y: i32) -> (i32, i32) {
        self.clamp((
            (x - self.work.left - self.edge).div_euclid(self.cell.0),
            (y - self.work.top - self.edge).div_euclid(self.cell.1),
        ))
    }

    /// The cell for an icon that Windows' own desktop shows with its top-left at `at` (screen
    /// px), on Windows' grid of `spacing` px: on this work area the same column and row of
    /// Windows' grid, so the icons keep their order and the gaps between them although
    /// Windows' spacing differs from these cells (it follows Windows' icon and text size). A
    /// column or row past this grid's edge counts from that edge instead, so icons at the far
    /// right or bottom stay there. A place on another monitor takes the cell nearest to it.
    /// Windows' first column and row sit a few px in from the work area's edge, less than
    /// half a cell. None without a spacing to count with.
    pub(super) fn windows_cell(&self, at: (i32, i32), spacing: (i32, i32)) -> Option<(i32, i32)> {
        let (sx, sy) = spacing;
        if sx <= 0 || sy <= 0 {
            return None;
        }
        let w = &self.work;
        if !self.on_work(at) {
            return Some(self.cell_at(at.0 + sx / 2, at.1 + sy / 2));
        }
        // Windows' columns and rows on this work area, and the icon's.
        let theirs = ((w.right - w.left) / sx, (w.bottom - w.top) / sy);
        let (c, r) = (
            (at.0 - w.left + sx / 2).div_euclid(sx),
            (at.1 - w.top + sy / 2).div_euclid(sy),
        );
        let fit = |i: i32, theirs: i32, ours: i32| {
            if i < ours {
                i
            } else {
                // Counted from the far edge (Windows' last is this grid's last), never into
                // the near half.
                (ours - (theirs - i).max(1)).max(ours / 2)
            }
        };
        Some((fit(c, theirs.0, self.cols), fit(r, theirs.1, self.rows)))
    }

    /// Whether a point (screen px) is on this grid's work area, the monitor 「桌面」 is on.
    pub(super) fn on_work(&self, at: (i32, i32)) -> bool {
        let w = &self.work;
        (w.left..w.right).contains(&at.0) && (w.top..w.bottom).contains(&at.1)
    }

    /// Takes a cell for one icon: `want` (moved into the grid) when it is free, else the free
    /// cell nearest to it; without `want` the first free cell down the columns. When the grid
    /// is full, the first free cell in the columns past its right edge.
    /// `full_to` is the caller's note for one run of claims on the same `taken` (start it at
    /// 0): the cells before it, counted down the columns, are known to be taken or blocked, so
    /// a very full 「桌面」 does not walk the same taken cells again for every icon (2,000 icons
    /// looked at two million cells per placing).
    pub(super) fn claim(
        &self,
        taken: &mut HashSet<(i32, i32)>,
        want: Option<(i32, i32)>,
        full_to: &mut i32,
    ) -> (i32, i32) {
        let free = |c: (i32, i32)| !self.blocked(c) && !taken.contains(&c);
        let rows = self.rows;
        let from = |i: i32, end: i32| (i..end * rows).map(move |i| (i / rows, i % rows));
        let wanted = want.map(|w| self.clamp(w));
        let cell = match wanted {
            Some(w) if free(w) => w,
            _ => {
                // The first free cell down the columns from the note on, then past the edge.
                let first = from(*full_to, self.cols + MAX_COLUMNS).find(|c| free(*c));
                *full_to = first.map_or((self.cols + MAX_COLUMNS) * rows, |c| c.0 * rows + c.1);
                let nearest = wanted
                    .filter(|_| first.is_some_and(|c| self.inside(c)))
                    .and_then(|w| {
                        from(*full_to, self.cols)
                            .filter(|c| free(*c))
                            .min_by_key(|&(c, r)| {
                                let dx = i64::from((c - w.0) * self.cell.0);
                                let dy = i64::from((r - w.1) * self.cell.1);
                                dx * dx + dy * dy
                            })
                    });
                nearest.or(first).unwrap_or((self.cols, 0))
            }
        };
        taken.insert(cell);
        cell
    }

    /// The cells icons dropped with their centres at `drops` (screen px) take, around the
    /// `taken` cells of the icons that stay: the one nearest `cursor` (the grabbed icon) first,
    /// each the cell under its centre or the free cell nearest to it.
    pub(super) fn drop_cells(
        &self,
        mut taken: HashSet<(i32, i32)>,
        cursor: (i32, i32),
        drops: &[(ItemId, (i32, i32))],
    ) -> Vec<(ItemId, [u16; 2])> {
        let mut order: Vec<&(ItemId, (i32, i32))> = drops.iter().collect();
        order.sort_by_key(|(_, (x, y))| {
            let (dx, dy) = (i64::from(x - cursor.0), i64::from(y - cursor.1));
            dx * dx + dy * dy
        });
        let mut full_to = 0;
        order
            .into_iter()
            .map(|(id, (x, y))| {
                let c = self.claim(&mut taken, Some(self.cell_at(*x, *y)), &mut full_to);
                (*id, [c.0.max(0) as u16, c.1.max(0) as u16])
            })
            .collect()
    }

    /// The cells of icons that saved `wanted` (None: a new icon). An icon whose saved cell is
    /// inside the grid, not under a fence and not taken keeps it; the others then take the
    /// free cell nearest to theirs, and the new ones the first free cells down the columns.
    /// The cells of the icons marked in `near` are only where to look from (an icon Windows has
    /// on another monitor, #204): they take the free cell nearest to theirs after every other
    /// icon with a cell got its own or the one nearest to it, so they never take the cell of
    /// an icon that stands there on this monitor.
    pub(super) fn place(&self, wanted: &[Option<(i32, i32)>], near: &[bool]) -> Vec<(i32, i32)> {
        let near = |i: usize| near.get(i).copied().unwrap_or(false);
        let mut taken = HashSet::new();
        let mut cells: Vec<Option<(i32, i32)>> = wanted
            .iter()
            .enumerate()
            .map(|(i, w)| {
                w.filter(|&c| !near(i) && self.inside(c) && !self.blocked(c) && taken.insert(c))
            })
            .collect();
        // Moved ones (cell taken, under a fence, off the grid), then the other monitors' ones,
        // then the new ones.
        let mut full_to = 0;
        for pass in 0..3 {
            for (i, w) in wanted.iter().enumerate() {
                let this_pass = match (w, near(i)) {
                    (None, _) => 2,
                    (Some(_), true) => 1,
                    (Some(_), false) => 0,
                };
                if cells[i].is_none() && this_pass == pass {
                    cells[i] = Some(self.claim(&mut taken, *w, &mut full_to));
                }
            }
        }
        cells.into_iter().flatten().collect()
    }
}

/// 自由摆放: which icons the desktop menu's click places (#238): the new ones, with no saved
/// cell and no place on Windows' desktop; on an empty 「桌面」 the first new file is all there
/// is. A pass that takes Windows' places (自由摆放 just started) places none there. After a sort
/// cleared the cells the App has dropped the click already (`App::arrange_desktop_fence`).
fn menu_asks(asked: &[Option<(i32, i32)>], windows_places: bool, menu: bool) -> Vec<bool> {
    let use_menu = menu && !windows_places;
    asked.iter().map(|a| use_menu && a.is_none()).collect()
}

/// Height (DIPs) a selected full name may take below a cell of `m`. Without labels nothing
/// unfolds, so there is none.
pub(super) fn unfold_room_dip(m: &GridMetrics) -> f32 {
    if m.label_lines == 0 {
        return 0.0;
    }
    MAX_UNFOLD_LINES.saturating_sub(u32::from(m.label_lines)) as f32 * m.line_h
}

impl FenceViewState {
    /// Lays the items out for `self.desktop` and returns the window rect that holds their
    /// cells (screen px), with room under the last icon of each column for a selected full
    /// name; None for a normal fence. The cells are kept in content-local DIPs for `layout`;
    /// `changed` says whether they moved or took another scale. The window's shape is
    /// `desktop_shape`.
    pub(super) fn arrange_desktop(&mut self) -> Option<(RECT, bool)> {
        let area = self.desktop.clone()?;
        // The cells are measured for the scale of the monitor they stand on, so a scale change
        // there or a move onto a monitor with another scale is taken first. Windows sends no
        // WM_DPICHANGED for a scale change by itself, only inside the window's next move or
        // resize: cells measured at the old scale would keep the rect, and the old DPI with it.
        let (cx, cy) = (
            (area.work.left + area.work.right) / 2,
            (area.work.top + area.work.bottom) / 2,
        );
        let rescaled = monitors::query(monitors::monitor_from_point(cx, cy))
            .is_some_and(|m| self.apply_dpi(m.dpi));
        let scale = self.scale();
        let m = self.grid_metrics();
        let cell = (
            (m.cell_w * scale).round() as i32,
            (m.cell_h * scale).round() as i32,
        );
        let edge = (EDGE_DIP * scale).round() as i32;
        let n = self.items.len();
        let cells = match area.free.as_ref() {
            Some(saved) => self.place_free(&area, saved, cell, edge),
            None => {
                self.desktop_free = None;
                desktop_cells(&area.work, &area.covered, cell, edge, n)
            }
        };
        // Under an icon with no icon below it the window has room for its selected full name
        // (up to `MAX_UNFOLD_LINES` lines), which would be cut off at the cell's bottom edge.
        let unfold = self.desktop_unfold_px();
        let icons = &cells[..n.min(cells.len())];
        let tops: HashSet<(i32, i32)> = icons.iter().map(|r| (r.left, r.top)).collect();
        let shapes: Vec<RECT> = icons
            .iter()
            .map(|r| {
                let below = tops.contains(&(r.left, r.bottom));
                RECT {
                    bottom: if below { r.bottom } else { r.bottom + unfold },
                    ..*r
                }
            })
            .collect();
        let used = if shapes.is_empty() {
            &cells[..1.min(cells.len())]
        } else {
            &shapes[..]
        };
        let mut rect = RECT {
            left: area.work.left,
            top: area.work.top,
            right: used.iter().map(|r| r.right).max()? + edge,
            bottom: used.iter().map(|r| r.bottom).max()? + edge,
        };
        // A 「桌面」 with more icons than cells: the rest stand in columns past the right edge
        // of the screen, where nobody sees them. The window ends at the work area. It used to
        // reach to the last of those columns (12,000 px for 1,200 icons) and drew every icon
        // on a surface that wide: 3 GB of memory and fences that no longer answered.
        let reach = rect.right;
        rect.right = rect.right.min(area.work.right + edge);
        if reach > rect.right {
            let past = icons.iter().filter(|r| r.right > area.work.right).count();
            tracing::debug!(
                fence = %self.fence_id,
                icons = n,
                past_the_edge = past,
                reach_px = reach - area.work.left,
                width_px = rect.right - rect.left,
                "desktop cells past the screen's edge: the window ends at the work area"
            );
            // The "+N" mark for them stands at the work area's bottom right corner.
            rect.right = area.work.right;
            rect.bottom = rect.bottom.max(area.work.bottom);
        }
        // Icons on their way and icons fading out are drawn outside the cells of the list (an
        // icon that leaves the last column, say): the window reaches to them until they are
        // at rest. It shrank to the cells at once, which cut such an icon off in one frame.
        for r in self.desktop_motion_rects() {
            let right = rect.left + ((r.x + r.w) * scale).ceil() as i32;
            let bottom = rect.top + ((r.y + r.h) * scale).ceil() as i32;
            rect.right = rect.right.max(right.min(area.work.right));
            rect.bottom = rect.bottom.max(bottom.min(area.work.bottom));
        }
        let slots: Vec<CellRect> = cells
            .iter()
            .map(|r| CellRect {
                x: (r.left - rect.left) as f32 / scale,
                y: (r.top - rect.top) as f32 / scale,
                w: m.cell_w,
                h: m.cell_h,
            })
            .collect();
        let changed = rescaled
            || slots != self.desktop_slots
            || std::mem::take(&mut self.desktop_slots_moved);
        self.desktop_slots = slots;
        Some((rect, changed))
    }

    /// Each icon's cell as placed last, by id (empty for a normal fence).
    pub(super) fn desktop_slots_by_id(&self) -> HashMap<ItemId, CellRect> {
        if !self.bare() {
            return HashMap::new();
        }
        self.items
            .iter()
            .zip(&self.desktop_slots)
            .map(|(it, slot)| (it.id, *slot))
            .collect()
    }

    /// 像桌面一样排列: the cells were placed again for icons that were here before (`before`
    /// has their cells): a sort of the freely placed 「桌面」 lines them up, a fence came to
    /// stand on some, the work area got smaller. Each icon whose cell moved glides there from
    /// where it is drawn (250 ms point-to-point, as a sort inside a fence); they used to
    /// stand in the new cells in the next frame. A list that changed has its glides already
    /// (`replace_items` places the cells itself, so nothing moves here), and cells of another
    /// size (an icon size step, another scale) snap. Returns whether any icon glides.
    pub(super) fn glide_to_new_slots(&mut self, before: &HashMap<ItemId, CellRect>) -> bool {
        if before.is_empty()
            || !self.motion.enabled()
            || self.rolled_up
            || !desktop::is_visible(self.hwnd)
        {
            return false;
        }
        let now = Instant::now();
        let mut gliding = 0usize;
        for (it, c) in self.items.iter().zip(&self.desktop_slots) {
            let Some(o) = before
                .get(&it.id)
                .filter(|_| !self.hand_moved.contains(&it.id))
            else {
                continue;
            };
            let same_size = (o.w - c.w).abs() < 0.5 && (o.h - c.h).abs() < 0.5;
            let moved = (o.x - c.x).abs() > 0.5 || (o.y - c.y).abs() > 0.5;
            if !same_size || !moved {
                continue;
            }
            let prev = self.item_motion.get(&it.id);
            let (fx, fy) = prev.map_or((o.x, o.y), |m| (m.x.value_at(now), m.y.value_at(now)));
            let alpha = prev.map_or(Tween::at(1.0, now), |m| m.alpha);
            let glide = |from: f32, to: f32| {
                self.motion
                    .tween(from, to, motion::NORMAL, Curve::PointToPoint, now)
            };
            let m = super::items::ItemMotion {
                x: glide(fx, c.x),
                y: glide(fy, c.y),
                alpha,
            };
            self.item_motion.insert(it.id, m);
            gliding += 1;
        }
        if gliding > 0 {
            tracing::debug!(
                fence = %self.fence_id,
                gliding,
                items = self.items.len(),
                "desktop cells placed again: icons glide to their new cells"
            );
            self.frames.request();
        }
        gliding > 0
    }

    /// 自由摆放: the cells (screen px) of the items from their saved cells, plus one free cell
    /// for a drop. Cells that changed (a new icon, one moved off a fence or into a smaller
    /// work area) go to the app to be saved.
    fn place_free(
        &mut self,
        area: &DesktopArea,
        saved: &BTreeMap<ItemId, [u16; 2]>,
        cell: (i32, i32),
        edge: i32,
    ) -> Vec<RECT> {
        let grid = FreeGrid::new(&area.work, &area.covered, cell, edge);
        let wanted: Vec<Option<(i32, i32)>> = self
            .items
            .iter()
            .map(|it| {
                saved
                    .get(&it.id)
                    .map(|c| (i32::from(c[0]), i32::from(c[1])))
            })
            .collect();
        // No saved cell yet (#204): the cell of the icon's place on Windows' own desktop.
        let spacing = area.windows.as_ref().map(|w| w.spacing_at(self.scale()));
        let from_windows: Vec<Option<(i32, i32)>> = self
            .items
            .iter()
            .zip(&wanted)
            .map(|(it, w)| {
                let windows = area.windows.as_ref().filter(|_| w.is_none())?;
                grid.windows_cell(*windows.places.get(&it.id)?, spacing?)
            })
            .collect();
        let asked: Vec<Option<(i32, i32)>> = wanted
            .iter()
            .zip(&from_windows)
            .map(|(w, win)| w.or(*win))
            .collect();
        // A place on another monitor only says where to look: it never takes the cell of an
        // icon that stands there on this one. So does a place where another icon has its saved
        // cell (icons that came back from a fence, feedback #357).
        let saved: HashSet<(i32, i32)> = wanted.iter().flatten().copied().collect();
        let near: Vec<bool> = self
            .items
            .iter()
            .zip(wanted.iter().zip(&from_windows))
            .map(|(it, (w, win))| {
                let at = area.windows.as_ref().and_then(|win| win.places.get(&it.id));
                w.is_none()
                    && (at.is_some_and(|at| !grid.on_work(*at))
                        || win.is_some_and(|cell| saved.contains(&cell)))
            })
            .collect();
        // A right-click on the desktop a moment ago (#238): the new icons go to the free cell
        // nearest to it, as 新建 and 粘贴 of that menu put them on a Windows desktop. It only
        // says where to look, like a place on another monitor: an icon standing there stays.
        let menu_cell = area
            .menu_at
            .filter(|at| grid.on_work(*at))
            .map(|at| grid.cell_at(at.0, at.1));
        let at_menu = menu_asks(&asked, area.windows.is_some(), menu_cell.is_some());
        let asked: Vec<Option<(i32, i32)>> = asked
            .iter()
            .zip(&at_menu)
            .map(|(a, m)| if *m { menu_cell } else { *a })
            .collect();
        let near: Vec<bool> = near.iter().zip(&at_menu).map(|(n, m)| *n || *m).collect();
        let placed = grid.place(&asked, &near);
        let by_menu = at_menu.iter().filter(|m| **m).count();
        if by_menu > 0 {
            tracing::info!(
                fence = %self.fence_id,
                icons = by_menu,
                click = ?area.menu_at,
                cell = ?menu_cell,
                first = ?at_menu.iter().zip(&placed).find(|(m, _)| **m).map(|(_, p)| *p),
                "free placement: new icons placed at the desktop menu's click"
            );
        }
        let mut taken: HashSet<(i32, i32)> = placed.iter().copied().collect();
        let spare = grid.claim(&mut taken, None, &mut 0);
        let rects = placed
            .iter()
            .chain(std::iter::once(&spare))
            .map(|c| grid.rect(*c))
            .collect();
        // The icons that did not get their saved cell. The app reads them from the latest pass
        // (`desktop_free_changes`) when it gets the note, so a pass that a later one replaced
        // (other fences not yet moved for new monitors, say) is never saved. One note per
        // change, not one on every pass that finds it.
        let saved_form = |c: (i32, i32)| [c.0.max(0) as u16, c.1.max(0) as u16];
        let changes: Vec<(ItemId, [u16; 2])> = self
            .items
            .iter()
            .zip(&wanted)
            .zip(&placed)
            .filter(|((_, w), p)| **w != Some(**p))
            .map(|((it, _), p)| (it.id, saved_form(*p)))
            .collect();
        if !changes.is_empty() && self.desktop_free_sent.as_ref() != Some(&changes) {
            let added = wanted.iter().filter(|w| w.is_none()).count();
            if let (Some(windows), Some(spacing)) = (&area.windows, spacing) {
                self.log_windows_places(&grid, windows, spacing, &from_windows, &placed, added);
            }
            tracing::info!(
                fence = %self.fence_id,
                icons = placed.len(),
                added,
                moved = changes.len() - added,
                cols = grid.cols,
                rows = grid.rows,
                covered = area.covered.len(),
                first = ?changes.first().map(|c| c.1),
                // Whether the added icons had their places on the Windows desktop to go by;
                // without them (and without a right-click) they take the first free cells.
                windows_places = area.windows.is_some(),
                "free placement: cells placed"
            );
            self.queue.push(Command::DesktopCellsPlaced {
                fence: self.fence_id,
            });
        }
        self.desktop_free_sent = (!changes.is_empty()).then_some(changes);
        self.desktop_free = Some((grid, placed));
        rects
    }

    /// 自由摆放 from Windows' own places (#204): how many icons got the cell of their place on
    /// Windows' desktop, how many the nearest free one (that cell taken, under another fence
    /// or past this grid's edge), how many came from another monitor and how many Windows did
    /// not show (the first free cells, as new icons).
    fn log_windows_places(
        &self,
        grid: &FreeGrid,
        windows: &WindowsIconPlaces,
        spacing: (i32, i32),
        from_windows: &[Option<(i32, i32)>],
        placed: &[(i32, i32)],
        added: usize,
    ) {
        let mut other_monitor = 0;
        for it in &self.items {
            if let Some(&at) = windows.places.get(&it.id)
                && !grid.on_work(at)
            {
                other_monitor += 1;
            }
        }
        let asked = from_windows.iter().flatten().count();
        let kept = from_windows
            .iter()
            .zip(placed)
            .filter(|(w, p)| **w == Some(**p))
            .count();
        tracing::info!(
            fence = %self.fence_id,
            icons = placed.len(),
            without_cell = added,
            windows_place = kept,
            nearest_free = asked - kept,
            other_monitor,
            not_on_windows = added - asked,
            windows_spacing = ?spacing,
            cell = ?grid.cell,
            cols = grid.cols,
            rows = grid.rows,
            "free placement: cells taken from the Windows desktop"
        );
    }

    /// 自由摆放: where icons dropped on the desktop go. `drops` are the items and where their
    /// centres landed (screen px); the one dropped nearest `cursor` (the icon that was grabbed)
    /// takes its cell first, the others the cell under their centre or the nearest free one,
    /// around the icons that stay. None when the fence does not place its icons freely.
    pub(super) fn desktop_drop_cells(
        &self,
        cursor: (i32, i32),
        drops: &[(ItemId, (i32, i32))],
    ) -> Option<Vec<(ItemId, [u16; 2])>> {
        // The grid of the last free placement stays behind once 「桌面」 is a normal fence again.
        if !self.places_freely() {
            return None;
        }
        let (grid, placed) = self.desktop_free.as_ref()?;
        let moving: HashSet<ItemId> = drops.iter().map(|(id, _)| *id).collect();
        let taken: HashSet<(i32, i32)> = self
            .items
            .iter()
            .zip(placed)
            .filter(|(it, _)| !moving.contains(&it.id))
            .map(|(_, c)| *c)
            .collect();
        Some(grid.drop_cells(taken, cursor, drops))
    }

    /// Each selected item's centre less the press point (screen px), in `selected_ids` order,
    /// as a drag starts: a 「桌面」 that places its icons freely puts them where they land.
    pub(super) fn drag_offsets(&self) -> Vec<(ItemId, (i32, i32))> {
        let scale = self.scale();
        let (cw, _) = self.content_size_px();
        let width_dip = cw as f32 / scale;
        let layout = self.layout(width_dip);
        let fixed = layout.fixed_top();
        let (px, py) = self.ole_drag_press;
        let mut idx: Vec<usize> = self.selected.iter().copied().collect();
        idx.sort_unstable();
        idx.into_iter()
            .filter_map(|i| {
                let it = self.items.get(i)?;
                let c = layout.cell(i);
                let (x, w) = match layout {
                    ItemLayout::Grid(_) => (c.x, c.w),
                    ItemLayout::Rows { .. } => (0.0, width_dip),
                };
                let cx = self.content_x + ((x + w / 2.0) * scale).round() as i32;
                let cy = self.content_y
                    + ((c.y - self.scroll_y + fixed + c.h / 2.0) * scale).round() as i32;
                Some((it.id, (cx - px, cy - py)))
            })
            .collect()
    }

    /// 像桌面一样排列: how many more icons find a whole cell on the screen, one that no other
    /// fence covers and no icon stands in. None for a normal fence.
    pub(super) fn desktop_room(&self) -> Option<usize> {
        let area = self.desktop.as_ref()?;
        let scale = self.scale();
        let m = self.grid_metrics();
        let cell = (
            (m.cell_w * scale).round() as i32,
            (m.cell_h * scale).round() as i32,
        );
        let edge = (EDGE_DIP * scale).round() as i32;
        let grid = FreeGrid::new(&area.work, &area.covered, cell, edge);
        let cells = grid.blocked.iter().filter(|covered| !**covered).count();
        let taken = match self.desktop_free.as_ref() {
            // 自由摆放: the icons that stand in a cell of the screen.
            Some((_, placed)) => placed
                .iter()
                .filter(|c| grid.inside(**c) && !grid.blocked(**c))
                .count(),
            // In columns: the icons fill the cells in order.
            None => self.items.len().min(cells),
        };
        Some(cells.saturating_sub(taken))
    }

    /// 自由摆放: the cells the latest pass gave icons other than their saved ones, and the saved
    /// cells it placed them from; None when every icon has its saved cell.
    pub(super) fn desktop_free_changes(
        &self,
    ) -> Option<(BTreeMap<ItemId, [u16; 2]>, Vec<(ItemId, [u16; 2])>)> {
        let from = self.desktop.as_ref()?.free.clone()?;
        Some((from, self.desktop_free_sent.clone()?))
    }

    /// 自由摆放: the slot (content DIPs, as `arrange_desktop` makes them) of the cell saved for
    /// `id`, on the grid of the last placing. An icon that comes from another fence has its
    /// cell saved before it joins the list (`App::drop_on_free_desktop`), so `replace_items`
    /// can start it towards that cell instead of the spare one. None without a saved cell or
    /// a grid.
    pub(super) fn saved_slot(&self, id: ItemId) -> Option<CellRect> {
        let area = self.desktop.as_ref()?;
        let cell = area.free.as_ref()?.get(&id)?;
        let (grid, _) = self.desktop_free.as_ref()?;
        let r = grid.rect((i32::from(cell[0]), i32::from(cell[1])));
        let scale = self.scale();
        let m = self.grid_metrics();
        Some(CellRect {
            x: (r.left - area.work.left) as f32 / scale,
            y: (r.top - area.work.top) as f32 / scale,
            w: m.cell_w,
            h: m.cell_h,
        })
    }

    /// Whether the icons stay where they are dropped (自由摆放 on an arranged 「桌面」).
    pub(super) fn places_freely(&self) -> bool {
        self.desktop.as_ref().is_some_and(|d| d.free.is_some())
    }

    /// Height (px) a selected full name may take below its cell.
    fn desktop_unfold_px(&self) -> i32 {
        (unfold_room_dip(&self.grid_metrics()) * self.scale()).round() as i32
    }

    /// The selected icon whose shortened name unfolds (the anchor), and how many lines below
    /// its cell the full name takes (`unfold_cache`, filled by the redraw before the shape is
    /// made; the most lines while it is not filled yet).
    fn desktop_unfolded(&self) -> Option<(usize, u32)> {
        let a = self
            .anchor_index
            .filter(|a| *a < self.items.len() && self.selected.contains(a))?;
        let it = &self.items[a];
        if it.label.as_deref().unwrap_or(&it.name) == it.name {
            return None;
        }
        let lines = self
            .unfold_cache
            .as_ref()
            .filter(|c| c.id == it.id)
            .map_or(MAX_UNFOLD_LINES, |c| c.lines);
        let extra = lines.saturating_sub(u32::from(self.label_lines));
        (extra > 0).then_some((a, extra))
    }

    /// The window's shape (window px): the icon cells, plus room under the selected icon for
    /// its full name; clicks anywhere else reach the desktop. While icons move or leave, the
    /// shape also holds what is drawn outside the cells: the way of each icon that glides to
    /// its cell (from where it is drawn now), and the place of each icon that fades out. The
    /// shape used to be the new cells alone, so a loose icon that left was cut off in one
    /// frame and an icon on its way showed only where it crossed a cell.
    /// `prune_content_motion` asks for the shape again when they have come to rest.
    fn desktop_shape(&self) -> Vec<RECT> {
        let scale = self.scale();
        let px = |v: f32| (v * scale).round() as i32;
        let unfolded = self.desktop_unfolded();
        let line_h = self.grid_metrics().line_h;
        // Cells past the right edge of the work area (a 「桌面」 with more icons than cells) are
        // outside the window: they take no part in its shape.
        let width = self
            .desktop
            .as_ref()
            .map_or(i32::MAX, |d| d.work.right - d.work.left);
        let mut shape: Vec<RECT> = self
            .desktop_slots
            .iter()
            .take(self.items.len())
            .enumerate()
            .filter(|(_, c)| px(c.x + c.w) <= width + 1)
            .map(|(i, c)| {
                let room = match unfolded {
                    Some((a, extra)) if a == i => px(extra as f32 * line_h),
                    _ => 0,
                };
                RECT {
                    left: px(c.x),
                    top: px(c.y),
                    right: px(c.x + c.w),
                    bottom: px(c.y + c.h) + room,
                }
            })
            .collect();
        shape.extend(self.desktop_motion_rects().iter().map(|r| RECT {
            left: px(r.x),
            top: px(r.y),
            right: px(r.x + r.w),
            bottom: px(r.y + r.h),
        }));
        // The "+N" mark takes clicks too.
        if let Some((_, r)) = self.spill_mark() {
            shape.push(RECT {
                left: px(r.left),
                top: px(r.top),
                right: px(r.right),
                bottom: px(r.bottom),
            });
        }
        shape
    }

    /// What is drawn outside the cells while icons move or leave (content DIPs): the way of
    /// each icon that glides, from where its glide began to its cell, and the place of each
    /// icon that fades out. The window and its shape hold them until the icons are at rest.
    fn desktop_motion_rects(&self) -> Vec<CellRect> {
        let m = self.grid_metrics();
        let mut out: Vec<CellRect> = self
            .item_motion
            .values()
            .map(|t| {
                let (x0, x1) = (t.x.origin(), t.x.target());
                let (y0, y1) = (t.y.origin(), t.y.target());
                CellRect {
                    x: x0.min(x1),
                    y: y0.min(y1),
                    w: (x0 - x1).abs() + m.cell_w,
                    h: (y0 - y1).abs() + m.cell_h,
                }
            })
            .collect();
        out.extend(self.leaving.iter().map(|l| CellRect {
            x: l.x,
            y: l.y,
            w: l.w,
            h: l.h,
        }));
        out
    }

    /// Gives the window its shape when the cells or the selected icon changed (`force`: the
    /// cells were placed again).
    pub(super) fn sync_desktop_shape(&mut self, force: bool) {
        if !self.bare() {
            return;
        }
        let key = (self.desktop_unfolded(), self.items.len());
        if !force && self.desktop_shape_for == Some(key) {
            return;
        }
        self.desktop_shape_for = Some(key);
        let first = self.desktop_shape_pending.is_none();
        self.desktop_shape_pending = Some(self.desktop_shape());
        if first {
            window::post_message(self.hwnd, WM_APP_DESKTOP_SHAPE, 0, 0);
        }
    }

    /// The icons of 像桌面一样排列 that a rectangle on the desktop (screen px) touches: the
    /// icon itself or the name under it. Selects nothing.
    pub(super) fn desktop_items_touched(&self, band: RECT) -> HashSet<usize> {
        let mut hit = HashSet::new();
        if !self.bare() || self.desktop_slots.is_empty() {
            return hit;
        }
        let win = window::window_rect(self.hwnd);
        let scale = self.scale();
        // In the window's DIPs, like the cells.
        let band = CellRect {
            x: (band.left - win.left) as f32 / scale,
            y: (band.top - win.top) as f32 / scale,
            w: (band.right - band.left) as f32 / scale,
            h: (band.bottom - band.top) as f32 / scale,
        };
        let m = self.grid_metrics();
        for (i, c) in self.desktop_slots.iter().take(self.items.len()).enumerate() {
            if super::hit::band_on_icon_or_label(&m, c, &band) {
                hit.insert(i);
            }
        }
        hit
    }

    /// A rectangle drawn on the empty desktop (screen px) selects the icons it touches, as
    /// Explorer's rubber band selects desktop icons: the icon itself or the name under it,
    /// what a press there takes (`hit_item`). The empty rest of a cell is desktop: a
    /// rectangle begun there selected the cell's icon without touching it (stress round
    /// marquee-06). With Ctrl or Shift the icons selected when it started stay selected.
    /// Returns whether any icon is in the band.
    pub(super) fn band_desktop_items(&mut self, band: RECT) -> bool {
        if !self.bare() || self.desktop_slots.is_empty() {
            return false;
        }
        let hit = self.desktop_items_touched(band);
        let any = !hit.is_empty();
        let base = self.desktop_band_base.clone().unwrap_or_default();
        let selected: HashSet<usize> = if self.desktop_band_invert {
            base.symmetric_difference(&hit).copied().collect()
        } else {
            base.union(&hit).copied().collect()
        };
        if selected != self.selected {
            self.selected = selected;
            let _ = self.redraw_content();
        }
        any
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn a_band_in_the_empty_edge_of_a_cell_touches_no_icon() {
        use crate::layout::{CellRect, GridMetrics};
        let m = GridMetrics::for_icon_size(48, 2);
        let cell = CellRect {
            x: 4.0,
            y: 4.0,
            w: 80.0,
            h: 96.0,
        };
        let touched = |x: f32, y: f32, w: f32, h: f32| {
            crate::fence_window::hit::band_on_icon_or_label(&m, &cell, &CellRect { x, y, w, h })
        };
        // The icon is 48 wide in the middle of 80: with its 4 of slack, 12 are empty beside it.
        assert!(
            !touched(77.0, 20.0, 40.0, 20.0),
            "7 into the cell, beside the icon"
        );
        assert!(touched(60.0, 20.0, 40.0, 20.0), "reaches the icon");
        // The name's box is as wide as the cell, as for a press.
        let name = m.label_rect(cell);
        assert!(
            touched(77.0, name.y + 2.0, 40.0, 6.0),
            "7 into the cell, in the name's rows"
        );
        assert!(!touched(90.0, 20.0, 40.0, 60.0), "outside the cell");
    }

    #[test]
    fn cells_go_down_each_column_and_skip_the_ones_under_other_fences() {
        let work = rect(0, 0, 1000, 400);
        // Three rows of 100 px fit in 400 - 4; a fence covers the second row of column one.
        let covered = [rect(10, 150, 300, 190)];
        let cells = desktop_cells(&work, &covered, (80, 100), 4, 4);
        let tops: Vec<(i32, i32)> = cells.iter().map(|c| (c.left, c.top)).collect();
        assert_eq!(
            tops,
            vec![(4, 4), (4, 204), (84, 4), (84, 204), (164, 4)],
            "column one, its third row, then column two below the fence, then column three"
        );
    }

    /// The cells come from the fence's grid: a smaller icon, a narrower spacing or hidden
    /// labels fit more icons in a column, and hidden labels leave no room for a full name.
    #[test]
    fn desktop_cells_follow_the_icon_grid() {
        use crate::layout::GridSpec;
        let spec = |icon_size, label_lines, spacing| GridSpec {
            icon_size,
            label_lines,
            spacing,
            icon_align: pecofence_core::IconAlign::Left,
            layout: ViewLayout::Icons,
            blend_icons: true,
        };
        let work = rect(0, 0, 1000, 404);
        let rows = |g: GridSpec| {
            let m = g.metrics(16.0);
            let cells = desktop_cells(&work, &[], (m.cell_w as i32, m.cell_h as i32), 4, 40);
            cells.iter().filter(|c| c.left == 4).count()
        };
        // 48 px with two label lines: 80 x 96 cells, four to a column of 400 px.
        assert_eq!(rows(spec(48, 2, 0)), 4);
        assert_eq!(rows(spec(24, 2, 0)), 5, "72 px cells");
        assert_eq!(rows(spec(48, 2, -12)), 4, "88 px cells");
        assert_eq!(rows(spec(48, 0, 0)), 6, "64 px squares");
        assert_eq!(rows(spec(48, 0, -12)), 7, "56 px squares");
        assert_eq!(unfold_room_dip(&spec(48, 0, 0).metrics(16.0)), 0.0);
        assert_eq!(
            unfold_room_dip(&spec(48, 2, 0).metrics(16.0)),
            (MAX_UNFOLD_LINES - 2) as f32 * 16.0
        );
        // Windows' text size makes the label lines, and so the room, taller.
        assert_eq!(
            unfold_room_dip(&spec(48, 1, 0).metrics(20.0)),
            (MAX_UNFOLD_LINES - 1) as f32 * 20.0
        );
    }

    /// As on the Windows desktop, a press takes an icon only on the icon or its name: the top
    /// right of the cell (where a fence with a title has its roll-up arrow) is desktop.
    #[test]
    fn only_the_icon_and_its_name_take_a_press() {
        use crate::layout::GridSpec;
        let m = GridSpec {
            icon_size: 48,
            label_lines: 2,
            spacing: 0,
            icon_align: pecofence_core::IconAlign::Left,
            layout: ViewLayout::Icons,
            blend_icons: true,
        }
        .metrics(16.0);
        let cell = CellRect {
            x: 0.0,
            y: 0.0,
            w: m.cell_w,
            h: m.cell_h,
        };
        assert!(
            super::super::hit::on_icon_or_label(&m, &cell, 40.0, 30.0),
            "the icon"
        );
        assert!(
            super::super::hit::on_icon_or_label(&m, &cell, 40.0, 70.0),
            "the name"
        );
        assert!(
            !super::super::hit::on_icon_or_label(&m, &cell, 76.0, 4.0),
            "top right"
        );
        assert!(
            !super::super::hit::on_icon_or_label(&m, &cell, 4.0, 20.0),
            "beside the icon"
        );
    }

    /// A 1000 x 400 work area of 80 x 100 px cells, 4 px in: 12 columns of 3 rows.
    fn free_grid(covered: &[RECT]) -> FreeGrid {
        FreeGrid::new(&rect(0, 0, 1000, 400), covered, (80, 100), 4)
    }

    #[test]
    fn free_icons_keep_their_cells_and_new_ones_take_the_first_free_cells() {
        let g = free_grid(&[]);
        assert_eq!((g.cols, g.rows), (12, 3));
        assert_eq!(g.rect((2, 1)), rect(164, 104, 244, 204));
        let placed = g.place(
            &[Some((5, 2)), None, Some((0, 0)), None, Some((11, 1))],
            &[],
        );
        assert_eq!(
            placed,
            vec![(5, 2), (0, 1), (0, 0), (0, 2), (11, 1)],
            "saved cells stay; new icons fill column one from the top around them"
        );
    }

    #[test]
    fn only_new_icons_go_to_the_desktop_menu_click() {
        let cell = Some((3, 1));
        // A new file among icons that keep their cells: that one.
        assert_eq!(menu_asks(&[cell, None], false, true), vec![false, true]);
        // An empty 「桌面」 (everything in fences): the first new file goes there too.
        assert_eq!(menu_asks(&[None], false, true), vec![true]);
        // 自由摆放 just started (Windows' places are taken), or no click: none.
        assert_eq!(menu_asks(&[cell, None], true, true), vec![false, false]);
        assert_eq!(menu_asks(&[cell, None], false, false), vec![false, false]);
    }

    #[test]
    fn new_icons_after_a_desktop_menu_go_next_to_its_click_around_the_icons_there() {
        // #238: 新建 in the desktop menu opened over cell (6, 1), where an icon already stands
        // (listed after the new ones, so order gives the new ones no claim to it).
        let g = free_grid(&[]);
        let click = g.cell_at(6 * 80 + 4 + 40, 100 + 4 + 50);
        assert_eq!(click, (6, 1));
        let placed = g.place(
            &[Some(click), Some(click), Some((6, 1)), None],
            &[true, true, false, false],
        );
        assert_eq!(placed[2], (6, 1), "the icon standing there keeps its cell");
        let near = |c: (i32, i32)| (c.0 - 6).abs() <= 1 && (c.1 - 1).abs() <= 1;
        assert!(
            near(placed[0]) && near(placed[1]) && placed[0] != placed[1],
            "the new ones take the free cells next to the click: {placed:?}"
        );
        assert_eq!(
            placed[3],
            (0, 0),
            "an icon without the click takes the first free cell"
        );
    }

    #[test]
    fn a_fence_over_an_icon_moves_it_to_the_nearest_free_cell() {
        // The fence covers columns 4 and 5 of the middle row.
        let g = free_grid(&[rect(330, 150, 470, 190)]);
        let placed = g.place(&[Some((4, 1)), Some((5, 1)), Some((3, 1))], &[]);
        assert_eq!(placed[2], (3, 1), "an icon beside the fence stays");
        // (4, 1) has a taken cell and the fence beside it: up a row (100 px). (5, 1) goes
        // right, 80 px, the nearest.
        assert_eq!(placed[0], (4, 0));
        assert_eq!(placed[1], (6, 1));
        let mut unique = placed.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), placed.len(), "never two icons in one cell");
    }

    #[test]
    fn a_smaller_work_area_moves_icons_inside_without_stacking_them() {
        // Saved on a larger screen: column 20 and row 7 are past this grid's edges.
        let g = free_grid(&[]);
        let placed = g.place(
            &[Some((20, 0)), Some((11, 0)), Some((3, 7)), Some((11, 2))],
            &[],
        );
        assert_eq!(
            placed[1],
            (11, 0),
            "an icon whose cell is still here keeps it"
        );
        assert_eq!(
            placed[0],
            (10, 0),
            "the nearest free cell inside, beside the one that kept its cell"
        );
        assert_eq!(placed[2], (3, 2), "the bottom row of its column");
        assert_eq!(placed[3], (11, 2));
    }

    #[test]
    fn far_more_icons_than_cells_each_get_a_cell_of_their_own() {
        let g = free_grid(&[]);
        assert_eq!((g.cols, g.rows), (12, 3));
        // 700 new icons and one that saved a cell in the middle of the grid.
        let mut wanted = vec![None; 700];
        wanted.push(Some((5, 1)));
        let placed = g.place(&wanted, &[]);
        assert_eq!(placed.len(), 701);
        assert_eq!(placed[700], (5, 1), "the saved cell is kept");
        let distinct: HashSet<(i32, i32)> = placed.iter().copied().collect();
        assert_eq!(distinct.len(), 701, "no two icons share a cell");
        // The grid's own cells down the columns, then the columns past its right edge.
        assert_eq!(&placed[..4], &[(0, 0), (0, 1), (0, 2), (1, 0)]);
        assert_eq!(placed[34], (11, 2), "the last free cell of the grid");
        assert_eq!(
            placed[35],
            (12, 0),
            "the next icon is the first past the edge"
        );
        assert_eq!(placed[699], (233, 1));
        // An icon whose saved cell is taken, on a full grid: the first cell past the edge.
        let mut wanted: Vec<Option<(i32, i32)>> = (0..36).map(|i| Some((i / 3, i % 3))).collect();
        wanted.push(Some((4, 2)));
        assert_eq!(g.place(&wanted, &[])[36], (12, 0));
    }

    #[test]
    fn a_full_grid_puts_the_rest_past_the_right_edge() {
        let g = FreeGrid::new(&rect(0, 0, 168, 208), &[], (80, 100), 4);
        assert_eq!((g.cols, g.rows), (2, 2));
        let placed = g.place(&[None, None, None, None, None, Some((0, 0))], &[]);
        assert_eq!(placed[5], (0, 0), "the saved cell wins over the new icons");
        assert_eq!(&placed[..5], &[(0, 1), (1, 0), (1, 1), (2, 0), (2, 1)]);
    }

    #[test]
    fn dropped_icons_land_under_their_centres_around_the_icons_that_stay() {
        let g = free_grid(&[]);
        let (a, b, c) = (ItemId::new_v4(), ItemId::new_v4(), ItemId::new_v4());
        // An icon stays in (7, 1); A is grabbed at (500, 160), B was one cell below it and C
        // one cell to its right, where the icon that stays is.
        let taken = HashSet::from([(7, 1)]);
        let cells = g.drop_cells(
            taken,
            (500, 160),
            &[(b, (500, 254)), (c, (580, 154)), (a, (504, 154))],
        );
        let find = |id| cells.iter().find(|(i, _)| *i == id).unwrap().1;
        assert_eq!(
            find(a),
            [6, 1],
            "the grabbed icon takes the cell under the cursor"
        );
        assert_eq!(find(b), [6, 2]);
        assert_eq!(
            find(c),
            [8, 1],
            "beside the icon that stays (80 px away, not 100)"
        );
        assert_eq!(cells[0].0, a, "the grabbed icon claims its cell first");
        // A point off the work area lands in the nearest cell inside it.
        assert_eq!(g.cell_at(-50, 900), (0, 2));
        assert_eq!(g.cell_at(5000, 10), (11, 0));
    }

    /// #204: an icon takes the column and row it has on Windows' own grid, whatever Windows'
    /// spacing; one Windows has on another monitor takes the cell nearest to its place.
    #[test]
    fn windows_places_keep_their_column_and_row() {
        let g = free_grid(&[]);
        // Windows' grid: 75 x 86 px, its first icon 2 px in from the work area's corner.
        let at = |c: i32, r: i32| (2 + c * 75, 3 + r * 86);
        let sp = (75, 86);
        assert_eq!(g.windows_cell(at(0, 0), sp), Some((0, 0)));
        assert_eq!(
            g.windows_cell(at(3, 2), sp),
            Some((3, 2)),
            "Windows' fourth column stays the fourth, though 3 x 75 px is in this grid's third"
        );
        assert_eq!(g.windows_cell(at(5, 1), sp), Some((5, 1)));
        // Windows has 13 columns and 4 rows here (1000 / 75, 400 / 86), this grid 12 and 3:
        // Windows' last column and row, past this grid's edges, are this grid's last ones.
        assert_eq!(g.windows_cell(at(12, 3), sp), Some((11, 2)));
        assert_eq!(
            g.windows_cell(at(11, 0), sp),
            Some((11, 0)),
            "fits: the same"
        );
        // A place between two of Windows' columns (将图标与网格对齐 off) takes the nearer one.
        assert_eq!(g.windows_cell((2 + 75 + 40, 3), sp), Some((2, 0)));
        // Another monitor, left of this one: the nearest cell, in the first column.
        assert_eq!(g.windows_cell((-600, 220), sp), Some((0, 2)));
        assert_eq!(
            g.windows_cell((10, 10), (0, 86)),
            None,
            "no grid to count on"
        );
    }

    /// Two monitors, the other one on the left (PF-Win11-2): an icon from there, listed first,
    /// wants the cell nearest its place, 0,0, where the Recycle Bin stands on this monitor. The
    /// bin keeps it; the other monitor's icon takes the free cell nearest to it.
    #[test]
    fn an_icon_from_another_monitor_never_takes_a_cell_of_this_one() {
        let g = free_grid(&[]);
        let sp = (76, 102);
        let from_left = g.windows_cell((-1905, 2), sp);
        let bin = g.windows_cell((14, 2), sp);
        assert_eq!((from_left, bin), (Some((0, 0)), Some((0, 0))));
        assert!(!g.on_work((-1905, 2)) && g.on_work((14, 2)));
        let placed = g.place(&[from_left, bin, Some((0, 1))], &[true, false, false]);
        assert_eq!(placed[1], (0, 0), "the bin keeps its own cell");
        assert_eq!(placed[2], (0, 1));
        assert_eq!(
            placed[0],
            (1, 0),
            "the nearest free cell (80 px right, not 100 down)"
        );
        // Without the mark it was the other way round: the first in the list took 0,0.
        assert_eq!(g.place(&[from_left, bin], &[])[0], (0, 0));
    }

    /// After a scale change Explorer reports its spacing in the scale it started at (measured on
    /// the test box): 76 x 104 at 150 % with icons 114 x 156 apart, 114 x 153 back at 100 %.
    #[test]
    fn windows_spacing_follows_the_monitor_scale() {
        let at = |spacing, explorer_dpi| WindowsIconPlaces {
            spacing,
            explorer_dpi,
            places: BTreeMap::new(),
        };
        assert_eq!(at((76, 104), Some(96)).spacing_at(1.5), (114, 156));
        assert_eq!(at((114, 153), Some(144)).spacing_at(1.0), (76, 102));
        assert_eq!(at((114, 156), Some(144)).spacing_at(1.5), (114, 156));
        assert_eq!(
            at((76, 102), None).spacing_at(1.5),
            (76, 102),
            "not known: as reported"
        );
    }

    #[test]
    fn windows_places_fill_the_grid_without_stacking_icons() {
        let g = free_grid(&[]);
        let sp = (75, 86);
        // A dense first column of Windows' four rows (this grid has three), and Windows' two
        // right-most columns.
        let asked: Vec<Option<(i32, i32)>> =
            [(0, 0), (0, 1), (0, 2), (0, 3), (12, 0), (11, 0), (12, 1)]
                .iter()
                .map(|&(c, r)| g.windows_cell((2 + c * 75, 3 + r * 86), sp))
                .collect();
        let placed = g.place(&asked, &[]);
        assert_eq!(&placed[..3], &[(0, 0), (0, 1), (0, 2)]);
        assert_eq!(
            placed[3],
            (1, 2),
            "the one more than fits goes beside the column's end"
        );
        assert_eq!(
            &placed[4..],
            &[(11, 0), (10, 0), (11, 1)],
            "far right stays far right"
        );
        let mut unique = placed.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), placed.len(), "never two icons in one cell");
    }

    #[test]
    fn an_empty_desktop_still_has_the_cell_a_drop_takes() {
        let cells = desktop_cells(&rect(0, 0, 500, 500), &[], (80, 100), 4, 0);
        assert_eq!(cells, vec![rect(4, 4, 84, 104)]);
    }
}
