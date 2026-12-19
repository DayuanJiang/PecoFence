//! A row of cells of a script fence or a light plugin's view: where each cell stands
//! ([`FenceChrome::measure_cells`]) and its drawing ([`FenceChrome::paint_cells`]).

use super::*;

/// Where a cell stands in its row.
pub(super) enum CellPlace {
    /// A slider: its left and the top of its line.
    Slider { x: f32, y: f32 },
    /// A picture: its left, its top, its width and its height.
    Picture { x: f32, top: f32, w: f32, h: f32 },
    /// A text, a button or a check box: its column's left, its line's top, its width, where the
    /// text starts (after a check box), the text's layout and, when the text was cut to fit,
    /// what is left of it.
    Text {
        cx: f32,
        ty: f32,
        w: f32,
        text_x: f32,
        layout: TextLayout,
        shown: Option<String>,
    },
}

/// How far a cell may stand past its room before it counts as not fitting, in DIPs. A row of
/// cells in a container is measured first and gets its box then, whose edges are put on whole
/// pixels: the box can be narrower than what the cells measured by up to a pixel (a DIP at
/// 100 %). Counted as not fitting, a button was laid out again in that width and cut ("Open
/// Task Manag…"), and a row's last cell went to a line of its own.
const CELL_SNAP: f32 = 1.0;

/// The room a row of cells stands in: its left and right edge, and the width between them.
#[derive(Clone, Copy)]
pub(super) struct CellsRoom {
    left: f32,
    right: f32,
    area: f32,
}

impl CellsRoom {
    /// A top-level row's room in a fence `width` DIPs wide: the text's margins at both sides.
    pub(super) fn of_fence(width: f32) -> Self {
        Self {
            left: NOTE_PAD_X,
            right: width - NOTE_PAD_X,
            area: width - 2.0 * NOTE_PAD_X,
        }
    }

    /// The room from `left` on, `area` DIPs wide (a row of cells in a container).
    pub(super) fn from(left: f32, area: f32) -> Self {
        Self {
            left,
            right: left + area,
            area,
        }
    }
}

/// What the cells of a row measure by themselves: each text's layout, the columns (a cell
/// under another stands in the column of the one above it: `leader`, with the column's count
/// and width at the leader's place), the height of a line, and for the line as a whole the
/// columns that stretch, the width of the others and of the gaps.
struct CellSizes {
    layouts: Vec<Option<TextLayout>>,
    leader: Vec<usize>,
    members: Vec<usize>,
    group_w: Vec<f32>,
    cell_h: f32,
    stretchers: usize,
    fixed: f32,
    gaps: f32,
}

/// A row of cells, measured for a width.
pub(super) struct CellsLaid {
    /// By cell; None for a cell that is not drawn (past the right edge of a row with sliders).
    places: Vec<Option<CellPlace>>,
    slider_w: f32,
    /// The height of one line of the row.
    cell_h: f32,
    /// The height of the row.
    pub(super) height: f32,
}

impl FenceChrome {
    /// What the cells of a row measure by themselves, whatever the room.
    fn cell_sizes(
        &self,
        tt: &ToolText,
        line_h: f32,
        cells: &[ScriptCellDraw<'_>],
    ) -> Result<CellSizes> {
        let pad = (SCRIPT_CELL_PAD_X * tt.k).round();
        let step = 2.0 * pad + SCRIPT_CELL_GAP;
        // Natural width of every cell (a slider has none: it takes what is left).
        let mut layouts = Vec::with_capacity(cells.len());
        let mut natural = Vec::with_capacity(cells.len());
        // The cells with a picture or a stack make the line taller; the others sit in the middle.
        let mut cell_h = line_h;
        for cell in cells {
            if cell.slider.is_some() {
                layouts.push(None);
                natural.push(0.0);
                continue;
            }
            if let Some(picture) = &cell.image {
                let (w, h) = Self::cell_picture_size(picture, cell.width, tt.k);
                cell_h = cell_h.max(h);
                layouts.push(None);
                natural.push(w);
                continue;
            }
            // (A button's glyph before its text is drawn apart: the layout is the text's.)
            let text = match Self::glyph_label(cell) {
                Some((_, rest)) => rest,
                None if cell.text.is_empty() => " ",
                None => cell.text,
            };
            let format = if cell.bold {
                &tt.bold
            } else if is_icon_text(text) {
                &tt.icon
            } else {
                &tt.body
            };
            let layout = self.layout_in(text, format, f32::MAX, f32::MAX)?;
            let text_w = layout.metrics().width_including_trailing_whitespace;
            let own = cell.width.map(|w| (w * tt.k).round());
            let scaled = |dip: f32| (dip * tt.k).round();
            natural.push(match cell.button {
                // A button's plate is its cell: as wide as the plugin says; a button with an
                // icon alone is a square; else the text with the button's side padding (and
                // a glyph before the text in the same padding).
                Some(_) => own.unwrap_or_else(|| match Self::glyph_label(cell) {
                    _ if is_icon_text(text) => scaled(cell.line.max(look::BUTTON_ICON_ONLY_WIDTH)),
                    Some(_) => Self::mark_room(tt, cell) + text_w + scaled(controls::BUTTON_PAD_X),
                    None => text_w + 2.0 * scaled(controls::BUTTON_PAD_X),
                }),
                None => Self::mark_room(tt, cell) + own.unwrap_or(text_w),
            });
            layouts.push(Some(layout));
        }
        // A cell that stands for a control makes the line as tall as the control.
        let tallest = cells.iter().map(|c| c.line).fold(0.0, f32::max);
        cell_h = cell_h.max((tallest * tt.k).round());
        // A cell with `under=true` goes under the text cell before it, in the same column: the
        // first cell of a column leads it, and the column is as wide as its widest cell.
        let plain = |i: usize| cells[i].slider.is_none() && cells[i].image.is_none();
        let mut leader: Vec<usize> = Vec::with_capacity(cells.len());
        for (c, cell) in cells.iter().enumerate() {
            let lead = if cell.under && c > 0 && plain(c) && plain(leader[c - 1]) {
                leader[c - 1]
            } else {
                c
            };
            leader.push(lead);
        }
        let mut members = vec![0usize; cells.len()];
        let mut group_w = vec![0.0f32; cells.len()];
        for (c, &lead) in leader.iter().enumerate() {
            members[lead] += 1;
            group_w[lead] = group_w[lead].max(natural[c]);
        }
        let stack_h = |lead: usize| {
            members[lead] as f32 * line_h + (members[lead] - 1) as f32 * 2.0 * SCRIPT_ROW_PAD_Y
        };
        for (lead, &count) in members.iter().enumerate() {
            if count > 0 {
                cell_h = cell_h.max(stack_h(lead));
            }
        }
        // The space after a cell: the usual one, or the cell's own (`gap=`).
        let gap_after = |cell: &ScriptCellDraw<'_>| cell.gap.map_or(step, |g| (g * tt.k).round());
        // Sliders and `fill=true` cells share what the others leave, so what follows them is
        // against the right edge.
        let stretches = |c: usize| cells[c].slider.is_some() || cells[c].fill;
        let columns: Vec<usize> = (0..cells.len()).filter(|&c| leader[c] == c).collect();
        let stretchers = columns.iter().filter(|&&c| stretches(c)).count();
        let fixed: f32 = columns
            .iter()
            .filter(|&&c| !stretches(c))
            .map(|&c| group_w[c])
            .sum();
        let gaps: f32 = columns
            .iter()
            .take(columns.len().saturating_sub(1))
            .map(|&c| gap_after(&cells[c]))
            .sum();
        Ok(CellSizes {
            layouts,
            leader,
            members,
            group_w,
            cell_h,
            stretchers,
            fixed,
            gaps,
        })
    }

    /// How wide a row of cells is on one line (a slider at its least width), and the least
    /// width it can stand in: its widest column, with sliders at least a slider's width.
    pub(super) fn cells_widths(
        &self,
        tt: &ToolText,
        line_h: f32,
        cells: &[ScriptCellDraw<'_>],
    ) -> Result<(f32, f32)> {
        let s = self.cell_sizes(tt, line_h, cells)?;
        let natural = s.fixed + s.gaps + s.stretchers as f32 * SCRIPT_SLIDER_MIN_W;
        let stretches = |c: usize| cells[c].slider.is_some() || cells[c].fill;
        let widest = (0..cells.len())
            .filter(|&c| s.leader[c] == c && !stretches(c))
            .map(|c| s.group_w[c])
            .fold(0.0f32, f32::max);
        let narrowest = match s.stretchers {
            0 => widest.min(natural),
            _ => widest.max(SCRIPT_SLIDER_MIN_W),
        };
        Ok((natural, narrowest))
    }

    /// A row of cells side by side from the left: buttons and text take their own width, the
    /// sliders share what is left (at least [`SCRIPT_SLIDER_MIN_W`]). A row without sliders
    /// goes on to a new line when the next cell does not fit the room; with sliders the cells
    /// past the right edge are not drawn. `top` is the row's top.
    pub(super) fn measure_cells(
        &self,
        tt: &ToolText,
        within: CellsRoom,
        line_h: f32,
        top: f32,
        cells: &[ScriptCellDraw<'_>],
    ) -> Result<CellsLaid> {
        let mut y = top;
        let mut lines = 1usize;
        let CellSizes {
            mut layouts,
            leader,
            members,
            group_w,
            cell_h,
            stretchers,
            fixed,
            gaps,
        } = self.cell_sizes(tt, line_h, cells)?;
        let pad = (SCRIPT_CELL_PAD_X * tt.k).round();
        let step = 2.0 * pad + SCRIPT_CELL_GAP;
        let stack_h = |lead: usize| {
            members[lead] as f32 * line_h + (members[lead] - 1) as f32 * 2.0 * SCRIPT_ROW_PAD_Y
        };
        let area = within.area;
        // The space after a cell: the usual one, or the cell's own (`gap=`).
        let gap_after = |cell: &ScriptCellDraw<'_>| cell.gap.map_or(step, |g| (g * tt.k).round());
        let slider_w = if stretchers == 0 {
            0.0
        } else {
            ((area - fixed - gaps) / stretchers as f32)
                .max(SCRIPT_SLIDER_MIN_W)
                .floor()
        };
        let wrap = stretchers == 0;
        let mut x = within.left;
        // Where the column being placed starts.
        let mut column_x = x;
        let mut places = Vec::with_capacity(cells.len());
        for (c, cell) in cells.iter().enumerate() {
            let under = leader[c] != c;
            if !wrap && !under && x >= within.right {
                break;
            }
            if cell.slider.is_some() {
                places.push(Some(CellPlace::Slider { x, y }));
                x += slider_w + gap_after(cell);
                continue;
            }
            if let Some(picture) = &cell.image {
                let (mut w, h) = Self::cell_picture_size(picture, cell.width, tt.k);
                if cell.fill {
                    w = slider_w;
                }
                if wrap && x > within.left && x + w > within.right + CELL_SNAP {
                    x = within.left;
                    y += cell_h + 2.0 * SCRIPT_ROW_PAD_Y;
                    lines += 1;
                }
                let top = y + (cell_h - h) / 2.0;
                places.push(Some(CellPlace::Picture { x, top, w, h }));
                x += w + gap_after(cell);
                continue;
            }
            let Some(layout) = layouts[c].take() else {
                places.push(None);
                continue;
            };
            // A check box takes room before the text.
            let room = Self::mark_room(tt, cell);
            // A column is as wide as its widest cell; a `fill=true` cell takes what is left and
            // ends its text with an ellipsis where it does not fit, as does a column wider than
            // the whole line (a check box's label in a narrow fence).
            let squeeze = !cell.fill && wrap && group_w[leader[c]] > area + CELL_SNAP;
            let w = if cell.fill {
                slider_w
            } else if squeeze {
                area
            } else {
                group_w[leader[c]]
            };
            let (layout, shown) = if cell.fill || squeeze {
                let format = if cell.bold { &tt.bold } else { &tt.body };
                // (A button's glyph is drawn apart, in the room before the text.)
                let label = Self::glyph_label(cell).map_or(cell.text, |(_, rest)| rest);
                let shown = self.fit_width(label, format, (w - room).max(1.0));
                let fitted = self.layout_in(
                    if shown.is_empty() { " " } else { &shown },
                    format,
                    f32::MAX,
                    f32::MAX,
                )?;
                (fitted, Some(shown))
            } else {
                (layout, None)
            };
            let text_w = layout.metrics().width_including_trailing_whitespace;
            if !under {
                if wrap && x > within.left && x + w > within.right + CELL_SNAP {
                    x = within.left;
                    y += cell_h + 2.0 * SCRIPT_ROW_PAD_Y;
                    lines += 1;
                }
                column_x = x;
            }
            let cx = column_x;
            // In the middle of a line that a picture or a stack made taller; a cell under
            // another is one line further down.
            let stack = stack_h(leader[c]);
            let ty = y
                + (cell_h - stack) / 2.0
                + (c - leader[c]) as f32 * (line_h + 2.0 * SCRIPT_ROW_PAD_Y);
            // (After a button's glyph the text starts at once.)
            let align = match Self::glyph_label(cell) {
                Some(_) => 0.0,
                None => cell.align,
            };
            let text_x = cx + room + (w - room - text_w).max(0.0) * align;
            places.push(Some(CellPlace::Text {
                cx,
                ty,
                w,
                text_x,
                layout,
                shown,
            }));
            if !under {
                x += w + gap_after(cell);
            }
        }
        Ok(CellsLaid {
            places,
            slider_w,
            cell_h,
            height: lines as f32 * cell_h + (lines - 1) as f32 * 2.0 * SCRIPT_ROW_PAD_Y,
        })
    }

    /// Draws the cells of row `row` where `laid` has them, and adds a record of each cell that takes
    /// the pointer to `painted` (in clip `clip`, standing in record `parent`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_cells(
        &self,
        session: &DrawingSession<'_>,
        theme: &Theme,
        tt: &ToolText,
        px: Px,
        line_h: f32,
        row: usize,
        cells: &[ScriptCellDraw<'_>],
        laid: &CellsLaid,
        pointer: (&[((usize, usize), f32)], Option<(usize, usize)>),
        (bitmaps, halo): (&RefCell<crate::bitmaps::BitmapCache>, Option<&(Brush, f32)>),
        (painted, clip, parent): (&mut Records, u16, Option<u32>),
    ) -> Result<()> {
        let primary = session.create_solid_brush(theme.text_primary)?;
        let (hover, pressed) = pointer;
        let plate = session.create_solid_brush(with_alpha(theme.text_primary, 0.07))?;
        // A button's plate as a WinUI subtle button has it: faded in under the pointer, lighter
        // while held; one that is on stays in the accent and brightens under the pointer.
        let fill = |at: (usize, usize), checked: bool| -> Option<ColorF> {
            let down = pressed == Some(at);
            let hot = if down { 1.0 } else { fade_of(hover, at) };
            if checked {
                Some(with_alpha(theme.accent_beside_text(), 0.30 + 0.12 * hot))
            } else if hot > 0.0 {
                let strength = if down { 0.04 } else { 0.07 };
                Some(with_alpha(theme.text_primary, strength * hot))
            } else {
                None
            }
        };
        // A slider's rail, 4 high: its whole length in the track's fill, and over it the
        // filled part, as the dot, in the accent's shade that goes with the fence's text.
        let dark_plate = theme.text_primary.r > 0.5;
        let track =
            session.create_solid_brush(look::CONTROL_STRONG_FILL_COLOR_DEFAULT.of(dark_plate))?;
        let accent = session.create_solid_brush(theme.accent_beside_text())?;
        let todo = TodoBrushes::new(session, theme)?;
        let pad = (SCRIPT_CELL_PAD_X * tt.k).round();
        let (slider_w, cell_h) = (laid.slider_w, laid.cell_h);
        for (c, (cell, place)) in cells.iter().zip(&laid.places).enumerate() {
            let Some(place) = place else {
                continue;
            };
            let hot = if cell.clickable {
                fade_of(hover, (row, c))
            } else {
                0.0
            };
            let own = match cell.color {
                Some(color) => Some(session.create_solid_brush(color)?),
                None => None,
            };
            match place {
                CellPlace::Slider { x, y } => {
                    let (x, y, value) = (*x, *y, cell.slider.unwrap_or(0.0));
                    let hit = Rect::from_xywh(
                        x,
                        y - SCRIPT_ROW_PAD_Y,
                        slider_w,
                        cell_h + 2.0 * SCRIPT_ROW_PAD_Y,
                    );
                    // The track runs from the cell's left edge to its right one, as a field
                    // does; the thumb stays whole inside it.
                    let span = (slider_w - 2.0 * SCRIPT_SLIDER_INSET).max(1.0);
                    let mid = y + cell_h / 2.0;
                    let thumb_x = x + SCRIPT_SLIDER_INSET + span * value;
                    let half = SCRIPT_SLIDER_TRACK_H / 2.0;
                    let corner = look::SLIDER_TRACK_CORNER_RADIUS;
                    let rail = Rect::from_xywh(x, mid - half, slider_w, 2.0 * half);
                    let filled_on = Rect::from_xywh(x, mid - half, thumb_x - x, 2.0 * half);
                    session.fill_rounded_rect(&RoundedRect::uniform(rail, corner), &track);
                    // The filled part and the dot: the accent (or the plugin's own colour),
                    // at 90 % under the pointer and at 80 % while the thumb is held.
                    let down = pressed == Some((row, c));
                    let strength = match down {
                        true => look::ACCENT_FILL_COLOR_TERTIARY_OPACITY,
                        false => 1.0 - (1.0 - look::ACCENT_FILL_COLOR_SECONDARY_OPACITY) * hot,
                    };
                    let filled = cell.color.unwrap_or(theme.accent_beside_text());
                    accent.set_color(with_alpha(filled, strength));
                    session.fill_rounded_rect(&RoundedRect::uniform(filled_on, corner), &accent);
                    let state = (hot, down);
                    controls::draw_thumb(
                        session,
                        theme,
                        px,
                        &plate,
                        (thumb_x, mid),
                        state,
                        &accent,
                    );
                    accent.set_color(theme.accent_beside_text());
                    if cell.clickable {
                        painted.push(row, Part::Cell(c), hit, clip, parent);
                    }
                }
                CellPlace::Picture { x, top, w, h } => {
                    let (x, top, w, h) = (*x, *top, *w, *h);
                    let Some(picture) = &cell.image else {
                        continue;
                    };
                    if cell.clickable {
                        let plate_rect = Rect::from_xywh(
                            x - pad,
                            top - SCRIPT_ROW_PAD_Y,
                            w + 2.0 * pad,
                            h + 2.0 * SCRIPT_ROW_PAD_Y,
                        );
                        if let Some(color) = fill((row, c), false) {
                            plate.set_color(color);
                            session
                                .fill_rounded_rect(&RoundedRect::uniform(plate_rect, 4.0), &plate);
                        }
                        painted.push(row, Part::Cell(c), plate_rect, clip, parent);
                    }
                    // In its own ratio, inside the cell, at the side `align` says.
                    let ratio = picture.image.width as f32 / picture.image.height.max(1) as f32;
                    let (mut dw, mut dh) = (h * ratio, h);
                    if dw > w {
                        dw = w;
                        dh = w / ratio;
                    }
                    if let Ok(bitmap) =
                        bitmaps
                            .borrow_mut()
                            .get_or_upload(session, picture.key, picture.image)
                    {
                        let dx = x + (w - dw) * cell.align;
                        session.draw_bitmap(
                            &bitmap,
                            &Rect::from_xywh(dx, top + (h - dh) / 2.0, dw, dh),
                            1.0,
                        );
                    }
                }
                CellPlace::Text {
                    cx,
                    ty,
                    w,
                    text_x,
                    layout,
                    shown,
                } => {
                    let (cx, ty, w, text_x) = (*cx, *ty, *w, *text_x);
                    if let Some(kind) = cell.button {
                        // A button: its plate, as tall as the line, the text in its middle.
                        let kind = match kind {
                            ButtonKind::Standard => controls::Plate::Button,
                            ButtonKind::Accent => controls::Plate::Accent,
                            ButtonKind::Quiet => controls::Plate::Quiet,
                        };
                        let down = pressed == Some((row, c));
                        let on = Rect::from_xywh(cx, ty - (cell_h - line_h) / 2.0, w, cell_h);
                        let state = (hot, down);
                        controls::draw_plate_round(
                            session,
                            theme,
                            px,
                            &plate,
                            on,
                            kind,
                            state,
                            cell.radius,
                        )?;
                        if cell.clickable {
                            painted.push(row, Part::Cell(c), on, clip, parent);
                        }
                        let ink = cell.color.unwrap_or(controls::plate_ink(theme, kind));
                        plate.set_color(ink);
                        let icon = is_icon_text(cell.text);
                        if icon && cell.glyph > 0.0 {
                            // An icon in a size of its own, in the middle of the button.
                            let format = self.glyph_format(cell.glyph * tt.k)?;
                            session.draw_text(cell.text, &format, &on, &plate);
                            continue;
                        }
                        if let Some((glyph, _)) = Self::glyph_label(cell) {
                            let mark = self.layout_in(glyph, &tt.icon, f32::MAX, f32::MAX)?;
                            let top = on.top + (cell_h - mark.metrics().height) / 2.0;
                            let at =
                                Vector2::new(cx + (controls::BUTTON_PAD_X * tt.k).round(), top);
                            session.draw_text_layout_color(at, &mark, &plate);
                        }
                        let top = ty + (line_h - layout.metrics().height) / 2.0;
                        let at = Vector2::new(text_x, if icon { top } else { ty });
                        session.draw_text_layout_color(at, layout, &plate);
                        continue;
                    }
                    if cell.clickable {
                        let plate_rect = Rect::from_xywh(
                            cx - pad,
                            ty - SCRIPT_ROW_PAD_Y,
                            w + 2.0 * pad,
                            line_h + 2.0 * SCRIPT_ROW_PAD_Y,
                        );
                        let state = (hot, pressed == Some((row, c)));
                        match cell.shape {
                            // A check box, a radio button and a colour answer the pointer
                            // themselves, as WinUI's do: no plate behind them.
                            _ if cell.checkbox.is_some() => {}
                            // A command: a quiet button inside the cell's bounds, a DIP in
                            // from the rows over and under it (two such rows do not touch).
                            CellShape::Command if !cell.checked => {
                                let on = Rect {
                                    top: plate_rect.top + 1.0,
                                    bottom: plate_rect.bottom - 1.0,
                                    ..plate_rect
                                };
                                controls::draw_quiet(session, theme, px, &plate, on, true, state);
                            }
                            // One glyph or sign: a square round it under the pointer and
                            // held, no larger than the cell's bounds.
                            CellShape::Glyph if !cell.checked => {
                                let side = (look::QUIET_GLYPH_PLATE * tt.k).round();
                                let (pw, ph) =
                                    (side.min(plate_rect.width()), side.min(plate_rect.height()));
                                let mid = text_x + layout.metrics().width / 2.0;
                                let on = Rect::from_xywh(
                                    mid - pw / 2.0,
                                    ty + (line_h - ph) / 2.0,
                                    pw,
                                    ph,
                                );
                                controls::draw_quiet(session, theme, px, &plate, on, false, state);
                            }
                            // (A cell that is on keeps its accent plate.)
                            _ => {
                                if let Some(color) = fill((row, c), cell.checked) {
                                    plate.set_color(color);
                                    let round = RoundedRect::uniform(plate_rect, 4.0);
                                    session.fill_rounded_rect(&round, &plate);
                                }
                            }
                        }
                        painted.push(row, Part::Cell(c), plate_rect, clip, parent);
                    } else if cell.blur || cell.hover {
                        let area = Rect::from_xywh(
                            cx,
                            ty - SCRIPT_ROW_PAD_Y,
                            w,
                            line_h + 2.0 * SCRIPT_ROW_PAD_Y,
                        );
                        painted.push(row, Part::Cell(c), area, clip, parent);
                    }
                    if let Some(done) = cell.checkbox {
                        let state = TodoBoxState::of(hot, pressed == Some((row, c)));
                        let mark = (done, cell.mark, state);
                        todo.draw_mark(tt, session, px, (cx, ty), line_h, mark);
                    }
                    // An icon is centred on the line (it is taller than the text).
                    let icon = is_icon_text(cell.text);
                    let top = ty + (line_h - layout.metrics().height) / 2.0;
                    let at = Vector2::new(text_x, if icon { top } else { ty });
                    if cell.blur {
                        // Blurred until the pointer is on it (a password in a clipboard history).
                        let format = if cell.bold {
                            &tt.bold
                        } else if icon {
                            &tt.icon
                        } else {
                            &tt.body
                        };
                        let text = shown.as_deref().unwrap_or(cell.text);
                        let color = cell.color.unwrap_or(theme.text_primary);
                        let reveal = fade_of(hover, (row, c));
                        self.draw_text_blurred(session, layout, text, format, at, color, reveal)?;
                        continue;
                    }
                    // Text in the fence's own colour gets its halo, as a plain row's does (a
                    // command's label stands on its plate and has none).
                    let plated = cell.clickable && cell.shape == CellShape::Command;
                    if let (Some((halo, down)), None, false) =
                        (halo.filter(|_| !plated), &own, icon)
                    {
                        session.draw_text_layout(Vector2::new(at.x, at.y + down), layout, halo);
                    }
                    session.draw_text_layout_color(at, layout, own.as_ref().unwrap_or(&primary));
                }
            }
        }
        Ok(())
    }

    /// A button whose label starts with a character of Segoe Fluent Icons and goes on with
    /// text (HTML has no field for a button's glyph): the glyph and the text after it.
    fn glyph_label<'a>(cell: &ScriptCellDraw<'a>) -> Option<(&'a str, &'a str)> {
        cell.button?;
        let first = cell.text.chars().next()?;
        if !('\u{E000}'..='\u{F8FF}').contains(&first) {
            return None;
        }
        let (glyph, rest) = cell.text.split_at(first.len_utf8());
        let rest = rest.trim_start();
        (!rest.is_empty()).then_some((glyph, rest))
    }

    /// The room the box before a cell's text takes: a check box's or a radio button's, and a
    /// colour's swatch, which is 4 DIPs wider.
    fn mark_room(tt: &ToolText, cell: &ScriptCellDraw<'_>) -> f32 {
        // A button's glyph: the button's side padding in, an icon wide, and its distance to
        // the label.
        if Self::glyph_label(cell).is_some() {
            let room =
                controls::BUTTON_PAD_X + look::ACTIONS_ICON_SIZE + look::SPACING_CONTROL_LABEL;
            return (room * tt.k).round();
        }
        match (cell.checkbox, cell.mark) {
            (None, _) => 0.0,
            (Some(_), CellMark::Swatch(_)) => {
                ((look::COLOR_SWATCH_SIZE + NOTE_BOX_GAP) * tt.k).round()
            }
            // A switch alone ends where its track ends (it stands at a column's edge).
            (Some(_), CellMark::Switch { .. }) => {
                let gap = match cell.text.is_empty() {
                    true => 0.0,
                    false => look::TOGGLE_SWITCH_CONTENT_GAP,
                };
                ((look::TOGGLE_SWITCH_SIZE[0] + gap) * tt.k).round()
            }
            (Some(_), _) => tt.todo_room(),
        }
    }

    /// The width and height (DIPs) of a cell that holds a picture: as tall as asked (never under
    /// 8), as wide as the cell's `width` or, without one, as its own ratio makes it.
    fn cell_picture_size(picture: &ScriptImageDraw<'_>, width: Option<f32>, k: f32) -> (f32, f32) {
        let h = picture.height.max(8.0);
        let ratio = picture.image.width as f32 / picture.image.height.max(1) as f32;
        (width.map_or(h * ratio, |w| (w * k).round()), h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plugin's button with this label.
    fn button(text: &str) -> ScriptCellDraw<'_> {
        ScriptCellDraw {
            text,
            color: None,
            clickable: true,
            slider: None,
            width: None,
            align: 0.0,
            checked: false,
            bold: false,
            gap: None,
            checkbox: None,
            image: None,
            fill: false,
            under: false,
            blur: false,
            hover: false,
            mark: CellMark::Check,
            button: Some(ButtonKind::Quiet),
            line: 0.0,
            radius: None,
            glyph: 0.0,
            shape: CellShape::Plain,
        }
    }

    #[test]
    fn a_box_a_pixel_narrower_cuts_no_label_and_a_cut_label_has_no_glyph() {
        let _ole = pecofence_platform::com::OleGuard::init().unwrap();
        let chrome = FenceChrome::new().unwrap();
        let tt = chrome.tool_text(1);
        let laid = |cells: &[ScriptCellDraw<'_>], width: f32| {
            let room = CellsRoom::from(0.0, width);
            chrome.measure_cells(tt, room, 20.0, 0.0, cells).unwrap()
        };
        // A button with a glyph and words, as pc-status's: in a box put on whole pixels, up
        // to a pixel narrower than the button measured, its words are whole.
        let open = [button("\u{E8A7} Open Task Manager")];
        let (natural, _) = chrome.cells_widths(tt, 20.0, &open).unwrap();
        let shown = |width: f32| match &laid(&open, width).places[0] {
            Some(CellPlace::Text { shown, .. }) => shown.clone(),
            _ => panic!("the button is a text"),
        };
        assert_eq!((shown(natural), shown(natural - 0.9)), (None, None));
        // In a box that is too narrow the words are cut, and the glyph, which is drawn apart
        // before them, is not among them (it was, and showed twice).
        let cut = shown(natural - 40.0).expect("cut to fit");
        assert!(
            cut.starts_with("Open") && cut != "Open Task Manager",
            "{cut}"
        );
        assert!(!cut.contains('\u{E8A7}'), "{cut}");
        // Two commands in a room a pixel short stay on one line; in a narrow one they wrap.
        let two = [button("Copy"), button("Clear")];
        let (wide, _) = chrome.cells_widths(tt, 20.0, &two).unwrap();
        assert_eq!(laid(&two, wide - 0.9).height, laid(&two, wide).height);
        assert!(laid(&two, wide - 20.0).height > laid(&two, wide).height);
    }
}
