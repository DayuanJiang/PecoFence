//! Icon grid layout in DIPs: cell geometry, hit testing, scrolling extents.

use pecofence_core::{DateBucket, FenceView, IconAlign, ViewLayout};

/// Left edge of the fence title (DIPs): the first icon column lines up with it.
const TITLE_X: f32 = 16.0;

pub use pecofence_core::model::{ICON_SIZE_MAX, ICON_SIZE_MIN, ICON_SIZE_STEP};

pub fn is_icon_size(size: u64) -> bool {
    (ICON_SIZE_MIN as u64..=ICON_SIZE_MAX as u64).contains(&size)
        && size.is_multiple_of(ICON_SIZE_STEP as u64)
}

/// The four sizes of the fence menu, which Ctrl+wheel steps through: 32 / 48 / 96 are the
/// desktop's small / medium / large, 64 sits between.
pub const ICON_SIZE_PRESETS: [u32; 4] = [32, 48, 64, 96];

/// The preset after `cur` (before it with `larger` false), from any size; `None` at the ends.
pub fn step_icon_preset(cur: u32, larger: bool) -> Option<u32> {
    if larger {
        ICON_SIZE_PRESETS.iter().copied().find(|s| *s > cur)
    } else {
        ICON_SIZE_PRESETS.iter().rev().copied().find(|s| *s < cur)
    }
}

/// What a fence's items are laid out from: the window takes it as one value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridSpec {
    pub icon_size: u32,
    pub label_lines: u8,
    /// Icon spacing in DIPs (`FenceView::spacing`).
    pub spacing: i32,
    pub icon_align: IconAlign,
    pub layout: ViewLayout,
}

impl GridSpec {
    pub fn of(view: &FenceView) -> Self {
        Self {
            icon_size: view.icon_size,
            label_lines: view.label_lines,
            spacing: view.spacing,
            icon_align: view.icon_align,
            layout: view.layout,
        }
    }

    /// The icon grid's cells for label lines `line_h` DIPs high.
    pub fn metrics(&self, line_h: f32) -> GridMetrics {
        GridMetrics::for_icon_size(self.icon_size, self.label_lines)
            .with_line_h(line_h)
            .with_spacing(self.spacing)
    }

    /// The icon grid of `count` items in `width` DIPs, its short rows aligned.
    pub fn grid(&self, line_h: f32, width: f32, count: usize, spans: &[GroupSpan]) -> Grid {
        self.grid_zoomed(line_h, width, count, spans, 1.0)
    }

    /// The same grid with every length times `zoom`: a zoomed fence lays its icons out at a
    /// larger scale and keeps the column count of the resting grid (`fence_window/zoom.rs`).
    pub fn grid_zoomed(
        &self,
        line_h: f32,
        width: f32,
        count: usize,
        spans: &[GroupSpan],
        zoom: f32,
    ) -> Grid {
        Grid::grouped(self.metrics(line_h).scaled(zoom), width, count, spans)
            .centred(self.icon_align == IconAlign::Center)
            .right_aligned(self.icon_align == IconAlign::Right)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridMetrics {
    pub icon: f32,
    pub cell_w: f32,
    pub cell_h: f32,
    pub pad_x: f32,
    pub pad_y: f32,
    pub label_lines: u8,
    pub line_h: f32,
    /// Top pad above the icon and gap between icon and label; the renderer positions the icon
    /// and label from these so a spacing change cannot push the label out of the cell.
    pub icon_top: f32,
    pub label_gap: f32,
}

impl GridMetrics {
    pub fn for_icon_size(icon: u32, label_lines: u8) -> Self {
        let icon = icon as f32;
        let line_h = 16.0;
        Self {
            icon,
            // 4 px grid: icon + 32 wide (32→64, 48→80, 64→96, 96→128) so a 72 DIP label holds
            // six 12 px CJK glyphs (the 96 px desktop "large" size gets a 120 DIP label); no
            // side padding, so the first icon's left edge lands on the title's x = 16. 8 top
            // pad, 4 icon→label gap, two 16 px label lines, 4 bottom. Without labels the cell
            // is a square with 8 around the icon.
            cell_w: if label_lines == 0 {
                icon + 16.0
            } else {
                icon + 32.0
            },
            cell_h: Self::cell_h_for(icon, line_h, label_lines),
            pad_x: 0.0,
            pad_y: 8.0,
            label_lines,
            line_h,
            icon_top: 8.0,
            label_gap: 4.0,
        }
        .align_bare_icons()
    }

    /// Every length of the grid times `k`: a zoomed fence lays its icons out at a larger
    /// scale, keeping the column count of the resting grid (labels keep their font size).
    pub fn scaled(mut self, k: f32) -> Self {
        if (k - 1.0).abs() < f32::EPSILON {
            return self;
        }
        self.icon *= k;
        self.cell_w *= k;
        self.cell_h *= k;
        self.pad_x *= k;
        self.pad_y *= k;
        self.line_h *= k;
        self.icon_top *= k;
        self.label_gap *= k;
        self
    }

    /// Side padding puts the first icon of a grid without labels on the title's x. A labelled
    /// cell gets there through its 16 DIPs on each side of the icon. A bare cell wider than that
    /// (spacing above 16) starts at the edge instead.
    fn align_bare_icons(mut self) -> Self {
        if self.label_lines == 0 {
            self.pad_x = (TITLE_X - (self.cell_w - self.icon) / 2.0).max(0.0);
        }
        self
    }

    /// Label line height from the system icon-title font (Accessibility text scaling): the
    /// cell grows with it, rounded up to the 4 px grid so cells stay on the grid (16 for the
    /// default 12 px font, i.e. a no-op). Apply before `with_spacing`.
    pub fn with_line_h(mut self, line_h: f32) -> Self {
        let line_h = (line_h.max(1.0) / 4.0).ceil() * 4.0;
        self.line_h = line_h;
        self.cell_h = Self::cell_h_for(self.icon, line_h, self.label_lines);
        self
    }

    /// 8 top pad, the icon, then the label (4 gap + its lines) and 4 bottom; with no label
    /// lines, 8 bottom.
    fn cell_h_for(icon: f32, line_h: f32, label_lines: u8) -> f32 {
        if label_lines == 0 {
            icon + 16.0
        } else {
            icon + 8.0 + 4.0 + line_h * label_lines as f32 + 4.0
        }
    }

    /// Fences "icon spacing" in DIPs: the cell grows by `px` in width and by 3/4 of that in
    /// height, rounded to the 4 px grid. Compact is -12 (-12 / -8), Loose 16 (+16 / +12). A
    /// shorter cell takes the height from the pad above the icon, the gap under it and the pad
    /// under the label at 2:1:1, so the label still ends inside the cell. A taller one adds it
    /// under the label. Cells without labels stay square around the centred icon: they grow by
    /// `px` each way and shrink by 8 at most, which compact reaches.
    pub fn with_spacing(mut self, px: i32) -> Self {
        use pecofence_core::Spacing;
        let px = px.clamp(Spacing::PX_MIN, Spacing::PX_MAX) as f32;
        if self.label_lines == 0 {
            let delta = px.max(-8.0);
            self.cell_w += delta;
            self.cell_h += delta;
            self.icon_top += delta / 2.0;
            return self.align_bare_icons();
        }
        let dh = (px * 0.75 / 4.0).round() * 4.0;
        self.cell_w += px;
        self.cell_h += dh;
        if dh < 0.0 {
            self.icon_top += dh / 2.0;
            self.label_gap += dh / 4.0;
        }
        self
    }

    /// Outer fence width in DIPs holding exactly `cols` icon columns; this is the value column
    /// snapping converges to, so new fences must be created at it.
    pub fn width_for_columns(&self, cols: u32) -> f32 {
        self.pad_x * 2.0 + cols.max(1) as f32 * self.cell_w
    }

    /// The label box under the icon of `cell`. Without labels it has no height, so it never
    /// takes a click, and the rename edit and the keyboard menu open right under the icon.
    pub fn label_rect(&self, cell: CellRect) -> CellRect {
        CellRect {
            x: cell.x,
            y: cell.y + self.icon_top + self.icon + self.label_gap,
            w: cell.w,
            h: self.line_h * self.label_lines as f32,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl CellRect {
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h
    }
}

/// Height of a "按时间分组" section header band (DIPs): 24 keeps the 4 px grid and sits just
/// under the 28 DIP details header and row height.
pub const GROUP_HEADER_H: f32 = 24.0;

/// Spare device px below the content of a fence at a fitting or whole-row height (title bar +
/// content + this).
pub const FIT_SLACK_PX: i32 = 2;

/// A contiguous run of the (already sorted) items shown as one section: under a dated header,
/// or — for the leading namespace items (Recycle Bin …) that have no date — under none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroupSpan {
    pub first: usize,
    pub len: usize,
    pub bucket: Option<DateBucket>,
}

impl GroupSpan {
    pub fn has_header(&self) -> bool {
        self.bucket.is_some()
    }
}

/// Splits the items into runs of equal bucket, in delivered order (`reverse` may flip the
/// sort, so runs are detected rather than assumed descending). Empty input = no spans.
pub fn group_spans(buckets: impl IntoIterator<Item = Option<DateBucket>>) -> Vec<GroupSpan> {
    let mut spans: Vec<GroupSpan> = Vec::new();
    for (i, bucket) in buckets.into_iter().enumerate() {
        match spans.last_mut() {
            Some(last) if last.bucket == bucket => last.len += 1,
            _ => spans.push(GroupSpan {
                first: i,
                len: 1,
                bucket,
            }),
        }
    }
    spans
}

/// A section header to draw: its band in scrollable-content DIPs and the group it heads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroupHeader {
    pub rect: CellRect,
    pub group: usize,
    pub bucket: DateBucket,
}

/// Vertical structure shared by the icon grid and the row layouts: every group is an optional
/// header band followed by a block of whole rows of `cols` cells, `row_h` apart (the row
/// pitch). Ungrouped = one headerless group holding everything, which reproduces the plain
/// grid exactly.
#[derive(Clone, Debug)]
pub struct Bands {
    cols: usize,
    row_h: f32,
    count: usize,
    groups: Vec<Band>,
    content_height: f32,
}

#[derive(Clone, Copy, Debug)]
struct Band {
    span: GroupSpan,
    /// Top of the header band (== `rows_y` without a header).
    top: f32,
    rows_y: f32,
    rows: usize,
}

impl Band {
    fn end(&self) -> usize {
        self.span.first + self.span.len
    }

    fn bottom(&self, row_h: f32) -> f32 {
        self.rows_y + self.rows as f32 * row_h
    }
}

impl Bands {
    fn new(cols: usize, row_h: f32, pad_y: f32, count: usize, spans: &[GroupSpan]) -> Self {
        let cols = cols.max(1);
        let single = [GroupSpan {
            first: 0,
            len: count,
            bucket: None,
        }];
        // The spans must tile 0..count; anything else falls back to the plain layout.
        let tiles = spans.first().is_some_and(|s| s.first == 0)
            && spans
                .windows(2)
                .all(|w| w[0].first + w[0].len == w[1].first)
            && spans.last().is_some_and(|s| s.first + s.len == count);
        let spans: &[GroupSpan] = if tiles { spans } else { &single };
        let mut y = pad_y;
        let mut groups = Vec::with_capacity(spans.len());
        for &span in spans {
            let top = y;
            if span.has_header() {
                y += GROUP_HEADER_H;
            }
            let rows = span.len.div_ceil(cols);
            groups.push(Band {
                span,
                top,
                rows_y: y,
                rows,
            });
            y += rows as f32 * row_h;
        }
        Self {
            cols,
            row_h,
            count,
            groups,
            content_height: y + pad_y,
        }
    }

    fn total_rows(&self) -> usize {
        self.groups.iter().map(|g| g.rows).sum()
    }

    fn is_grouped(&self) -> bool {
        self.groups.len() > 1 || self.groups[0].span.has_header()
    }

    /// Index of the band holding `index`; indices past the end land in the last band (the
    /// insertion caret after the last item).
    fn band_index(&self, index: usize) -> usize {
        self.groups
            .iter()
            .position(|g| index < g.end())
            .unwrap_or(self.groups.len() - 1)
    }

    /// (band index, row in the band, column) of `index`.
    fn place(&self, index: usize) -> (usize, usize, usize) {
        let gi = self.band_index(index);
        let local = index.saturating_sub(self.groups[gi].span.first);
        (gi, local / self.cols, local % self.cols)
    }

    fn cell_y(&self, index: usize) -> f32 {
        let (gi, row, _) = self.place(index);
        self.groups[gi].rows_y + row as f32 * self.row_h
    }

    fn band_at(&self, y: f32) -> Option<&Band> {
        self.groups
            .iter()
            .find(|g| y >= g.top && y < g.bottom(self.row_h))
    }

    /// Item at column `col` under `y`: None inside a header band, in the empty tail of a
    /// group's last row, or outside every band (so a point never maps into another group).
    fn hit(&self, col: usize, y: f32) -> Option<usize> {
        let g = self.band_at(y)?;
        if y < g.rows_y || col >= self.cols {
            return None;
        }
        let row = ((y - g.rows_y) / self.row_h).floor() as usize;
        let i = g.span.first + row * self.cols + col;
        (row < g.rows && i < g.end()).then_some(i)
    }

    /// Band for an insertion point: the one under `y`, else the first / last.
    fn band_near(&self, y: f32) -> &Band {
        self.band_at(y).unwrap_or_else(|| {
            if y < self.groups[0].top {
                &self.groups[0]
            } else {
                &self.groups[self.groups.len() - 1]
            }
        })
    }

    /// Insertion slot from a floored row and the caller's rounded column, clamped to the
    /// group under the point (grouping never applies to Manual sort, so this only matters for
    /// the single headerless group, where it is the plain-grid formula).
    fn insertion(&self, y: f32, col: usize) -> usize {
        let g = self.band_near(y);
        let row = ((y - g.rows_y) / self.row_h).floor().max(0.0) as usize;
        (g.span.first + row * self.cols + col.min(self.cols)).min(g.end())
    }

    /// Row variant: the nearest row boundary.
    fn insertion_rounded(&self, y: f32) -> usize {
        let g = self.band_near(y);
        let row = ((y - g.rows_y) / self.row_h).round().max(0.0) as usize;
        (g.span.first + row).min(g.end())
    }

    fn headers(&self, width: f32) -> Vec<GroupHeader> {
        self.groups
            .iter()
            .enumerate()
            .filter_map(|(i, g)| {
                Some(GroupHeader {
                    rect: CellRect {
                        x: 0.0,
                        y: g.top,
                        w: width,
                        h: GROUP_HEADER_H,
                    },
                    group: i,
                    bucket: g.span.bucket?,
                })
            })
            .collect()
    }

    /// Header band of the group `index` opens, if it has one.
    fn header_of_first(&self, index: usize, width: f32) -> Option<CellRect> {
        let g = self.groups.iter().find(|g| index < g.end())?;
        (g.span.first == index && g.span.has_header()).then_some(CellRect {
            x: 0.0,
            y: g.top,
            w: width,
            h: GROUP_HEADER_H,
        })
    }

    /// The row `steps` rows (signed) away from the row of `index`, crossing group boundaries:
    /// (band index, row), or None when the list ends before all steps are taken.
    fn row_step(&self, index: usize, steps: i32) -> Option<(usize, usize)> {
        let (mut gi, mut row, _) = self.place(index);
        for _ in 0..steps.unsigned_abs() {
            if steps > 0 {
                if row + 1 < self.groups[gi].rows {
                    row += 1;
                } else {
                    gi = (gi + 1..self.groups.len()).find(|&j| self.groups[j].rows > 0)?;
                    row = 0;
                }
            } else if row > 0 {
                row -= 1;
            } else {
                gi = (0..gi).rev().find(|&j| self.groups[j].rows > 0)?;
                row = self.groups[gi].rows - 1;
            }
        }
        Some((gi, row))
    }

    /// Item indices in row `row` of band `gi`.
    fn row_items(&self, gi: usize, row: usize) -> std::ops::Range<usize> {
        let g = &self.groups[gi];
        let start = g.span.first + row * self.cols;
        start..(start + self.cols).min(g.end())
    }

    /// Items in the row under `y`: 0 in a header band and outside every row.
    fn row_len_at(&self, y: f32) -> usize {
        let Some(gi) = self
            .groups
            .iter()
            .position(|g| y >= g.rows_y && y < g.bottom(self.row_h))
        else {
            return 0;
        };
        let row = ((y - self.groups[gi].rows_y) / self.row_h).floor() as usize;
        self.row_items(gi, row).len()
    }

    /// Items in the row an insertion at `y` lands in (the row `insertion` picks).
    fn insertion_row_len(&self, y: f32) -> usize {
        let g = self.band_near(y);
        let row = ((y - g.rows_y) / self.row_h).floor().max(0.0) as usize;
        let start = g.span.first + row * self.cols;
        g.end().saturating_sub(start).min(self.cols)
    }

    fn neighbour(
        &self,
        index: usize,
        dx: i32,
        dy: i32,
        count: usize,
        centre_x: impl Fn(usize) -> f32,
    ) -> Option<usize> {
        let count = count.min(self.count);
        if count == 0 || index >= count {
            return None;
        }
        if dy == 0 {
            let last = count as i64 - 1;
            return Some((index as i64 + i64::from(dx)).clamp(0, last) as usize);
        }
        let (gi, row) = self.row_step(index, dy)?;
        let cx = centre_x(index);
        self.row_items(gi, row)
            .filter(|&i| i < count)
            .min_by(|&a, &b| {
                (centre_x(a) - cx)
                    .abs()
                    .total_cmp(&(centre_x(b) - cx).abs())
            })
    }
}

/// Lays out `count` items inside a content area of `width` DIPs (below the title bar), with
/// vertical scroll offset `scroll_y`. Returns cell rects in content-local DIPs (already scrolled).
/// With group spans, every group starts a fresh row block under its header band.
pub struct Grid {
    pub metrics: GridMetrics,
    pub columns: usize,
    /// Column pitch: the cell width plus an equal share of the width left over after the
    /// whole columns, so the grid fills any fence width (Explorer's auto-arrange). Cells keep
    /// `metrics.cell_w` and sit centred in their pitch.
    pub pitch: f32,
    pub content_height: f32,
    bands: Bands,
    /// 图标对齐 居中: a row with fewer items than columns sits in the middle (`centred`).
    centre: bool,
    /// 图标对齐 右对齐: every row fills from the right edge (`right_aligned`).
    rtl: bool,
    /// 像桌面一样排列 (`Fence::desktop_layout`): one fixed cell per item in list order, plus
    /// one for a drop after the last (`with_slots`). Empty = the usual rows.
    slots: Vec<CellRect>,
    /// 自由摆放: the slots stand anywhere on the desktop, not down the columns in list order.
    free: bool,
}

impl Grid {
    #[cfg(test)]
    pub fn new(metrics: GridMetrics, width: f32, count: usize) -> Self {
        Self::grouped(metrics, width, count, &[])
    }

    pub fn grouped(metrics: GridMetrics, width: f32, count: usize, spans: &[GroupSpan]) -> Self {
        let usable = (width - metrics.pad_x * 2.0).max(metrics.cell_w);
        let columns = ((usable / metrics.cell_w).floor() as usize).max(1);
        let bands = Bands::new(columns, metrics.cell_h, metrics.pad_y, count, spans);
        Self {
            metrics,
            columns,
            pitch: usable / columns as f32,
            content_height: bands.content_height,
            bands,
            centre: false,
            rtl: false,
            slots: Vec::new(),
            free: false,
        }
    }

    /// 像桌面一样排列: the items take `slots` in order, top to bottom down each column as on the
    /// Windows desktop; the window computes them from its work area and the fences over it.
    /// The content is as tall as the cells of the `count` items.
    pub fn with_slots(mut self, slots: Vec<CellRect>, count: usize) -> Self {
        if !slots.is_empty() {
            self.content_height = slots
                .iter()
                .take(count.max(1))
                .map(|c| c.y + c.h)
                .fold(0.0, f32::max);
            self.slots = slots;
        }
        self
    }

    pub fn has_slots(&self) -> bool {
        !self.slots.is_empty()
    }

    /// 自由摆放: the slots are where the icons were put, so the arrow keys go by place only.
    pub fn placed_freely(mut self, on: bool) -> Self {
        self.free = on;
        self
    }

    /// Keyboard neighbour among fixed slots: up / down step along the list (it runs down the
    /// columns); left / right go to the nearest item in the next column that way. Placed
    /// freely (自由摆放), every arrow goes to the nearest item that way, the ones in the same
    /// row (or column) first, as on a Windows desktop without 自动排列图标.
    fn slot_neighbour(&self, index: usize, dx: i32, dy: i32, count: usize) -> Option<usize> {
        let count = count.min(self.slots.len());
        if count == 0 || index >= count {
            return None;
        }
        if self.free {
            let c = self.slots[index];
            let (ax, ay) = (dx.signum() as f32, dy.signum() as f32);
            return (0..count)
                .filter(|&i| (self.slots[i].x - c.x) * ax + (self.slots[i].y - c.y) * ay > 0.5)
                .min_by(|&a, &b| {
                    let d = |i: usize| {
                        let (sx, sy) = (self.slots[i].x - c.x, self.slots[i].y - c.y);
                        let along = (sx * ax + sy * ay).abs();
                        let across = (sx * ay - sy * ax).abs();
                        across * 4.0 + along
                    };
                    d(a).total_cmp(&d(b))
                });
        }
        if dx == 0 {
            let last = count as i64 - 1;
            return Some((index as i64 + i64::from(dy)).clamp(0, last) as usize);
        }
        let c = self.slots[index];
        (0..count)
            .filter(|&i| (self.slots[i].x - c.x) * dx as f32 > 0.5)
            .min_by(|&a, &b| {
                let d = |i: usize| {
                    let s = self.slots[i];
                    (s.x - c.x).abs() * 4.0 + (s.y - c.y).abs()
                };
                d(a).total_cmp(&d(b))
            })
    }

    /// 图标对齐 居中 (#154): a row that does not fill the columns, the last one too, moves
    /// right by half the width its missing cells leave, so that width is split on both sides.
    pub fn centred(mut self, on: bool) -> Self {
        self.centre = on;
        self
    }

    /// 图标对齐 右对齐 (GitHub #222): the columns count from the right edge, so the first item
    /// of every row stands at the right and the next one to its left. A row that is not full
    /// (the last one) keeps its items against the right edge, and an item added at the end
    /// takes the free cell to their left: no other icon moves. Clicks, the arrow keys, the
    /// selection rectangle and the insertion mark all go by the mirrored cells.
    pub fn right_aligned(mut self, on: bool) -> Self {
        self.rtl = on;
        self
    }

    /// How far a row of `len` items moves right; an empty row counts as one item (where the
    /// first item of an empty fence goes).
    fn row_shift(&self, len: usize) -> f32 {
        if !self.centre || self.rtl {
            return 0.0;
        }
        self.columns.saturating_sub(len.max(1)) as f32 * self.pitch / 2.0
    }

    /// The column on screen (counted from the left) of the list's column `col`, and back.
    fn mirror(&self, col: usize) -> usize {
        if self.rtl {
            self.columns.saturating_sub(1 + col)
        } else {
            col
        }
    }

    /// Rect of item `index` in content coordinates (before scrolling). Cells sit centred in
    /// their column pitch.
    pub fn cell(&self, index: usize) -> CellRect {
        if let Some(last) = self.slots.last() {
            return self.slots.get(index).copied().unwrap_or(*last);
        }
        let (gi, row, col) = self.bands.place(index);
        let shift = self.row_shift(self.bands.row_items(gi, row).len());
        CellRect {
            x: self.metrics.pad_x
                + shift
                + self.mirror(col) as f32 * self.pitch
                + (self.pitch - self.metrics.cell_w) / 2.0,
            y: self.bands.groups[gi].rows_y + row as f32 * self.bands.row_h,
            w: self.metrics.cell_w,
            h: self.metrics.cell_h,
        }
    }

    /// Index of the item under a content-local point (already adjusted for scroll).
    pub fn hit_test(&self, x: f32, y: f32, count: usize) -> Option<usize> {
        if self.has_slots() {
            return (0..count.min(self.slots.len())).find(|&i| self.slots[i].contains(x, y));
        }
        let row_x = x - self.row_shift(self.bands.row_len_at(y));
        if row_x < self.metrics.pad_x || y < self.metrics.pad_y {
            return None;
        }
        let col = ((row_x - self.metrics.pad_x) / self.pitch).floor() as usize;
        if col >= self.columns {
            return None;
        }
        let idx = self.bands.hit(self.mirror(col), y)?;
        (idx < count && self.cell(idx).contains(x, y)).then_some(idx)
    }

    /// Maximum scroll offset for a viewport of `view_height` DIPs.
    pub fn max_scroll(&self, view_height: f32) -> f32 {
        (self.content_height - view_height).max(0.0)
    }

    /// Insertion index for a drop at content-local point (nearest cell boundary).
    pub fn insertion_index(&self, x: f32, y: f32, count: usize) -> usize {
        if count == 0 {
            return 0;
        }
        if self.has_slots() {
            // The cell nearest the point; the drop goes before it in its upper half and after
            // it in its lower half (the items run down the columns), as the grid takes the
            // nearest cell boundary.
            let centre = |c: &CellRect| (c.x + c.w / 2.0, c.y + c.h / 2.0);
            let dist = |c: &CellRect| {
                let (cx, cy) = centre(c);
                (cx - x).powi(2) + (cy - y).powi(2)
            };
            let Some(k) = (0..=count.min(self.slots.len() - 1))
                .min_by(|&a, &b| dist(&self.slots[a]).total_cmp(&dist(&self.slots[b])))
            else {
                return count;
            };
            let after = k < count && y > centre(&self.slots[k]).1;
            return (k + after as usize).min(count);
        }
        let row_x = x - self.row_shift(self.bands.insertion_row_len(y));
        let colf = if self.rtl {
            // Slots count from the right edge of the last column.
            self.columns as f32 - (row_x - self.metrics.pad_x) / self.pitch
        } else {
            (row_x - self.metrics.pad_x) / self.pitch
        };
        self.bands
            .insertion(y, colf.max(0.0).round() as usize)
            .min(count)
    }

    fn centre_x(&self, index: usize) -> f32 {
        let c = self.cell(index);
        c.x + c.w / 2.0
    }
}

/// Row metrics for the List / Details layouts (DIPs). Rows are one line of their text (the
/// icon-label font, which Settings › Accessibility › Text size makes larger) plus 12, and 28 at
/// least: 28 at the default 12 DIP text, 32 and 36 at 15 and 18 DIPs (text size 125 % and
/// 150 %; Explorer's rows are 28, 31 and 36). The small icon stays 20 DIPs. Details adds a
/// header as tall as a row that stays put while the rows scroll.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowMetrics {
    pub row_h: f32,
    pub icon: f32,
    pub header_h: f32,
    pub pad_y: f32,
}

impl RowMetrics {
    /// `line_h`: one line of the row text in DIPs (16 at the default 12 DIP text).
    pub fn list(line_h: f32) -> Self {
        Self {
            row_h: (line_h + 12.0).round().max(28.0),
            icon: 20.0,
            header_h: 0.0,
            pad_y: 4.0,
        }
    }

    pub fn details(line_h: f32) -> Self {
        let list = Self::list(line_h);
        Self {
            header_h: list.row_h,
            ..list
        }
    }

    /// The rows' icon for a fence's 「图标大小」 (feedback #120): 20 DIPs at the default 48 and
    /// in proportion to it, 16 to 48; an icon taller than the row text makes the row taller.
    /// The details header keeps the height of the text.
    pub fn with_icon_size(self, icon_size: u32) -> Self {
        let icon = (icon_size as f32 * 20.0 / 48.0).round().clamp(16.0, 48.0);
        Self {
            row_h: self.row_h.max(icon + 8.0),
            icon,
            ..self
        }
    }
}

/// Row text size over the default 12 DIPs (never below 1): the item rename box is this much
/// larger.
pub fn row_text_scale(text: f32) -> f32 {
    text.max(12.0) / 12.0
}

/// Icon edge in DIPs for a view layout: `icon_size` in Icons, the rows' icon for it otherwise.
pub fn icon_dip(layout: ViewLayout, icon_size: u32) -> f32 {
    match layout {
        ViewLayout::Icons => icon_size as f32,
        ViewLayout::List => RowMetrics::list(0.0).with_icon_size(icon_size).icon,
        ViewLayout::Details => RowMetrics::details(0.0).with_icon_size(icon_size).icon,
    }
}

/// Icon edge in physical pixels on a monitor of `dpi`: the size icons are extracted at.
pub fn icon_px(layout: ViewLayout, icon_size: u32, dpi: u32) -> u32 {
    (icon_dip(layout, icon_size) * (dpi as f32 / 96.0)).round() as u32
}

/// Column split of the details view for a content width (DIPs). Narrow fences drop the type,
/// then the date column, so the name always keeps at least ~120 DIPs. Larger row text leaves
/// the widths as they are, as in Explorer (long values end in an ellipsis).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DetailColumns {
    pub name_x: f32,
    pub name_w: f32,
    pub date: Option<(f32, f32)>,
    pub type_: Option<(f32, f32)>,
    pub size: Option<(f32, f32)>,
}

impl DetailColumns {
    pub const DATE_W: f32 = 136.0;
    pub const TYPE_W: f32 = 108.0;
    pub const SIZE_W: f32 = 76.0;
    pub const GUTTER: f32 = 8.0;
    /// Where the rows' icons and the 名称 caption start: the fence title's left edge.
    pub const NAME_X: f32 = TITLE_X;

    pub const DEFAULT_WIDTHS: [f32; 3] = [Self::DATE_W, Self::TYPE_W, Self::SIZE_W];
    pub const MIN_COL_W: f32 = 40.0;
    pub const MAX_COL_W: f32 = 480.0;
    /// What the name column keeps before a column is dropped: 8 less than the 120 the name had
    /// when it started at 8, so a fence keeps the columns it showed at its width.
    pub const MIN_NAME_W: f32 = 112.0;
    /// Half-width of the grab zone on a column's left edge (DIPs).
    pub const DIVIDER_GRIP: f32 = 5.0;

    #[cfg(test)]
    pub fn for_width(width: f32) -> Self {
        Self::for_width_with(width, Self::DEFAULT_WIDTHS, [true; 3])
    }

    /// `widths` = user-sized (修改日期, 类型, 大小) column widths; `visible` = which of them the
    /// user shows (header context menu). A hidden column is neither placed nor reserved.
    pub fn for_width_with(width: f32, widths: [f32; 3], visible: [bool; 3]) -> Self {
        let clamp = |w: f32| w.clamp(Self::MIN_COL_W, Self::MAX_COL_W);
        let (date_w, type_w, size_w) = (clamp(widths[0]), clamp(widths[1]), clamp(widths[2]));
        let name_x = Self::NAME_X;
        let min_name = Self::MIN_NAME_W;
        let mut right = width - Self::GUTTER;
        let mut size = None;
        let mut date = None;
        let mut type_ = None;
        // Drop order when narrow: type first, then date, then size; Explorer order on screen
        // is 名称, 修改日期, 类型, 大小, so lay the survivors out right-to-left in that order.
        // Each column only costs its width (+ gutter after the first) when it is shown.
        let mut avail = right - name_x - min_name;
        let mut include = |shown: bool, w: f32| -> bool {
            if !shown {
                return false;
            }
            let cost = if avail < right - name_x - min_name {
                w + Self::GUTTER
            } else {
                w
            };
            if avail >= cost {
                avail -= cost;
                true
            } else {
                false
            }
        };
        let want_size = include(visible[2], size_w);
        let want_date = include(visible[0], date_w);
        // 类型 goes first: it does not stand in while the 修改日期 the user shows has no room.
        // It did for the 28 DIPs between the two fits, so a fence dragged wider showed
        // 名称 类型 大小, then 修改日期 in the place of 类型, then all three.
        let want_type = (want_date || !visible[0]) && include(visible[1], type_w);
        if want_size {
            size = Some((right - size_w, size_w));
            right -= size_w + Self::GUTTER;
        }
        if want_type {
            type_ = Some((right - type_w, type_w));
            right -= type_w + Self::GUTTER;
        }
        if want_date {
            date = Some((right - date_w, date_w));
            right -= date_w + Self::GUTTER;
        }
        Self {
            name_x,
            name_w: (right - name_x).max(40.0),
            date,
            type_,
            size,
        }
    }

    /// How wide a column that is `width` wide now may get under a divider drag: it takes room
    /// from the name column down to that column's minimum, and no further. Wider, and
    /// `for_width_with` would drop a column to give the name its room back: the type column
    /// vanished in the middle of the drag and the divider jumped away from the pointer.
    pub fn drag_limit(&self, width: f32) -> f32 {
        // Half a DIP short of the exact fit, which rounding could miss.
        width + (self.name_w - Self::MIN_NAME_W - 0.5).max(0.0)
    }

    /// The column whose left-edge divider is under a content-local x (header resize grip).
    /// Dragging that divider resizes this column (Explorer resizes the column to the LEFT of a
    /// divider; here the name column is elastic, so the right-hand column takes the drag).
    pub fn divider_at(&self, x: f32) -> Option<DetailColumn> {
        let near = |c: Option<(f32, f32)>| {
            c.is_some_and(|(cx, _)| (x - (cx - Self::GUTTER / 2.0)).abs() <= Self::DIVIDER_GRIP)
        };
        if near(self.date) {
            Some(DetailColumn::Date)
        } else if near(self.type_) {
            Some(DetailColumn::Type)
        } else if near(self.size) {
            Some(DetailColumn::Size)
        } else {
            None
        }
    }

    /// Which column a content-local x falls in (header hit test).
    pub fn column_at(&self, x: f32) -> Option<DetailColumn> {
        let hit = |c: Option<(f32, f32)>| c.is_some_and(|(cx, cw)| x >= cx && x < cx + cw);
        if hit(self.size) {
            Some(DetailColumn::Size)
        } else if hit(self.type_) {
            Some(DetailColumn::Type)
        } else if hit(self.date) {
            Some(DetailColumn::Date)
        } else if x >= self.name_x - 8.0 && x < self.name_x + self.name_w {
            // The 名称 cell reaches 8 DIPs left of its caption: it starts 8 DIPs from the edge,
            // as it did before the caption moved to the title's edge.
            Some(DetailColumn::Name)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetailColumn {
    Name,
    Date,
    Type,
    Size,
}

/// The one layout abstraction fence windows use: an icon grid, or rows (List / Details).
pub enum ItemLayout {
    Grid(Grid),
    Rows {
        metrics: RowMetrics,
        width: f32,
        bands: Bands,
    },
}

impl ItemLayout {
    #[cfg(test)]
    pub fn rows(metrics: RowMetrics, width: f32, count: usize) -> Self {
        Self::rows_grouped(metrics, width, count, &[])
    }

    pub fn rows_grouped(
        metrics: RowMetrics,
        width: f32,
        count: usize,
        spans: &[GroupSpan],
    ) -> Self {
        Self::Rows {
            metrics,
            width,
            bands: Bands::new(1, metrics.row_h, metrics.pad_y, count, spans),
        }
    }

    /// 「调整大小时按整行整列对齐」: the part of a viewport `view_h` DIPs tall (below the
    /// fixed header) that shows rows — the pads and as many whole rows as fit, one at least.
    /// The rows keep their pitch, so the items stay put whatever the fence height; the height
    /// left over stays empty under the last whole row. `view_h` itself when not even one row
    /// fits, and for grouped layouts (the header bands have no row rhythm).
    pub fn whole_rows_h(&self, view_h: f32) -> f32 {
        let bands = self.bands();
        if bands.is_grouped() {
            return view_h;
        }
        let pad_y = self.top_pad();
        // The small tolerance keeps a whole-row height from losing a row to float error.
        let rows = ((view_h - pad_y * 2.0) / bands.row_h + 1e-3)
            .floor()
            .max(1.0);
        (pad_y * 2.0 + rows * bands.row_h).min(view_h)
    }

    fn bands(&self) -> &Bands {
        match self {
            Self::Grid(g) => &g.bands,
            Self::Rows { bands, .. } => bands,
        }
    }

    /// Full content width the header bands span (rows know it; the grid's headers run from
    /// its left pad to the right edge of the last column).
    fn header_width(&self) -> f32 {
        match self {
            Self::Grid(g) => g.metrics.pad_x * 2.0 + g.columns as f32 * g.pitch,
            Self::Rows { width, .. } => *width,
        }
    }

    pub fn columns(&self) -> usize {
        match self {
            Self::Grid(g) => g.columns,
            Self::Rows { .. } => 1,
        }
    }

    pub fn row_count(&self) -> usize {
        self.bands().total_rows()
    }

    /// Items are shown under "按时间分组" section headers.
    pub fn is_grouped(&self) -> bool {
        self.bands().is_grouped()
    }

    /// Section headers in scrollable-content coordinates (below the fixed details header).
    pub fn headers(&self) -> Vec<GroupHeader> {
        self.bands().headers(self.header_width())
    }

    /// The header band item `index` opens a group under, if any (scroll-into-view reveals it).
    pub fn group_header_of(&self, index: usize) -> Option<CellRect> {
        self.bands().header_of_first(index, self.header_width())
    }

    /// Scrollable content height, excluding a fixed details header.
    pub fn content_height(&self) -> f32 {
        match self {
            Self::Grid(g) => g.content_height,
            Self::Rows { bands, .. } => bands.content_height,
        }
    }

    /// Height of the part that does not scroll (details header).
    pub fn fixed_top(&self) -> f32 {
        match self {
            Self::Grid(_) => 0.0,
            Self::Rows { metrics, .. } => metrics.header_h,
        }
    }

    /// One wheel notch / one keyboard row: the row pitch.
    pub fn row_step(&self) -> f32 {
        self.bands().row_h
    }

    pub fn top_pad(&self) -> f32 {
        match self {
            Self::Grid(g) => g.metrics.pad_y,
            Self::Rows { metrics, .. } => metrics.pad_y,
        }
    }

    /// Rect of item `index` in scrollable-content coordinates (below the fixed header).
    pub fn cell(&self, index: usize) -> CellRect {
        match self {
            Self::Grid(g) => g.cell(index),
            Self::Rows { width, bands, .. } => CellRect {
                x: 0.0,
                y: bands.cell_y(index),
                w: *width,
                h: bands.row_h,
            },
        }
    }

    /// Keyboard neighbour of `index`: `dx` steps along the list (clamped to its ends); `dy`
    /// rows up / down — the item of the target row whose centre is nearest horizontally,
    /// crossing group headers — or None when there is no such row (no wrap between rows).
    pub fn neighbour(&self, index: usize, dx: i32, dy: i32, count: usize) -> Option<usize> {
        match self {
            Self::Grid(g) if g.has_slots() => g.slot_neighbour(index, dx, dy, count),
            // Right-aligned rows run from right to left: Left goes on along the list.
            Self::Grid(g) => {
                let dx = if g.rtl { -dx } else { dx };
                g.bands.neighbour(index, dx, dy, count, |i| g.centre_x(i))
            }
            Self::Rows { bands, .. } => bands.neighbour(index, dx, dy, count, |_| 0.0),
        }
    }

    /// Insertion index (0..=count) for a drop at a scrollable-content point.
    pub fn insertion_index(&self, x: f32, y: f32, count: usize) -> usize {
        match self {
            Self::Grid(g) => g.insertion_index(x, y, count),
            Self::Rows { bands, .. } => bands.insertion_rounded(y).min(count),
        }
    }

    /// 2-DIP insertion caret before display index `index` (`index == count` = after the last
    /// item), in scrollable-content coordinates.
    pub fn insertion_caret(&self, index: usize, count: usize) -> CellRect {
        match self {
            Self::Grid(g) if g.has_slots() => {
                // Slots run down the columns: a line above the cell the drop takes.
                let c = g.cell(index);
                CellRect {
                    x: c.x,
                    y: (c.y - 1.0).max(0.0),
                    w: c.w,
                    h: 2.0,
                }
            }
            Self::Grid(g) => {
                // The edge of a cell the list comes from (the mark before an item stands
                // there) and the one it goes on to: left and right, swapped in rows that
                // fill from the right (图标对齐 右对齐). At the right edge of a fence that is
                // a whole number of cells wide the mark stays inside the content, both DIPs
                // of it, as it does at the left edge.
                let inside = self.header_width() - 2.0;
                let lead = |c: CellRect| {
                    if g.rtl {
                        (c.x + c.w - 1.0).min(inside)
                    } else {
                        (c.x - 1.0).max(0.0)
                    }
                };
                let trail = |c: CellRect| {
                    if g.rtl {
                        (c.x - 1.0).max(0.0)
                    } else {
                        (c.x + c.w - 1.0).min(inside)
                    }
                };
                if count == 0 {
                    let c = g.cell(0);
                    return CellRect {
                        x: if g.rtl { c.x + c.w - 2.0 } else { c.x },
                        y: c.y,
                        w: 2.0,
                        h: c.h,
                    };
                }
                let (_, _, col) = g.bands.place(index);
                if index < count || col != 0 {
                    let c = g.cell(index);
                    CellRect {
                        x: lead(c),
                        y: c.y,
                        w: 2.0,
                        h: c.h,
                    }
                } else {
                    // After a full last row: the far edge of the last cell.
                    let c = g.cell(count - 1);
                    CellRect {
                        x: trail(c),
                        y: c.y,
                        w: 2.0,
                        h: c.h,
                    }
                }
            }
            Self::Rows { metrics, width, .. } => {
                let y = if index < count {
                    self.cell(index).y
                } else if count == 0 {
                    metrics.pad_y
                } else {
                    let c = self.cell(count - 1);
                    c.y + c.h
                };
                CellRect {
                    x: 0.0,
                    y: y - 1.0,
                    w: *width,
                    h: 2.0,
                }
            }
        }
    }

    /// Index under a scrollable-content point (already adjusted for scroll and header).
    pub fn hit_test(&self, x: f32, y: f32, count: usize) -> Option<usize> {
        match self {
            Self::Grid(g) => g.hit_test(x, y, count),
            Self::Rows {
                metrics,
                width,
                bands,
            } => {
                if y < metrics.pad_y || x < 0.0 || x >= *width {
                    return None;
                }
                bands.hit(0, y).filter(|&i| i < count)
            }
        }
    }

    /// Maximum scroll offset for a scrollable viewport of `view_height` DIPs.
    pub fn max_scroll(&self, view_height: f32) -> f32 {
        (self.content_height() - view_height).max(0.0)
    }
}

/// Keeping fences out of each other's way (device px). Only fences lying wholly beyond an edge
/// count, so a size change never runs into a new neighbour while an overlap the user made
/// stays as it is.
pub mod clearance {
    use pecofence_platform::RECT;

    fn spans_x(a: &RECT, b: &RECT) -> bool {
        a.left < b.right && a.right > b.left
    }

    fn spans_y(a: &RECT, b: &RECT) -> bool {
        a.top < b.bottom && a.bottom > b.top
    }

    /// Lowest bottom edge `r` may grow to: `gap` above the nearest fence that shares some of its
    /// width and starts at or below its bottom edge.
    pub fn limit_below(others: &[RECT], r: &RECT, gap: i32) -> Option<i32> {
        others
            .iter()
            .filter(|o| spans_x(o, r) && o.top >= r.bottom)
            .map(|o| o.top - gap)
            .min()
    }

    /// Which way a fence with 向上展开 opens from its title row, and how tall: upward when
    /// `want` fits the room `above` (from the row's bottom edge up), else downward when it fits
    /// the room `below` (from its top edge down), else toward the side with more room, as tall
    /// as that room.
    pub fn expand_side(want: i32, above: i32, below: i32) -> (bool, i32) {
        if want <= above {
            (true, want)
        } else if want <= below {
            (false, want)
        } else if above >= below {
            (true, above)
        } else {
            (false, below)
        }
    }

    /// Highest top edge `r` may grow to (a fence that expands upward): `gap` below the nearest
    /// fence that shares some of its width and ends at or above its top edge.
    pub fn limit_above(others: &[RECT], r: &RECT, gap: i32) -> Option<i32> {
        others
            .iter()
            .filter(|o| spans_x(o, r) && o.bottom <= r.top)
            .map(|o| o.bottom + gap)
            .max()
    }

    pub fn axis_span(r: RECT, axis: usize) -> [i32; 2] {
        if axis == 0 {
            [r.left, r.right]
        } else {
            [r.top, r.bottom]
        }
    }
    pub fn expand(r: RECT, [x, y]: [i32; 2]) -> RECT {
        RECT {
            left: r.left - x,
            right: r.right + x,
            top: r.top - y,
            bottom: r.bottom + y,
        }
    }
    pub fn fits(r: &RECT, work: &RECT, occupied: &[RECT]) -> bool {
        r.left < r.right
            && r.top < r.bottom
            && r.left >= work.left
            && r.top >= work.top
            && r.right <= work.right
            && r.bottom <= work.bottom
            && !occupied.iter().any(|other| overlaps(r, other, 0))
    }

    /// True when `a` and `b` overlap by more than half a gap (fences snapped a gap apart, or
    /// touching, do not count).
    pub fn overlaps(a: &RECT, b: &RECT, gap: i32) -> bool {
        let t = gap / 2;
        a.left < b.right - t && a.right > b.left + t && a.top < b.bottom - t && a.bottom > b.top + t
    }

    /// The position nearest to `r` (same size) inside `work` that overlaps none of `others`:
    /// candidates are `r`'s own row / column and every edge of the other fences and the work
    /// area with the snapping gap. A candidate pushed back into the work area may sit closer
    /// than the gap, but never on another fence. `None` when there is no such spot.
    pub fn nearest_free(r: &RECT, others: &[RECT], work: &RECT, gap: i32) -> Option<RECT> {
        nearest_spot(r, others, work, gap, false)
    }

    /// [`nearest_free`] for a card that should not stand against a fence (a notice): the
    /// nearest spot that keeps `gap` to every one of `others`. Where there is none, the
    /// nearest free spot, moved to the middle of the room it has between the fences above and
    /// below it and then between those beside it, when that room is too small for the gap at
    /// both ends. (A spot level with one fence's edge could stand 1 px from the next fence.)
    pub fn nearest_free_apart(r: &RECT, others: &[RECT], work: &RECT, gap: i32) -> Option<RECT> {
        if let Some(c) = nearest_spot(r, others, work, gap, true) {
            return Some(c);
        }
        let mut c = nearest_spot(r, others, work, gap, false)?;
        let (w, h) = (c.right - c.left, c.bottom - c.top);
        let in_columns = |o: &&RECT| o.left < c.right && o.right > c.left;
        let above = others.iter().filter(in_columns).map(|o| o.bottom);
        let above = above.filter(|&b| b <= c.top).fold(work.top, i32::max);
        let below = others.iter().filter(in_columns).map(|o| o.top);
        let below = below.filter(|&t| t >= c.bottom).fold(work.bottom, i32::min);
        if below - above < h + 2 * gap {
            c.top = above + (below - above - h) / 2;
            c.bottom = c.top + h;
        }
        let in_rows = |o: &&RECT| o.top < c.bottom && o.bottom > c.top;
        let before = others.iter().filter(in_rows).map(|o| o.right);
        let before = before.filter(|&x| x <= c.left).fold(work.left, i32::max);
        let after = others.iter().filter(in_rows).map(|o| o.left);
        let after = after.filter(|&x| x >= c.right).fold(work.right, i32::min);
        if after - before < w + 2 * gap {
            c.left = before + (after - before - w) / 2;
            c.right = c.left + w;
        }
        Some(c)
    }

    /// The candidate of [`nearest_free`] nearest to `r`: one that overlaps none of `others`,
    /// or with `keep_gap` one that keeps `gap` to each of them.
    fn nearest_spot(
        r: &RECT,
        others: &[RECT],
        work: &RECT,
        gap: i32,
        keep_gap: bool,
    ) -> Option<RECT> {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if w > work.right - work.left || h > work.bottom - work.top {
            return None;
        }
        let mut xs = vec![r.left, work.left + gap, work.right - gap - w];
        let mut ys = vec![r.top, work.top + gap, work.bottom - gap - h];
        for o in others {
            xs.extend([o.right + gap, o.left - gap - w, o.left, o.right - w]);
            ys.extend([o.bottom + gap, o.top - gap - h, o.top, o.bottom - h]);
        }
        let mut best: Option<(i64, RECT)> = None;
        for &x in &xs {
            for &y in &ys {
                let c = RECT {
                    left: x.clamp(work.left, work.right - w),
                    top: y.clamp(work.top, work.bottom - h),
                    right: x.clamp(work.left, work.right - w) + w,
                    bottom: y.clamp(work.top, work.bottom - h) + h,
                };
                if others.iter().any(|o| overlaps(&c, o, 0)) {
                    continue;
                }
                if keep_gap && !others.iter().all(|o| apart(&c, o, gap)) {
                    continue;
                }
                let (dx, dy) = ((c.left - r.left) as i64, (c.top - r.top) as i64);
                let d = dx * dx + dy * dy;
                if best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, c));
                }
            }
        }
        best.map(|(_, c)| c)
    }

    /// `a` is at least `gap` away from `b`, beside, above or below it.
    fn apart(a: &RECT, b: &RECT, gap: i32) -> bool {
        a.left >= b.right + gap
            || a.right + gap <= b.left
            || a.top >= b.bottom + gap
            || a.bottom + gap <= b.top
    }

    /// [`nearest_free`] for `r` made shorter, down to `min_h`: the tallest height that has a free
    /// spot the gap away from every other fence, at the spot of that height nearest to `r`.
    /// `None` when not even `min_h` fits.
    pub fn nearest_free_shorter(
        r: &RECT,
        others: &[RECT],
        work: &RECT,
        gap: i32,
        min_h: i32,
    ) -> Option<RECT> {
        const STEPS: i32 = 16;
        let h = r.bottom - r.top;
        if min_h >= h {
            return None;
        }
        (1..=STEPS).find_map(|k| {
            let cut = RECT {
                bottom: r.top + h - (h - min_h) * k / STEPS,
                ..*r
            };
            nearest_free(&cut, others, work, gap)
                .filter(|s| others.iter().all(|o| apart(s, o, gap)))
        })
    }

    /// How far a rolled-up fence reaches beyond its resting rect once it opens: to the left,
    /// to the right, and below ([`landing_spot`] and [`pull_apart`] keep that whole room inside
    /// the work area).
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct OpenHang {
        pub left: i32,
        pub right: i32,
        pub below: i32,
    }

    impl OpenHang {
        /// A fence can straddle monitors. Test each corner of its expanded footprint
        /// against the work area at that point, both during the drag and on release.
        pub fn fits_on_screen(self, rest: &RECT, in_work: impl Fn(i32, i32) -> bool) -> bool {
            let left = rest.left - self.left;
            let right = rest.right + self.right - 1;
            let bottom = rest.bottom + self.below - 1;
            in_work(left, rest.top)
                && in_work(right, rest.top)
                && in_work(left, bottom)
                && in_work(right, bottom)
        }
    }

    /// Where a fence let go at `rest` lands (`rest`: its window as it rests, the title row of a
    /// rolled-up one). `hang` is how far it reaches beyond that to the left, right and below
    /// once it opens (a rolled-up fence's expanded rect); `on_screen`: that whole room lies on
    /// the screens. It stays when it is on the screen and overlaps none of `others` (title rows
    /// may stack closely: an expanding fence pushes the ones below). Otherwise it moves the
    /// shortest way to a spot clear of `others` where its whole room fits `work`, so it never
    /// opens under the taskbar or off the screen and a restart, which keeps saved rects inside
    /// the work area, puts it back at the same spot. With no free spot, a fence off the screen
    /// still comes back into `work`. `None`: it stays where it is.
    pub fn landing_spot(
        rest: &RECT,
        hang: OpenHang,
        others: &[RECT],
        work: &RECT,
        on_screen: bool,
        gap: i32,
    ) -> Option<RECT> {
        if on_screen && !others.iter().any(|o| overlaps(rest, o, gap)) {
            return None;
        }
        let (w, h) = (rest.right - rest.left, rest.bottom - rest.top);
        let room = opening_room(rest, hang, work);
        nearest_free(rest, others, &room, gap)
            .or_else(|| {
                (!on_screen).then(|| {
                    let left = rest.left.clamp(room.left, (room.right - w).max(room.left));
                    let top = rest.top.clamp(room.top, (room.bottom - h).max(room.top));
                    RECT {
                        left,
                        top,
                        right: left + w,
                        bottom: top + h,
                    }
                })
            })
            .filter(|spot| spot != rest)
    }

    /// Bounds for the resting window that leave room for expansion from its
    /// anchored edge. Oversized fences keep the same anchor as on restart.
    pub(crate) fn opening_room(rest: &RECT, hang: OpenHang, work: &RECT) -> RECT {
        let (w, h) = (rest.right - rest.left, rest.bottom - rest.top);
        let left = (work.left + hang.left.max(0))
            .min(work.right - w)
            .max(work.left);
        let right = (work.right - hang.right.max(0))
            .max(left + w)
            .min(work.right);
        RECT {
            left,
            top: work.top,
            right,
            bottom: (work.bottom - hang.below.max(0)).max(work.top + h),
        }
    }

    /// Give a released pair room to spring apart. Fall back to exact
    /// clearance, then to the pre-contact position in a crowded work area.
    pub fn rebound_spot(
        rest: &RECT,
        hang: OpenHang,
        others: &[RECT],
        work: &RECT,
        on_screen: bool,
        gap: i32,
        previous: RECT,
    ) -> Option<RECT> {
        if on_screen && others.iter().all(|other| apart(rest, other, gap)) {
            return None;
        }
        let is_clear = |rect: &RECT| !others.iter().any(|other| overlaps(rect, other, 0));
        let mut previous = RECT {
            left: previous.left,
            top: previous.top,
            right: previous.left + rest.right - rest.left,
            bottom: previous.top + rest.bottom - rest.top,
        };
        if !is_clear(&previous) {
            previous = nearest_free(&previous, others, work, 0).unwrap_or(previous);
        }
        nearest_free_apart(rest, others, &opening_room(rest, hang, work), gap)
            .filter(|spot| spot != rest && is_clear(spot))
            .or_else(|| landing_spot(rest, hang, others, work, on_screen, 0).filter(is_clear))
            .or_else(|| {
                (!is_clear(rest) && is_clear(&previous) && previous != *rest).then_some(previous)
            })
    }

    #[cfg(test)]
    #[test]
    fn a_release_separates_contact_inside_snap_tolerance() {
        let rect = |left, right| RECT {
            left,
            top: 0,
            right,
            bottom: 80,
        };
        let held = rect(48, 102);
        let other = rect(100, 200);
        let work = rect(0, 240);
        let hang = OpenHang::default();
        assert_eq!(landing_spot(&held, hang, &[other], &work, true, 8), None);
        for pressed in [held, rect(46, 100)] {
            let spot = rebound_spot(&pressed, hang, &[other], &work, true, 8, rect(28, 82))
                .expect("separation");
            assert!(spot.right <= other.left - 8);
        }
    }

    #[cfg(test)]
    #[test]
    fn an_already_clear_origin_is_used_if_the_current_work_area_is_full() {
        let held = RECT {
            left: 5,
            top: 0,
            right: 105,
            bottom: 90,
        };
        let work = RECT {
            left: 0,
            top: 0,
            right: 110,
            bottom: 90,
        };
        let previous = RECT {
            left: -150,
            top: 0,
            right: -50,
            bottom: 90,
        };
        assert_eq!(
            rebound_spot(
                &held,
                OpenHang::default(),
                &[work],
                &work,
                true,
                8,
                previous
            ),
            Some(previous)
        );
    }

    /// One fence for [`pull_apart`].
    #[derive(Clone, Copy, Debug)]
    pub struct Resting {
        pub rect: RECT,
        /// Its monitor's work area.
        pub work: Option<RECT>,
        pub spacing: pecofence_core::ResolvedSpacing,
        pub scale: f32,
        pub margin: i32,
        /// Kept in this order: 0 for a fence at its own spot, higher for ones placed later.
        pub rank: u8,
        pub movable: bool,
        /// The shortest it may be made where no spot has room for its height (its title row and
        /// one row of icons; its own height when it may not be made shorter).
        pub min_h: i32,
        /// How far it reaches beyond `rect` once it opens (see [`landing_spot`]): a fence that
        /// moves goes only where that room stays inside `work`.
        pub hang: OpenHang,
    }

    /// Pulls overlapping fences apart. In order of rank, then the larger first, each fence
    /// stays where it is unless it covers one kept before it; then, if it may move, it goes to
    /// the nearest spot free of every other fence (or, failing that, of the kept ones), so the
    /// fewest and smallest move. Where no spot has room for its height (a screen that got
    /// smaller, as at 150 %), it goes to the nearest spot it fits made shorter, down to its
    /// `min_h`; its items scroll. With no free spot at all it stays. Returns (index, new rect)
    /// moves.
    pub fn pull_apart(fences: &[Resting]) -> Vec<(usize, RECT)> {
        let area = |r: &RECT| (r.right - r.left) as i64 * (r.bottom - r.top) as i64;
        let mut order: Vec<usize> = (0..fences.len()).collect();
        order.sort_by_key(|&i| {
            let r = &fences[i].rect;
            (fences[i].rank, std::cmp::Reverse(area(r)), r.top, r.left)
        });
        let mut rects: Vec<RECT> = fences.iter().map(|f| f.rect).collect();
        let mut kept: Vec<usize> = Vec::new();
        let mut moves = Vec::new();
        for i in order {
            let (f, r) = (&fences[i], rects[i]);
            let covers = kept.iter().any(|&k| overlaps(&r, &rects[k], 0));
            let Some(work) = f.work.filter(|_| covers && f.movable) else {
                kept.push(i);
                continue;
            };
            let room = opening_room(&r, f.hang, &work);
            // Resolve the same pair on the destination monitor as a manual drop.
            let find = |padded: bool| {
                let obstacle = |j: usize| {
                    if padded {
                        expand(rects[j], f.spacing.pair(fences[j].spacing, f.scale))
                    } else {
                        rects[j]
                    }
                };
                let others: Vec<_> = (0..rects.len()).filter(|&j| j != i).map(obstacle).collect();
                let fixed: Vec<_> = kept.iter().copied().map(obstacle).collect();
                let room = if padded {
                    expand(room, [-f.margin; 2])
                } else {
                    room
                };
                nearest_free(&r, &others, &room, 0)
                    .or_else(|| nearest_free(&r, &fixed, &room, 0))
                    .or_else(|| nearest_free_shorter(&r, &others, &room, 0, f.min_h))
                    .or_else(|| nearest_free_shorter(&r, &fixed, &room, 0, f.min_h))
            };
            let spot = find(true).or_else(|| find(false));
            if let Some(spot) = spot {
                rects[i] = spot;
                moves.push((i, spot));
            }
            kept.push(i);
        }
        moves
    }

    /// How far each edge of a window being resized from `cur` to `proposed` may go.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct EdgeLimits {
        pub left: Option<i32>,
        pub top: Option<i32>,
        pub right: Option<i32>,
        pub bottom: Option<i32>,
    }

    #[cfg(test)]
    pub fn sizing_limits(others: &[RECT], cur: &RECT, proposed: &RECT, gap: i32) -> EdgeLimits {
        sizing_limits_by(others, cur, proposed, |_| [gap; 2])
    }

    pub fn sizing_limits_by(
        others: &[RECT],
        cur: &RECT,
        proposed: &RECT,
        gaps: impl Fn(usize) -> [i32; 2],
    ) -> EdgeLimits {
        let mut l = EdgeLimits::default();
        for (i, o) in others.iter().enumerate() {
            let [x, y] = gaps(i);
            if spans_y(o, proposed) {
                if o.left >= cur.right {
                    l.right = Some(l.right.map_or(o.left - x, |v| v.min(o.left - x)));
                }
                if o.right <= cur.left {
                    l.left = Some(l.left.map_or(o.right + x, |v| v.max(o.right + x)));
                }
            }
            if spans_x(o, proposed) {
                if o.top >= cur.bottom {
                    l.bottom = Some(l.bottom.map_or(o.top - y, |v| v.min(o.top - y)));
                }
                if o.bottom <= cur.top {
                    l.top = Some(l.top.map_or(o.bottom + y, |v| v.max(o.bottom + y)));
                }
            }
        }
        // Never pull an edge back past where it already is (a neighbour inside the gap).
        EdgeLimits {
            left: l.left.map(|v| v.min(cur.left)),
            top: l.top.map(|v| v.min(cur.top)),
            right: l.right.map(|v| v.max(cur.right)),
            bottom: l.bottom.map(|v| v.max(cur.bottom)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rc(left: i32, top: i32, right: i32, bottom: i32) -> pecofence_platform::RECT {
        pecofence_platform::RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    /// Growth stops a gap short of a fence below (above, for a fence that expands upward);
    /// fences beside, on the other side or already overlapped do not count.
    #[test]
    fn clearance_limits_only_count_fences_beyond_the_edge() {
        use clearance::{limit_above, limit_below};
        let me = rc(100, 100, 300, 140); // e.g. a rolled fence: title row only
        let below = rc(120, 200, 320, 400);
        let beside = rc(400, 100, 500, 400);
        let overlapped = rc(150, 120, 250, 160);
        let others = [below, beside, overlapped];
        assert_eq!(limit_below(&others, &me, 8), Some(192));
        assert_eq!(limit_below(&[beside], &me, 8), None);
        let above = rc(120, 0, 320, 60);
        assert_eq!(
            limit_above(&[above, below, beside, overlapped], &me, 8),
            Some(68)
        );
        assert_eq!(limit_above(&others, &me, 8), None);
    }

    /// 向上展开 opens upward where the fence fits above its title row, downward where it fits
    /// only below, and toward the larger room, as tall as that room, where it fits neither way.
    #[test]
    fn expand_side_prefers_up_then_down_then_the_larger_room() {
        use clearance::expand_side;
        assert_eq!(expand_side(300, 712, 44), (true, 300)); // above the taskbar
        assert_eq!(expand_side(300, 66, 690), (false, 300)); // near the top
        assert_eq!(expand_side(300, 400, 400), (true, 300)); // both: up
        assert_eq!(expand_side(600, 336, 420), (false, 420));
        assert_eq!(expand_side(600, 420, 336), (true, 420));
    }

    /// A dropped fence moves the shortest way out of the one it covers, stays inside the work
    /// area, and has nowhere to go when the screen is full.
    #[test]
    fn nearest_free_moves_the_shortest_way_out() {
        use clearance::{nearest_free, overlaps};
        let work = rc(0, 0, 1000, 800);
        let other = rc(100, 100, 400, 400);
        let dropped = rc(350, 150, 550, 300); // overlaps `other` by 50 px on the right
        let spot = nearest_free(&dropped, &[other], &work, 8).unwrap();
        assert_eq!(spot, rc(408, 150, 608, 300));
        assert!(!overlaps(&spot, &other, 8));
        // Touching or a gap apart is not an overlap.
        assert!(!overlaps(&rc(408, 0, 500, 50), &rc(400, 0, 408, 50), 8));
        // Near the right edge the way out is to the left, never off screen.
        let wall = rc(700, 0, 1000, 800);
        let spot = nearest_free(&rc(800, 100, 900, 200), &[wall], &work, 8).unwrap();
        assert_eq!((spot.left, spot.right), (592, 692));
        // Nowhere to go.
        assert_eq!(nearest_free(&rc(10, 10, 110, 110), &[work], &work, 8), None);
    }

    /// A notice that has to leave its corner keeps the gap to every fence where a spot allows
    /// it (level with one fence's lower edge it stood 1 px above the next fence), and else
    /// stands in the middle of the room it has.
    #[test]
    fn a_notice_keeps_the_gap_to_the_fences_around_it() {
        use clearance::{nearest_free, nearest_free_apart};
        let work = rc(0, 0, 400, 400);
        let card = rc(184, 284, 384, 384);
        let side = rc(0, 100, 150, 259);
        let below = rc(0, 260, 400, 400);
        // Room for the gap at both ends: 16 px from the fence above and from the one below.
        let above = rc(0, 0, 400, 90);
        let fences = [side, below, above];
        assert_eq!(
            nearest_free(&card, &fences, &work, 16),
            Some(rc(184, 159, 384, 259)),
            "level with the side fence's lower edge: 1 px above the fence below"
        );
        let spot = nearest_free_apart(&card, &fences, &work, 16).unwrap();
        assert!(
            spot.bottom + 16 <= below.top && spot.top >= above.bottom + 16,
            "{spot:?}"
        );
        assert!(spot.left >= side.right + 16, "{spot:?}");
        // 110 px of room for a 100 px card: 5 px at each end.
        let above = rc(0, 0, 400, 150);
        let spot = nearest_free_apart(&card, &[side, below, above], &work, 16).unwrap();
        assert_eq!((spot.top, spot.bottom), (155, 255));
    }

    /// A rolled-up fence (36 px title row, 250 px expanded) is placed by its whole expanded
    /// rect: let go low on a 1600 x 852 work area, past the right edge, or onto a fence near
    /// the bottom, it lands where it opens above the taskbar (the review's four drops), while
    /// title rows of a column of rolled fences still stack closely.
    #[test]
    fn landing_spot_keeps_a_rolled_fence_open_inside_the_work_area() {
        use clearance::{OpenHang, landing_spot, overlaps};
        let work = rc(0, 0, 1600, 852);
        let hang = OpenHang {
            left: 0,
            right: 0,
            below: 250 - 36,
        };
        let row = |x: i32, y: i32| rc(x, y, x + 300, y + 36);
        let opens_inside = |r: &pecofence_platform::RECT| r.top + 250 <= 852 && r.right <= 1600;
        // Dropped low: up to where it opens flush with the work-area bottom, as a restart
        // places it (602 = 852 - 250).
        let spot = landing_spot(&row(600, 780), hang, &[], &work, false, 8).unwrap();
        assert_eq!(spot, row(600, 602));
        // The title 60 px above the taskbar.
        let spot = landing_spot(&row(300, 756), hang, &[], &work, false, 8).unwrap();
        assert_eq!(spot, row(300, 602));
        // Past the right edge and low.
        let spot = landing_spot(&row(1400, 753), hang, &[], &work, false, 8).unwrap();
        assert_eq!(spot, row(1300, 602));
        // Onto another fence near the bottom: out of its way, and still opening inside (0.3.1
        // moved it below that fence, to 646, where it opened 44 px under the taskbar).
        let big = rc(588, 300, 888, 638);
        let spot = landing_spot(&row(588, 534), hang, &[big], &work, true, 8).unwrap();
        assert!(!overlaps(&spot, &big, 8) && opens_inside(&spot), "{spot:?}");
        // A fence that is not rolled up (no hang) still moves to just below the other one.
        let open = rc(588, 534, 888, 570);
        let spot = landing_spot(&open, OpenHang::default(), &[big], &work, true, 8).unwrap();
        assert_eq!(spot, row(588, 646));
        // A column of rolled fences: a title row between two others stays (the push makes
        // room when one of them opens).
        let column = [row(100, 100), row(100, 188)];
        assert_eq!(
            landing_spot(&row(100, 144), hang, &column, &work, true, 8),
            None
        );
        // Up high and clear: stays.
        assert_eq!(
            landing_spot(&row(700, 200), hang, &[big], &work, true, 8),
            None
        );
        // No free spot anywhere: one off the screen still comes back in.
        let full = [rc(0, 0, 1600, 852)];
        let spot = landing_spot(&row(600, 780), hang, &full, &work, false, 8).unwrap();
        assert_eq!(spot, row(600, 602));
        // Expanded taller than the work area: it opens from the top, as a restart places it.
        let spot = landing_spot(
            &row(600, 400),
            OpenHang {
                left: 0,
                right: 0,
                below: 1000,
            },
            &[],
            &work,
            false,
            8,
        )
        .unwrap();
        assert_eq!(spot, row(600, 0));
        // Right-anchored compact rolled fence (`hang.left > 0`): stays docked against the right
        // edge because it opens leftward into the work area.
        let right_hang = OpenHang {
            left: 500,
            right: 0,
            below: 0,
        };
        assert_eq!(
            landing_spot(&row(1300, 200), right_hang, &[], &work, true, 8),
            None
        );
        // Dropped too close to the left edge to open leftward: pushed right to `left = hang.left`.
        let spot = landing_spot(&row(200, 200), right_hang, &[], &work, false, 8).unwrap();
        assert_eq!(spot, row(500, 200));
    }

    /// Issue #24: a 4K@150% layout lands on a 1920×1080@125% laptop by its anchored edges, the
    /// right-hand column piled up. Every fence ends up apart inside the work area; the largest
    /// stays, and a fence at its own spot stays even when it is smaller.
    #[test]
    fn fences_from_a_bigger_screen_are_pulled_apart() {
        use clearance::{Resting, overlaps, pull_apart};
        let work = rc(0, 0, 1920, 1020);
        let fence = |rect: pecofence_platform::RECT, rank| Resting {
            rect,
            work: Some(work),
            spacing: pecofence_core::ResolvedSpacing {
                gap: [10.0; 2],
                padding: None,
            },
            scale: 1.,
            margin: 10,
            rank,
            movable: rank > 0,
            min_h: rect.bottom - rect.top,
            hang: clearance::OpenHang::default(),
        };
        let mut fences = vec![
            fence(rc(592, 27, 1516, 607), 2),   // 新栅栏
            fence(rc(1528, 27, 1900, 597), 2),  // 程序
            fence(rc(1603, 297, 1901, 595), 2), // 文件与文档
            fence(rc(1235, 514, 1533, 762), 2), // 文件夹
            fence(rc(1604, 210, 1902, 995), 2), // 桌面
        ];
        let settle = |fences: &mut Vec<Resting>| {
            for (i, spot) in pull_apart(fences) {
                fences[i].rect = spot;
            }
        };
        settle(&mut fences);
        assert_eq!(fences[0].rect, rc(592, 27, 1516, 607));
        for (i, a) in fences.iter().enumerate() {
            let r = a.rect;
            assert!(
                r.left >= 0 && r.top >= 0 && r.right <= 1920 && r.bottom <= 1020,
                "{r:?}"
            );
            for b in &fences[i + 1..] {
                assert!(!overlaps(&r, &b.rect, 10), "{r:?} covers {:?}", b.rect);
            }
        }
        // A fence the user put there (rank 0) wins over a bigger one placed for it.
        let mut fences = vec![
            fence(rc(0, 0, 400, 400), 2),
            fence(rc(100, 100, 300, 300), 0),
        ];
        settle(&mut fences);
        assert_eq!(fences[1].rect, rc(100, 100, 300, 300));
        assert!(!overlaps(&fences[0].rect, &fences[1].rect, 10));
    }

    /// Fence review S8: seven fences laid out at 100 % on 1600x900, then 150 % on Windows 11 (a
    /// 72 px taskbar). Two fences have no spot with room for their height; they are made shorter
    /// into the nearest one rather than left on top of their neighbours.
    #[test]
    fn fences_with_no_room_for_their_height_get_shorter() {
        use clearance::{Resting, nearest_free_shorter, overlaps, pull_apart};
        let work = rc(0, 0, 1600, 828);
        let fence = |rect: pecofence_platform::RECT, min_h| Resting {
            rect,
            work: Some(work),
            spacing: pecofence_core::ResolvedSpacing {
                gap: [12.0; 2],
                padding: None,
            },
            scale: 1.,
            margin: 12,
            rank: 1,
            movable: true,
            min_h,
            hang: clearance::OpenHang::default(),
        };
        let mut fences = vec![
            fence(rc(60, 60, 600, 510), 225),    // Files and documents
            fence(rc(1000, 60, 1540, 510), 225), // portal
            fence(rc(60, 350, 600, 680), 225),   // Locked
            fence(rc(760, 60, 1240, 390), 225),  // Folders (two tabs)
            fence(rc(350, 12, 890, 66), 54),     // Programs, rolled up
            fence(rc(350, 350, 890, 404), 54),   // Media, rolled up
        ];
        let widths: Vec<i32> = fences.iter().map(|f| f.rect.right - f.rect.left).collect();
        for (i, spot) in pull_apart(&fences) {
            fences[i].rect = spot;
        }
        assert_eq!(fences[0].rect, rc(60, 60, 600, 510));
        assert_eq!(fences[1].rect, rc(1000, 60, 1540, 510));
        for (i, a) in fences.iter().enumerate() {
            let r = a.rect;
            assert!(
                r.left >= 0 && r.top >= 0 && r.right <= 1600 && r.bottom <= 828,
                "{r:?}"
            );
            assert!(r.bottom - r.top >= a.min_h, "{r:?}");
            assert_eq!(r.right - r.left, widths[i], "{r:?}");
            for b in &fences[i + 1..] {
                assert!(!overlaps(&r, &b.rect, 12), "{r:?} covers {:?}", b.rect);
            }
        }
        assert!(fences[2].rect.bottom - fences[2].rect.top < 330);
        assert!(fences[3].rect.bottom - fences[3].rect.top < 330);
        // Not shorter than the minimum, and no spot at all on a full screen.
        let full = [rc(0, 0, 1600, 828)];
        assert_eq!(
            nearest_free_shorter(&rc(10, 10, 110, 410), &full, &work, 12, 100),
            None
        );
        assert_eq!(
            nearest_free_shorter(&rc(10, 10, 110, 110), &[], &work, 12, 100),
            None
        );
    }

    /// Dragged edges stop at neighbours beyond them, and a neighbour already inside the gap
    /// never pulls an edge back.
    #[test]
    fn sizing_limits_stop_edges_at_neighbours() {
        use clearance::{EdgeLimits, sizing_limits};
        let cur = rc(100, 100, 300, 300);
        let proposed = rc(100, 100, 360, 420);
        let others = [
            rc(350, 50, 450, 200),
            rc(80, 400, 280, 500),
            rc(0, 0, 90, 90),
        ];
        assert_eq!(
            sizing_limits(&others, &cur, &proposed, 8),
            EdgeLimits {
                left: None,
                top: None,
                right: Some(342),
                bottom: Some(392),
            }
        );
        let tight = [rc(304, 100, 400, 300)];
        assert_eq!(sizing_limits(&tight, &cur, &proposed, 8).right, Some(300));
    }

    /// The default icon-title font (12 px, 16 line) reproduces today's cells exactly; a
    /// scaled font grows the cell on the 4 px grid, before spacing is applied.
    #[test]
    fn line_height_follows_the_icon_title_font_on_the_grid() {
        let base = GridMetrics::for_icon_size(48, 2);
        assert_eq!(base.with_line_h(16.0), base);
        assert_eq!(base.with_line_h(15.0), base, "rounds up to the 4 px grid");
        let big = GridMetrics::for_icon_size(48, 2).with_line_h(20.0);
        assert_eq!(big.line_h, 20.0);
        assert_eq!(big.cell_h, base.cell_h + 8.0);
        assert_eq!(big.cell_w, base.cell_w);
        let odd = GridMetrics::for_icon_size(48, 1).with_line_h(17.0);
        assert_eq!(odd.line_h, 20.0);
        assert_eq!(odd.cell_h % 4.0, 0.0);
        let compact = GridMetrics::for_icon_size(48, 2)
            .with_line_h(20.0)
            .with_spacing(pecofence_core::Spacing::Compact.px());
        assert_eq!(compact.cell_h, big.cell_h - 8.0);
    }

    /// Any width fills: the space past the whole columns widens every column's pitch equally,
    /// cells keep their size centred in it, and the gaps between them are not hit.
    #[test]
    fn grid_spreads_the_leftover_width_over_the_columns() {
        let m = GridMetrics::for_icon_size(48, 2); // 80 DIP cells, no side padding
        let g = Grid::new(m, 300.0, 7);
        assert_eq!(g.columns, 3);
        assert_eq!(g.pitch, 100.0);
        let c = g.cell(1);
        assert_eq!((c.x, c.w), (110.0, 80.0));
        assert_eq!(
            g.cell(2).x + g.cell(2).w + 10.0,
            300.0,
            "last column ends at the edge"
        );
        assert_eq!(g.hit_test(105.0, c.y + 1.0, 7), None, "gap between cells");
        assert_eq!(g.hit_test(150.0, c.y + 1.0, 7), Some(1));
        assert_eq!(g.insertion_index(200.0, c.y + 1.0, 7), 2);
    }

    /// 图标对齐 居中 (#154): a short row, alone or last, moves right by half the width its
    /// missing cells leave; full rows stay put. Hit testing, insertion slots, the caret and the
    /// arrow keys follow the moved cells.
    #[test]
    fn centred_grid_splits_a_short_rows_leftover_width() {
        let m = GridMetrics::for_icon_size(48, 2); // 80 DIP cells
        // 5 columns of 80 DIPs: 3 icons leave 160 DIPs, 80 on each side.
        let three = Grid::new(m, 400.0, 3).centred(true);
        let left = Grid::new(m, 400.0, 3);
        assert_eq!((three.columns, three.pitch), (5, 80.0));
        assert_eq!(left.cell(0).x, 0.0);
        assert_eq!(three.cell(0).x, 80.0);
        assert_eq!(three.cell(2).x + three.cell(2).w + 80.0, 400.0);
        let y = three.cell(0).y + 1.0;
        assert_eq!(three.hit_test(40.0, y, 3), None, "the left margin is empty");
        assert_eq!(three.hit_test(100.0, y, 3), Some(0));
        assert_eq!(three.hit_test(260.0, y, 3), Some(2));
        assert_eq!(three.hit_test(360.0, y, 3), None, "the right margin");
        assert_eq!(three.insertion_index(20.0, y, 3), 0);
        assert_eq!(three.insertion_index(165.0, y, 3), 1);
        assert_eq!(three.insertion_index(390.0, y, 3), 3);
        let l = ItemLayout::Grid(three);
        assert_eq!(l.insertion_caret(0, 3).x, 79.0);
        assert_eq!(l.insertion_caret(3, 3).x, 319.0, "after the last icon");

        // 7 icons: a full first row and a last row of 2, 120 DIPs in from each side.
        let seven = Grid::new(m, 400.0, 7).centred(true);
        assert_eq!(seven.cell(4).x, 320.0, "a full row does not move");
        assert_eq!(seven.cell(5).x, 120.0);
        assert_eq!(seven.cell(6).x, 200.0);
        let y2 = seven.cell(5).y + 1.0;
        assert_eq!(seven.hit_test(100.0, y2, 7), None);
        assert_eq!(seven.hit_test(150.0, y2, 7), Some(5));
        assert_eq!(seven.hit_test(230.0, y2, 7), Some(6));
        assert_eq!(seven.insertion_index(60.0, y2, 7), 5);
        assert_eq!(seven.insertion_index(380.0, y2, 7), 7);
        let l = ItemLayout::Grid(seven);
        // Down from the middle icon of the full row and back, by the nearest centre.
        assert_eq!(l.neighbour(2, 0, 1, 7), Some(5));
        assert_eq!(l.neighbour(6, 0, -1, 7), Some(2));
        assert_eq!(l.neighbour(4, 0, 1, 7), Some(6));
        assert_eq!(l.insertion_caret(7, 7).x, 279.0);

        // An empty fence: the first icon goes to the middle.
        let empty = ItemLayout::Grid(Grid::new(m, 400.0, 0).centred(true));
        assert_eq!(empty.insertion_caret(0, 0).x, 160.0);
    }

    /// 图标对齐 右对齐 (GitHub #222): every row fills from the right edge, the first icon at
    /// the right and the next to its left. One icon, a full row, one more than a full row and
    /// a last row that is not full; an icon added at the end moves no other icon.
    #[test]
    fn right_aligned_grid_fills_every_row_from_the_right_edge() {
        let m = GridMetrics::for_icon_size(48, 2); // 80 DIP cells
        let right = |count| Grid::new(m, 400.0, count).right_aligned(true);
        let one = right(1);
        assert_eq!((one.columns, one.pitch), (5, 80.0));
        assert_eq!(one.cell(0).x, 320.0, "one icon stands at the right edge");
        // A full row is the mirror image of the left-aligned one.
        let (five, left) = (right(5), Grid::new(m, 400.0, 5));
        for i in 0..5 {
            assert_eq!(five.cell(i).x, left.cell(4 - i).x);
            assert_eq!(five.cell(i).y, left.cell(i).y);
        }
        // One more starts the next row at the right edge; the first row stays as it was.
        let six = right(6);
        for i in 0..5 {
            assert_eq!(six.cell(i), five.cell(i));
        }
        assert_eq!(
            (six.cell(5).x, six.cell(5).y),
            (320.0, five.cell(0).y + m.cell_h)
        );
        // A last row of two: against the right edge, the free cells to their left.
        let seven = right(7);
        assert_eq!(
            seven.cell(5),
            six.cell(5),
            "the seventh icon moved no other"
        );
        assert_eq!(seven.cell(6).x, 240.0);
        let (y1, y2) = (seven.cell(0).y + 1.0, seven.cell(5).y + 1.0);
        assert_eq!(seven.hit_test(330.0, y1, 7), Some(0));
        assert_eq!(seven.hit_test(10.0, y1, 7), Some(4));
        assert_eq!(seven.hit_test(330.0, y2, 7), Some(5));
        assert_eq!(seven.hit_test(250.0, y2, 7), Some(6));
        assert_eq!(seven.hit_test(170.0, y2, 7), None, "the free cells");
        // Drops: before the first icon at the right edge, after the last one to the left.
        assert_eq!(seven.insertion_index(395.0, y1, 7), 0);
        assert_eq!(seven.insertion_index(5.0, y1, 7), 5);
        assert_eq!(seven.insertion_index(395.0, y2, 7), 5);
        assert_eq!(seven.insertion_index(322.0, y2, 7), 6);
        assert_eq!(seven.insertion_index(245.0, y2, 7), 7);
        assert_eq!(seven.insertion_index(10.0, y2, 7), 7);
        let l = ItemLayout::Grid(seven);
        // The mark stands on the side the list comes from: the right edge of the cell. At the
        // fence's right edge both of its 2 DIPs are inside the content (400 wide).
        assert_eq!(l.insertion_caret(0, 7).x, 398.0);
        assert_eq!(
            l.insertion_caret(5, 7).x,
            398.0,
            "the start of the second row"
        );
        assert_eq!(l.insertion_caret(6, 7).x, 319.0);
        assert_eq!(l.insertion_caret(7, 7).x, 239.0, "after the last icon");
        // Left and Right go where the eye goes; at a row's end they go on along the list.
        assert_eq!(
            l.neighbour(5, -1, 0, 7),
            Some(6),
            "Left: the icon to the left"
        );
        assert_eq!(
            l.neighbour(6, 1, 0, 7),
            Some(5),
            "Right: the icon to the right"
        );
        assert_eq!(
            l.neighbour(6, -1, 0, 7),
            Some(6),
            "the last icon: Left stays"
        );
        assert_eq!(
            l.neighbour(0, 1, 0, 7),
            Some(0),
            "the first icon: Right stays"
        );
        assert_eq!(
            l.neighbour(4, -1, 0, 7),
            Some(5),
            "Left at a row's left end"
        );
        assert_eq!(l.neighbour(0, 0, 1, 7), Some(5), "Down the right column");
        assert_eq!(l.neighbour(1, 0, 1, 7), Some(6));
        assert_eq!(
            l.neighbour(4, 0, 1, 7),
            Some(6),
            "the nearest of a short row"
        );
        assert_eq!(l.neighbour(6, 0, -1, 7), Some(1));

        // After a full last row the mark stands at the left edge of the last cell; in an
        // empty fence where the first icon goes.
        let full = ItemLayout::Grid(right(5));
        assert_eq!(full.insertion_caret(5, 5).x, 0.0);
        let empty = ItemLayout::Grid(right(0));
        assert_eq!(empty.insertion_caret(0, 0).x, 398.0);
        // A width that is no whole number of cells: the first column ends where the last
        // column of a left-aligned grid ends.
        let wide = Grid::new(m, 300.0, 4).right_aligned(true);
        assert_eq!((wide.columns, wide.pitch), (3, 100.0));
        assert_eq!(wide.cell(0).x + wide.cell(0).w + 10.0, 300.0);
        assert_eq!(wide.cell(3).x, wide.cell(0).x, "the fourth under the first");
        // One column (a tall narrow fence): the same column as left-aligned.
        let narrow = Grid::new(m, 96.0, 3).right_aligned(true);
        assert_eq!(narrow.columns, 1);
        assert_eq!(narrow.cell(2).x, Grid::new(m, 96.0, 3).cell(2).x);
    }

    /// 右对齐 under 按时间分组: every group starts its rows at the right edge, clicks land on
    /// the mirrored cells and never cross a header.
    #[test]
    fn right_aligned_groups_start_at_the_right_edge() {
        let m = GridMetrics::for_icon_size(48, 2);
        let spans = group_spans(
            std::iter::repeat_n(Some(DateBucket::Today), 5).chain([Some(DateBucket::Earlier)]),
        );
        let l = ItemLayout::Grid(Grid::grouped(m, 320.0, 6, &spans).right_aligned(true));
        assert_eq!(l.columns(), 4);
        assert_eq!(l.cell(0).x, 240.0);
        assert_eq!(l.cell(3).x, 0.0);
        assert_eq!(l.cell(4).x, 240.0, "the second row of 今天");
        assert_eq!(l.cell(5).x, 240.0, "更早 starts at the right edge too");
        for i in 0..6 {
            let c = l.cell(i);
            assert_eq!(l.hit_test(c.x + c.w / 2.0, c.y + c.h / 2.0, 6), Some(i));
        }
        let c4 = l.cell(4);
        assert_eq!(l.hit_test(c4.x - 40.0, c4.y + 5.0, 6), None, "free cell");
        assert_eq!(l.neighbour(0, 0, 1, 6), Some(4));
        assert_eq!(l.neighbour(4, 0, 1, 6), Some(5), "down across the header");
        assert_eq!(l.neighbour(4, -1, 0, 6), Some(5), "Left goes on into 更早");
    }

    /// 「整数个图标」 at any height: the rows keep their pitch (the items never move with the
    /// fence height), the viewport shows the whole rows that fit and the height left over stays
    /// empty under them; the content scrolls by whole rows.
    #[test]
    fn whole_rows_leave_the_height_left_over_empty() {
        let m = GridMetrics::for_icon_size(48, 2); // 80 x 96 cells, 8 DIP top / bottom pad
        let l = ItemLayout::Grid(Grid::new(m, 320.0, 10)); // 4 columns, 3 rows
        let shown = l.whole_rows_h(16.0 + 2.0 * 96.0 + 30.0);
        assert_eq!(
            shown,
            16.0 + 2.0 * 96.0,
            "two whole rows, 30 DIP left empty"
        );
        assert_eq!(l.max_scroll(shown), 96.0, "one whole row to scroll");
        assert_eq!((l.cell(4).y, l.row_step()), (8.0 + 96.0, 96.0));
        // Exactly whole rows, or less than one row: the whole viewport.
        assert_eq!(l.whole_rows_h(16.0 + 2.0 * 96.0), 16.0 + 2.0 * 96.0);
        assert_eq!(l.whole_rows_h(50.0), 50.0);
        // Header bands have no row rhythm: grouped layouts keep the whole viewport.
        assert_eq!(grouped_grid().1.whole_rows_h(250.0), 250.0);
        // List rows alike.
        let rows = ItemLayout::rows(RowMetrics::list(16.0), 200.0, 5);
        let shown = rows.whole_rows_h(8.0 + 3.0 * 28.0 + 12.0);
        assert_eq!(shown, 8.0 + 3.0 * 28.0);
        assert_eq!(rows.max_scroll(shown), 2.0 * 28.0);
    }

    /// Fences of any icon size, spacing, label lines and view share every height: each shows
    /// whole rows only, at its own pitch, and scrolls by whole rows, so their edges can line up.
    #[test]
    fn every_cell_size_shows_whole_rows_at_a_shared_height() {
        let mut layouts: Vec<(String, ItemLayout, f32, f32)> = Vec::new();
        for icon in (ICON_SIZE_MIN..=ICON_SIZE_MAX).step_by(ICON_SIZE_STEP as usize) {
            for lines in [0u8, 1, 2, 3] {
                for spacing in spacing_values() {
                    let m = GridMetrics::for_icon_size(icon, lines).with_spacing(spacing);
                    layouts.push((
                        format!("{icon} px, {lines} lines, spacing {spacing}"),
                        ItemLayout::Grid(Grid::new(m, 300.0, 40)),
                        m.pad_y,
                        m.cell_h,
                    ));
                }
            }
        }
        for (name, rm) in [
            ("list", RowMetrics::list(16.0)),
            ("details", RowMetrics::details(16.0)),
        ] {
            layouts.push((
                name.into(),
                ItemLayout::rows(rm, 300.0, 40),
                rm.pad_y,
                rm.row_h,
            ));
        }
        for (name, l, pad_y, row_h) in &layouts {
            let one_row = pad_y * 2.0 + row_h;
            for view_h in (60..=900).step_by(7).map(|h| h as f32) {
                let shown = l.whole_rows_h(view_h);
                if view_h < one_row {
                    assert_eq!(shown, view_h, "{name} at {view_h}");
                    continue;
                }
                assert!(
                    shown <= view_h && view_h - shown < *row_h,
                    "{name} at {view_h}"
                );
                let whole = (shown - pad_y * 2.0) / row_h;
                assert!(
                    (whole - whole.round()).abs() < 1e-3,
                    "{name} at {view_h}: {whole} rows"
                );
                let scroll_rows = l.max_scroll(shown) / row_h;
                assert!(
                    (scroll_rows - scroll_rows.round()).abs() < 1e-3,
                    "{name} at {view_h}: scrolls {scroll_rows} rows"
                );
                let c = l.cell(0);
                assert!(
                    c.y >= *pad_y && c.y + c.h <= shown - pad_y + 1e-3,
                    "{name} at {view_h}"
                );
            }
        }
    }

    #[test]
    fn columns_and_hit_test() {
        let g = Grid::new(GridMetrics::for_icon_size(48, 2), 320.0, 7);
        assert_eq!(g.columns, 4);
        assert_eq!(g.bands.total_rows(), 2);
        let c = g.cell(4);
        assert_eq!(g.hit_test(c.x + 1.0, c.y + 1.0, 7), Some(4));
        assert_eq!(g.hit_test(1.0, 1.0, 7), None);
        assert_eq!(g.hit_test(c.x + 1.0, 10_000.0, 7), None);
    }

    /// New fences are created at `width_for_columns`, which must be a fixed point of the
    /// column snap (`round((w - 2*pad) / cell)` columns → same width) or they would grow on
    /// the first sync and drift on every start.
    #[test]
    fn default_fence_width_is_a_column_snap_fixed_point() {
        let m = GridMetrics::for_icon_size(48, 2);
        assert_eq!(m.width_for_columns(3), 240.0);
        assert_eq!(m.width_for_columns(4), 320.0);
        for cols in 1..8u32 {
            let w = m.width_for_columns(cols);
            let snapped_cols = ((w - m.pad_x * 2.0) / m.cell_w).round();
            assert_eq!(snapped_cols, cols as f32);
            assert_eq!(m.pad_x * 2.0 + snapped_cols * m.cell_w, w);
        }
    }

    #[test]
    fn detail_columns_drop_from_the_right_when_narrow() {
        let wide = DetailColumns::for_width(480.0);
        assert!(wide.size.is_some() && wide.date.is_some() && wide.type_.is_some());
        // Explorer order: name, date, type, size.
        let (dx, _) = wide.date.unwrap();
        let (tx, _) = wide.type_.unwrap();
        let (sx, _) = wide.size.unwrap();
        assert!(wide.name_x < dx && dx < tx && tx < sx);
        assert_eq!(wide.column_at(sx + 1.0), Some(DetailColumn::Size));
        assert_eq!(wide.column_at(10.0), Some(DetailColumn::Name));
        let narrow = DetailColumns::for_width(200.0);
        assert!(narrow.type_.is_none() && narrow.date.is_none());
        assert!(narrow.name_w >= 40.0);
    }

    #[test]
    fn grid_spec_takes_the_view_and_builds_its_cells() {
        let view = FenceView {
            icon_size: 52,
            label_lines: 0,
            spacing: 8,
            icon_align: IconAlign::Center,
            layout: ViewLayout::List,
            ..Default::default()
        };
        let spec = GridSpec::of(&view);
        assert_eq!(
            spec,
            GridSpec {
                icon_size: 52,
                label_lines: 0,
                spacing: 8,
                icon_align: IconAlign::Center,
                layout: ViewLayout::List,
            }
        );
        assert_eq!(
            spec.metrics(20.0),
            GridMetrics::for_icon_size(52, 0)
                .with_line_h(20.0)
                .with_spacing(8)
        );
        let left = GridSpec {
            icon_align: IconAlign::Left,
            ..spec
        };
        let (flat, centred) = (
            left.grid(20.0, 400.0, 1, &[]),
            spec.grid(20.0, 400.0, 1, &[]),
        );
        let shift = (centred.columns - 1) as f32 * centred.pitch / 2.0;
        assert_eq!(centred.cell(0).x, flat.cell(0).x + shift);
    }

    /// 图标对齐 居中 with every icon size, spacing and label count, hidden labels included: a
    /// short row has as much room on its left as on its right, and full rows do not move.
    #[test]
    fn a_centred_short_row_is_centred_for_every_cell() {
        for icon_size in (ICON_SIZE_MIN..=ICON_SIZE_MAX).step_by(ICON_SIZE_STEP as usize) {
            for label_lines in [0u8, 1, 2, 3] {
                for spacing in spacing_values() {
                    let spec = GridSpec {
                        icon_size,
                        label_lines,
                        spacing,
                        icon_align: IconAlign::Center,
                        layout: ViewLayout::Icons,
                    };
                    let name = format!("icon {icon_size} lines {label_lines} spacing {spacing}");
                    let width = spec.metrics(16.0).width_for_columns(5) + 6.0;
                    let g = spec.grid(16.0, width, 7, &[]);
                    let flat = GridSpec {
                        icon_align: IconAlign::Left,
                        ..spec
                    }
                    .grid(16.0, width, 7, &[]);
                    assert_eq!(g.columns, 5, "{name}");
                    assert_eq!(g.cell(4), flat.cell(4), "{name}: a full row moved");
                    let (first, last) = (g.cell(5), g.cell(6));
                    let (l, r) = (first.x, width - (last.x + last.w));
                    assert!((l - r).abs() < 0.01, "{name}: {l} left, {r} right");
                    let mid = first.y + first.h / 2.0;
                    assert_eq!(g.hit_test(first.x + 1.0, mid, 7), Some(5), "{name}");
                    assert_eq!(g.hit_test(first.x - 1.0, mid, 7), None, "{name}");
                }
            }
        }
    }

    /// A config saved before `spacingPx` gets the cells it had: 48 px icons, two label lines.
    #[test]
    fn a_config_without_spacing_px_keeps_its_cells() {
        for (preset, cell) in [
            ("compact", (68.0, 88.0, 4.0, 2.0)),
            ("normal", (80.0, 96.0, 8.0, 4.0)),
            ("loose", (96.0, 108.0, 8.0, 4.0)),
        ] {
            let view: FenceView = serde_json::from_value(serde_json::json!({
                "iconSize": 48, "sort": "manual", "labelLines": 2, "autoHeight": false,
                "spacing": preset,
            }))
            .unwrap();
            let m = GridSpec::of(&view).metrics(16.0);
            assert_eq!(
                (m.cell_w, m.cell_h, m.icon_top, m.label_gap),
                cell,
                "{preset}"
            );
        }
    }

    /// Cells without labels at any spacing keep their padding at 0 or more, so the first and last
    /// columns' hover plates stay inside the content.
    #[test]
    fn bare_cells_stay_inside_the_content_at_every_spacing() {
        for icon in (ICON_SIZE_MIN..=ICON_SIZE_MAX).step_by(ICON_SIZE_STEP as usize) {
            for spacing in spacing_values() {
                let m = GridMetrics::for_icon_size(icon, 0).with_spacing(spacing);
                let name = format!("icon {icon} spacing {spacing}");
                assert!(m.pad_x >= 0.0, "{name}: pad {}", m.pad_x);
                let w = m.width_for_columns(4);
                let g = Grid::new(m, w, 4);
                assert_eq!(g.columns, 4, "{name}");
                let (first, last) = (g.cell(0), g.cell(3));
                assert!(first.x >= 0.0 && last.x + last.w <= w, "{name}");
            }
        }
    }

    fn spacing_values() -> impl Iterator<Item = i32> {
        use pecofence_core::Spacing;
        (Spacing::PX_MIN..=Spacing::PX_MAX).step_by(Spacing::PX_STEP as usize)
    }

    /// The presets' cells, as fixed numbers: configs saved with a preset must keep them, also
    /// with the icon-title font scaled (line heights 20 and 24).
    #[test]
    fn spacing_presets_keep_their_cells() {
        use pecofence_core::Spacing;
        for icon in [32u32, 48, 64, 96] {
            for lines in [1u8, 2, 3] {
                for line_h in [16.0f32, 20.0, 24.0] {
                    let base = GridMetrics::for_icon_size(icon, lines).with_line_h(line_h);
                    let (w, h) = (
                        icon as f32 + 32.0,
                        icon as f32 + 16.0 + line_h * lines as f32,
                    );
                    assert_eq!((base.cell_w, base.cell_h), (w, h));
                    assert_eq!(base.with_spacing(Spacing::Normal.px()), base);
                    let compact = base.with_spacing(Spacing::Compact.px());
                    assert_eq!(
                        (
                            compact.cell_w,
                            compact.cell_h,
                            compact.icon_top,
                            compact.label_gap
                        ),
                        (w - 12.0, h - 8.0, 4.0, 2.0)
                    );
                    let loose = base.with_spacing(Spacing::Loose.px());
                    assert_eq!(
                        (loose.cell_w, loose.cell_h, loose.icon_top, loose.label_gap),
                        (w + 16.0, h + 12.0, 8.0, 4.0)
                    );
                }
            }
        }
    }

    #[test]
    fn label_stays_inside_the_cell_for_every_spacing() {
        for icon in (ICON_SIZE_MIN..=ICON_SIZE_MAX).step_by(ICON_SIZE_STEP as usize) {
            for lines in [1u8, 2, 3] {
                for line_h in [16.0, 20.0] {
                    let mut prev: Option<GridMetrics> = None;
                    for spacing in spacing_values() {
                        let m = GridMetrics::for_icon_size(icon, lines)
                            .with_line_h(line_h)
                            .with_spacing(spacing);
                        let name = format!("spacing {spacing} icon {icon} lines {lines}");
                        // Every size stays on the 4 px grid the column snap relies on.
                        assert_eq!(m.cell_w % 4.0, 0.0, "{name}: cell_w {}", m.cell_w);
                        assert_eq!(m.cell_h % 4.0, 0.0, "{name}: cell_h {}", m.cell_h);
                        assert!(
                            m.cell_w - pecofence_render::fence_chrome::ICON_LABEL_SIDE_INSET * 2.0
                                >= m.icon,
                            "{name}: the label is narrower than the icon"
                        );
                        // Two 12 px CJK glyphs per label line, also at the smallest size.
                        let label_w =
                            m.cell_w - pecofence_render::fence_chrome::ICON_LABEL_SIDE_INSET * 2.0;
                        assert!(label_w >= 24.0, "{name}: label {label_w}");
                        // The hover and selection plate is inset 2 DIPs: icon and label stay on it.
                        assert!(m.icon_top >= 2.0 && m.label_gap >= 1.0, "{name}");
                        assert_eq!(m.icon_top.fract() + m.label_gap.fract(), 0.0, "{name}");
                        let bottom_pad = m.cell_h
                            - (m.icon_top + m.icon + m.label_gap + m.line_h * lines as f32);
                        assert!(bottom_pad >= 2.0, "{name}: bottom pad {bottom_pad}");
                        if let Some(p) = prev {
                            assert!(m.cell_w > p.cell_w && m.cell_h >= p.cell_h, "{name}");
                        }
                        prev = Some(m);
                    }
                }
            }
        }
    }

    /// No labels: square cells with the icon centred, on the 4 px grid, for every icon size and
    /// spacing; the label font size changes nothing; the column snap still converges.
    #[test]
    fn cells_without_labels_are_squares_around_the_icon() {
        use pecofence_core::Spacing::{Compact, Loose, Normal};
        for icon in [32u32, 48, 64, 96] {
            let i = icon as f32;
            for (spacing, side, top, pad) in [
                (Compact, 8.0, 4.0, 12.0),
                (Normal, 16.0, 8.0, 8.0),
                (Loose, 32.0, 16.0, 0.0),
            ] {
                let m = GridMetrics::for_icon_size(icon, 0)
                    .with_line_h(20.0)
                    .with_spacing(spacing.px());
                assert_eq!(
                    (m.cell_w, m.cell_h),
                    (i + side, i + side),
                    "{icon} {spacing:?}"
                );
                assert_eq!(m.icon_top, top, "{icon} {spacing:?}");
                assert_eq!(
                    m.icon_top * 2.0 + i,
                    m.cell_h,
                    "{icon} {spacing:?}: centred"
                );
                assert_eq!(m.cell_w % 4.0, 0.0);
                assert_eq!(m.pad_x, pad, "{icon} {spacing:?}");
                let w = m.width_for_columns(3);
                assert_eq!(((w - m.pad_x * 2.0) / m.cell_w).round(), 3.0);
                // The first icon lines up with the title, as in labelled grids.
                let c = Grid::new(m, w, 3).cell(0);
                assert_eq!(c.x + (c.w - i) / 2.0, 16.0, "{icon} {spacing:?}");
            }
        }
        assert_eq!(
            GridMetrics::for_icon_size(48, 2).width_for_columns(4),
            320.0,
            "labelled cells keep no side padding"
        );
        // 48 px: 64 x 64 cells and 8 side padding, five columns in 336 DIPs.
        let bare = GridMetrics::for_icon_size(48, 0);
        let g = Grid::new(bare, 336.0, 7);
        assert_eq!((g.columns, g.bands.total_rows()), (5, 2));
        let c = g.cell(6);
        assert_eq!((c.x, c.y, c.h), (8.0 + 64.0, 8.0 + 64.0, 64.0));
        assert_eq!(g.hit_test(c.x + 32.0, c.y + 32.0, 7), Some(6));
        assert_eq!(g.hit_test(4.0, c.y + 32.0, 7), None, "side padding");
        assert_eq!(g.content_height, 8.0 + 2.0 * 64.0 + 8.0);
    }

    /// The label box sits under the icon; without labels it has no height, so a click never
    /// lands on it (no slow-click rename) and the rename edit opens right under the icon.
    #[test]
    fn label_rect_has_no_height_without_labels() {
        let cell = CellRect {
            x: 8.0,
            y: 8.0,
            w: 64.0,
            h: 64.0,
        };
        let bare = GridMetrics::for_icon_size(48, 0).label_rect(cell);
        assert_eq!((bare.y, bare.h), (8.0 + 8.0 + 48.0 + 4.0, 0.0));
        assert!(!bare.contains(bare.x + 1.0, bare.y));
        let two = GridMetrics::for_icon_size(48, 2).label_rect(cell);
        assert_eq!((two.y, two.h), (bare.y, 32.0));
        assert!(two.contains(two.x + 1.0, two.y));
        let compact = GridMetrics::for_icon_size(48, 0)
            .with_spacing(pecofence_core::Spacing::Compact.px())
            .label_rect(cell);
        assert_eq!(compact.y, 8.0 + 4.0 + 48.0 + 4.0);
    }

    #[test]
    fn icon_sizes_are_multiples_of_four_from_24_to_128() {
        for size in [24, 28, 52, 96, 124, 128] {
            assert!(is_icon_size(size), "{size}");
        }
        for size in [0, 20, 23, 25, 50, 66, 129, 132, 256, u64::MAX] {
            assert!(!is_icon_size(size), "{size}");
        }
        assert!(ICON_SIZE_PRESETS.iter().all(|&s| is_icon_size(s as u64)));
    }

    /// Ctrl+wheel steps between the menu's presets, also from a size the slider set between them.
    #[test]
    fn icon_presets_step_from_any_size() {
        assert_eq!(step_icon_preset(48, true), Some(64));
        assert_eq!(step_icon_preset(48, false), Some(32));
        assert_eq!(step_icon_preset(52, true), Some(64));
        assert_eq!(step_icon_preset(52, false), Some(48));
        assert_eq!(step_icon_preset(24, true), Some(32));
        assert_eq!(step_icon_preset(24, false), None);
        assert_eq!(step_icon_preset(28, false), None);
        assert_eq!(step_icon_preset(80, true), Some(96));
        assert_eq!(step_icon_preset(100, false), Some(96));
        assert_eq!(step_icon_preset(96, true), None);
        assert_eq!(step_icon_preset(128, true), None);
    }

    #[test]
    fn detail_columns_skip_hidden_columns() {
        let all = DetailColumns::for_width_with(480.0, DetailColumns::DEFAULT_WIDTHS, [true; 3]);
        let no_type = DetailColumns::for_width_with(
            480.0,
            DetailColumns::DEFAULT_WIDTHS,
            [true, false, true],
        );
        assert!(no_type.type_.is_none());
        assert!(no_type.date.is_some() && no_type.size.is_some());
        assert!(no_type.name_w > all.name_w);
        // Hiding the widest column lets a narrow fence keep the others (340 DIP: 大小 and
        // 类型 + gutter fit once 修改日期 is hidden).
        let narrow = DetailColumns::for_width_with(
            340.0,
            DetailColumns::DEFAULT_WIDTHS,
            [false, true, true],
        );
        assert!(narrow.date.is_none() && narrow.type_.is_some() && narrow.size.is_some());
    }

    #[test]
    fn insertion_index_and_caret_follow_cells() {
        let l = ItemLayout::Grid(Grid::new(GridMetrics::for_icon_size(48, 2), 320.0, 6));
        let c1 = l.cell(1);
        // Left half of cell 1 -> before it; right half -> after it.
        assert_eq!(l.insertion_index(c1.x + 4.0, c1.y + 4.0, 6), 1);
        assert_eq!(l.insertion_index(c1.x + c1.w - 4.0, c1.y + 4.0, 6), 2);
        assert_eq!(l.insertion_index(10_000.0, 10_000.0, 6), 6);
        let caret = l.insertion_caret(1, 6);
        assert_eq!(caret.x, c1.x - 1.0);
        assert_eq!(caret.w, 2.0);
        // After the last item of a full row: the last cell's right edge, which is the fence's
        // (320 wide, four cells): the whole mark stays inside.
        let last = l.cell(3);
        let end = l.insertion_caret(4, 4);
        assert_eq!(end.x, last.x + last.w - 2.0);
        // A fence with room left over: the cells stand in from the edge, the mark on the edge
        // of the cell.
        let wide = ItemLayout::Grid(Grid::new(GridMetrics::for_icon_size(48, 2), 336.0, 4));
        let last = wide.cell(3);
        assert_eq!(wide.insertion_caret(4, 4).x, last.x + last.w - 1.0);
        let rows = ItemLayout::rows(RowMetrics::list(16.0), 200.0, 3);
        assert_eq!(rows.insertion_index(10.0, 4.0 + 28.0 * 1.6, 3), 2);
        assert_eq!(rows.insertion_index(10.0, 9_999.0, 3), 3);
        assert_eq!(rows.insertion_caret(3, 3).y, 4.0 + 3.0 * 28.0 - 1.0);
    }

    #[test]
    fn detail_columns_honour_user_widths_and_expose_dividers() {
        let c = DetailColumns::for_width_with(600.0, [200.0, 60.0, 100.0], [true; 3]);
        assert_eq!(c.date.unwrap().1, 200.0);
        assert_eq!(c.type_.unwrap().1, 60.0);
        assert_eq!(c.size.unwrap().1, 100.0);
        let (dx, _) = c.date.unwrap();
        assert_eq!(c.divider_at(dx - 4.0), Some(DetailColumn::Date));
        assert_eq!(c.divider_at(dx + 30.0), None);
        // Widths clamp so a dragged column can never eat the whole fence.
        let tiny = DetailColumns::for_width_with(600.0, [1.0, 1.0, 1.0], [true; 3]);
        assert_eq!(tiny.size.unwrap().1, DetailColumns::MIN_COL_W);
    }

    /// A fence dragged wider gets 大小, then 修改日期, then 类型: 类型 never shows without the
    /// 修改日期 the user has not hidden (it stood in for it between 328 and 355 DIPs).
    #[test]
    fn the_type_column_never_stands_in_for_the_date_column() {
        let mut shown = Vec::new();
        for width in 150..520 {
            let c = DetailColumns::for_width(width as f32);
            assert!(
                c.type_.is_none() || c.date.is_some(),
                "width {width}: 类型 without 修改日期"
            );
            let now = (c.size.is_some(), c.date.is_some(), c.type_.is_some());
            if shown.last() != Some(&now) {
                shown.push(now);
            }
        }
        assert_eq!(
            shown,
            vec![
                (false, false, false),
                (true, false, false),
                (true, true, false),
                (true, true, true)
            ]
        );
    }

    /// The rows' icons start at the title's left edge, and a fence shows the columns it showed
    /// when the name started at 8 DIPs: all three from 472 DIPs on.
    #[test]
    fn rows_start_at_the_title_and_keep_their_columns() {
        assert_eq!(DetailColumns::for_width(480.0).name_x, TITLE_X);
        assert_eq!(DetailColumns::NAME_X, 16.0);
        assert!(DetailColumns::for_width(472.0).type_.is_some());
        assert!(DetailColumns::for_width(471.0).type_.is_none());
        assert!(DetailColumns::for_width(471.0).date.is_some());
    }

    /// A divider drag widens its column only as far as the name column has room: at the limit
    /// every column is still shown. Without the limit the type column was dropped in the
    /// middle of the drag (and the divider jumped to where the columns then stood).
    #[test]
    fn a_dragged_column_stops_before_another_one_is_dropped() {
        let width = 500.0;
        let cols = DetailColumns::for_width(width);
        assert!(cols.type_.is_some());
        let limit = cols.drag_limit(DetailColumns::DATE_W);
        assert!(limit > DetailColumns::DATE_W + 10.0, "{limit}");
        let with_date = |w: f32| {
            let widths = [w, DetailColumns::TYPE_W, DetailColumns::SIZE_W];
            DetailColumns::for_width_with(width, widths, [true; 3])
        };
        let at_limit = with_date(limit);
        assert!(at_limit.date.is_some() && at_limit.type_.is_some() && at_limit.size.is_some());
        assert!(at_limit.name_w >= DetailColumns::MIN_NAME_W);
        // What a drag did before: a little wider and the type column goes.
        assert!(with_date(limit + 10.0).type_.is_none());
        // No room left: the column keeps its width.
        let tight = DetailColumns::for_width(472.0);
        assert!(tight.drag_limit(DetailColumns::DATE_W) < DetailColumns::DATE_W + 1.0);
    }

    /// Larger row text (Windows' text size 150 %: an 18 DIP font, 24 DIP lines) makes the rows
    /// and the header taller but leaves the columns at their widths, as in Explorer: a 640 DIP
    /// fence still shows all four columns at the default widths.
    #[test]
    fn detail_columns_keep_their_widths_with_larger_text() {
        assert_eq!(RowMetrics::details(24.0).header_h, 36.0);
        let c = DetailColumns::for_width_with(640.0, DetailColumns::DEFAULT_WIDTHS, [true; 3]);
        assert_eq!(c.date.unwrap().1, DetailColumns::DATE_W);
        assert_eq!(c.type_.unwrap().1, DetailColumns::TYPE_W);
        assert_eq!(c.size.unwrap().1, DetailColumns::SIZE_W);
        assert!(c.name_w >= 120.0);
    }

    #[test]
    fn rows_layout_hit_tests_by_row() {
        let l = ItemLayout::rows(RowMetrics::details(16.0), 300.0, 5);
        assert_eq!(l.columns(), 1);
        assert_eq!(l.fixed_top(), 28.0);
        let c = l.cell(2);
        assert_eq!(l.hit_test(10.0, c.y + 1.0, 5), Some(2));
        assert_eq!(l.hit_test(10.0, 1.0, 5), None);
        assert_eq!(l.hit_test(10.0, c.y + 1000.0, 5), None);
        assert_eq!(l.content_height(), 4.0 * 2.0 + 5.0 * 28.0);
    }

    /// Rows keep their size for the default 12 DIP text (a 16 DIP line) and smaller, and grow
    /// with larger text (Windows' text size at 125 % and 150 %), header included; the icon
    /// stays.
    #[test]
    fn rows_grow_with_the_row_text() {
        let m = |line_h: f32| {
            let d = RowMetrics::details(line_h);
            (d.row_h, d.icon, d.header_h)
        };
        assert_eq!(m(16.0), (28.0, 20.0, 28.0));
        assert_eq!(m(14.0), m(16.0));
        assert_eq!(m(20.0), (32.0, 20.0, 32.0));
        assert_eq!(m(24.0), (36.0, 20.0, 36.0));
        assert_eq!(RowMetrics::list(24.0).header_h, 0.0);
        assert_eq!(row_text_scale(18.0), 1.5);
        assert_eq!(row_text_scale(10.0), 1.0);
    }

    /// List and details rows follow the fence's 「图标大小」 (feedback #120): the default 48 keeps
    /// the 20 DIP icon and the 28 DIP row, a larger size makes both larger; the header keeps the
    /// height of its text.
    #[test]
    fn row_icon_follows_the_icon_size() {
        let at = |size| RowMetrics::details(16.0).with_icon_size(size);
        assert_eq!((at(48).icon, at(48).row_h), (20.0, 28.0));
        assert_eq!((at(32).icon, at(32).row_h), (16.0, 28.0));
        assert_eq!((at(24).icon, at(24).row_h), (16.0, 28.0));
        assert_eq!((at(64).icon, at(64).row_h), (27.0, 35.0));
        assert_eq!((at(96).icon, at(96).row_h), (40.0, 48.0));
        assert_eq!((at(128).icon, at(128).row_h), (48.0, 56.0));
        assert!([24, 48, 96, 128].iter().all(|&s| at(s).header_h == 28.0));
        // Larger row text still sets the row when it is taller than the icon.
        assert_eq!(RowMetrics::list(40.0).with_icon_size(64).row_h, 52.0);
        assert_eq!(icon_dip(ViewLayout::List, 96), 40.0);
        assert_eq!(icon_dip(ViewLayout::Icons, 96), 96.0);
    }

    fn overlaps(a: CellRect, b: CellRect) -> bool {
        a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
    }

    /// Two headerless namespace items, five 今天, one 更早, in a 4-column grid.
    fn grouped_grid() -> (GridMetrics, ItemLayout) {
        let m = GridMetrics::for_icon_size(48, 2);
        let spans = group_spans(
            [None, None]
                .into_iter()
                .chain(std::iter::repeat_n(Some(DateBucket::Today), 5))
                .chain([Some(DateBucket::Earlier)]),
        );
        assert_eq!(spans.len(), 3);
        (m, ItemLayout::Grid(Grid::grouped(m, 320.0, 8, &spans)))
    }

    #[test]
    fn group_spans_detects_runs_in_delivered_order() {
        let spans = group_spans([
            None,
            Some(DateBucket::Earlier),
            Some(DateBucket::Earlier),
            Some(DateBucket::Today),
        ]);
        assert_eq!(
            spans,
            vec![
                GroupSpan {
                    first: 0,
                    len: 1,
                    bucket: None
                },
                GroupSpan {
                    first: 1,
                    len: 2,
                    bucket: Some(DateBucket::Earlier)
                },
                GroupSpan {
                    first: 3,
                    len: 1,
                    bucket: Some(DateBucket::Today)
                },
            ]
        );
        assert!(group_spans(std::iter::empty()).is_empty());
    }

    #[test]
    fn grouped_grid_stacks_header_bands_and_row_blocks() {
        let (m, l) = grouped_grid();
        assert!(l.is_grouped());
        assert_eq!(l.columns(), 4);
        let headers = l.headers();
        assert_eq!(headers.len(), 2, "the namespace run has no header");
        // Namespace run: one row at the top pad; then the 今天 header, two rows (4 + 1);
        // then the 更早 header and its single row.
        assert_eq!(l.cell(0).y, m.pad_y);
        assert_eq!(l.cell(1).x, m.pad_x + m.cell_w);
        assert_eq!(headers[0].rect.y, m.pad_y + m.cell_h);
        assert_eq!(headers[0].rect.h, GROUP_HEADER_H);
        assert_eq!(headers[0].bucket, DateBucket::Today);
        assert_eq!(headers[0].group, 1);
        assert_eq!(l.cell(2).y, headers[0].rect.y + GROUP_HEADER_H);
        assert_eq!(l.cell(2).x, m.pad_x, "each group starts a fresh row");
        assert_eq!(l.cell(5).x, m.pad_x + 3.0 * m.cell_w);
        assert_eq!(l.cell(6).y, l.cell(2).y + m.cell_h);
        assert_eq!(l.cell(6).x, m.pad_x);
        assert_eq!(headers[1].rect.y, l.cell(6).y + m.cell_h);
        assert_eq!(headers[1].bucket, DateBucket::Earlier);
        assert_eq!(l.cell(7).y, headers[1].rect.y + GROUP_HEADER_H);
        assert_eq!(l.row_count(), 4);
        assert_eq!(
            l.content_height(),
            m.pad_y * 2.0 + 4.0 * m.cell_h + 2.0 * GROUP_HEADER_H
        );
        assert_eq!(l.max_scroll(100.0), l.content_height() - 100.0);
        for i in 0..8 {
            for j in 0..8 {
                assert!(i == j || !overlaps(l.cell(i), l.cell(j)), "{i} vs {j}");
            }
            for h in &headers {
                assert!(!overlaps(l.cell(i), h.rect), "{i} under a header");
            }
        }
    }

    #[test]
    fn grouped_grid_hit_tests_never_cross_groups() {
        let (m, l) = grouped_grid();
        for i in 0..8 {
            let c = l.cell(i);
            assert_eq!(l.hit_test(c.x + c.w / 2.0, c.y + c.h / 2.0, 8), Some(i));
            assert_eq!(l.hit_test(c.x + 1.0, c.y + 1.0, 8), Some(i));
        }
        for h in l.headers() {
            assert_eq!(l.hit_test(10.0, h.rect.y + 1.0, 8), None);
            assert_eq!(l.hit_test(300.0, h.rect.y + h.rect.h - 0.5, 8), None);
        }
        // Empty tail of a short row: right of the two namespace items, right of item 6.
        let c0 = l.cell(0);
        assert_eq!(l.hit_test(c0.x + 2.0 * c0.w + 5.0, c0.y + 5.0, 8), None);
        let c6 = l.cell(6);
        assert_eq!(l.hit_test(c6.x + c6.w + 5.0, c6.y + 5.0, 8), None);
        assert_eq!(l.hit_test(c6.x + 3.0 * c6.w + 5.0, c6.y + 5.0, 8), None);
        // Below everything.
        assert_eq!(l.hit_test(10.0, l.content_height() + 1.0, 8), None);
        let _ = m;
    }

    #[test]
    fn neighbour_crosses_group_headers_by_nearest_column() {
        let (_, l) = grouped_grid();
        assert_eq!(l.neighbour(0, 0, 1, 8), Some(2), "down into 今天 row 0");
        assert_eq!(l.neighbour(1, 0, 1, 8), Some(3));
        assert_eq!(
            l.neighbour(5, 0, 1, 8),
            Some(6),
            "short row: nearest column"
        );
        assert_eq!(l.neighbour(3, 0, -1, 8), Some(1));
        assert_eq!(
            l.neighbour(4, 0, -1, 8),
            Some(1),
            "nearest when the row above is short"
        );
        assert_eq!(l.neighbour(6, 0, -1, 8), Some(2));
        assert_eq!(l.neighbour(7, 0, -1, 8), Some(6));
        assert_eq!(l.neighbour(7, 0, 1, 8), None, "no wrap past the last row");
        assert_eq!(l.neighbour(0, 0, -1, 8), None);
        assert_eq!(
            l.neighbour(1, 1, 0, 8),
            Some(2),
            "right crosses into the next group"
        );
        assert_eq!(l.neighbour(7, 1, 0, 8), Some(7), "clamped at the end");
        assert_eq!(l.neighbour(0, -1, 0, 8), Some(0));
        assert_eq!(l.neighbour(0, 0, 3, 8), Some(7), "three rows down");
        assert_eq!(l.neighbour(0, 0, 4, 8), None, "page past the end");
        assert_eq!(l.neighbour(7, 0, -3, 8), Some(0));
        assert_eq!(l.neighbour(8, 0, 1, 8), None);
        // Plain grid: the old `cur ± cols` arithmetic.
        let plain = ItemLayout::Grid(Grid::new(GridMetrics::for_icon_size(48, 2), 320.0, 10));
        assert_eq!(plain.neighbour(1, 0, 1, 10), Some(5));
        assert_eq!(plain.neighbour(6, 0, -1, 10), Some(2));
        // A short last row takes the nearest column instead of refusing to move.
        assert_eq!(plain.neighbour(7, 0, 1, 10), Some(9));
        assert_eq!(plain.neighbour(9, 0, 1, 10), None);
        assert_eq!(plain.neighbour(9, 1, 0, 10), Some(9));
        let rows = ItemLayout::rows(RowMetrics::list(16.0), 200.0, 3);
        assert_eq!(rows.neighbour(0, 0, 1, 3), Some(1));
        assert_eq!(rows.neighbour(2, 0, 1, 3), None);
    }

    #[test]
    fn plain_grid_is_one_headerless_group() {
        let m = GridMetrics::for_icon_size(48, 2);
        let plain = Grid::new(m, 320.0, 7);
        let one = Grid::grouped(
            m,
            320.0,
            7,
            &[GroupSpan {
                first: 0,
                len: 7,
                bucket: None,
            }],
        );
        // Spans that do not tile the items are ignored rather than trusted.
        let broken = Grid::grouped(
            m,
            320.0,
            7,
            &[GroupSpan {
                first: 0,
                len: 3,
                bucket: Some(DateBucket::Today),
            }],
        );
        for g in [&plain, &one, &broken] {
            assert_eq!(g.columns, 4);
            assert_eq!(g.bands.total_rows(), 2);
            assert_eq!(g.content_height, m.pad_y * 2.0 + 2.0 * m.cell_h);
            for i in 0..7 {
                assert_eq!(g.cell(i), plain.cell(i));
                assert_eq!(
                    g.cell(i),
                    CellRect {
                        x: m.pad_x + (i % 4) as f32 * m.cell_w,
                        y: m.pad_y + (i / 4) as f32 * m.cell_h,
                        w: m.cell_w,
                        h: m.cell_h,
                    }
                );
            }
        }
        let l = ItemLayout::Grid(one);
        assert!(!l.is_grouped());
        assert!(l.headers().is_empty());
        assert_eq!(l.group_header_of(0), None);
        let empty = ItemLayout::Grid(Grid::new(m, 320.0, 0));
        assert_eq!(empty.content_height(), m.pad_y * 2.0);
        assert_eq!(empty.insertion_caret(0, 0).y, m.pad_y);
    }

    #[test]
    fn grouped_rows_layout_interleaves_header_bands() {
        let spans = group_spans([
            Some(DateBucket::Today),
            Some(DateBucket::Today),
            Some(DateBucket::Yesterday),
        ]);
        let l = ItemLayout::rows_grouped(RowMetrics::details(16.0), 300.0, 3, &spans);
        let m = RowMetrics::details(16.0);
        let headers = l.headers();
        assert_eq!(headers.len(), 2);
        assert_eq!(headers[0].rect.y, m.pad_y);
        assert_eq!(headers[0].rect.w, 300.0);
        assert_eq!(l.cell(0).y, m.pad_y + GROUP_HEADER_H);
        assert_eq!(l.cell(1).y, l.cell(0).y + m.row_h);
        assert_eq!(headers[1].rect.y, l.cell(1).y + m.row_h);
        assert_eq!(l.cell(2).y, headers[1].rect.y + GROUP_HEADER_H);
        assert_eq!(
            l.content_height(),
            m.pad_y * 2.0 + 3.0 * m.row_h + 2.0 * GROUP_HEADER_H
        );
        assert_eq!(l.fixed_top(), m.header_h);
        for h in &headers {
            assert_eq!(l.hit_test(10.0, h.rect.y + 2.0, 3), None);
        }
        for i in 0..3 {
            let c = l.cell(i);
            assert_eq!(l.hit_test(10.0, c.y + c.h / 2.0, 3), Some(i));
        }
        assert_eq!(l.group_header_of(0), Some(headers[0].rect));
        assert_eq!(l.group_header_of(1), None);
        assert_eq!(l.group_header_of(2), Some(headers[1].rect));
        assert_eq!(l.insertion_caret(3, 3).y, l.cell(2).y + m.row_h - 1.0);
        assert_eq!(
            l.neighbour(1, 0, 1, 3),
            Some(2),
            "down across the 昨天 header"
        );
        assert_eq!(l.neighbour(2, 0, -1, 3), Some(1));
    }
}
