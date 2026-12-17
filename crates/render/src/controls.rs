//! The plate of a control in a light plugin's view (a text box, a drop-down, a button). The
//! fills are set against a fence's translucent plate, in three tiers: a card is a little
//! lighter than the plate, a field lighter than a card, a button lighter than a field. WinUI's
//! own values (ControlFillColorDefault at white 70 %, a bottom edge at black 45 %) are made for
//! an opaque page: on the glass they were the brightest and heaviest things in the fence.
//! The light values go with dark text, the dark ones with light text: a fence's text is
//! picked for the plate behind it, whatever the colour mode.

use super::*;

/// A one-line field and a button are this tall at the normal text size, and so is the line of
/// a check box, a radio button and a slider.
pub const CONTROL_H: f32 = 28.0;
/// A field's text stands this far in from its frame's sides, and a box of several lines has
/// this much over and under its lines.
pub const FIELD_PAD_X: f32 = 8.0;
pub const FIELD_PAD_Y: f32 = 6.0;
/// A button's text stands this far in from its sides, and a button is at least this wide.
pub(super) const BUTTON_PAD_X: f32 = 12.0;
pub(super) const BUTTON_MIN_W: f32 = 64.0;
/// Half of a slider's thumb, and of the dot in it.
pub(super) const THUMB_R: f32 = 8.0;
const THUMB_DOT_R: f32 = 6.0;

/// What a plate is drawn for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Plate {
    /// A box of one line to type in (text, number, date, time).
    Field,
    /// A box of several lines.
    Box,
    /// A drop-down: it is a button, not a text control.
    Select,
    /// A box that cannot be typed in.
    ReadOnly,
    Button,
    /// The accent button (HTML's `submit`).
    Accent,
    /// A tool button: a faint plate without a hairline.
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

/// A control's corner radius: 4, and 8 in Liquid Glass, whose fence is rounder.
pub(super) fn radius(theme: &Theme) -> f32 {
    if theme.liquid_glass { 8.0 } else { 4.0 }
}

/// How tall a field of `lines` lines is whose text is `text_h` tall at the text scale `k`,
/// and how far under its top the text starts: one line is as tall as a control, several lines
/// have their padding over and under them.
pub(super) fn field_size(k: f32, text_h: f32, lines: usize) -> (f32, f32) {
    let h = match lines {
        0 | 1 => (CONTROL_H * k).round().max(text_h + 2.0),
        _ => text_h + 2.0 * (FIELD_PAD_Y * k).round(),
    };
    (h, (h - text_h) / 2.0)
}

/// The text colour on a plate: the fence's text in every state (a held button does not fade
/// its label); on the accent white, or a dark blue on the light shade.
pub(super) fn plate_ink(theme: &Theme, plate: Plate) -> ColorF {
    match (plate, theme.text_primary.r > 0.5) {
        (Plate::Accent, true) => ColorF::from_rgba8(0x06, 0x21, 0x33, 0xFF),
        (Plate::Accent, false) => ColorF::from_rgba8(0xFF, 0xFF, 0xFF, 0xFF),
        _ => theme.text_primary,
    }
}

/// The ground of a drop-down's list (opaque: it stands over other windows) and its border
/// (black 14 %, white 18 %), for dark text and for light text.
fn list_colors(theme: &Theme) -> (ColorF, ColorF) {
    match theme.text_primary.r > 0.5 {
        true => (
            ColorF::from_rgba8(0x23, 0x2A, 0x38, 0xFF),
            ColorF::from_rgba8(0xFF, 0xFF, 0xFF, 0x2E),
        ),
        false => (
            ColorF::from_rgba8(0xEE, 0xF3, 0xF8, 0xFF),
            ColorF::from_rgba8(0, 0, 0, 0x24),
        ),
    }
}

/// The fill of a chosen segment (CSS `SelectedItem`) and of the groove its tray is where the
/// text is light; where it is dark, a standard button's fill and a faint groove.
pub(super) fn segment_fills(light_text: bool) -> (ColorF, ColorF) {
    match light_text {
        true => (
            ColorF::from_rgba8(0xFF, 0xFF, 0xFF, 0x2E),
            ColorF::from_rgba8(0, 0, 0, 0x3D),
        ),
        false => (
            ColorF::from_rgba8(0xFF, 0xFF, 0xFF, 0x8C),
            ColorF::from_rgba8(0, 0, 0, 0x14),
        ),
    }
}

/// The texts of a view that read worst, each with the fill of the control it stands on (a
/// clear fill: on the plate itself): what the fence's backing is made strong enough for
/// (`Theme::with_backing_over`). Light text loses on a fill that lightens the plate: the grey
/// hint in a field (white 8 %) and the label of a chosen segment (white 18 %; a standard
/// button's white 10 % is less). Dark text loses on one that darkens it: the grey label in a
/// groove (black 8 %).
pub(crate) fn texts_on_fills(theme: &Theme) -> [(ColorF, ColorF); 3] {
    let light_text = theme.text_primary.r > 0.5;
    let (chosen, groove) = segment_fills(light_text);
    let grey = theme.text_secondary;
    let field = ColorF::from_rgba8(0xFF, 0xFF, 0xFF, 0x14);
    match light_text {
        true => [
            (grey, ColorF::TRANSPARENT),
            (grey, field),
            (theme.text_primary, chosen),
        ],
        false => [
            (grey, ColorF::TRANSPARENT),
            (grey, groove),
            (theme.text_primary, ColorF::TRANSPARENT),
        ],
    }
}

/// A slider's rail where it is empty: opaque, the plate's colour with as much of the text's
/// (from 45 % up in steps of 5) as sets it off 3 : 1 from the plate. Where no plate colour is
/// known, the text's colour at WinUI's share for a rail (ControlStrongFill: white 54 %,
/// black 45 %).
pub(super) fn rail_color(theme: &Theme) -> ColorF {
    let ink = theme.text_primary;
    let Some(plate) = theme.plate_under_text() else {
        return with_alpha(ink, if ink.r > 0.5 { 0.54 } else { 0.45 });
    };
    let over = |a: f32| {
        let mix = |c: f32, to: f32| c + (to - c) * a;
        ColorF::new(mix(plate.r, ink.r), mix(plate.g, ink.g), mix(plate.b, ink.b), 1.0)
    };
    (0..=11u8)
        .map(|s| over(0.45 + 0.05 * f32::from(s)))
        .find(|c| crate::theme::contrast(*c, plate) >= 3.0)
        .unwrap_or(over(1.0))
}

/// The fill of a tool button's tile: black over a light plate and white over a dark one, as
/// much as sets the tile off from the plate by `ratio` : 1 (1.25 at rest, 1.40 under the
/// pointer, 1.55 held), so that it reads the same in every look. Where no plate colour is
/// known (a fence without a sampled material) the share `fixed` (percent).
fn quiet_fill(theme: &Theme, ratio: f32, fixed: f32) -> ColorF {
    let light_text = theme.text_primary.r > 0.5;
    let v = if light_text { 1.0 } else { 0.0 };
    let tile = |a: f32| ColorF::new(v, v, v, a);
    let Some(plate) = theme.plate_under_text() else {
        return tile(fixed / 100.0);
    };
    let over = |a: f32| {
        let mix = |c: f32| c + (v - c) * a;
        ColorF::new(mix(plate.r), mix(plate.g), mix(plate.b), 1.0)
    };
    // The contrast grows with the share: halving finds it.
    let (mut low, mut high) = (0.0f32, 0.6f32);
    for _ in 0..8 {
        let mid = (low + high) / 2.0;
        if crate::theme::contrast(over(mid), plate) < ratio {
            low = mid;
        } else {
            high = mid;
        }
    }
    tile(high)
}

impl FenceChrome {
    /// How tall a row of a drop-down's list is at 文字大小 `text_size`: as its field.
    pub fn list_row_height(&self, text_size: u8) -> f32 {
        (CONTROL_H * self.tool_text(text_size).k).round()
    }

    /// The window of a drop-down's list: the list, `width` by `height` DIPs, `margin` DIPs in
    /// from the picture's edges, its ground with corners of 8 and a border, and under it a
    /// soft shadow (4 down, 12 wide, black 18 % at its darkest), which the margin has room for.
    pub fn draw_list_frame(
        &self,
        session: &DrawingSession<'_>,
        theme: &Theme,
        scale: f32,
        (width, height): (f32, f32),
        margin: f32,
    ) -> Result<()> {
        session.clear(ColorF::TRANSPARENT);
        let px = Px::new(scale);
        let (ground, line) = list_colors(theme);
        let all = Rect::from_xywh(margin, margin, width, height);
        // Thirteen plates one over the other, each a DIP smaller: together black 18 %.
        let brush = session.create_solid_brush(ColorF::new(0.0, 0.0, 0.0, 0.0152))?;
        for grow in (0..=12u8).rev().map(f32::from).filter(|g| *g <= margin - 4.0) {
            let plate = Rect::from_xywh(
                all.left - grow,
                all.top - grow + 4.0,
                width + 2.0 * grow,
                height + 2.0 * grow,
            );
            session.fill_rounded_rect(&RoundedRect::uniform(plate, 8.0 + grow), &brush);
        }
        brush.set_color(ground);
        session.fill_rounded_rect(&RoundedRect::uniform(all, 8.0), &brush);
        brush.set_color(line);
        session.draw_rounded_rect(&px.ring(all, 8.0), &brush, px.hair());
        Ok(())
    }

    /// The rows of a drop-down's list one under the other on a clear ground, `width` DIPs
    /// wide: each row's text (and whether it can be chosen) in the fence's text format, where
    /// the field's text starts; the row `chosen` on a tint of the accent with a check mark at
    /// its right end; with `hover` every row as it is under the pointer (a faint plate, the
    /// chosen one's tint a little stronger), and with `keys` as the row the keys stand on
    /// (that plate with a hairline inside it).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_list_rows(
        &self,
        session: &DrawingSession<'_>,
        theme: &Theme,
        scale: f32,
        text_size: u8,
        width: f32,
        rows: &[(&str, bool)],
        chosen: Option<usize>,
        (hover, keys): (bool, bool),
    ) -> Result<()> {
        session.clear(ColorF::TRANSPARENT);
        let tt = self.tool_text(text_size);
        let row_h = self.list_row_height(text_size);
        let dark = theme.text_primary.r > 0.5;
        let accent = theme.accent_beside_text();
        let brush = session.create_solid_brush(theme.text_primary)?;
        let inset = (FIELD_PAD_X * tt.k).round();
        let check_room = (36.0 * tt.k).round();
        for (i, (text, enabled)) in rows.iter().enumerate() {
            let top = i as f32 * row_h;
            let plate = match (chosen == Some(i), hover && *enabled, dark) {
                (true, over, _) => Some(with_alpha(accent, if over { 0.2 } else { 0.14 })),
                (false, true, true) => Some(with_alpha(theme.text_primary, 0.08)),
                (false, true, false) => Some(with_alpha(theme.text_primary, 0.06)),
                _ => None,
            };
            if let Some(plate) = plate {
                brush.set_color(plate);
                let on = Rect::from_xywh(4.0, top + 1.0, width - 8.0, row_h - 2.0);
                session.fill_rounded_rect(&RoundedRect::uniform(on, 4.0), &brush);
                if keys && *enabled {
                    let px = Px::new(scale);
                    brush.set_color(with_alpha(theme.text_primary, 0.6));
                    session.draw_rounded_rect(&px.ring(on, 4.0), &brush, px.hair());
                }
            }
            let room = (width - inset - check_room).max(1.0);
            let shown = self.fit_width(text, &tt.body, room);
            let shown = if shown.is_empty() {
                " "
            } else {
                shown.as_str()
            };
            let layout = self.layout_in(shown, &tt.body, f32::MAX, f32::MAX)?;
            let at = Vector2::new(inset, top + (row_h - layout.metrics().height) / 2.0);
            brush.set_color(match enabled {
                true => theme.text_primary,
                false => with_alpha(theme.text_primary, 0.4),
            });
            session.draw_text_layout_color(at, &layout, &brush);
            if chosen == Some(i) {
                brush.set_color(accent);
                let glyph = (12.0 * tt.k).round();
                let mark = Rect::from_xywh(width - glyph - glyph, top, glyph, row_h);
                session.draw_text(CHECK_GLYPH, &tt.glyph, &mark, &brush);
            }
        }
        Ok(())
    }
}

/// A slider's thumb round `at`: a disc 16 DIPs across whose ring of 2 DIPs stands out from the
/// plate (white on a light plate, a dark grey on a dark one), and in it a dot drawn with
/// `dot`.
pub(super) fn draw_thumb(
    session: &DrawingSession<'_>,
    theme: &Theme,
    px: Px,
    brush: &Brush,
    at: (f32, f32),
    hot: f32,
    dot: &Brush,
) {
    let dark = theme.text_primary.r > 0.5;
    let disc =
        |r: f32| RoundedRect::uniform(Rect::from_xywh(at.0 - r, at.1 - r, 2.0 * r, 2.0 * r), r);
    let (face, edge) = match dark {
        true => (
            ColorF::from_rgba8(0x45, 0x45, 0x45, 0xFF),
            ColorF::from_rgba8(0xFF, 0xFF, 0xFF, 0x33),
        ),
        false => (
            ColorF::from_rgba8(0xFF, 0xFF, 0xFF, 0xE6),
            ColorF::from_rgba8(0, 0, 0, 0x29),
        ),
    };
    brush.set_color(face);
    session.fill_rounded_rect(&disc(THUMB_R), brush);
    brush.set_color(edge);
    let half = px.hair() / 2.0;
    session.draw_rounded_rect(&disc(THUMB_R - half), brush, px.hair());
    session.fill_rounded_rect(&disc(THUMB_DOT_R + 0.5 * hot), dot);
}

/// The plate of a control in `rect`: its fill at rest, under the pointer (`hot`, 0 to 1:
/// always brighter than at rest) and held (`down`), a hairline round it, and for some one
/// edge drawn stronger (the bottom edge of a field to type in and of a button on a light
/// plate, the top edge of a drop-down on a dark one). In Liquid Glass no edge is stronger.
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

/// [`draw_plate`] with corners of the control's own (`corner`: a round button), else the
/// look's.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_plate_round(
    session: &DrawingSession<'_>,
    theme: &Theme,
    px: Px,
    brush: &Brush,
    rect: Rect,
    plate: Plate,
    (hot, down): (f32, bool),
    corner: Option<f32>,
) -> Result<()> {
    let dark = theme.text_primary.r > 0.5;
    let grey = |v: f32, percent: f32| ColorF {
        r: v,
        g: v,
        b: v,
        a: percent / 100.0,
    };
    let (white, black) = (
        |percent: f32| grey(1.0, percent),
        |percent: f32| grey(0.0, percent),
    );
    let accent = theme.accent_beside_text();
    // At rest, under the pointer, held.
    let [rest, over, held] = match (plate, dark) {
        (Plate::Field, false) => [white(38.0), white(48.0), white(48.0)],
        (Plate::Field, true) => [white(8.0), white(11.0), white(11.0)],
        (Plate::Box, false) => [white(26.0), white(36.0), white(36.0)],
        (Plate::Box, true) => [white(6.0), white(9.0), white(9.0)],
        (Plate::Select, false) => [white(38.0), white(48.0), white(30.0)],
        (Plate::Select, true) => [white(8.0), white(11.0), white(6.0)],
        (Plate::ReadOnly, false) => [white(14.0); 3],
        (Plate::ReadOnly, true) => [white(4.0); 3],
        (Plate::Button, false) => [white(55.0), white(66.0), white(45.0)],
        (Plate::Button, true) => [white(10.0), white(13.0), white(7.0)],
        (Plate::Accent, _) => [
            accent,
            lerp(accent, white(100.0), 0.1),
            lerp(accent, black(100.0), 0.16),
        ],
        // (It reads as a button at rest, and held it is stronger than under the pointer.)
        (Plate::Quiet, false) => [
            quiet_fill(theme, 1.25, 5.0),
            quiet_fill(theme, 1.40, 9.0),
            quiet_fill(theme, 1.55, 13.0),
        ],
        (Plate::Quiet, true) => [
            quiet_fill(theme, 1.25, 7.0),
            quiet_fill(theme, 1.40, 12.0),
            quiet_fill(theme, 1.55, 16.0),
        ],
    };
    let fill = if down { held } else { lerp(rest, over, hot) };
    let glass = theme.liquid_glass;
    let stroke = match (plate, dark) {
        (Plate::Accent | Plate::Quiet, _) => None,
        (_, false) if glass => Some(white(40.0)),
        (Plate::Button, false) => Some(black(8.0)),
        (Plate::Button, true) => Some(white(14.0)),
        (_, false) => Some(black(10.0)),
        (_, true) => Some(white(12.0)),
    };
    // The stronger edge and whether it is the bottom one.
    let edge = match (plate, dark) {
        _ if glass => None,
        (Plate::Field, false) => Some((black(20.0), true)),
        (Plate::Field, true) => Some((white(24.0), true)),
        (Plate::Select, false) | (Plate::Button, false) => Some((black(16.0), true)),
        (Plate::Select, true) => Some((white(9.0), false)),
        _ => None,
    };
    let radius = corner.unwrap_or(radius(theme));
    if fill.a > 0.0 {
        brush.set_color(fill);
        session.fill_rounded_rect(&RoundedRect::uniform(rect, radius), brush);
    }
    let (ring, hair) = (px.ring(rect, radius), px.hair());
    if let Some(stroke) = stroke {
        brush.set_color(stroke);
        session.draw_rounded_rect(&ring, brush, hair);
    }
    if let Some((color, bottom)) = edge {
        let (from, to) = match bottom {
            true => (px.snap(rect.bottom) - hair, px.snap(rect.bottom)),
            false => (px.snap(rect.top), px.snap(rect.top) + hair),
        };
        let _row = pecofence_platform::d2d::push_axis_aligned_clip(
            session.raw(),
            rect.left,
            from,
            rect.right,
            to,
        )?;
        brush.set_color(color);
        session.draw_rounded_rect(&ring, brush, hair);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{ThemeMode, contrast};

    #[test]
    fn a_tool_buttons_tile_and_a_sliders_rail_are_set_off_from_the_plate_by_their_ratios() {
        for (mode, grey) in [(ThemeMode::Dark, 40), (ThemeMode::Light, 215)] {
            let wallpaper = crate::Image::solid(32, 24, [grey; 3]);
            let theme = Theme::for_mode(mode).over_acrylic(&wallpaper, 1.0, None, None);
            let plate = theme.plate_under_text().expect("a sampled plate");
            let over = |c: ColorF| {
                let mix = |under: f32, top: f32| under + (top - under) * c.a;
                ColorF::new(mix(plate.r, c.r), mix(plate.g, c.g), mix(plate.b, c.b), 1.0)
            };
            for (ratio, fixed) in [(1.25, 5.0), (1.40, 9.0), (1.55, 13.0)] {
                let got = contrast(over(quiet_fill(&theme, ratio, fixed)), plate);
                assert!((got - ratio).abs() < 0.03, "{mode:?}: {got} for {ratio}");
            }
            let rail = rail_color(&theme);
            assert!(rail.a == 1.0 && contrast(rail, plate) >= 3.0, "{mode:?}: {rail:?}");
        }
        // No plate colour known: the fixed shares.
        let plain = Theme::for_mode(ThemeMode::Dark);
        assert!((quiet_fill(&plain, 1.25, 7.0).a - 0.07).abs() < 1e-6);
        assert!(rail_color(&plain).a < 1.0);
    }
}
