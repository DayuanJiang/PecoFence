//! The plate of a control in a light plugin's view (a text box, a drop-down, a button), by the
//! numbers of WinUI 3's theme resources (microsoft-ui-xaml, controls/dev/CommonStyles:
//! Common_themeresources_any.xaml, TextBox_, Button_ and ComboBox_themeresources.xaml). The
//! light values go with dark text, the dark ones with light text: a fence's text is picked for
//! the plate behind it, whatever the colour mode.

use super::*;

/// A control is this tall at the normal text size (TextControlThemeMinHeight,
/// ComboBoxMinHeight, CheckBoxHeight, SliderHorizontalHeight).
pub(super) const CONTROL_H: f32 = 32.0;
/// A field's text stands this far in from its frame's sides (TextControlThemePadding's left),
/// and a box of several lines has this much over and under its lines (its 5 and 6 with the
/// border's 1).
pub const FIELD_PAD_X: f32 = 10.0;
pub const FIELD_PAD_Y: f32 = 6.0;
/// A button's text stands this far in from its sides (ButtonPadding).
pub(super) const BUTTON_PAD_X: f32 = 11.0;
/// ControlCornerRadius.
const RADIUS: f32 = 4.0;

/// What a plate is drawn for: a text box or a drop-down, a button, the accent button.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Plate {
    Field,
    Button,
    Accent,
}

/// How tall a field is whose text is `text_h` tall at the text scale `k`, and how far under
/// its top the text starts.
pub(super) fn field_size(k: f32, text_h: f32) -> (f32, f32) {
    let h = (text_h + 2.0 * (FIELD_PAD_Y * k).round()).max((CONTROL_H * k).round());
    (h, (h - text_h) / 2.0)
}

/// The text colour on a plate: on the accent WinUI's TextOnAccentFillColorPrimary (Secondary
/// while held), else the fence's text (TextFillColorSecondary while a button is held).
pub(super) fn plate_ink(theme: &Theme, plate: Plate, down: bool) -> ColorF {
    let dark = theme.text_primary.r > 0.5;
    match (plate, dark, down) {
        (Plate::Accent, true, false) => ColorF::from_rgba8(0, 0, 0, 0xFF),
        (Plate::Accent, true, true) => ColorF::from_rgba8(0, 0, 0, 0x80),
        (Plate::Accent, false, false) => ColorF::from_rgba8(0xFF, 0xFF, 0xFF, 0xFF),
        (Plate::Accent, false, true) => ColorF::from_rgba8(0xFF, 0xFF, 0xFF, 0xB3),
        (Plate::Button, _, true) => theme.text_secondary,
        _ => theme.text_primary,
    }
}

/// A slider's thumb round `at`, as WinUI's: a disc of the control's solid fill 18 DIPs across
/// (SliderHorizontalThumbWidth, ControlSolidFillColorDefault) in a hairline, and in it a dot
/// drawn with `dot` that grows under the pointer (SliderInnerThumbWidth 12, at 0.86 of it at
/// rest and 1.167 under the pointer).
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
        true => (0x45, ColorF::from_rgba8(0xFF, 0xFF, 0xFF, 0x18)),
        false => (0xFF, ColorF::from_rgba8(0, 0, 0, 0x29)),
    };
    brush.set_color(ColorF::from_rgba8(face, face, face, 0xFF));
    session.fill_rounded_rect(&disc(9.0), brush);
    brush.set_color(edge);
    let half = px.hair() / 2.0;
    session.draw_rounded_rect(&disc(9.0 - half), brush, px.hair());
    session.fill_rounded_rect(&disc(6.0 * (0.86 + 0.307 * hot)), dot);
}

/// The plate of a control in `rect`: its fill at rest, under the pointer (`hot`, 0 to 1) and
/// held (`down`), a hairline round it, and one edge drawn stronger (a field's bottom edge,
/// the edge a button's elevation shows at).
pub(super) fn draw_plate(
    session: &DrawingSession<'_>,
    theme: &Theme,
    px: Px,
    brush: &Brush,
    rect: Rect,
    plate: Plate,
    (hot, down): (f32, bool),
) -> Result<()> {
    let dark = theme.text_primary.r > 0.5;
    let white = |a: u8| ColorF::from_rgba8(0xFF, 0xFF, 0xFF, a);
    let black = |a: u8| ColorF::from_rgba8(0, 0, 0, a);
    let pale = |a: u8| ColorF::from_rgba8(0xF9, 0xF9, 0xF9, a);
    // ControlFillColorDefault, Secondary (under the pointer) and Tertiary (held).
    let fills = match dark {
        true => [white(0x0F), white(0x15), white(0x08)],
        false => [white(0xB3), pale(0x80), pale(0x4D)],
    };
    let fill = match plate {
        // AccentFillColorDefault, Secondary (0.9) and Tertiary (0.8).
        Plate::Accent => {
            let strength = if down { 0.8 } else { 1.0 - 0.1 * hot };
            with_alpha(theme.accent_beside_text(), strength)
        }
        _ if down => fills[2],
        _ => lerp(fills[0], fills[1], hot),
    };
    // ControlStrokeColorDefault; on the accent ControlStrokeColorOnAccentDefault, and none
    // while it is held.
    let stroke = match (plate, dark) {
        (Plate::Accent, _) if down => None,
        (Plate::Accent, _) => Some(white(0x14)),
        (_, true) => Some(white(0x12)),
        (_, false) => Some(black(0x0F)),
    };
    // The stronger edge and whether it is the bottom one: a field's ControlStrongStrokeColorDefault,
    // a button's ControlStrokeColorSecondary (at the top on a dark plate), the accent
    // button's ControlStrokeColorOnAccentSecondary. A held button has none.
    let edge = match (plate, dark) {
        (Plate::Field, true) => Some((white(0x8B), true)),
        (Plate::Field, false) => Some((black(0x72), true)),
        _ if down => None,
        (Plate::Button, true) => Some((white(0x18), false)),
        (Plate::Button, false) => Some((black(0x29), true)),
        (Plate::Accent, true) => Some((black(0x23), true)),
        (Plate::Accent, false) => Some((black(0x66), true)),
    };
    brush.set_color(fill);
    session.fill_rounded_rect(&RoundedRect::uniform(rect, RADIUS), brush);
    let (ring, hair) = (px.ring(rect, RADIUS), px.hair());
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
