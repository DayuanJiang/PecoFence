//! The look of the controls a light plugin's view is drawn with: every value under the name
//! it has at its source, for the source's light theme and for its dark one.
//!
//! - Sizes, structure, states, and the fills and edges of a box to type in, a drop-down and
//!   a standard button: WinUI 3's theme resources (microsoft/microsoft-ui-xaml). Its fills
//!   and edges are veils of white or black, so a control is the same thing on a light plate
//!   and on a dark one: a veil, a faint ring and, under a box, the strong line.
//! - The drop-down's list and a colour's swatch: Fluent UI React's tokens
//!   (microsoft/fluentui). WinUI marks the list's chosen row with a pill at its left edge,
//!   which the owner's rule on stripes rules out.
//! - Default spacing: Adaptive Cards' HostConfig (microsoft/AdaptiveCards).
//!
//! Ours alone are each view's layout and the backing that keeps a fence's text legible
//! (theme.rs). A fence's text sizes are the user's 文字大小 and a plugin's own sizes and
//! weights are CSS's, so no default of a control's type is left to set here.
//!
//! A fence's text is picked for the plate behind it, whatever the colour mode: dark text
//! takes the light theme's values, light text the dark theme's ([Shade::of]).
//!
//! Not in this table: the check box and the radio button. They are the note fences' own
//! (16 across, released in 0.3.0), drawn by one painter for notes and plugins, with the
//! states of WinUI's CheckBox (the box fills under the pointer and dims while held).
//!
//! Four things are ours where WinUI's are made for an opaque page. A held button keeps its
//! label's colour (ButtonForegroundPressed is TextFillColorSecondary, which is pale on a
//! see-through plate). The accent button under the pointer and held stays opaque and goes
//! towards black by what WinUI takes off its opacity (at 90 % and 80 % the plate would show
//! through and the label lose its contrast). A box's frame is ControlStrokeColorSecondary
//! on all four sides (WinUI's ControlStrokeColorDefault is told from its page, not from a
//! plate that may be as bright). A box that cannot be typed in is that frame alone, without
//! the fill and the bottom line (WinUI's text box has no look for IsReadOnly).

use windows_canvas::ColorF;

/// A colour of a source's light theme and of its dark theme, each 0xAARRGGBB.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shade(pub u32, pub u32);

impl Shade {
    /// The colour that goes with a fence's text: the dark theme's beside light text.
    pub fn of(self, light_text: bool) -> ColorF {
        let c = if light_text { self.1 } else { self.0 };
        ColorF::from_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, (c >> 24) as u8)
    }
}

// ---------------------------------------------------------------------------------------
// WinUI 3: microsoft/microsoft-ui-xaml
// ---------------------------------------------------------------------------------------

// dxaml/xcp/dxaml/themes/generic.xaml

/// TextControlThemeMinHeight: a box of one line. A button's padding and one line of text
/// come to the same, and ComboBoxMinHeight, SliderHorizontalHeight and CheckBoxHeight are
/// the same number: the height of every control's line.
pub const TEXT_CONTROL_THEME_MIN_HEIGHT: f32 = 32.0;
/// ControlContentThemeFontSize: the text size these sizes go with. A fence's 文字大小
/// scales them with its text.
pub const CONTROL_CONTENT_THEME_FONT_SIZE: f32 = 14.0;

// controls/dev/CommonStyles/Common_themeresources.xaml

/// TextControlThemePadding: left, top, right, bottom, inside the border.
pub const TEXT_CONTROL_THEME_PADDING: [f32; 4] = [10.0, 5.0, 6.0, 6.0];
/// TextControlBorderThemeThickness.
pub const TEXT_CONTROL_BORDER_THEME_THICKNESS: f32 = 1.0;
/// TextControlBorderThemeThicknessFocused, its bottom side: the focus line.
pub const TEXT_CONTROL_BORDER_THEME_THICKNESS_FOCUSED: f32 = 2.0;

// controls/dev/CommonStyles/Button_themeresources.xaml

/// ButtonPadding: left, top, right, bottom, inside the border.
pub const BUTTON_PADDING: [f32; 4] = [11.0, 5.0, 11.0, 6.0];
/// ButtonBorderThemeThickness.
pub const BUTTON_BORDER_THEME_THICKNESS: f32 = 1.0;

// controls/dev/ComboBox/ComboBox_themeresources.xaml

/// ComboBoxPadding, its left side: where a drop-down's text starts.
pub const COMBO_BOX_PADDING_LEFT: f32 = 12.0;
/// The template's DropDownGlyph (E70D): its FontSize, the right side of its Margin, and the
/// width of the column it stands in, which the text ends before.
pub const COMBO_BOX_DROP_DOWN_GLYPH_FONT_SIZE: f32 = 12.0;
pub const COMBO_BOX_DROP_DOWN_GLYPH_MARGIN_RIGHT: f32 = 14.0;
pub const COMBO_BOX_DROP_DOWN_COLUMN_WIDTH: f32 = 38.0;

// controls/dev/CommonStyles/CornerRadius_themeresources.xaml

/// ControlCornerRadius.
pub const CONTROL_CORNER_RADIUS: f32 = 4.0;

// microsoft/WinUI-Gallery, WinUIGallery/Samples/Spacing/SpacingPage.xaml

/// "8epx: Spacing between UI controls, control + label": a button's glyph to its label.
pub const SPACING_CONTROL_LABEL: f32 = 8.0;

// controls/dev/CommonStyles/Slider_themeresources.xaml

/// SliderTrackThemeHeight and SliderTrackCornerRadius.
pub const SLIDER_TRACK_THEME_HEIGHT: f32 = 4.0;
pub const SLIDER_TRACK_CORNER_RADIUS: f32 = 2.0;
/// SliderHorizontalThumbWidth and SliderInnerThumbWidth.
pub const SLIDER_HORIZONTAL_THUMB_WIDTH: f32 = 18.0;
pub const SLIDER_INNER_THUMB_WIDTH: f32 = 12.0;
/// The template's scale of SliderInnerThumb at rest, under the pointer and pressed.
pub const SLIDER_INNER_THUMB_SCALE: [f32; 3] = [0.86, 1.167, 0.71];

// controls/dev/CommonStyles/ToggleSwitch_themeresources.xaml

/// OuterBorder: the track of a switch. SwitchKnobOn and SwitchKnobOff: its knob at rest, under
/// the pointer and held, when it stands 3 from the track's end. The column between a switch
/// and its content.
pub const TOGGLE_SWITCH_SIZE: [f32; 2] = [40.0, 20.0];
pub const TOGGLE_SWITCH_KNOB: [[f32; 2]; 3] = [[12.0, 12.0], [14.0, 14.0], [17.0, 14.0]];
pub const TOGGLE_SWITCH_KNOB_HELD_MARGIN: f32 = 3.0;
pub const TOGGLE_SWITCH_CONTENT_GAP: f32 = 12.0;

// controls/dev/CommonStyles/Common_themeresources_any.xaml

/// ControlAltFillColorSecondary, Tertiary and Quarternary: ToggleSwitchFillOff at rest, under
/// the pointer and held. (ControlAltFillColorDisabled, a switch that is off and disabled,
/// is clear.)
pub const CONTROL_ALT_FILL_COLOR: [Shade; 3] = [
    Shade(0x0600_0000, 0x1900_0000),
    Shade(0x0F00_0000, 0x0BFF_FFFF),
    Shade(0x1800_0000, 0x12FF_FFFF),
];
/// AccentFillColorDisabled: ToggleSwitchFillOnDisabled. (ControlStrongStrokeColorDisabled,
/// ToggleSwitchStrokeOffDisabled, has the same two values and is not used: see switch_look.)
pub const CONTROL_STRONG_STROKE_COLOR_DISABLED: Shade = Shade(0x3700_0000, 0x28FF_FFFF);
/// TextOnAccentFillColorDisabled: ToggleSwitchKnobFillOnDisabled.
pub const TEXT_ON_ACCENT_FILL_COLOR_DISABLED: Shade = Shade(0xFFFF_FFFF, 0x87FF_FFFF);

/// ControlFillColorDefault, Secondary and Tertiary: TextControlBackground,
/// ComboBoxBackground and ButtonBackground at rest, under the pointer (PointerOver) and
/// pressed. The first is also CSS ButtonFace.
pub const CONTROL_FILL_COLOR_DEFAULT: Shade = Shade(0xB3FF_FFFF, 0x0FFF_FFFF);
pub const CONTROL_FILL_COLOR_SECONDARY: Shade = Shade(0x80F9_F9F9, 0x15FF_FFFF);
pub const CONTROL_FILL_COLOR_TERTIARY: Shade = Shade(0x4DF9_F9F9, 0x08FF_FFFF);
/// ControlStrokeColorDefault: the ring of ControlElevationBorderBrush (a standard button),
/// in every state. Also CSS ButtonBorder.
pub const CONTROL_STROKE_COLOR_DEFAULT: Shade = Shade(0x0F00_0000, 0x12FF_FFFF);
/// ControlStrongStrokeColorDefault: the other stop of TextControlElevationBorderBrush, the
/// line along the bottom of a box and of a drop-down.
pub const CONTROL_STRONG_STROKE_COLOR_DEFAULT: Shade = Shade(0x7200_0000, 0x8BFF_FFFF);
/// TextOnAccentFillColorPrimary: the accent button's label.
pub const TEXT_ON_ACCENT_FILL_COLOR_PRIMARY: Shade = Shade(0xFFFF_FFFF, 0xFF00_0000);
/// AccentFillColorSecondaryBrush and AccentFillColorTertiaryBrush: AccentFillColorDefault
/// at these opacities (under the pointer, pressed). AccentFillColorDefault itself is the
/// system's accent, SystemAccentColorDark1 in light and SystemAccentColorLight2 in dark:
/// Theme::accent_beside_text.
pub const ACCENT_FILL_COLOR_SECONDARY_OPACITY: f32 = 0.9;
pub const ACCENT_FILL_COLOR_TERTIARY_OPACITY: f32 = 0.8;
/// ControlStrokeColorOnAccentDefault and Secondary: AccentControlElevationBorderBrush, the
/// ring of an accent button and its bottom edge.
pub const CONTROL_STROKE_COLOR_ON_ACCENT_DEFAULT: Shade = Shade(0x14FF_FFFF, 0x14FF_FFFF);
pub const CONTROL_STROKE_COLOR_ON_ACCENT_SECONDARY: Shade = Shade(0x6600_0000, 0x2300_0000);
/// ControlStrongFillColorDefault: SliderTrackFill, the empty part of a slider's rail.
pub const CONTROL_STRONG_FILL_COLOR_DEFAULT: Shade = Shade(0x7200_0000, 0x8BFF_FFFF);
/// ControlSolidFillColorDefault: SliderOuterThumbBackground.
pub const CONTROL_SOLID_FILL_COLOR_DEFAULT: Shade = Shade(0xFFFF_FFFF, 0xFF45_4545);
/// ControlStrokeColorSecondary: the stronger stop of ControlElevationBorderBrush, a
/// standard button's bottom edge in light (in dark it is the top edge, a step of 2 % of
/// white that does not show), the ring of a slider's thumb (SliderThumbBorderBrush), and
/// here the frame of a box and of a drop-down.
pub const CONTROL_STROKE_COLOR_SECONDARY: Shade = Shade(0x2900_0000, 0x18FF_FFFF);
/// SubtleFillColorSecondary: ListViewItemBackgroundSelected, the chosen one of several
/// (CSS SelectedItem), and HyperlinkButtonBackgroundPointerOver, a link under the pointer.
pub const SUBTLE_FILL_COLOR_SECONDARY: Shade = Shade(0x0900_0000, 0x0FFF_FFFF);
/// SubtleFillColorTertiary: CalendarViewCalendarItemPressedBackground and
/// LoopingSelectorItemBackgroundPressed, a day or a time item that is held, and
/// HyperlinkButtonBackgroundPressed, a link that is held.
pub const SUBTLE_FILL_COLOR_TERTIARY: Shade = Shade(0x0600_0000, 0x0AFF_FFFF);
/// ControlStrongFillColorDisabled: CalendarViewNavigationButtonForegroundDisabled, an arrow
/// with nothing to go to. (An arrow that has: ControlStrongFillColorDefault.)
pub const CONTROL_STRONG_FILL_COLOR_DISABLED: Shade = Shade(0x5100_0000, 0x3FFF_FFFF);
/// TextFillColorDisabled: CalendarViewHeaderNavigationButtonForegroundDisabled, the header
/// of the last view.
pub const TEXT_FILL_COLOR_DISABLED: Shade = Shade(0x5C00_0000, 0x5DFF_FFFF);
/// DividerStrokeColorDefault: TimePickerFlyoutPresenterSpacerFill, the lines inside a
/// flyout.
pub const DIVIDER_STROKE_COLOR_DEFAULT: Shade = Shade(0x0F00_0000, 0x15FF_FFFF);

// controls/dev/CommonStyles/CalendarDatePicker_themeresources.xaml

/// The CalendarGlyph of a date's field (E787): its column's Width. (Its FontSize is 12;
/// ours is FIELD_GLYPH_FONT_SIZE.)
pub const CALENDAR_DATE_PICKER_GLYPH_COLUMN_WIDTH: f32 = 32.0;

// controls/dev/CommonStyles/CalendarView_themeresources.xaml

/// CalendarViewHeaderNavigationFontWeight and CalendarViewWeekDayFontWeight (SemiBold); the
/// day names are CaptionTextBlockStyle (12).
pub const CALENDAR_VIEW_HEADER_NAVIGATION_FONT_WEIGHT: i32 = 600;
pub const CALENDAR_VIEW_WEEK_DAY_FONT_SIZE: f32 = 12.0;
/// CalendarViewNavigationButtonFontSize: the arrows (EDDB, EDDC), also a time column's.
pub const CALENDAR_VIEW_NAVIGATION_BUTTON_FONT_SIZE: f32 = 8.0;
/// CalendarViewHeaderNavigationButtonPadding, its left side.
pub const CALENDAR_VIEW_HEADER_NAVIGATION_BUTTON_PADDING_LEFT: f32 = 8.0;

// controls/dev/CommonStyles/TimePicker_themeresources.xaml, DateTimePickerFlyout_themeresources.xaml

/// LoopingSelectorItemMargin: an item's plate inside its place, sideways and up and down.
pub const LOOPING_SELECTOR_ITEM_MARGIN: [f32; 2] = [4.0, 2.0];
/// LoopingSelectorUpDownButtonHeight.
pub const LOOPING_SELECTOR_UP_DOWN_BUTTON_HEIGHT: f32 = 34.0;
/// The tick and the cross (E8FB, E711) of TimePickerFlyoutPresenter: their FontSize.
pub const TIME_PICKER_FLYOUT_COMMAND_FONT_SIZE: f32 = 16.0;

// ---------------------------------------------------------------------------------------
// Fluent UI React v9: microsoft/fluentui
// ---------------------------------------------------------------------------------------

// packages/tokens/src/alias/lightColor.ts and darkColor.ts (webLightTheme, webDarkTheme)

/// colorNeutralBackground1 and its Hover: the list's ground and a row of it under the
/// pointer.
pub const COLOR_NEUTRAL_BACKGROUND1: Shade = Shade(0xFFFF_FFFF, 0xFF29_2929);
pub const COLOR_NEUTRAL_BACKGROUND1_HOVER: Shade = Shade(0xFFF5_F5F5, 0xFF3D_3D3D);
/// colorNeutralStroke1: the hairline round a colour's swatch (a white one shows on a white
/// plate).
pub const COLOR_NEUTRAL_STROKE1: Shade = Shade(0xFFD1_D1D1, 0xFF66_6666);
/// colorStrokeFocus1: the inner ring of a colour's swatch under the pointer.
pub const COLOR_STROKE_FOCUS1: Shade = Shade(0xFFFF_FFFF, 0xFF00_0000);
/// colorStrokeFocus2: the ring of the list's row the keys stand on.
pub const COLOR_STROKE_FOCUS2: Shade = Shade(0xFF00_0000, 0xFFFF_FFFF);
/// colorNeutralForegroundDisabled: a row of the list that cannot be chosen.
pub const COLOR_NEUTRAL_FOREGROUND_DISABLED: Shade = Shade(0xFFBD_BDBD, 0xFF5C_5C5C);
/// colorNeutralShadowAmbient and colorNeutralShadowKey: black 12 % and 14 %, in dark 24 %
/// and 28 %.
pub const COLOR_NEUTRAL_SHADOW_AMBIENT: Shade = Shade(0x1F00_0000, 0x3D00_0000);
pub const COLOR_NEUTRAL_SHADOW_KEY: Shade = Shade(0x2400_0000, 0x4700_0000);

// packages/tokens/src/utils/shadows.ts

/// shadow16, the list's: "0 0 2px ambient, 0 8px 16px key". The ambient shadow's blur, and
/// the key shadow's way down and its blur.
pub const SHADOW16_AMBIENT_BLUR: f32 = 2.0;
pub const SHADOW16_KEY_Y: f32 = 8.0;
pub const SHADOW16_KEY_BLUR: f32 = 16.0;

// packages/tokens/src/global/spacings.ts and borderRadius.ts

/// spacingHorizontalXXS: between two rows of the list (Listbox rowGap).
pub const SPACING_HORIZONTAL_XXS: f32 = 2.0;
/// spacingHorizontalXS: the list's padding (Listbox), and between a row's check mark and
/// its text (Option columnGap).
pub const SPACING_HORIZONTAL_XS: f32 = 4.0;
/// spacingHorizontalS: a row's text from the row's sides (Option padding).
pub const SPACING_HORIZONTAL_S: f32 = 8.0;
/// borderRadiusMedium: the list and a row of it.
pub const BORDER_RADIUS_MEDIUM: f32 = 4.0;

// packages/react-components/react-combobox/library/src/components/Option/useOptionStyles.styles.ts

/// The check mark's box before a row's text (checkIcon: width and height), and the ring of
/// the row the keys stand on (its focus border, "2px solid").
pub const OPTION_CHECK_ICON_SIZE: f32 = 16.0;
pub const OPTION_FOCUS_BORDER_WIDTH: f32 = 2.0;

// packages/react-components/react-button/library/src/components/Button/useButtonStyles.styles.ts

/// A button with an icon alone is a square: iconOnly minWidth and maxWidth, medium.
pub const BUTTON_ICON_ONLY_WIDTH: f32 = 32.0;

// packages/react-components/react-swatch-picker/library/src/components/ColorSwatch/useColorSwatchStyles.styles.ts

/// A colour's swatch: width and height at size medium, a square with borderRadiusMedium.
pub const COLOR_SWATCH_SIZE: f32 = 28.0;
/// Its rings under the pointer and held (":hover" and ":hover:active": "inset 0 0 0
/// strokeWidthThick colorBrandStroke1, inset 0 0 0 strokeWidthThicker colorStrokeFocus1",
/// held Thicker and Thickest): the accent this wide from the edge, and colorStrokeFocus1
/// from there to the second width.
pub const STROKE_WIDTH_THICK: f32 = 2.0;
pub const STROKE_WIDTH_THICKER: f32 = 3.0;
pub const STROKE_WIDTH_THICKEST: f32 = 4.0;

// ---------------------------------------------------------------------------------------
// PecoFence's own: the quiet shape of a command
// ---------------------------------------------------------------------------------------

// A cell of a plugin that is a command standing for itself (暂停, Copy, 全部删除) is a bare
// word in a plugin made for 0.5.6; it gets a quiet button's shape inside its own bounds, so
// no row grows. No library has a button that small on a see-through plate: the values are
// the medians of five reviews of the store's plugins (2026-12-18), and a tool button and a
// cell that is one glyph take the same fills under the pointer and held, with nothing at rest.
// Beside light text the fills under the pointer and held are the standard button's
// (BUTTON_FILL_POINTER_OVER, BUTTON_FILL_PRESSED): the medians there, white at 10 and 4 %
// against 6 % at rest, were near twins on a fence's dark plate, as WinUI's were for the button.

/// The fill at rest, under the pointer and held.
pub const QUIET_FILL: Shade = Shade(0x52FF_FFFF, 0x0FFF_FFFF);
pub const QUIET_FILL_HOVER: Shade = Shade(0x8CFF_FFFF, BUTTON_FILL_POINTER_OVER.1);
pub const QUIET_FILL_PRESSED: Shade = Shade(0x38FF_FFFF, BUTTON_FILL_PRESSED.1);
/// The edge, a hairline, and held.
pub const QUIET_STROKE: Shade = Shade(0x1400_0000, 0x14FF_FFFF);
pub const QUIET_STROKE_PRESSED: Shade = Shade(0x1F00_0000, 0x14FF_FFFF);
/// The plate of a cell that is one glyph or sign, under the pointer: a square this wide, or
/// the cell's bounds where they are smaller.
pub const QUIET_GLYPH_PLATE: f32 = 28.0;

/// A standard button's fill under the pointer and held. Beside dark text WinUI's
/// (ControlFillColorSecondary and Tertiary). Beside light text PecoFence's own: WinUI's three
/// fills are white at 6, 8 and 3 %, which on a fence's dark plate are near twins (rest against
/// pointer 1.07 : 1, two of five reviews). Under the pointer white at 14 %, held a veil of
/// black, darker than the plate round it: each a clear step from rest (about 1.3 : 1).
pub const BUTTON_FILL_POINTER_OVER: Shade = Shade(0x80F9_F9F9, 0x24FF_FFFF);
pub const BUTTON_FILL_PRESSED: Shade = Shade(0x4DF9_F9F9, 0x5900_0000);

/// The empty part of a bar nobody drags (CSS Scrollbar, a row's `progress`): PecoFence's own.
/// A slider's rail (black at 45 %, white at 55 %) is nearly as strong as the fill beside it
/// (1.0 to 1.5 : 1 on the sheets of the review of 2026-12-19, four of five reviews). Under
/// dark text the accent is a dark blue with 2.8 to 4.0 : 1 on the plate itself, so no ground
/// darker than the plate has 3 : 1 against it: a veil of white, as a box's fill is (4.5 : 1
/// and more on those plates). Under light text white at 16 %, as the row's bar had (6 : 1).
pub const BAR_GROUND: Shade = Shade(0x80FF_FFFF, 0x29FF_FFFF);

/// The glyph at the right end of a date's and a time's field: the body text's size. WinUI's
/// CalendarGlyph is 12, which reads small and pale on a fence's plate (four of five reviews).
pub const FIELD_GLYPH_FONT_SIZE: f32 = 14.0;

// ---------------------------------------------------------------------------------------
// Adaptive Cards: microsoft/AdaptiveCards
// ---------------------------------------------------------------------------------------

// source/shared/cpp/ObjectModel/HostConfig.h

/// SpacingConfig.defaultSpacing: between two rows of which one is a control.
pub const SPACING_DEFAULT: f32 = 8.0;
/// ActionsConfig.iconSize: the room of a button's glyph before its label.
pub const ACTIONS_ICON_SIZE: f32 = 16.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shade_gives_the_light_themes_colour_beside_dark_text_and_the_dark_themes_beside_light() {
        let fill = CONTROL_FILL_COLOR_SECONDARY;
        assert_eq!(fill.of(false), ColorF::from_rgba8(0xF9, 0xF9, 0xF9, 0x80));
        assert_eq!(fill.of(true), ColorF::from_rgba8(0xFF, 0xFF, 0xFF, 0x15));
    }
}
