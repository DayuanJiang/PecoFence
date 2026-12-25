//! The flyout of a light plugin's `date` or `time` input as the App opens it: the model
//! (`pecofence_plugin_host::pick`) fed with what its window hears, and its picture drawn with
//! the fence's own render stack, text and colours. It runs in the popup loop of
//! `pecofence_platform::flyout` with the App free.

use pecofence_platform::flyout::{self, Input, Popup};
use pecofence_platform::{RECT, datepick, monitors, window};
use pecofence_plugin_host as host;
use pecofence_plugin_host::pick::{
    Calendar, CalendarPlaces, Column, Done, Part, TimePart, TimePlaces, TimeWheel, View, WheelSum,
};
use pecofence_render::fence_chrome::{
    CalendarWords, FenceChrome, PickerLook, PickerText, TOOL_TEXT_SIZES,
};
use pecofence_render::{Matrix3x2, RenderStack, RenderTarget, Theme};
use std::rc::Rc;
use std::time::Instant;

/// What a fence's flyout is drawn with: its render stack and chrome, its text colours (as a
/// drop-down's list takes them) and its scale.
pub(crate) type Look = (Rc<RenderStack>, Rc<FenceChrome>, Theme, f32);

/// The model, where its parts stand, and the part under the pointer and the part held.
enum Kind {
    Date(Calendar, CalendarPlaces, (Part, Part)),
    Time(TimeWheel, TimePlaces, (TimePart, TimePart)),
}

pub(super) struct PickFlyout {
    look: Look,
    text: PickerText,
    region: datepick::Region,
    kind: Kind,
    /// The window on the screen (px: left, top, width, height): the flyout with `margin` px
    /// of room round it for its shadow.
    bounds: (i32, i32, i32, i32),
    margin: i32,
    target: RenderTarget,
    /// The picture of the flyout's ground and shadow, drawn once.
    frame: Vec<u8>,
    /// The picture is to be drawn again.
    dirty: bool,
    done: Option<Done>,
    wheel: WheelSum,
    /// Where the button went down, when a digit was typed last, and a time column's arrow
    /// button that is held with how often it has stepped.
    pressed_at: (i32, i32),
    typed: Option<Instant>,
    held: Option<(TimePart, u32)>,
}

impl PickFlyout {
    /// The flyout of the date or time input `line` whose field stands at `field` on the
    /// screen: a calendar under the field, or a time's columns as wide as the field with the
    /// chosen row over it. Its sizes follow the fence's text size `text_size` and get smaller
    /// where the monitor has no room for them.
    pub fn open(look: Look, text_size: u8, field: RECT, line: &host::view::Input) -> Option<Self> {
        let (scale, margin) = (look.3, look.1.list_shadow_room());
        let work = monitors::query(monitors::monitor_from_point(field.left, field.top))
            .map_or(field, |m| m.work_area);
        let room = (work.bottom - work.top) as f32 / scale - 2.0 * margin;
        let (now, region) = (datepick::local_now(), datepick::region());
        let mut k = TOOL_TEXT_SIZES[usize::from(text_size.min(3))] / TOOL_TEXT_SIZES[1];
        let kind = if line.kind == "time" {
            let [hour, minute] = host::view::time_of(&line.value).unwrap_or([now[3], now[4]]);
            let form = host::pick::clock_form(&datepick::short_time());
            let wheel = TimeWheel::open(hour, minute, form);
            let places = TimePlaces {
                k,
                columns: wheel.columns().len(),
                width: ((field.right - field.left) as f32 / scale).max(242.0 * k),
                height: (398.0 * k).min(room),
            };
            Kind::Time(wheel, places, (TimePart::None, TimePart::None))
        } else {
            let day = |n: Option<f64>| n.and_then(host::view::day_of);
            let (value, range) = (
                host::view::date_of(&line.value),
                (day(line.min), day(line.greatest)),
            );
            let cal = Calendar::open(value, range, [now[0], now[1], now[2]], region.first_day);
            // A calendar taller than the work area: a smaller one.
            let clear = cal.clear;
            while (CalendarPlaces { k, clear }).size().1 > room && k > 0.5 {
                k *= 0.9;
            }
            Kind::Date(cal, CalendarPlaces { k, clear }, (Part::None, Part::None))
        };
        let px = |dip: f32| (dip * scale).round() as i32;
        // A time's chosen row lies over its field; a calendar stands under its field.
        let (size, anchor) = match &kind {
            Kind::Date(_, places, _) => (places.size(), None),
            Kind::Time(_, places, _) => {
                let row = places.item(0, 0);
                let middle = (px(places.size().0 / 2.0), px((row[1] + row[3]) / 2.0));
                (places.size(), Some(middle))
            }
        };
        let (time, (w, h), margin) = (anchor.is_some(), (px(size.0), px(size.1)), px(margin));
        // (The flyout's window, its shadow's room included, stays in the work area.)
        let (x, y) = flyout::place(field, (w, h), anchor, margin);
        let bounds = (x - margin, y - margin, w + 2 * margin, h + 2 * margin);
        tracing::info!(
            time,
            has_value = !line.value.is_empty(),
            has_min = line.min.is_some(),
            has_max = line.greatest.is_some(),
            first_day = region.first_day,
            scale,
            size_factor = k,
            corner = ?(x, y),
            size = ?(w, h),
            over_field = y < field.bottom,
            "plugin fence: the flyout of its date or time input opens"
        );
        let mut flyout = Self {
            target: look
                .0
                .create_render_target(bounds.2 as u32, bounds.3 as u32)
                .ok()?,
            text: look.1.picker_text(k).ok()?,
            frame: Vec::new(),
            look,
            region,
            kind,
            bounds,
            margin,
            dirty: true,
            done: None,
            wheel: WheelSum::default(),
            pressed_at: (0, 0),
            typed: None,
            held: None,
        };
        flyout.frame = flyout.draw(true)?;
        Some(flyout)
    }

    /// Runs the flyout for the fence's window `owner` until it ends: the value for its input
    /// (the empty text: no date), or None when it was left.
    pub fn run(&mut self, owner: pecofence_platform::HWND) -> Option<String> {
        let left = flyout::run(owner, self.bounds, self);
        let value = match (left, self.done.take()) {
            (None, Some(Done::Value(value))) => Some(value),
            _ => None,
        };
        tracing::info!(
            ?left,
            has_value = value.is_some(),
            cleared = value.as_deref() == Some(""),
            "plugin fence: the flyout of its date or time input closed (why it was left, or with a value)"
        );
        value
    }

    /// A point of the window in the flyout's DIPs.
    fn dips(&self, x: i32, y: i32) -> (f32, f32) {
        let scale = self.look.3;
        (
            (x - self.margin) as f32 / scale,
            (y - self.margin) as f32 / scale,
        )
    }

    /// The pointer at a point: moved there (`press` None), pressed (true) or released
    /// (false). A release where the press began, no farther from it than a drag begins, is
    /// a click; a swipe is none.
    fn point(&mut self, at: (i32, i32), press: Option<bool>) -> Option<Done> {
        let (x, y) = self.dips(at.0, at.1);
        let slop = window::drag_threshold();
        let tap = (at.0 - self.pressed_at.0).abs() <= slop.0
            && (at.1 - self.pressed_at.1).abs() <= slop.1;
        if press == Some(true) {
            self.pressed_at = at;
        }
        // The part under the pointer and the part held follow; true: a click on the part.
        fn track<P: Copy + PartialEq>(
            on: &mut (P, P),
            part: P,
            none: P,
            press: Option<bool>,
        ) -> bool {
            let was = *on;
            on.0 = part;
            match press {
                Some(true) => on.1 = part,
                Some(false) => on.1 = none,
                None => {}
            }
            press == Some(false) && was.1 == part
        }
        let mut done = None;
        let was_held = self.held.take().filter(|_| press.is_none());
        match &mut self.kind {
            Kind::Date(cal, places, on) => {
                let (before, part) = (*on, places.part_at(cal.view, x, y));
                if track(on, part, Part::None, press) && tap {
                    done = cal.click(part);
                    on.0 = places.part_at(cal.view, x, y);
                }
                self.dirty |= before != *on || press == Some(false);
            }
            Kind::Time(wheel, places, on) => {
                let (before, part) = (*on, places.part_at(x, y));
                let click = track(on, part, TimePart::None, press) && tap;
                match (part, press) {
                    // An arrow button steps at the press and goes on while it is held.
                    (TimePart::Up(_) | TimePart::Down(_), Some(true)) => {
                        self.held = Some((part, 0))
                    }
                    (_, None) => self.held = was_held,
                    (TimePart::Item(c, from_chosen), _) if click => {
                        wheel.step(wheel.columns()[c], from_chosen);
                        wheel.column = c;
                    }
                    (TimePart::Accept, _) if click => done = Some(Done::Value(wheel.value())),
                    (TimePart::Dismiss, _) if click => done = Some(Done::Leave),
                    _ => {}
                }
                self.dirty |= before != *on || press == Some(false);
            }
        }
        if matches!(self.held, Some((_, 0))) {
            self.step_held();
        }
        done
    }

    /// The held arrow button of a time column steps once.
    fn step_held(&mut self) {
        if let (Kind::Time(wheel, ..), Some((part, steps))) = (&mut self.kind, &mut self.held) {
            match *part {
                TimePart::Up(c) => wheel.step(wheel.columns()[c], -1),
                TimePart::Down(c) => wheel.step(wheel.columns()[c], 1),
                _ => {}
            }
            *steps += 1;
            self.dirty = true;
        }
    }

    /// The flyout's frame alone (`frame`), or what stands in it on a clear ground.
    fn draw(&self, frame: bool) -> Option<Vec<u8>> {
        let (_, chrome, theme, scale) = &self.look;
        let by = PickerLook {
            theme,
            scale: *scale,
            text: &self.text,
            margin: self.margin as f32 / scale,
        };
        let all = Matrix3x2 {
            m11: *scale,
            m12: 0.0,
            m21: 0.0,
            m22: *scale,
            m31: 0.0,
            m32: 0.0,
        };
        let drawn = self.target.draw(|s| {
            s.set_transform(&all);
            match &self.kind {
                Kind::Date(_, places, _) if frame => {
                    chrome.draw_picker_frame(s, &by, places.size())
                }
                Kind::Time(_, places, _) if frame => {
                    chrome.draw_picker_frame(s, &by, places.size())
                }
                Kind::Date(cal, places, on) => {
                    let [year, month, _] = cal.focus;
                    let words = CalendarWords {
                        header: &datepick::year_month_text(year, month),
                        region: &self.region,
                        clear: pecofence_core::i18n::text("清除"),
                    };
                    chrome.draw_calendar(s, &by, (cal, places), *on, &words)
                }
                Kind::Time(wheel, places, on) => {
                    chrome.draw_time(s, &by, (wheel, places), *on, &self.region)
                }
            }
        });
        drawn.ok()?;
        self.target.read_pixels().ok()
    }
}

impl Popup for PickFlyout {
    fn input(&mut self, input: Input) -> bool {
        let (m, w, h) = (
            self.margin,
            self.bounds.2 - self.margin,
            self.bounds.3 - self.margin,
        );
        self.done = match input {
            Input::Move(x, y) => self.point((x, y), None),
            // The shadow's room is outside the flyout.
            Input::Down(x, y) if x < m || x >= w || y < m || y >= h => Some(Done::Leave),
            Input::Down(x, y) => self.point((x, y), Some(true)),
            Input::Up(x, y) => self.point((x, y), Some(false)),
            Input::Wheel(x, y, delta) => {
                // Away from the user is back: an earlier month, a smaller number.
                let (steps, (x, y)) = (-self.wheel.add(delta), self.dips(x, y));
                self.dirty |= steps != 0;
                match &mut self.kind {
                    Kind::Date(cal, ..) => cal.page(steps),
                    Kind::Time(wheel, places, _) => match places.part_at(x, y) {
                        TimePart::Item(c, _) | TimePart::Up(c) | TimePart::Down(c) => {
                            wheel.step(wheel.columns()[c], steps)
                        }
                        _ => {}
                    },
                }
                None
            }
            Input::Key { vk, ctrl, alt } => {
                self.dirty = true;
                match &mut self.kind {
                    Kind::Date(cal, ..) => cal.key(vk, ctrl),
                    Kind::Time(wheel, ..) => wheel.key(vk, alt),
                }
            }
            Input::Char(c) => {
                if let (Kind::Time(wheel, ..), true) = (&mut self.kind, c.is_ascii_digit()) {
                    wheel.digit(c, self.typed.is_none_or(|t| t.elapsed().as_millis() > 1000));
                    (self.typed, self.dirty) = (Some(Instant::now()), true);
                }
                None
            }
            Input::Tick => {
                self.step_held();
                None
            }
        };
        self.done.is_some()
    }

    fn picture(&mut self) -> Option<Vec<u8>> {
        if !std::mem::take(&mut self.dirty) {
            return None;
        }
        let began = Instant::now();
        let mut picture = self.frame.clone();
        flyout::lay_over(&mut picture, &self.draw(false)?);
        let ms = began.elapsed().as_secs_f32() * 1000.0;
        tracing::debug!(ms, "flyout frame: its picture drawn again");
        Some(picture)
    }

    /// The first repeat of a held arrow button after 400 ms, then every 60.
    fn repeat(&self) -> Option<u32> {
        self.held
            .map(|(_, steps)| if steps <= 1 { 400 } else { 60 })
    }

    /// The state and, in the window's px, where the steps find the parts: a calendar's
    /// first place and the distance of its places, its header, arrows and clear button; a
    /// time's columns, the rows' distance, its tick and cross.
    fn state(&self) -> String {
        let (scale, m) = (self.look.3, self.margin as f32);
        let px = |dip: f32| (dip * scale) as i32;
        let mid = |p: [f32; 4]| {
            format!(
                "{},{}",
                px((p[0] + p[2]) / 2.0) + m as i32,
                px((p[1] + p[3]) / 2.0) + m as i32
            )
        };
        match &self.kind {
            Kind::Date(cal, places, _) => {
                // (Seven days in a row, or four months or years.)
                let across = if cal.view == View::Month { 7 } else { 4 };
                let cell = |i: usize| places.cell(cal.view, i);
                let clear = if places.clear {
                    mid(places.clear_button())
                } else {
                    "-".into()
                };
                format!(
                    "kind=date {} cell0={} right={} down={} header={} prev={} next={} clear={clear}",
                    cal.state(),
                    mid(cell(0)),
                    px(cell(1)[0] - cell(0)[0]),
                    px(cell(across)[1] - cell(0)[1]),
                    mid(places.header()),
                    mid(places.arrow(false)),
                    mid(places.arrow(true)),
                )
            }
            Kind::Time(wheel, places, _) => {
                let name = |c: &Column| format!("{c:?}").to_lowercase();
                let columns: Vec<String> = (wheel.columns().iter().enumerate())
                    .map(|(i, c)| format!("{}@{}", name(c), mid(places.item(i, 0))))
                    .collect();
                format!(
                    "kind=time {} columns={} row={} accept={} dismiss={}",
                    wheel.state(),
                    columns.join(";"),
                    px(40.0 * places.k),
                    mid(places.command(true)),
                    mid(places.command(false)),
                )
            }
        }
    }
}
