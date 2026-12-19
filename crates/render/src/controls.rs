//! The plate of a control in a light plugin's view (a text box, a drop-down, a button), a
//! slider's thumb and the drop-down's list, drawn with the values of the table in
//! control_look.rs. The light theme's values go with dark text, the dark theme's with light
//! text: a fence's text is picked for the plate behind it, whatever the colour mode.

use super::*;
use crate::control_look as look;

/// A one-line field and a button are this tall at the normal text size, and so is the line
/// of a check box, a radio button and a slider.
pub const CONTROL_H: f32 = look::TEXT_CONTROL_THEME_MIN_HEIGHT;
/// A field's text stands this far in from its frame's sides: the text control's left
/// padding and its border. (Its right padding, 6, is the room beside its delete button; a
/// box here has a button in it only by a plugin's own paddingRight.)
pub const FIELD_PAD_X: f32 =
    look::TEXT_CONTROL_THEME_PADDING[0] + look::TEXT_CONTROL_BORDER_THEME_THICKNESS;
/// A box of several lines has this much over its lines, and the bottom padding under them.
pub const FIELD_PAD_Y: f32 =
    look::TEXT_CONTROL_THEME_PADDING[1] + look::TEXT_CONTROL_BORDER_THEME_THICKNESS;
const FIELD_PAD_BOTTOM: f32 =
    look::TEXT_CONTROL_THEME_PADDING[3] + look::TEXT_CONTROL_BORDER_THEME_THICKNESS;
/// A box as PecoFence 0.5.6 drew it: its text this far in from its sides, and this far under
/// its top and over its bottom whatever its lines. The view of a plugin that declares less
/// than 0.5.7 keeps these sizes, so that it is no taller and wraps no line earlier in a
/// fence that was sized for it ([`ScriptScroll::old_sizes`]).
pub const OLD_FIELD_PAD_X: f32 = 6.0;
pub const OLD_FIELD_PAD_Y: f32 = 4.0;
/// A drop-down's text stands this far in from its left side.
pub(super) const SELECT_PAD_X: f32 = look::COMBO_BOX_PADDING_LEFT;
/// A button's text stands this far in from its sides: its padding and its border.
pub(super) const BUTTON_PAD_X: f32 = look::BUTTON_PADDING[0] + look::BUTTON_BORDER_THEME_THICKNESS;
/// Half of a slider's thumb.
pub(super) const THUMB_R: f32 = look::SLIDER_HORIZONTAL_THUMB_WIDTH / 2.0;
/// A control's corner radius.
pub(super) const RADIUS: f32 = look::CONTROL_CORNER_RADIUS;

/// What a plate is drawn for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Plate {
    /// A box of one line to type in (text, number, date, time).
    Field,
    /// A box of several lines.
    Box,
    /// A drop-down.
    Select,
    /// A box that cannot be typed in, a drop-down that cannot be opened: the frame of a box
    /// without its fill and without the line along its bottom. It does not answer the pointer.
    ReadOnly,
    Button,
    /// The accent button (HTML's submit).
    Accent,
    /// A tool button: nothing at rest, a tile under the pointer.
    Quiet,
}

/// The plate of a row's box: a drop-down's, a box's that cannot be typed in, a box's of
/// several lines, a field's.
pub(super) fn field_plate(row: &ScriptRowDraw<'_>) -> Plate {
    match row.line {
        _ if row.read_only => Plate::ReadOnly,
        _ if row.dropdown => Plate::Select,
        Some((.., lines)) if lines > 1 => Plate::Box,
        _ => Plate::Field,
    }
}

/// How tall a field of lines lines is whose text is text_h tall at the text scale k, and
/// how far under its top the text starts: one line is as tall as a control with its text
/// in the middle, several lines have the text control's padding over and under them. With
/// old, 0.5.6's box: its padding over and under the text.
pub(super) fn field_size(k: f32, text_h: f32, lines: usize, old: bool) -> (f32, f32) {
    if old {
        let pad = (OLD_FIELD_PAD_Y * k).round();
        return (text_h + 2.0 * pad, pad);
    }
    match lines {
        0 | 1 => {
            let h = (CONTROL_H * k).round().max(text_h + 2.0);
            (h, (h - text_h) / 2.0)
        }
        _ => {
            let top = (FIELD_PAD_Y * k).round();
            (text_h + top + (FIELD_PAD_BOTTOM * k).round(), top)
        }
    }
}

/// The text colour on a plate: the fence's text; on the accent TextOnAccentFillColorPrimary.
/// A held button keeps it: its fill tells that it is held (WinUI's pressed labels are its
/// secondary texts, which are pale on a see-through plate).
pub(super) fn plate_ink(theme: &Theme, plate: Plate) -> ColorF {
    match plate {
        Plate::Accent => look::TEXT_ON_ACCENT_FILL_COLOR_PRIMARY.of(theme.text_primary.r > 0.5),
        _ => theme.text_primary,
    }
}

/// The ground of a drop-down's list (opaque: it stands over other windows) and its border:
/// none, as Fluent UI React's Listbox has none (its shadow sets it off).
pub(super) fn list_colors(theme: &Theme) -> (ColorF, ColorF) {
    let ground = look::COLOR_NEUTRAL_BACKGROUND1.of(theme.text_primary.r > 0.5);
    (ground, ColorF::TRANSPARENT)
}

/// The fill of the chosen one of several (CSS SelectedItem).
pub(super) fn selected_fill(theme: &Theme) -> ColorF {
    look::SUBTLE_FILL_COLOR_SECONDARY.of(theme.text_primary.r > 0.5)
}

/// The texts of a view that read worst, each with the fill it stands on (a clear fill: on
/// the plate itself): what the fence's backing is made strong enough for
/// (Theme::with_backing_over). The grey text on the plate, the grey text on the chosen one
/// of several, and a box's hint under the pointer: beside light text these fills are veils
/// of white, which take the plate towards the text. (Beside dark text a box's fill takes
/// the plate away from the text.)
pub(crate) fn texts_on_fills(theme: &Theme) -> [(ColorF, ColorF); 3] {
    let grey = theme.text_secondary;
    let over = look::CONTROL_FILL_COLOR_SECONDARY.of(theme.text_primary.r > 0.5);
    [
        (grey, ColorF::TRANSPARENT),
        (grey, selected_fill(theme)),
        (grey, over),
    ]
}

/// A switch as WinUI's ToggleSwitch has it, on or off, at rest, under the pointer, held, or
/// disabled (`state` None): its track's fill and edge, its knob's colour, and the knob's width
/// and height in DIPs. On, the track is the accent, which darkens as an accent button's does.
/// Off, the edge is the secondary text's ink as the knob is (WinUI's ControlStrongStroke,
/// black at 45 % and white at 55 %, receded over a bright part of the wallpaper): that ink is
/// what a fence's plate and backing are made readable for. Disabled and off, the edge is as
/// pale as the knob (ControlStrongStrokeColorDisabled left a track that could not be seen).
pub(super) fn switch_look(
    theme: &Theme,
    on: bool,
    state: Option<TodoBoxState>,
) -> (ColorF, Option<ColorF>, ColorF, [f32; 2]) {
    let of = |shade: look::Shade| shade.of(theme.text_primary.r > 0.5);
    let at = match state {
        Some(TodoBoxState::Hover) => 1,
        Some(TodoBoxState::Pressed) => 2,
        _ => 0,
    };
    let knob = look::TOGGLE_SWITCH_KNOB[at];
    let pale = of(look::CONTROL_STRONG_STROKE_COLOR_DISABLED);
    match (state, on) {
        (None, true) => (
            pale,
            None,
            of(look::TEXT_ON_ACCENT_FILL_COLOR_DISABLED),
            knob,
        ),
        (None, false) => {
            let dot = of(look::TEXT_FILL_COLOR_DISABLED);
            (ColorF::TRANSPARENT, Some(dot), dot, knob)
        }
        (Some(_), true) => {
            let black = ColorF::from_rgba8(0, 0, 0, 0xFF);
            let (over, held) = (
                look::ACCENT_FILL_COLOR_SECONDARY_OPACITY,
                look::ACCENT_FILL_COLOR_TERTIARY_OPACITY,
            );
            let fill = lerp(
                theme.accent_beside_text(),
                black,
                [0.0, 1.0 - over, 1.0 - held][at],
            );
            (
                fill,
                None,
                of(look::TEXT_ON_ACCENT_FILL_COLOR_PRIMARY),
                knob,
            )
        }
        (Some(_), false) => {
            let ink = theme.text_secondary;
            (of(look::CONTROL_ALT_FILL_COLOR[at]), Some(ink), ink, knob)
        }
    }
}

/// The quiet shape's fill and edge: of a command cell, which shows at rest, and of a
/// tool button and a cell of one glyph, which come in under the pointer (hot, 0 to 1) and held
/// (down).
pub(super) fn quiet_look(theme: &Theme, rest: bool, (hot, down): (f32, bool)) -> (ColorF, ColorF) {
    let of = |shade: look::Shade| shade.of(theme.text_primary.r > 0.5);
    let (over, edge) = (of(look::QUIET_FILL_HOVER), of(look::QUIET_STROKE));
    let clear = |c: ColorF| ColorF { a: 0.0, ..c };
    let (fill_rest, edge_rest) = match rest {
        true => (of(look::QUIET_FILL), edge),
        false => (clear(over), clear(edge)),
    };
    match down {
        true => (of(look::QUIET_FILL_PRESSED), of(look::QUIET_STROKE_PRESSED)),
        false => (lerp(fill_rest, over, hot), lerp(edge_rest, edge, hot)),
    }
}

/// The quiet shape in rect (whole pixels): its fill and its hairline edge.
pub(super) fn draw_quiet(
    session: &DrawingSession<'_>,
    theme: &Theme,
    px: Px,
    brush: &Brush,
    rect: Rect,
    rest: bool,
    state: (f32, bool),
) {
    let (fill, edge) = quiet_look(theme, rest, state);
    let rect = Rect {
        left: px.snap(rect.left),
        top: px.snap(rect.top),
        right: px.snap(rect.right),
        bottom: px.snap(rect.bottom),
    };
    if fill.a > 0.0 {
        brush.set_color(fill);
        session.fill_rounded_rect(&RoundedRect::uniform(rect, RADIUS), brush);
    }
    if edge.a > 0.0 {
        brush.set_color(edge);
        session.draw_rounded_rect(&px.ring(rect, RADIUS), brush, px.hair());
    }
}

/// A plate's fill, the ring round it and its stronger bottom edge: at rest, under the
/// pointer (hot, 0 to 1) and held (down).
fn plate_look(
    theme: &Theme,
    plate: Plate,
    (hot, down): (f32, bool),
) -> (ColorF, Option<ColorF>, Option<ColorF>) {
    let light_text = theme.text_primary.r > 0.5;
    let of = |shade: look::Shade| shade.of(light_text);
    // At rest, under the pointer, held.
    let three = |[rest, over, held]: [ColorF; 3]| match down {
        true => held,
        false => lerp(rest, over, hot),
    };
    // The ring of a standard button and the frame of a box and a drop-down, in every state;
    // their fill. (A box's frame is the stronger stop of WinUI's elevation border: on a
    // fence's plate the sides are told by it, on WinUI's page by the page.)
    let ring = of(look::CONTROL_STROKE_COLOR_DEFAULT);
    let frame = of(look::CONTROL_STROKE_COLOR_SECONDARY);
    let fill = three([
        of(look::CONTROL_FILL_COLOR_DEFAULT),
        of(look::CONTROL_FILL_COLOR_SECONDARY),
        of(look::CONTROL_FILL_COLOR_TERTIARY),
    ]);
    match plate {
        // TextControlElevationBorderBrush: the frame, and the strong line along the bottom.
        Plate::Field | Plate::Box | Plate::Select => (
            fill,
            Some(frame),
            Some(of(look::CONTROL_STRONG_STROKE_COLOR_DEFAULT)),
        ),
        // The frame alone: no fill to type on, no line that says "type here".
        Plate::ReadOnly => (ColorF::TRANSPARENT, Some(frame), None),
        // ControlElevationBorderBrush: the ring, and the stronger edge along the bottom in
        // light; ButtonBorderBrushPressed is the ring alone.
        Plate::Button => {
            let fill = three([
                of(look::CONTROL_FILL_COLOR_DEFAULT),
                of(look::BUTTON_FILL_POINTER_OVER),
                of(look::BUTTON_FILL_PRESSED),
            ]);
            let edge = (!down && !light_text).then(|| of(look::CONTROL_STROKE_COLOR_SECONDARY));
            (fill, Some(ring), edge)
        }
        // A tool button: nothing at rest, the quiet shape under the pointer and held.
        Plate::Quiet => {
            let (fill, edge) = quiet_look(theme, false, (hot, down));
            (fill, Some(edge).filter(|e| e.a > 0.0), None)
        }
        Plate::Accent => {
            // AccentFillColorSecondary and Tertiary are the accent at 90 % and 80 % over
            // WinUI's page; over a fence's see-through plate the fill stays opaque and goes
            // that far towards black, so the label keeps its contrast while the button is held.
            let accent = theme.accent_beside_text();
            let black = ColorF::from_rgba8(0, 0, 0, 0xFF);
            let fill = three([
                accent,
                lerp(
                    accent,
                    black,
                    1.0 - look::ACCENT_FILL_COLOR_SECONDARY_OPACITY,
                ),
                lerp(
                    accent,
                    black,
                    1.0 - look::ACCENT_FILL_COLOR_TERTIARY_OPACITY,
                ),
            ]);
            // (AccentButtonBorderBrushPressed is transparent.)
            let edge = |shade: look::Shade| (!down).then(|| of(shade));
            (
                fill,
                edge(look::CONTROL_STROKE_COLOR_ON_ACCENT_DEFAULT),
                edge(look::CONTROL_STROKE_COLOR_ON_ACCENT_SECONDARY),
            )
        }
    }
}

/// A slider's thumb round at: the outer disc with its ring, and in it the dot, drawn with
/// dot, which grows under the pointer (hot, 0 to 1) and shrinks while the thumb is held.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_thumb(
    session: &DrawingSession<'_>,
    theme: &Theme,
    px: Px,
    brush: &Brush,
    at: (f32, f32),
    (hot, down): (f32, bool),
    dot: &Brush,
) {
    let light_text = theme.text_primary.r > 0.5;
    let disc =
        |r: f32| RoundedRect::uniform(Rect::from_xywh(at.0 - r, at.1 - r, 2.0 * r, 2.0 * r), r);
    brush.set_color(look::CONTROL_SOLID_FILL_COLOR_DEFAULT.of(light_text));
    session.fill_rounded_rect(&disc(THUMB_R), brush);
    brush.set_color(look::CONTROL_STROKE_COLOR_SECONDARY.of(light_text));
    let half = px.hair() / 2.0;
    session.draw_rounded_rect(&disc(THUMB_R - half), brush, px.hair());
    let [rest, over, held] = look::SLIDER_INNER_THUMB_SCALE;
    let scale = match down {
        true => held,
        false => rest + (over - rest) * hot,
    };
    session.fill_rounded_rect(&disc(look::SLIDER_INNER_THUMB_WIDTH / 2.0 * scale), dot);
}

/// The plate of a control in rect: its fill, the ring round it and, for a box and a
/// drop-down, the stronger bottom edge, at rest, under the pointer (hot, 0 to 1) and held
/// (down).
pub(super) fn draw_plate(
    session: &DrawingSession<'_>,
    theme: &Theme,
    px: Px,
    brush: &Brush,
    rect: Rect,
    plate: Plate,
    state: (f32, bool),
) -> Result<()> {
    draw_plate_round(session, theme, px, brush, rect, plate, state, None)
}

/// [draw_plate] with corners of the control's own (corner: a round button), else the
/// control corner radius.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_plate_round(
    session: &DrawingSession<'_>,
    theme: &Theme,
    px: Px,
    brush: &Brush,
    rect: Rect,
    plate: Plate,
    state: (f32, bool),
    corner: Option<f32>,
) -> Result<()> {
    let (fill, ring, bottom) = plate_look(theme, plate, state);
    let radius = corner.unwrap_or(RADIUS);
    // The plate covers whole pixels: a fill that ends between two pixels has a soft edge (a
    // top-level row starts where the rows over it end, which is seldom a whole pixel).
    let rect = Rect {
        left: px.snap(rect.left),
        top: px.snap(rect.top),
        right: px.snap(rect.right),
        bottom: px.snap(rect.bottom),
    };
    let all = RoundedRect::uniform(rect, radius);
    if fill.a > 0.0 {
        brush.set_color(fill);
        session.fill_rounded_rect(&all, brush);
    }
    let (line, hair) = (px.ring(rect, radius), px.hair());
    if let Some(ring) = ring {
        brush.set_color(ring);
        session.draw_rounded_rect(&line, brush, hair);
    }
    // The bottom rows of the plate, thick DIPs of them, are drawn by draw.
    let bottom_rows = |thick: f32, draw: &dyn Fn()| -> Result<()> {
        let to = px.snap(rect.bottom);
        let _rows = pecofence_platform::d2d::push_axis_aligned_clip(
            session.raw(),
            rect.left,
            to - thick,
            rect.right,
            to,
        )?;
        draw();
        Ok(())
    };
    if let Some(bottom) = bottom {
        brush.set_color(bottom);
        bottom_rows(hair, &|| session.draw_rounded_rect(&line, brush, hair))?;
    }
    // A drop-down that is held has the focus line of an open one.
    if plate == Plate::Select && state.1 {
        draw_focus_line(session, theme, px, brush, rect)?;
    }
    Ok(())
}

/// The focus line of a text control that has the keyboard, as WinUI's text box and Fluent
/// UI's Input have it: the accent along the bottom edge of the plate `rect`, inside its
/// round corners. A drop-down that is held or open, a box that is typed in on the fence
/// (today's popup paints the same line over its box).
pub(super) fn draw_focus_line(
    session: &DrawingSession<'_>,
    theme: &Theme,
    px: Px,
    brush: &Brush,
    rect: Rect,
) -> Result<()> {
    let (left, right, bottom) = (
        px.snap(rect.left),
        px.snap(rect.right),
        px.snap(rect.bottom),
    );
    let plate = Rect {
        left,
        top: px.snap(rect.top),
        right,
        bottom,
    };
    let thick = look::TEXT_CONTROL_BORDER_THEME_THICKNESS_FOCUSED;
    let _rows = pecofence_platform::d2d::push_axis_aligned_clip(
        session.raw(),
        left,
        bottom - thick,
        right,
        bottom,
    )?;
    brush.set_color(theme.accent_beside_text());
    session.fill_rounded_rect(&RoundedRect::uniform(plate, RADIUS), brush);
    Ok(())
}

impl FenceChrome {
    /// How tall a row of a drop-down's list is at 文字大小 text_size: as a control (the
    /// option's padding and one line of text come to the same), and the gap to the next row.
    pub fn list_row_height(&self, text_size: u8) -> f32 {
        (CONTROL_H * self.tool_text(text_size).k).round() + look::SPACING_HORIZONTAL_XXS
    }

    /// The list's padding over its first row and under its last (each row has half the gap
    /// between two rows in it).
    pub fn list_pad(&self) -> f32 {
        look::SPACING_HORIZONTAL_XS - look::SPACING_HORIZONTAL_XXS / 2.0
    }

    /// The room round the list that its shadow needs.
    pub fn list_shadow_room(&self) -> f32 {
        look::SHADOW16_KEY_Y + look::SHADOW16_KEY_BLUR
    }

    /// The window of a drop-down's list: the list, width by height DIPs, margin DIPs in
    /// from the picture's edges, its ground with round corners, and under it the shadow
    /// (shadow16: an ambient one round it and a key one further down), which the margin has
    /// room for.
    pub fn draw_list_frame(
        &self,
        session: &DrawingSession<'_>,
        theme: &Theme,
        _scale: f32,
        (width, height): (f32, f32),
        margin: f32,
    ) -> Result<()> {
        session.clear(ColorF::TRANSPARENT);
        let light_text = theme.text_primary.r > 0.5;
        let (ground, _) = list_colors(theme);
        let all = Rect::from_xywh(margin, margin, width, height);
        let corner = look::BORDER_RADIUS_MEDIUM;
        let brush = session.create_solid_brush(ColorF::TRANSPARENT)?;
        // A blurred shadow as plates one over the other, a DIP apart: the plate that is
        // grow bigger than the list has the share of the shadow's colour that a blur of
        // blur DIPs (two standard deviations) gives at that distance.
        let shadow = |color: ColorF, blur: f32, down: f32| {
            let sigma = blur / 2.0;
            let reach = blur.ceil() as i32;
            let mut total = 0.0;
            let shares: Vec<(f32, f32)> = (-reach..=reach)
                .map(|g| {
                    let share = (-0.5 * (g as f32 / sigma).powi(2)).exp();
                    total += share;
                    (g as f32, share)
                })
                .collect();
            for (grow, share) in shares {
                if grow + down > margin || 2.0 * grow <= -width.min(height) {
                    continue;
                }
                let plate = Rect::from_xywh(
                    all.left - grow,
                    all.top - grow + down,
                    width + 2.0 * grow,
                    height + 2.0 * grow,
                );
                brush.set_color(with_alpha(color, share / total));
                let round = RoundedRect::uniform(plate, (corner + grow).max(0.0));
                session.fill_rounded_rect(&round, &brush);
            }
        };
        shadow(
            look::COLOR_NEUTRAL_SHADOW_KEY.of(light_text),
            look::SHADOW16_KEY_BLUR,
            look::SHADOW16_KEY_Y,
        );
        shadow(
            look::COLOR_NEUTRAL_SHADOW_AMBIENT.of(light_text),
            look::SHADOW16_AMBIENT_BLUR,
            0.0,
        );
        brush.set_color(ground);
        session.fill_rounded_rect(&RoundedRect::uniform(all, corner), &brush);
        Ok(())
    }

    /// The rows of a drop-down's list one under the other on a clear ground, width DIPs
    /// wide: each row's text (and whether it can be chosen) in the fence's text format,
    /// after the room of the check mark that the row chosen has; with hover every row as
    /// it is under the pointer (a plate), and with keys as the row the keys stand on (a ring
    /// round it).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_list_rows(
        &self,
        session: &DrawingSession<'_>,
        theme: &Theme,
        _scale: f32,
        text_size: u8,
        width: f32,
        rows: &[(&str, bool)],
        chosen: Option<usize>,
        (hover, keys): (bool, bool),
    ) -> Result<()> {
        session.clear(ColorF::TRANSPARENT);
        let tt = self.tool_text(text_size);
        let row_h = self.list_row_height(text_size);
        let light_text = theme.text_primary.r > 0.5;
        let brush = session.create_solid_brush(theme.text_primary)?;
        // A row's plate stands in from the list's sides by the list's padding and has half
        // the gap between two rows over and under it.
        let side = look::SPACING_HORIZONTAL_XS;
        let half_gap = look::SPACING_HORIZONTAL_XXS / 2.0;
        let mark_x = side + (look::SPACING_HORIZONTAL_S * tt.k).round();
        let mark_w = (look::OPTION_CHECK_ICON_SIZE * tt.k).round();
        let inset = mark_x + mark_w + (look::SPACING_HORIZONTAL_XS * tt.k).round();
        for (i, (text, enabled)) in rows.iter().enumerate() {
            let top = i as f32 * row_h;
            let on = Rect::from_xywh(
                side,
                top + half_gap,
                width - 2.0 * side,
                row_h - 2.0 * half_gap,
            );
            let plate = RoundedRect::uniform(on, look::BORDER_RADIUS_MEDIUM);
            if hover && *enabled && keys {
                brush.set_color(look::COLOR_STROKE_FOCUS2.of(light_text));
                session.draw_rounded_rect(&plate, &brush, look::OPTION_FOCUS_BORDER_WIDTH);
            } else if hover && *enabled {
                brush.set_color(look::COLOR_NEUTRAL_BACKGROUND1_HOVER.of(light_text));
                session.fill_rounded_rect(&plate, &brush);
            }
            brush.set_color(match enabled {
                true => theme.text_primary,
                false => look::COLOR_NEUTRAL_FOREGROUND_DISABLED.of(light_text),
            });
            if chosen == Some(i) {
                let mark = Rect::from_xywh(mark_x, top, mark_w, row_h);
                session.draw_text(CHECK_GLYPH, &tt.glyph, &mark, &brush);
            }
            let room =
                (width - inset - side - (look::SPACING_HORIZONTAL_S * tt.k).round()).max(1.0);
            let shown = self.fit_width(text, &tt.body, room);
            let shown = if shown.is_empty() {
                " "
            } else {
                shown.as_str()
            };
            let layout = self.layout_in(shown, &tt.body, f32::MAX, f32::MAX)?;
            let at = Vector2::new(inset, top + (row_h - layout.metrics().height) / 2.0);
            session.draw_text_layout_color(at, &layout, &brush);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_switch_takes_winuis_fills_edge_and_knob_in_every_state() {
        let rgba = |r: u8, g: u8, b: u8, a: u8| ColorF::from_rgba8(r, g, b, a);
        let (light, dark) = (Theme::light(), Theme::dark());
        let (rest, over, held) = (
            Some(TodoBoxState::Rest),
            Some(TodoBoxState::Hover),
            Some(TodoBoxState::Pressed),
        );
        // Off: the alt fills, an edge and a knob in the secondary text's colour, a knob that
        // grows under the pointer and widens while held.
        let edge = Some(light.text_secondary);
        let off = |state| switch_look(&light, false, state);
        assert_eq!(
            off(rest),
            (rgba(0, 0, 0, 0x06), edge, light.text_secondary, [12.0; 2])
        );
        assert_eq!(
            off(over),
            (rgba(0, 0, 0, 0x0F), edge, light.text_secondary, [14.0; 2])
        );
        assert_eq!(off(held).0, rgba(0, 0, 0, 0x18));
        assert_eq!(off(held).3, [17.0, 14.0]);
        let white = |a: u8| rgba(0xFF, 0xFF, 0xFF, a);
        let off_dark = switch_look(&dark, false, over);
        assert_eq!(
            (off_dark.0, off_dark.1),
            (white(0x0B), Some(dark.text_secondary))
        );
        // On: the accent without an edge, darker under the pointer and held, and the knob
        // in the colour of text on the accent.
        let on = |theme: &Theme, state| switch_look(theme, true, state);
        let accent = light.accent_beside_text();
        assert_eq!(on(&light, rest), (accent, None, white(0xFF), [12.0; 2]));
        assert!(on(&light, over).0.b < accent.b && on(&light, held).0.b < on(&light, over).0.b);
        assert_eq!(on(&dark, rest).2, rgba(0, 0, 0, 0xFF));
        // Disabled: a clear track with an edge as pale as its knob, or a pale fill.
        let (pale, dot) = (rgba(0, 0, 0, 0x37), rgba(0, 0, 0, 0x5C));
        let no = |on| switch_look(&light, on, None);
        assert_eq!(no(false), (ColorF::TRANSPARENT, Some(dot), dot, [12.0; 2]));
        assert_eq!(no(true), (pale, None, white(0xFF), [12.0; 2]));
        assert_eq!(switch_look(&dark, true, None).2, white(0x87));
    }

    #[test]
    fn each_plate_takes_the_tables_values_at_rest_under_the_pointer_and_held() {
        let rgba = |r: u8, g: u8, b: u8, a: u8| ColorF::from_rgba8(r, g, b, a);
        let grey = |v: u8| rgba(v, v, v, 0xFF);
        let (light, dark) = (Theme::light(), Theme::dark());
        let (rest, over, held) = ((0.0, false), (1.0, false), (1.0, true));
        // A box: WinUI's three fills, one frame and one bottom line in every state.
        let (ring, line) = (rgba(0, 0, 0, 0x0F), rgba(0, 0, 0, 0x72));
        let frame = rgba(0, 0, 0, 0x29);
        for plate in [Plate::Field, Plate::Box, Plate::Select] {
            let at = |theme: &Theme, state| plate_look(theme, plate, state);
            assert_eq!(
                at(&light, rest),
                (rgba(0xFF, 0xFF, 0xFF, 0xB3), Some(frame), Some(line))
            );
            assert_eq!(
                at(&light, over),
                (rgba(0xF9, 0xF9, 0xF9, 0x80), Some(frame), Some(line))
            );
            assert_eq!(
                at(&dark, held),
                (
                    rgba(0xFF, 0xFF, 0xFF, 0x08),
                    Some(rgba(0xFF, 0xFF, 0xFF, 0x18)),
                    Some(rgba(0xFF, 0xFF, 0xFF, 0x8B))
                )
            );
        }
        // A box that cannot be typed in: the frame alone whatever the pointer does.
        for state in [rest, over, held] {
            assert_eq!(
                plate_look(&light, Plate::ReadOnly, state),
                (ColorF::TRANSPARENT, Some(frame), None)
            );
        }
        // A standard button: the same fills; its stronger bottom edge in light until it is
        // held.
        let button = |theme: &Theme, state| plate_look(theme, Plate::Button, state);
        assert_eq!(
            button(&light, rest),
            (
                rgba(0xFF, 0xFF, 0xFF, 0xB3),
                Some(ring),
                Some(rgba(0, 0, 0, 0x29))
            )
        );
        assert_eq!(button(&light, over).0, rgba(0xF9, 0xF9, 0xF9, 0x80));
        assert_eq!(
            button(&light, held),
            (rgba(0xF9, 0xF9, 0xF9, 0x4D), Some(ring), None)
        );
        assert_eq!(button(&dark, rest).0, rgba(0xFF, 0xFF, 0xFF, 0x0F));
        // Beside light text the three are ours: WinUI's 6, 8 and 3 % of white are near twins.
        assert_eq!(button(&dark, over).0, rgba(0xFF, 0xFF, 0xFF, 0x24));
        assert_eq!(button(&dark, held).0, rgba(0, 0, 0, 0x59));
        assert_eq!(button(&dark, rest).2, None);
        // A tool button: nothing at rest; the quiet shape's fill and edge under the pointer
        // and held.
        let tool = |theme: &Theme, state| plate_look(theme, Plate::Quiet, state);
        assert_eq!((tool(&light, rest).0.a, tool(&light, rest).1), (0.0, None));
        assert_eq!(
            tool(&light, over),
            (
                rgba(0xFF, 0xFF, 0xFF, 0x8C),
                Some(rgba(0, 0, 0, 0x14)),
                None
            )
        );
        assert_eq!(
            tool(&dark, held),
            (
                rgba(0xFF, 0xFF, 0xFF, 0x0A),
                Some(rgba(0xFF, 0xFF, 0xFF, 0x14)),
                None
            )
        );
        // A command cell has the shape at rest too.
        assert_eq!(
            quiet_look(&light, true, rest),
            (rgba(0xFF, 0xFF, 0xFF, 0x52), rgba(0, 0, 0, 0x14))
        );
        assert_eq!(
            quiet_look(&light, true, held),
            (rgba(0xFF, 0xFF, 0xFF, 0x38), rgba(0, 0, 0, 0x1F))
        );
        assert_eq!(
            quiet_look(&dark, true, over).0,
            rgba(0xFF, 0xFF, 0xFF, 0x1A)
        );
        // The accent button: the accent, a tenth of the way to black under the pointer and a
        // fifth held, opaque in every state, with its ring and bottom edge until it is held;
        // its label is white on the dark shade and black on the light one.
        for theme in [&light, &dark] {
            let accent = theme.accent_beside_text();
            let at = |state| plate_look(theme, Plate::Accent, state);
            assert_eq!(at(rest).0, accent);
            let towards_black = |by: f32| ColorF {
                r: accent.r * (1.0 - by),
                g: accent.g * (1.0 - by),
                b: accent.b * (1.0 - by),
                a: 1.0,
            };
            let near = |a: ColorF, b: ColorF| {
                [a.r - b.r, a.g - b.g, a.b - b.b, a.a - b.a]
                    .iter()
                    .all(|d| d.abs() < 0.001)
            };
            assert!(near(at(over).0, towards_black(0.1)), "{:?}", at(over).0);
            assert!(near(at(held).0, towards_black(0.2)), "{:?}", at(held).0);
            assert_eq!((at(held).1, at(held).2), (None, None));
            assert!(at(rest).1.is_some() && at(rest).2.is_some());
        }
        assert_eq!(plate_ink(&light, Plate::Accent), grey(0xFF));
        assert_eq!(plate_ink(&dark, Plate::Accent), grey(0x00));
        assert_eq!(plate_ink(&light, Plate::Button), light.text_primary);
    }

    #[test]
    fn a_field_is_as_tall_as_a_control_and_a_box_of_several_lines_has_the_padding_round_them() {
        // One line: 32 at the normal text size, the text in its middle; scaled with the text.
        assert_eq!(field_size(1.0, 19.0, 1, false), (32.0, 6.5));
        assert_eq!(field_size(1.5, 28.0, 1, false), (48.0, 10.0));
        // A line taller than a control has a DIP over and under it.
        assert_eq!(field_size(1.0, 40.0, 1, false), (42.0, 1.0));
        // Several lines: 6 over them, 7 under them.
        assert_eq!(field_size(1.0, 57.0, 3, false), (70.0, 6.0));
    }
}
