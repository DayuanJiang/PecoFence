//! The pictures of the flyouts of a light plugin's `date` and `time` inputs, drawn with the
//! fence's own text and theme into the frame of a drop-down's list. Sizes and states after
//! WinUI (microsoft/microsoft-ui-xaml, MIT: controls/dev/CommonStyles/
//! CalendarView_themeresources.xaml, TimePicker_themeresources.xaml,
//! DateTimePickerFlyout_themeresources.xaml; a day's states as
//! dxaml/xcp/core/core/elements/CalendarViewBaseItemChrome.cpp picks them). The places come
//! from `pecofence_plugin_host::pick`, the colours and text sizes from the controls' table
//! (`control_look.rs`). Ours: the list's opaque ground and the fence's accent.

use super::*;
use pecofence_platform::datepick::Region;
use pecofence_plugin_host::pick::{
    Calendar, CalendarPlaces, Column, Part, Place, TimePart, TimePlaces, TimeWheel, Title, View,
};

/// A flyout's text formats at `k` times the standard text size, made once when it opens (a
/// kept layout is found again by its format): a day and a time item (14), the header (14,
/// semibold), the day names (12, semibold), the arrows (8) and the tick and cross (16).
pub struct PickerText {
    body: TextFormat,
    strong: TextFormat,
    names: TextFormat,
    arrow: TextFormat,
    command: TextFormat,
    k: f32,
}

/// A flyout's colours, for the fence's text colour as the list's are.
struct Inks {
    ink: ColorF,
    second: ColorF,
    /// The arrows and a strike-through; an arrow and a header that do nothing.
    strong: ColorF,
    off: ColorF,
    still: ColorF,
    accent: ColorF,
    on_accent: ColorF,
    ground: ColorF,
    line: ColorF,
    /// Under the pointer, and held.
    over: ColorF,
    held: ColorF,
}

impl Inks {
    fn of(theme: &Theme) -> Self {
        let light_text = theme.text_primary.r > 0.5;
        let of = |shade: look::Shade| shade.of(light_text);
        Self {
            ink: theme.text_primary,
            second: theme.text_secondary,
            strong: of(look::CONTROL_STRONG_FILL_COLOR_DEFAULT),
            off: of(look::CONTROL_STRONG_FILL_COLOR_DISABLED),
            still: of(look::TEXT_FILL_COLOR_DISABLED),
            accent: theme.accent_beside_text(),
            on_accent: of(look::TEXT_ON_ACCENT_FILL_COLOR_PRIMARY),
            ground: controls::list_colors(theme).0,
            line: of(look::DIVIDER_STROKE_COLOR_DEFAULT),
            over: of(look::SUBTLE_FILL_COLOR_SECONDARY),
            held: of(look::SUBTLE_FILL_COLOR_TERTIARY),
        }
    }
}

/// What a calendar says in words: its header, the region's names and the clear button.
pub struct CalendarWords<'a> {
    pub header: &'a str,
    pub region: &'a Region,
    pub clear: &'a str,
}

impl FenceChrome {
    pub fn picker_text(&self, k: f32) -> Result<PickerText> {
        let text = |size: f32, weight: i32| {
            Self::build_tool_format(font_text(), size * k, FontWeight(weight), false)
        };
        let glyph = |size: f32| {
            let face = crate::theme::font_icons();
            TextFormat::with_locale(face, size * k, FontWeight::NORMAL, text_locale())
                .map(|f| f.with_word_wrapping(WordWrapping::NoWrap))
        };
        let (size, strong) = (
            look::CONTROL_CONTENT_THEME_FONT_SIZE,
            look::CALENDAR_VIEW_HEADER_NAVIGATION_FONT_WEIGHT,
        );
        Ok(PickerText {
            body: text(size, 400)?,
            strong: text(size, strong)?,
            names: text(look::CALENDAR_VIEW_WEEK_DAY_FONT_SIZE, strong)?,
            arrow: glyph(look::CALENDAR_VIEW_NAVIGATION_BUTTON_FONT_SIZE)?,
            command: glyph(look::TIME_PICKER_FLYOUT_COMMAND_FONT_SIZE)?,
            k,
        })
    }

    /// `text` in the middle of `r`.
    fn draw_centred(
        &self,
        session: &DrawingSession<'_>,
        text: &str,
        format: &TextFormat,
        r: Rect,
        brush: &Brush,
    ) -> Result<()> {
        let layout = self.layout_in(text, format, f32::MAX, f32::MAX)?;
        let m = layout.metrics();
        let at = Vector2::new(
            r.left + (r.width() - m.width_including_trailing_whitespace) / 2.0,
            r.top + (r.height() - m.height) / 2.0,
        );
        session.draw_text_layout_color(at, &layout, brush);
        Ok(())
    }

    /// The calendar of a date input, `margin` DIPs in from the picture's edges (the room of
    /// its shadow): the header and its arrows, the day names and the 42 days, or the 16
    /// months or years; with `hover` the part under the pointer and `pressed` the part held.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_calendar(
        &self,
        session: &DrawingSession<'_>,
        theme: &Theme,
        scale: f32,
        text: &PickerText,
        margin: f32,
        (cal, places): (&Calendar, &CalendarPlaces),
        (hover, pressed): (Part, Part),
        words: &CalendarWords<'_>,
    ) -> Result<()> {
        let (px, k, c) = (Px::new(scale), text.k, Inks::of(theme));
        let size = places.size();
        self.draw_list_frame(session, theme, scale, size, margin)?;
        let rect = |p: Place| {
            let [l, t, r, b] = p.map(|v| px.snap(v + margin));
            Rect::from_xywh(l, t, r - l, b - t)
        };
        let brush = session.create_solid_brush(c.ink)?;
        // A quiet button's plate under the pointer or held, and whether the keys stand there.
        let plate = |part: Part, r: Rect, radius: f32| {
            if hover == part || pressed == part {
                brush.set_color(if pressed == part { c.held } else { c.over });
                session.fill_rounded_rect(&RoundedRect::uniform(r, radius), &brush);
            }
        };
        let hairline = |top: f32| {
            brush.set_color(c.line);
            let top = px.snap(top + margin);
            session.fill_rect(
                &Rect::from_xywh(margin + k, top, size.0 - 2.0 * k, px.hair()),
                &brush,
            );
        };

        // The header: it opens the next view, and is still in the decade view.
        let header = rect(places.header());
        if cal.view != View::Decade {
            plate(Part::Header, header, look::CONTROL_CORNER_RADIUS);
        }
        brush.set_color(match cal.view {
            View::Decade => c.still,
            _ => c.ink,
        });
        let title = match cal.title() {
            Title::Month(..) => words.header.to_string(),
            Title::Year(year) => year.to_string(),
            Title::Decade(from, to) => format!("{from} - {to}"),
        };
        let layout = self.layout_in(&title, &text.strong, f32::MAX, f32::MAX)?;
        let top = header.top + (header.height() - layout.metrics().height) / 2.0;
        session.draw_text_layout_color(
            Vector2::new(
                header.left + look::CALENDAR_VIEW_HEADER_NAVIGATION_BUTTON_PADDING_LEFT * k,
                top,
            ),
            &layout,
            &brush,
        );
        for (forward, part, glyph) in [
            (false, Part::Prev, "\u{EDDB}"),
            (true, Part::Next, "\u{EDDC}"),
        ] {
            let r = rect(places.arrow(forward));
            let can = cal.can_page(forward);
            if can {
                plate(part, r, look::CONTROL_CORNER_RADIUS);
            }
            brush.set_color(if can { c.strong } else { c.off });
            self.draw_centred(session, glyph, &text.arrow, r, &brush)?;
        }
        hairline(places.line());

        if cal.view == View::Month {
            for column in 0..7 {
                let name = &words.region.day_names[(usize::from(cal.first) + column) % 7];
                brush.set_color(c.ink);
                self.draw_centred(
                    session,
                    name,
                    &text.names,
                    rect(places.day_name(column)),
                    &brush,
                )?;
            }
        }
        for (i, cell) in cal.cells().iter().enumerate() {
            let r = rect(places.cell(cal.view, i));
            let (middle, radius) = (
                Vector2::new((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0),
                r.width().min(r.height()) / 2.0,
            );
            let disc = |inset: f32| Ellipse::new(middle, radius - inset, radius - inset);
            let (over, held) = (hover == Part::Cell(i), pressed == Part::Cell(i));
            let ink = match (cell.today, cell.blocked) {
                // Today: a disc in the accent (fainter under the pointer, held, or where it
                // cannot be chosen), and with the chosen day a ring inside it.
                (true, blocked) => {
                    let share = match (blocked || held, over) {
                        (true, _) => look::ACCENT_FILL_COLOR_TERTIARY_OPACITY,
                        (false, true) => look::ACCENT_FILL_COLOR_SECONDARY_OPACITY,
                        _ => 1.0,
                    };
                    brush.set_color(with_alpha(c.accent, share));
                    session.fill_ellipse(&disc(0.0), &brush);
                    if cell.chosen {
                        brush.set_color(c.on_accent);
                        session.draw_ellipse(&disc(1.0 + px.hair() / 2.0), &brush, px.hair());
                    }
                    c.on_accent
                }
                (false, true) => c.ink,
                (false, false) => {
                    if over || held {
                        brush.set_color(if held { c.held } else { c.over });
                        session.fill_ellipse(&disc(0.0), &brush);
                    }
                    if cell.chosen {
                        brush.set_color(with_alpha(
                            c.accent,
                            if over {
                                look::ACCENT_FILL_COLOR_SECONDARY_OPACITY
                            } else {
                                1.0
                            },
                        ));
                        session.draw_ellipse(&disc(px.hair() / 2.0), &brush, px.hair());
                    }
                    match (cell.chosen, held || cell.out) {
                        (true, _) => c.accent,
                        (false, true) => c.second,
                        _ => c.ink,
                    }
                }
            };
            brush.set_color(ink);
            let label = match cal.view {
                View::Year => words.region.months[usize::from(cell.shows - 1)].clone(),
                _ => cell.shows.to_string(),
            };
            self.draw_centred(session, &label, &text.body, r, &brush)?;
            // A day that cannot be chosen: a line through its number, corner to corner of a
            // square 1.25 times the text's size.
            if cell.blocked {
                let half = look::CONTROL_CONTENT_THEME_FONT_SIZE
                    * look::CALENDAR_VIEW_STRIKETHROUGH_FONT_SIZE_MULTIPLIER
                    * k
                    / 2.0;
                brush.set_color(c.strong);
                session.draw_line(
                    Vector2::new(middle.x - half, middle.y - half),
                    Vector2::new(middle.x + half, middle.y + half),
                    &brush,
                    px.hair(),
                );
            }
            // The keys' place: 2 in the text's colour at the disc's edge, 1 of the ground
            // inside it.
            if cell.focus && cal.keys && !cal.on_clear {
                brush.set_color(c.ink);
                session.draw_ellipse(&disc(1.0), &brush, 2.0);
                brush.set_color(c.ground);
                session.draw_ellipse(&disc(2.5), &brush, 1.0);
            }
        }

        // The foot row of an input that has a value: the button that takes it away.
        if places.clear {
            hairline(places.foot());
            let r = rect(places.clear_button());
            plate(Part::Clear, r, look::CONTROL_CORNER_RADIUS);
            if cal.on_clear {
                brush.set_color(c.ink);
                let ring =
                    Rect::from_xywh(r.left + 1.0, r.top + 1.0, r.width() - 2.0, r.height() - 2.0);
                session.draw_rounded_rect(
                    &RoundedRect::uniform(ring, look::CONTROL_CORNER_RADIUS),
                    &brush,
                    2.0,
                );
            }
            brush.set_color(c.ink);
            self.draw_centred(session, words.clear, &text.body, r, &brush)?;
        }
        Ok(())
    }

    /// The columns of a time input, `margin` DIPs in from the picture's edges: each column's
    /// items with the chosen one in the middle on a bar in the accent, a column's arrow
    /// buttons while the pointer is on it, and the tick and the cross.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_time(
        &self,
        session: &DrawingSession<'_>,
        theme: &Theme,
        scale: f32,
        text: &PickerText,
        margin: f32,
        (wheel, places): (&TimeWheel, &TimePlaces),
        (hover, pressed): (TimePart, TimePart),
        region: &Region,
    ) -> Result<()> {
        let (px, k, c) = (Px::new(scale), text.k, Inks::of(theme));
        let size = places.size();
        self.draw_list_frame(session, theme, scale, size, margin)?;
        let rect = |p: Place| {
            let [l, t, r, b] = p.map(|v| px.snap(v + margin));
            Rect::from_xywh(l, t, r - l, b - t)
        };
        // An item's or a button's plate inside its place.
        let [side, up] = look::LOOPING_SELECTOR_ITEM_MARGIN;
        let inner = |r: Rect| {
            let on = Rect::from_xywh(
                r.left + side * k,
                r.top + up * k,
                r.width() - 2.0 * side * k,
                r.height() - 2.0 * up * k,
            );
            RoundedRect::uniform(on, look::CONTROL_CORNER_RADIUS)
        };
        let brush = session.create_solid_brush(c.accent)?;
        let columns = wheel.columns();
        // The bar of the chosen items, over all columns.
        let (first, last) = (places.item(0, 0), places.item(columns.len() - 1, 0));
        session.fill_rounded_rect(&inner(rect([first[0], first[1], last[2], last[3]])), &brush);
        for (i, column) in columns.iter().enumerate() {
            let room = rect(places.column(i));
            let (count, at, round) = wheel.span(*column);
            {
                let _clip = pecofence_platform::d2d::push_axis_aligned_clip(
                    session.raw(),
                    room.left,
                    room.top,
                    room.right,
                    room.bottom,
                );
                for from_chosen in -5..=5 {
                    let index = match round {
                        true => (at + from_chosen).rem_euclid(count),
                        false => at + from_chosen,
                    };
                    if !(0..count).contains(&index) {
                        continue;
                    }
                    let r = rect(places.item(i, from_chosen));
                    let part = TimePart::Item(i, from_chosen);
                    if from_chosen != 0 && (hover == part || pressed == part) {
                        brush.set_color(if pressed == part { c.held } else { c.over });
                        session.fill_rounded_rect(&inner(r), &brush);
                    }
                    let label = match column {
                        Column::Hour => wheel.shows(*column, index).to_string(),
                        Column::Minute => format!("{index:02}"),
                        Column::Period if index == 0 => region.am.clone(),
                        Column::Period => region.pm.clone(),
                    };
                    brush.set_color(if from_chosen == 0 { c.on_accent } else { c.ink });
                    self.draw_centred(session, &label, &text.body, r, &brush)?;
                }
            }
            // The column under the pointer has an arrow button at each end, on the ground.
            let on_column = matches!(hover, TimePart::Item(c, _) | TimePart::Up(c) | TimePart::Down(c) if c == i);
            if on_column {
                let ends = [
                    (TimePart::Up(i), room.top, "\u{EDDB}"),
                    (
                        TimePart::Down(i),
                        room.bottom - look::LOOPING_SELECTOR_UP_DOWN_BUTTON_HEIGHT * k,
                        "\u{EDDC}",
                    ),
                ];
                for (part, top, glyph) in ends {
                    let r = Rect::from_xywh(
                        room.left,
                        top,
                        room.width(),
                        look::LOOPING_SELECTOR_UP_DOWN_BUTTON_HEIGHT * k,
                    );
                    brush.set_color(c.ground);
                    session.fill_rect(&r, &brush);
                    brush.set_color(if hover == part { c.ink } else { c.second });
                    self.draw_centred(session, glyph, &text.arrow, r, &brush)?;
                }
            }
            // The column the keys stand on.
            if wheel.keys && wheel.column == i {
                brush.set_color(c.ink);
                let ring = Rect::from_xywh(
                    room.left + 1.0,
                    room.top + 1.0,
                    room.width() - 2.0,
                    room.height() - 2.0,
                );
                session.draw_rounded_rect(
                    &RoundedRect::uniform(ring, look::CONTROL_CORNER_RADIUS),
                    &brush,
                    2.0,
                );
            }
            if i > 0 {
                brush.set_color(c.line);
                session.fill_rect(
                    &Rect::from_xywh(room.left - px.hair(), room.top, px.hair(), room.height()),
                    &brush,
                );
            }
        }
        // The foot row: the tick takes the time, the cross leaves it.
        let foot = rect(places.command(true)).top;
        brush.set_color(c.line);
        session.fill_rect(
            &Rect::from_xywh(margin + k, foot, size.0 - 2.0 * k, px.hair()),
            &brush,
        );
        for (accept, part, glyph) in [
            (true, TimePart::Accept, "\u{E8FB}"),
            (false, TimePart::Dismiss, "\u{E711}"),
        ] {
            let r = rect(places.command(accept));
            if hover == part || pressed == part {
                brush.set_color(if pressed == part { c.held } else { c.over });
                session.fill_rounded_rect(&inner(r), &brush);
            }
            brush.set_color(c.ink);
            self.draw_centred(session, glyph, &text.command, r, &brush)?;
        }
        Ok(())
    }
}
