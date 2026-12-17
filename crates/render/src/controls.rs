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
/// Half of a slider's thumb (18 across, as WinUI's), and of the dot in it.
pub(super) const THUMB_R: f32 = 9.0;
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

/// The other set of defaults, for the pictures of the sixth sample: with
/// `PECOFENCE_PLUGIN_LOOK=solid` in the environment fields, drop-downs, standard buttons,
/// boxes that cannot be typed in, cards and the drop-down's list are opaque, in Fluent UI
/// React's neutral colours as measured on its page; everything else is as without it. Not
/// a setting of the user's.
pub fn solid_controls() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        pecofence_core::brand::var_os("PECOFENCE_PLUGIN_LOOK").is_some_and(|v| v == "solid")
    })
}

/// A control of the solid set (`solid_controls`): its fill, the hairline round it, and the
/// stronger bottom edge of a field and a drop-down. `light_text`: the dark colours (the
/// library's dark theme), else its light ones. Tokens: colorNeutralBackground1 with Hover
/// and Pressed, colorNeutralStroke1 with Hover and Pressed, colorNeutralStrokeAccessible
/// with Hover and Pressed; a box that cannot be typed in is colorNeutralBackground3 in
/// colorNeutralStroke2. None for the accent and the tool button, which are the same in
/// both sets.
fn solid_look(
    plate: Plate,
    light_text: bool,
    (hot, down): (f32, bool),
) -> Option<(ColorF, ColorF, Option<ColorF>)> {
    let grey = |v: u8| ColorF::from_rgba8(v, v, v, 0xFF);
    // At rest, under the pointer, held (a field that is held is one that is typed in).
    let three = |c: [u8; 3]| match down {
        true => grey(c[2]),
        false => lerp(grey(c[0]), grey(c[1]), hot),
    };
    // (The library's own steps under the pointer, #D1D1D1 to #C7C7C7 and #666666 to
    // #757575, are lost on a fence: a field's hairline goes to the stroke the library has
    // for a pressed one, #B3B3B3, and to #8A8A8A on the dark colours.)
    let (ring, bottom) = match light_text {
        true => ([0x66, 0x8A, 0x6B], [0xAD, 0xC7, 0xB3]),
        false => ([0xD1, 0xB3, 0xB3], [0x61, 0x4D, 0x4D]),
    };
    let ground = if light_text { 0x29 } else { 0xFF };
    match (plate, light_text) {
        (Plate::Field | Plate::Box | Plate::Select, _) => {
            Some((grey(ground), three(ring), Some(three(bottom))))
        }
        (Plate::Button, true) => Some((three([0x29, 0x3D, 0x1F]), three(ring), None)),
        // (Under the pointer #EBEBEB, the library's "selected" neutral: its #F5F5F5 is 3.5
        // L* from white and was lost.)
        (Plate::Button, false) => Some((three([0xFF, 0xEB, 0xE0]), three(ring), None)),
        (Plate::ReadOnly, true) => Some((grey(0x14), grey(0x52), None)),
        (Plate::ReadOnly, false) => Some((grey(0xF5), grey(0xE0), None)),
        (Plate::Accent | Plate::Quiet, _) => None,
    }
}

/// How much white a field under the pointer has over it more than at rest (a share of the
/// way to white), for light text or dark and for a box of several lines or of one: the
/// editor that opens over a field takes it off the colour the screen shows.
pub fn field_hover_share(light_text: bool, several: bool) -> f32 {
    // (A solid field keeps its fill under the pointer.)
    if solid_controls() {
        return 0.0;
    }
    let (rest, hover): (f32, f32) = match (several, light_text) {
        (false, false) => (0.38, 0.48),
        (false, true) => (0.08, 0.11),
        (true, false) => (0.26, 0.36),
        (true, true) => (0.06, 0.09),
    };
    (hover - rest) / (1.0 - rest)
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
    let grey = |v: u8| ColorF::from_rgba8(v, v, v, 0xFF);
    match theme.text_primary.r > 0.5 {
        // (The solid set: a field's ground and hairline.)
        true if solid_controls() => (grey(0x29), grey(0x66)),
        false if solid_controls() => (grey(0xFF), grey(0xD1)),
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
    // (A solid field's hint stands on the field alone, whatever the plate is.)
    let field = match solid_controls() {
        true => ColorF::TRANSPARENT,
        false => ColorF::from_rgba8(0xFF, 0xFF, 0xFF, 0x14),
    };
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

/// `top` drawn over `under` at its alpha.
fn over(under: ColorF, top: ColorF) -> ColorF {
    let mix = |u: f32, t: f32| u + (t - u) * top.a;
    ColorF::new(
        mix(under.r, top.r),
        mix(under.g, top.g),
        mix(under.b, top.b),
        1.0,
    )
}

/// CIE L* of an opaque colour.
fn lstar(c: ColorF) -> f32 {
    crate::theme::lstar([c.r, c.g, c.b])
}

/// White, or black where `target` is darker than `under`, at the share that brings
/// `under` to the lightness `target` (CIE L*).
fn toward_lstar(under: ColorF, target: f32) -> ColorF {
    let v = if target >= lstar(under) { 1.0 } else { 0.0 };
    let tile = |a: f32| ColorF::new(v, v, v, a);
    let gap = |a: f32| (lstar(over(under, tile(a))) - lstar(under)).abs();
    let want = (target - lstar(under)).abs();
    // The lightness moves one way with the share: halving finds it.
    let (mut low, mut high) = (0.0f32, 1.0f32);
    for _ in 0..10 {
        let mid = (low + high) / 2.0;
        if gap(mid) < want {
            low = mid;
        } else {
            high = mid;
        }
    }
    tile(high)
}

/// White at the share that sets a tile off from `under` by `ratio` : 1 (all white where
/// the plate is too light for that).
fn lighter_by(under: ColorF, ratio: f32) -> ColorF {
    let tile = |a: f32| ColorF::new(1.0, 1.0, 1.0, a);
    let (mut low, mut high) = (0.0f32, 1.0f32);
    for _ in 0..10 {
        let mid = (low + high) / 2.0;
        if crate::theme::contrast(over(under, tile(mid)), under) < ratio {
            low = mid;
        } else {
            high = mid;
        }
    }
    tile(high)
}

/// The fills of a tool button's tile at rest, under the pointer and held, on the plate
/// `under` it. As WinUI's subtle buttons and Fluent UI's: nothing at rest; under the pointer
/// a tile that is darker than the plate where the text is dark and lighter where it is
/// light, set off by 1.15 : 1, and held by 1.25 : 1 (WinUI's own shares, black 3.5 % and
/// white 6 %, are for a nearly opaque ground and are lost on the glass). Where the plate
/// under it is not known, fixed shares.
fn quiet_fills(under: Option<ColorF>, light_text: bool) -> [ColorF; 3] {
    let v = if light_text { 1.0 } else { 0.0 };
    let tile = |a: f32| ColorF::new(v, v, v, a);
    let Some(under) = under else {
        return match light_text {
            true => [tile(0.0), tile(0.09), tile(0.14)],
            false => [tile(0.0), tile(0.06), tile(0.10)],
        };
    };
    // The share of black or white that sets the tile off by `ratio`: halving finds it.
    let by = |ratio: f32| {
        let (mut low, mut high) = (0.0f32, 0.6f32);
        for _ in 0..10 {
            let mid = (low + high) / 2.0;
            if crate::theme::contrast(over(under, tile(mid)), under) < ratio {
                low = mid;
            } else {
                high = mid;
            }
        }
        tile(high)
    };
    [tile(0.0), by(1.15), by(1.25)]
}

/// What is drawn over a standard button's fill under the pointer and held, on the plate
/// `under` it. The directions are WinUI's and Fluent UI's: where the text is light the
/// button gets lighter under the pointer and darker held; where it is dark it gets darker
/// under the pointer and darker still held. The steps are 5 L* each way for light text, 4
/// and 8 for dark text (the steps of its own fill were 2 to 3 L*, lost in the glass's own
/// variation).
fn button_steps(under: Option<ColorF>, rest: ColorF, light_text: bool) -> Option<[ColorF; 2]> {
    let on = over(under?, rest);
    let (hot, held) = if light_text {
        (5.0, -5.0)
    } else {
        (-4.0, -8.0)
    };
    Some([
        toward_lstar(on, lstar(on) + hot),
        toward_lstar(on, lstar(on) + held),
    ])
}

/// The fill of a box that cannot be typed in: half a field's, and at least as much white
/// as sets it off from the plate `under` it by 1.08 : 1.
fn read_only_fill(under: Option<ColorF>, light_text: bool) -> ColorF {
    let half: f32 = if light_text { 0.04 } else { 0.19 };
    let least = under.map_or(0.0, |u| lighter_by(u, 1.08).a);
    ColorF::new(1.0, 1.0, 1.0, half.max(least))
}

/// A slider's rail on the plate: the colour of its empty part, of its filled part, and
/// whether the filled part needs a hairline round it.
///
/// The empty part is thin and light: the text's colour at 30 % (white at 32 % where the
/// text is light); where that is less than 15 L* from the filled part (a plate of middle
/// lightness), white at 55 %. The filled part is `fill` (the accent that goes with the
/// text, or the plugin's own colour); the accent is moved towards the text's colour, at
/// most 60 % of the way, until it has 3 : 1 at the weakest place along its length
/// (`least` gives a colour's least contrast there), and gets the hairline when it still has
/// not, as a colour of the plugin's own does.
pub(super) fn rail_colors(
    theme: &Theme,
    under: Option<ColorF>,
    fill: ColorF,
    own: bool,
    least: impl Fn(ColorF) -> Option<f32>,
) -> (ColorF, ColorF, bool) {
    let ink = theme.text_primary;
    let reads = |c: ColorF| least(c).is_none_or(|ratio| ratio >= 3.0);
    let towards = |step: u8| lerp(fill, ColorF { a: 1.0, ..ink }, 0.05 * f32::from(step));
    let filled = match own {
        true => fill,
        false => (0..=12u8)
            .map(towards)
            .find(|c| reads(*c))
            .unwrap_or(towards(12)),
    };
    let light_text = ink.r > 0.5;
    let thin = ColorF {
        a: if light_text { 0.32 } else { 0.30 },
        ..ink
    };
    let apart =
        |empty: ColorF| under.is_none_or(|u| (lstar(over(u, empty)) - lstar(filled)).abs() >= 15.0);
    let empty = match apart(thin) {
        true => thin,
        false => ColorF::new(1.0, 1.0, 1.0, 0.55),
    };
    (empty, filled, !reads(filled))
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
        for grow in (0..=12u8)
            .rev()
            .map(f32::from)
            .filter(|g| *g <= margin - 4.0)
        {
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

/// A slider's thumb round `at`: a disc 18 DIPs across (WinUI's) whose ring of 3 DIPs stands
/// out from the plate (white on a light plate, a dark grey on a dark one), and in it a dot
/// of 12 drawn with `dot`.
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
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_plate(
    session: &DrawingSession<'_>,
    theme: &Theme,
    px: Px,
    brush: &Brush,
    rect: Rect,
    plate: Plate,
    state: (f32, bool),
    under: Option<ColorF>,
) -> Result<()> {
    draw_plate_round(session, theme, px, brush, rect, plate, state, None, under)
}

/// [`draw_plate`] with corners of the control's own (`corner`: a round button), else the
/// look's. `under`: the plate's colour under the control where it is known; a tool button,
/// a standard button's steps and a box that cannot be typed in are set off against it.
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
    under: Option<ColorF>,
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
        (Plate::ReadOnly, _) => [read_only_fill(under, dark); 3],
        (Plate::Button, false) => [white(55.0), white(66.0), white(45.0)],
        (Plate::Button, true) => [white(10.0), white(13.0), white(7.0)],
        (Plate::Accent, _) => [
            accent,
            lerp(accent, white(100.0), 0.1),
            lerp(accent, black(100.0), 0.16),
        ],
        // (It reads as a button at rest, and held it is stronger than under the pointer.)
        (Plate::Quiet, _) => quiet_fills(under, dark),
    };
    // A standard button on a known plate keeps its fill and gets its step over it.
    let step = match plate {
        Plate::Button => button_steps(under, rest, dark).map(|[over, held]| match down {
            true => held,
            // (`with_alpha` multiplies the alpha.)
            false => with_alpha(over, hot),
        }),
        _ => None,
    };
    let fill = match (step, down) {
        (Some(_), _) => rest,
        (None, true) => held,
        (None, false) => lerp(rest, over, hot),
    };
    let glass = theme.liquid_glass;
    let stroke = match (plate, dark) {
        // (A held tool button has an edge, so that it differs from the one under the pointer.)
        (Plate::Quiet, _) if down => Some(with_alpha(theme.text_primary, 0.3)),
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
        // (Light text: WinUI lights the top edge of a button and of a drop-down.)
        (Plate::Select, true) | (Plate::Button, true) => Some((white(9.0), false)),
        _ => None,
    };
    // The solid set has its own fill and edges for the controls it covers.
    let solid = solid_look(plate, dark, (hot, down)).filter(|_| solid_controls());
    let (fill, stroke, edge, step) = match solid {
        Some((fill, ring, bottom)) => (fill, Some(ring), bottom.map(|c| (c, true)), None),
        None => (fill, stroke, edge, step),
    };
    let radius = corner.unwrap_or(radius(theme));
    if fill.a > 0.0 {
        brush.set_color(fill);
        session.fill_rounded_rect(&RoundedRect::uniform(rect, radius), brush);
    }
    if let Some(step) = step.filter(|s| s.a > 0.0) {
        brush.set_color(step);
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
    fn a_tool_buttons_tile_a_buttons_steps_and_a_read_only_box_are_set_off_from_the_plate() {
        let grey = |v: f32| ColorF::new(v, v, v, 1.0);
        for (under, light_text) in [(grey(0.16), true), (grey(0.45), true), (grey(0.78), false)] {
            let [rest, hot, held] = quiet_fills(Some(under), light_text);
            let on = |fill: ColorF| over(under, fill);
            // Nothing at rest; a tile 1.15 : 1 under the pointer and 1.25 : 1 held, lighter
            // than the plate for light text and darker for dark text.
            assert_eq!(rest.a, 0.0);
            assert!((contrast(on(hot), under) - 1.15).abs() < 0.02, "{under:?}");
            assert!((contrast(on(held), under) - 1.25).abs() < 0.02, "{under:?}");
            assert_eq!(lstar(on(hot)) > lstar(under), light_text, "{under:?}");
            // A standard button: its steps under the pointer and held.
            let fill = ColorF::new(1.0, 1.0, 1.0, if light_text { 0.10 } else { 0.55 });
            let [up, down] = button_steps(Some(under), fill, light_text).expect("a known plate");
            let button = on(fill);
            let (hot, held) = if light_text {
                (5.0, -5.0)
            } else {
                (-4.0, -8.0)
            };
            assert!(
                (lstar(over(button, up)) - lstar(button) - hot).abs() < 0.3,
                "{under:?}"
            );
            assert!(
                (lstar(over(button, down)) - lstar(button) - held).abs() < 0.3,
                "{under:?}"
            );
            // A box that cannot be typed in: at least 1.08 : 1, at least half a field's fill.
            let quiet = read_only_fill(Some(under), light_text);
            assert!(contrast(on(quiet), under) >= 1.079, "{under:?}");
            assert!(quiet.a >= if light_text { 0.04 } else { 0.19 });
        }
        // No plate colour known: fixed shares, no steps.
        assert_eq!(quiet_fills(None, true)[1].a, 0.09);
        assert!(button_steps(None, grey(1.0), true).is_none());
    }

    #[test]
    fn the_solid_set_has_opaque_fields_and_buttons_and_leaves_the_accent_and_tool_buttons() {
        let hex = |c: ColorF| [c.r, c.g, c.b, c.a].map(|v| (v * 255.0).round() as u8);
        // Dark text: a white field with the library's hairline and a stronger bottom edge;
        // under the pointer only its edges change.
        let (fill, ring, bottom) = solid_look(Plate::Field, false, (0.0, false)).unwrap();
        assert_eq!(hex(fill), [0xFF; 4]);
        assert_eq!((hex(ring)[0], hex(bottom.unwrap())[0]), (0xD1, 0x61));
        let (hot_fill, hot_ring, _) = solid_look(Plate::Field, false, (1.0, false)).unwrap();
        assert_eq!((hex(hot_fill)[0], hex(hot_ring)[0]), (0xFF, 0xB3));
        // A standard button steps by its fill, and has no stronger edge.
        let fills = [(0.0, false), (1.0, false), (0.0, true)]
            .map(|state| hex(solid_look(Plate::Button, false, state).unwrap().0)[0]);
        assert_eq!(fills, [0xFF, 0xEB, 0xE0]);
        assert!(
            solid_look(Plate::Button, false, (0.0, false))
                .unwrap()
                .2
                .is_none()
        );
        // Light text: the dark colours.
        let fills = [(0.0, false), (1.0, false), (0.0, true)]
            .map(|state| hex(solid_look(Plate::Button, true, state).unwrap().0)[0]);
        assert_eq!(fills, [0x29, 0x3D, 0x1F]);
        assert_eq!(
            hex(solid_look(Plate::Select, true, (0.0, false)).unwrap().0)[0],
            0x29
        );
        // The accent button and the tool button are the same in both sets.
        assert!(solid_look(Plate::Accent, false, (0.0, false)).is_none());
        assert!(solid_look(Plate::Quiet, true, (1.0, false)).is_none());
    }

    #[test]
    fn a_sliders_filled_part_reads_at_its_weakest_place_and_the_empty_part_is_thin_and_light() {
        let grey = |v: f32| ColorF::new(v, v, v, 1.0);
        let accent = ColorF::from_rgba8(0x00, 0x5F, 0xB8, 0xFF);
        // Dark text on a light plate with a place of middle lightness under the rail.
        let theme = Theme::for_mode(ThemeMode::Light);
        let weak = grey(0.55);
        let least = |c: ColorF| Some(contrast(c, weak).min(contrast(c, grey(0.8))));
        let (empty, filled, hairline) = rail_colors(&theme, Some(grey(0.8)), accent, false, least);
        assert!(contrast(filled, weak) >= 3.0 && !hairline, "{filled:?}");
        // Moved towards the text's colour: darker than the accent, and still blue.
        assert!(lstar(filled) < lstar(accent) && filled.b > filled.r);
        assert_eq!((empty.r, empty.a), (0.0, 0.30));
        // A colour of the plugin's own is left as it is and gets the hairline.
        let own = ColorF::from_rgba8(0xE8, 0x59, 0x0C, 0xFF);
        let (_, kept, hairline) = rail_colors(&theme, Some(grey(0.8)), own, true, least);
        assert!(kept == own && hairline);
        // A plate of middle lightness: the thin dark line is too near the filled part.
        let (empty, filled, _) = rail_colors(&theme, Some(grey(0.42)), accent, false, |_| None);
        assert!(filled == accent && empty == ColorF::new(1.0, 1.0, 1.0, 0.55));
        // Light text (the accent's light shade goes with it): white at 32 %.
        let dark = Theme::for_mode(ThemeMode::Dark);
        let light_accent = ColorF::from_rgba8(0x4C, 0xC2, 0xFF, 0xFF);
        let (empty, ..) = rail_colors(&dark, Some(grey(0.1)), light_accent, false, |_| None);
        assert_eq!((empty.r, empty.a), (1.0, 0.32));
    }
}
