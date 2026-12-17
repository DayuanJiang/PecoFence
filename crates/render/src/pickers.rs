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
    Calendar, CalendarPlaces, Column, Part, Place, TimePart, TimePlaces, TimeWheel, View,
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

/// What a calendar says in words: the month's header, the region's names and the clear button.
pub struct CalendarWords<'a> {
    pub header: &'a str,
    pub region: &'a Region,
    pub clear: &'a str,
}

/// What a flyout's picture is drawn with: the fence's theme and scale, the flyout's text, and
/// the room round it for its shadow (DIPs).
pub struct PickerLook<'a> {
    pub theme: &'a Theme,
    pub scale: f32,
    pub text: &'a PickerText,
    pub margin: f32,
}

/// The drawing of one picture: the session with a brush, the colours, and the places moved
/// in by the shadow's room and set on whole pixels.
struct Pen<'a, 's> {
    chrome: &'a FenceChrome,
    session: &'a DrawingSession<'s>,
    brush: Brush,
    px: Px,
    margin: f32,
    k: f32,
    c: Inks,
}

impl Pen<'_, '_> {
    fn rect(&self, p: Place) -> Rect {
        let [l, t, r, b] = p.map(|v| self.px.snap(v + self.margin));
        Rect::from_xywh(l, t, r - l, b - t)
    }

    fn fill(&self, color: ColorF, r: Rect) {
        self.brush.set_color(color);
        let corners = look::CONTROL_CORNER_RADIUS;
        (self.session).fill_rounded_rect(&RoundedRect::uniform(r, corners), &self.brush);
    }

    /// A quiet part's plate while the pointer is on it or it is held.
    fn plate(&self, over: bool, held: bool, r: Rect) {
        if over || held {
            self.fill(if held { self.c.held } else { self.c.over }, r);
        }
    }

    /// A hairline across the flyout at `top` (a place's top edge).
    fn line(&self, top: f32, width: f32) {
        self.brush.set_color(self.c.line);
        let on = Rect::from_xywh(
            self.margin + self.k,
            top,
            width - 2.0 * self.k,
            self.px.hair(),
        );
        self.session.fill_rect(&on, &self.brush);
    }

    /// The keys' mark round a button or a column: 2 in the text's colour, inside its edge.
    fn ring(&self, r: Rect) {
        self.brush.set_color(self.c.ink);
        let on = Rect::from_xywh(r.left + 1.0, r.top + 1.0, r.width() - 2.0, r.height() - 2.0);
        let corners = look::CONTROL_CORNER_RADIUS;
        (self.session).draw_rounded_rect(&RoundedRect::uniform(on, corners), &self.brush, 2.0);
    }

    /// `text` in `ink` in the middle of `r`, or `left` DIPs in from its left edge.
    fn text(&self, text: &str, format: &TextFormat, r: Rect, ink: ColorF) -> Result<()> {
        self.text_at(text, format, r, ink, None)
    }

    fn text_at(
        &self,
        text: &str,
        format: &TextFormat,
        r: Rect,
        ink: ColorF,
        left: Option<f32>,
    ) -> Result<()> {
        let layout = self.chrome.layout_in(text, format, f32::MAX, f32::MAX)?;
        let m = layout.metrics();
        let centred = (r.width() - m.width_including_trailing_whitespace) / 2.0;
        let at = Vector2::new(
            r.left + left.unwrap_or(centred),
            r.top + (r.height() - m.height) / 2.0,
        );
        self.brush.set_color(ink);
        self.session
            .draw_text_layout_color(at, &layout, &self.brush);
        Ok(())
    }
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

    /// The frame of a flyout of `size` alone: the list's ground and shadow. It is drawn once;
    /// what stands in the flyout is drawn over a clear ground each time and laid over it
    /// (the shadow is most of a picture's cost where Windows renders without a graphics card).
    pub fn draw_picker_frame(
        &self,
        session: &DrawingSession<'_>,
        by: &PickerLook<'_>,
        size: (f32, f32),
    ) -> Result<()> {
        self.draw_list_frame(session, by.theme, by.scale, size, by.margin)
    }

    /// The pen for what stands in a flyout, on a clear ground.
    fn picker_pen<'a, 's>(
        &'a self,
        session: &'a DrawingSession<'s>,
        by: &PickerLook<'_>,
    ) -> Result<Pen<'a, 's>> {
        session.clear(ColorF::TRANSPARENT);
        Ok(Pen {
            chrome: self,
            session,
            brush: session.create_solid_brush(by.theme.text_primary)?,
            px: Px::new(by.scale),
            margin: by.margin,
            k: by.text.k,
            c: Inks::of(by.theme),
        })
    }

    /// The calendar of a date input: the header and its arrows, the day names and the 42
    /// days, or the 16 months or years; `on`: the part under the pointer and the part held.
    pub fn draw_calendar(
        &self,
        session: &DrawingSession<'_>,
        by: &PickerLook<'_>,
        (cal, places): (&Calendar, &CalendarPlaces),
        (hover, pressed): (Part, Part),
        words: &CalendarWords<'_>,
    ) -> Result<()> {
        let (text, size) = (by.text, places.size());
        let pen = self.picker_pen(session, by)?;
        let (c, px, k) = (&pen.c, pen.px, pen.k);
        let on = |part: Part| (hover == part, pressed == part);

        // The header: it opens the next view, and is still in the decade view.
        let (header, (from, to)) = (pen.rect(places.header()), cal.scope());
        let (title, ink) = match cal.view {
            View::Month => (words.header.to_string(), c.ink),
            View::Year => (from[0].to_string(), c.ink),
            View::Decade => (format!("{} - {}", from[0], to[0]), c.still),
        };
        if cal.view != View::Decade {
            pen.plate(on(Part::Header).0, on(Part::Header).1, header);
        }
        let inset = look::CALENDAR_VIEW_HEADER_NAVIGATION_BUTTON_PADDING_LEFT * k;
        pen.text_at(&title, &text.strong, header, ink, Some(inset))?;
        for (forward, part, glyph) in [
            (false, Part::Prev, "\u{EDDB}"),
            (true, Part::Next, "\u{EDDC}"),
        ] {
            let (r, can) = (pen.rect(places.arrow(forward)), cal.can_page(forward));
            pen.plate(can && on(part).0, can && on(part).1, r);
            let ink = if can { c.strong } else { c.off };
            pen.text(glyph, &text.arrow, r, ink)?;
        }
        pen.line(px.snap(places.line() + by.margin), size.0);

        for column in 0..if cal.view == View::Month { 7 } else { 0 } {
            let name = &words.region.day_names[(usize::from(cal.first) + column) % 7];
            pen.text(name, &text.names, pen.rect(places.day_name(column)), c.ink)?;
        }
        for (i, cell) in cal.cells().iter().enumerate() {
            let r = pen.rect(places.cell(cal.view, i));
            let middle = Vector2::new((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
            let radius = r.width().min(r.height()) / 2.0;
            let disc = |inset: f32| Ellipse::new(middle, radius - inset, radius - inset);
            let fill = |color: ColorF| {
                pen.brush.set_color(color);
                session.fill_ellipse(&disc(0.0), &pen.brush);
            };
            let round = |color: ColorF, inset: f32, width: f32| {
                pen.brush.set_color(color);
                session.draw_ellipse(&disc(inset + width / 2.0), &pen.brush, width);
            };
            let (over, held) = on(Part::Cell(i));
            let ink = match (cell.today, cell.blocked) {
                // Today: a disc in the accent (fainter under the pointer, held, or where it
                // cannot be chosen), and with the chosen day a ring inside it.
                (true, blocked) => {
                    fill(with_alpha(
                        c.accent,
                        match (blocked || held, over) {
                            (true, _) => look::ACCENT_FILL_COLOR_TERTIARY_OPACITY,
                            (false, true) => look::ACCENT_FILL_COLOR_SECONDARY_OPACITY,
                            _ => 1.0,
                        },
                    ));
                    if cell.chosen {
                        round(c.on_accent, 1.0, px.hair());
                    }
                    c.on_accent
                }
                (false, true) => c.ink,
                (false, false) => {
                    if over || held {
                        fill(if held { c.held } else { c.over });
                    }
                    if cell.chosen {
                        let share = if over {
                            look::ACCENT_FILL_COLOR_SECONDARY_OPACITY
                        } else {
                            1.0
                        };
                        round(with_alpha(c.accent, share), 0.0, px.hair());
                    }
                    match (cell.chosen, held || cell.out) {
                        (true, _) => c.accent,
                        (false, true) => c.second,
                        _ => c.ink,
                    }
                }
            };
            let label = match cal.view {
                View::Year => words.region.months[usize::from(cell.shows - 1)].clone(),
                _ => cell.shows.to_string(),
            };
            pen.text(&label, &text.body, r, ink)?;
            // A day that cannot be chosen: a line through its number, corner to corner of a
            // square 1.25 times the text's size.
            if cell.blocked {
                let half = look::CONTROL_CONTENT_THEME_FONT_SIZE * k / 2.0
                    * look::CALENDAR_VIEW_STRIKETHROUGH_FONT_SIZE_MULTIPLIER;
                let corner = |way: f32| Vector2::new(middle.x + way * half, middle.y + way * half);
                pen.brush.set_color(c.strong);
                session.draw_line(corner(-1.0), corner(1.0), &pen.brush, px.hair());
            }
            // The keys' place: 2 in the text's colour at the disc's edge, 1 of the ground
            // inside it.
            if cell.focus && cal.keys && !cal.on_clear {
                round(c.ink, 0.0, 2.0);
                round(c.ground, 2.0, 1.0);
            }
        }

        // The foot row of an input that has a value: the button that takes it away.
        if places.clear {
            pen.line(px.snap(places.foot() + by.margin), size.0);
            let r = pen.rect(places.clear_button());
            pen.plate(on(Part::Clear).0, on(Part::Clear).1, r);
            if cal.on_clear {
                pen.ring(r);
            }
            pen.text(words.clear, &text.body, r, c.ink)?;
        }
        Ok(())
    }

    /// The columns of a time input: each column's items with the chosen one in the middle on
    /// a bar in the accent, a column's arrow buttons while the pointer is on it, and the tick
    /// and the cross; `on`: the part under the pointer and the part held.
    pub fn draw_time(
        &self,
        session: &DrawingSession<'_>,
        by: &PickerLook<'_>,
        (wheel, places): (&TimeWheel, &TimePlaces),
        (hover, pressed): (TimePart, TimePart),
        region: &Region,
    ) -> Result<()> {
        let (text, size) = (by.text, places.size());
        let pen = self.picker_pen(session, by)?;
        let (c, px, k) = (&pen.c, pen.px, pen.k);
        let on = |part: TimePart| (hover == part, pressed == part);
        // An item's or a button's plate inside its place.
        let [side, up] = look::LOOPING_SELECTOR_ITEM_MARGIN.map(|v| v * k);
        let inner = |r: Rect| {
            Rect::from_xywh(
                r.left + side,
                r.top + up,
                r.width() - 2.0 * side,
                r.height() - 2.0 * up,
            )
        };
        let columns = wheel.columns();
        // The bar of the chosen items, over all columns.
        let (first, last) = (places.item(0, 0), places.item(columns.len() - 1, 0));
        pen.fill(
            c.accent,
            inner(pen.rect([first[0], first[1], last[2], last[3]])),
        );
        for (i, column) in columns.iter().enumerate() {
            let room = pen.rect(places.column(i));
            let (count, at, round) = wheel.span(*column);
            {
                let (raw, [l, t, r, b]) = (
                    session.raw(),
                    [room.left, room.top, room.right, room.bottom],
                );
                let _clip = pecofence_platform::d2d::push_axis_aligned_clip(raw, l, t, r, b);
                for from_chosen in -5..=5 {
                    let index = match round {
                        true => (at + from_chosen).rem_euclid(count),
                        false => at + from_chosen,
                    };
                    if !(0..count).contains(&index) {
                        continue;
                    }
                    let r = pen.rect(places.item(i, from_chosen));
                    let (over, held) = on(TimePart::Item(i, from_chosen));
                    pen.plate(from_chosen != 0 && over, from_chosen != 0 && held, inner(r));
                    let label = match column {
                        Column::Hour => wheel.shows(*column, index).to_string(),
                        Column::Minute => format!("{index:02}"),
                        Column::Period if index == 0 => region.am.clone(),
                        Column::Period => region.pm.clone(),
                    };
                    let ink = if from_chosen == 0 { c.on_accent } else { c.ink };
                    pen.text(&label, &text.body, r, ink)?;
                }
            }
            // The column under the pointer has an arrow button at each end, on the ground.
            let high = look::LOOPING_SELECTOR_UP_DOWN_BUTTON_HEIGHT * k;
            let ends = [
                (TimePart::Up(i), room.top, "\u{EDDB}"),
                (TimePart::Down(i), room.bottom - high, "\u{EDDC}"),
            ];
            let here = matches!(hover, TimePart::Item(c, _) | TimePart::Up(c) | TimePart::Down(c) if c == i);
            for (part, top, glyph) in ends.into_iter().filter(|_| here) {
                let r = Rect::from_xywh(room.left, top, room.width(), high);
                pen.brush.set_color(c.ground);
                session.fill_rect(&r, &pen.brush);
                let ink = if hover == part { c.ink } else { c.second };
                pen.text(glyph, &text.arrow, r, ink)?;
            }
            // The column the keys stand on, and the line between two columns.
            if wheel.keys && wheel.column == i {
                pen.ring(room);
            }
            if i > 0 {
                pen.brush.set_color(c.line);
                let line =
                    Rect::from_xywh(room.left - px.hair(), room.top, px.hair(), room.height());
                session.fill_rect(&line, &pen.brush);
            }
        }
        // The foot row: the tick takes the time, the cross leaves it.
        pen.line(pen.rect(places.command(true)).top, size.0);
        for (accept, part, glyph) in [
            (true, TimePart::Accept, "\u{E8FB}"),
            (false, TimePart::Dismiss, "\u{E711}"),
        ] {
            let r = pen.rect(places.command(accept));
            pen.plate(on(part).0, on(part).1, inner(r));
            pen.text(glyph, &text.command, r, c.ink)?;
        }
        Ok(())
    }
}
