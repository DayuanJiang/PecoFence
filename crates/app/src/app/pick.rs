//! The flyout of a light plugin's `date` or `time` input as the App opens it: the model
//! (`pecofence_plugin_host::pick`) fed with what its window hears, and its picture drawn with
//! the fence's own render stack, text and colours. It runs in the popup loop of
//! `pecofence_platform::flyout` with the App free.

use pecofence_platform::flyout::{self, Input, Left, Popup};
use pecofence_platform::{RECT, datepick, monitors};
use pecofence_plugin_host as host;
use pecofence_plugin_host::pick::{
    Calendar, CalendarPlaces, Column, Done, Part, TimePart, TimePlaces, TimeWheel, WheelSum,
};
use pecofence_render::fence_chrome::{CalendarWords, FenceChrome, PickerText, TOOL_TEXT_SIZES};
use pecofence_render::{Matrix3x2, RenderStack, RenderTarget, Theme};
use std::rc::Rc;
use std::time::Instant;

/// What a fence's flyout is drawn with: its render stack and chrome, its text colours (as a
/// drop-down's list takes them) and its scale.
pub(crate) type Look = (Rc<RenderStack>, Rc<FenceChrome>, Theme, f32);

/// The model and where the pointer is on it and where it was pressed.
enum Kind {
    Date(Calendar, CalendarPlaces, (Part, Part)),
    Time(TimeWheel, TimePlaces, (TimePart, TimePart)),
}

pub(super) struct PickFlyout {
    look: Look,
    text: PickerText,
    region: datepick::Region,
    clear: &'static str,
    kind: Kind,
    /// The window on the screen (px: left, top, width, height): the flyout with `margin` px
    /// of room round it for its shadow.
    bounds: (i32, i32, i32, i32),
    margin: i32,
    target: RenderTarget,
    /// The picture is to be drawn again.
    dirty: bool,
    done: Option<Done>,
    wheel: WheelSum,
    /// When a digit was typed last, and a time column's arrow button that is held with how
    /// often it has stepped.
    typed: Option<Instant>,
    held: Option<(TimePart, u32)>,
}

impl PickFlyout {
    /// The flyout of the date or time input `line` whose field stands at `field` on the
    /// screen: a calendar under the field, or a time's columns with the chosen row over it.
    /// Its sizes follow the fence's text size `text_size` and get smaller where the monitor
    /// has no room for them.
    pub fn open(look: Look, text_size: u8, field: RECT, line: &host::view::Input) -> Option<Self> {
        let scale = look.3;
        let work = monitors::query(monitors::monitor_from_point(field.left, field.top))
            .map_or(field, |m| m.work_area);
        let room = (work.bottom - work.top) as f32 / scale;
        let now = datepick::local_now();
        let region = datepick::region();
        let time = line.kind == "time";
        let mut k = TOOL_TEXT_SIZES[usize::from(text_size.min(3))] / TOOL_TEXT_SIZES[1];
        let kind = match time {
            true => {
                let [hour, minute] = host::view::time_of(&line.value).unwrap_or([now[3], now[4]]);
                let wheel = TimeWheel::open(
                    hour,
                    minute,
                    host::pick::clock_form(&datepick::short_time()),
                );
                let places = TimePlaces {
                    k,
                    columns: wheel.columns().len(),
                    height: (398.0 * k).min(room - 32.0),
                };
                Kind::Time(wheel, places, (TimePart::None, TimePart::None))
            }
            false => {
                let day = |n: Option<f64>| n.and_then(host::view::day_of);
                let value = host::view::date_of(&line.value);
                let today = [now[0], now[1], now[2]];
                let cal = Calendar::open(
                    value,
                    day(line.min),
                    day(line.greatest),
                    today,
                    region.first_day,
                );
                // A calendar taller than the work area: a smaller one.
                while (CalendarPlaces {
                    k,
                    clear: cal.clear,
                })
                .size()
                .1 > room - 32.0
                    && k > 0.5
                {
                    k *= 0.9;
                }
                let places = CalendarPlaces {
                    k,
                    clear: cal.clear,
                };
                Kind::Date(cal, places, (Part::None, Part::None))
            }
        };
        let size = match &kind {
            Kind::Date(_, places, _) => places.size(),
            Kind::Time(_, places, _) => places.size(),
        };
        let px = |dip: f32| (dip * scale).round() as i32;
        let (w, h, margin) = (px(size.0), px(size.1), px(16.0));
        let (x, y) = flyout::place(field, (w, h), time);
        let target = (look.0)
            .create_render_target((w + 2 * margin) as u32, (h + 2 * margin) as u32)
            .ok()?;
        let text = look.1.picker_text(k).ok()?;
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
        Some(Self {
            look,
            text,
            region,
            clear: pecofence_core::i18n::text("清除"),
            kind,
            bounds: (x - margin, y - margin, w + 2 * margin, h + 2 * margin),
            margin,
            target,
            dirty: true,
            done: None,
            wheel: WheelSum::default(),
            typed: None,
            held: None,
        })
    }

    /// Runs the flyout for the fence's window `owner` until it ends: the value for its input
    /// (the empty text: no date), or None when it was left.
    pub fn run(&mut self, owner: pecofence_platform::HWND) -> Option<String> {
        let left: Option<Left> = flyout::run(owner, self.bounds, self);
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

    /// The pointer went to a part or pressed one: the picture follows.
    fn point(&mut self, x: i32, y: i32, press: Option<bool>) -> Option<Done> {
        let (x, y) = self.dips(x, y);
        let mut done = None;
        match &mut self.kind {
            Kind::Date(cal, places, (hover, pressed)) => {
                let part = places.part_at(cal.view, x, y);
                let was = (*hover, *pressed);
                *hover = part;
                match press {
                    Some(true) => *pressed = part,
                    Some(false) => {
                        // A release where the press began is a click.
                        if std::mem::replace(pressed, Part::None) == part {
                            done = cal.click(part);
                            *hover = places.part_at(cal.view, x, y);
                        }
                        self.dirty = true;
                    }
                    None => {}
                }
                self.dirty |= was != (*hover, *pressed);
            }
            Kind::Time(wheel, places, (hover, pressed)) => {
                let part = places.part_at(x, y);
                let was = (*hover, *pressed);
                *hover = part;
                match press {
                    // An arrow button steps at the press and goes on while it is held.
                    Some(true) => {
                        *pressed = part;
                        self.held = match part {
                            TimePart::Up(_) | TimePart::Down(_) => Some((part, 0)),
                            _ => None,
                        };
                        self.dirty |= self.held.is_some();
                    }
                    Some(false) => {
                        self.held = None;
                        if std::mem::replace(pressed, TimePart::None) == part {
                            match part {
                                TimePart::Item(c, from_chosen) => {
                                    wheel.step(wheel.columns()[c], from_chosen);
                                    wheel.column = c;
                                }
                                TimePart::Accept => done = Some(Done::Value(wheel.value())),
                                TimePart::Dismiss => done = Some(Done::Leave),
                                _ => {}
                            }
                        }
                        self.dirty = true;
                    }
                    None => {}
                }
                self.dirty |= was != (*hover, *pressed);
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

    fn draw(&self) -> Option<Vec<u8>> {
        let (_, chrome, theme, scale) = &self.look;
        let (scale, margin) = (*scale, self.margin as f32 / *scale);
        let all = Matrix3x2 {
            m11: scale,
            m12: 0.0,
            m21: 0.0,
            m22: scale,
            m31: 0.0,
            m32: 0.0,
        };
        let drawn = self.target.draw(|s| {
            s.set_transform(&all);
            match &self.kind {
                Kind::Date(cal, places, on) => {
                    let header = match cal.title() {
                        host::pick::Title::Month(y, m) => datepick::year_month_text(y, m),
                        _ => String::new(),
                    };
                    let words = CalendarWords {
                        header: &header,
                        region: &self.region,
                        clear: self.clear,
                    };
                    chrome.draw_calendar(
                        s,
                        theme,
                        scale,
                        &self.text,
                        margin,
                        (cal, places),
                        *on,
                        &words,
                    )
                }
                Kind::Time(wheel, places, on) => chrome.draw_time(
                    s,
                    theme,
                    scale,
                    &self.text,
                    margin,
                    (wheel, places),
                    *on,
                    &self.region,
                ),
            }
        });
        drawn.ok()?;
        self.target.read_pixels().ok()
    }
}

impl Popup for PickFlyout {
    fn input(&mut self, input: Input) -> bool {
        let done = match input {
            Input::Move(x, y) => self.point(x, y, None),
            Input::Down(x, y) => {
                // The shadow's room is outside the flyout.
                let (w, h) = (self.bounds.2 - self.margin, self.bounds.3 - self.margin);
                match x >= self.margin && x < w && y >= self.margin && y < h {
                    true => self.point(x, y, Some(true)),
                    false => Some(Done::Leave),
                }
            }
            Input::Up(x, y) => self.point(x, y, Some(false)),
            Input::Wheel(x, y, delta) => {
                // Away from the user is back: an earlier month, a smaller number.
                let steps = -self.wheel.add(delta);
                let (x, y) = self.dips(x, y);
                match &mut self.kind {
                    Kind::Date(cal, ..) => cal.wheel(steps),
                    Kind::Time(wheel, places, _) => {
                        if let TimePart::Item(c, _) | TimePart::Up(c) | TimePart::Down(c) =
                            places.part_at(x, y)
                        {
                            wheel.step(wheel.columns()[c], steps);
                        }
                    }
                }
                self.dirty |= steps != 0;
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
                    let fresh = self.typed.is_none_or(|t| t.elapsed().as_millis() > 1000);
                    wheel.digit(c, fresh);
                    self.typed = Some(Instant::now());
                    self.dirty = true;
                }
                None
            }
            Input::Tick => {
                self.step_held();
                None
            }
        };
        self.done = done;
        self.done.is_some()
    }

    fn picture(&mut self) -> Option<Vec<u8>> {
        if !std::mem::take(&mut self.dirty) {
            return None;
        }
        let began = Instant::now();
        let picture = self.draw();
        tracing::debug!(
            ms = began.elapsed().as_secs_f32() * 1000.0,
            "flyout frame: its picture drawn again"
        );
        picture
    }

    fn repeat(&self) -> Option<u32> {
        // The first repeat after 400 ms, then every 60.
        self.held
            .map(|(_, steps)| if steps <= 1 { 400 } else { 60 })
    }

    /// The state and, in the window's px, where the steps find the parts: a calendar's
    /// first place and the distance of its places, its header, arrows and clear button; a
    /// time's columns, its middle row and the rows' distance, its tick and cross.
    fn state(&self) -> String {
        let (scale, m) = (self.look.3, self.margin as f32);
        let mid = |p: [f32; 4]| {
            format!(
                "{},{}",
                ((p[0] + p[2]) / 2.0 * scale + m) as i32,
                ((p[1] + p[3]) / 2.0 * scale + m) as i32
            )
        };
        match &self.kind {
            Kind::Date(cal, places, _) => {
                // (Seven days in a row, or four months or years.)
                let across = if cal.view == host::pick::View::Month {
                    7
                } else {
                    4
                };
                let (a, right, down) = (
                    places.cell(cal.view, 0),
                    places.cell(cal.view, 1),
                    places.cell(cal.view, across),
                );
                format!(
                    "kind=date {} cell0={} right={} down={} header={} prev={} next={} clear={}",
                    cal.state(),
                    mid(a),
                    ((right[0] - a[0]) * scale) as i32,
                    ((down[1] - a[1]) * scale) as i32,
                    mid(places.header()),
                    mid(places.arrow(false)),
                    mid(places.arrow(true)),
                    if places.clear {
                        mid(places.clear_button())
                    } else {
                        "-".into()
                    },
                )
            }
            Kind::Time(wheel, places, _) => {
                let names = |c: &Column| match c {
                    Column::Hour => "hour",
                    Column::Minute => "minute",
                    Column::Period => "period",
                };
                let columns: Vec<String> = (wheel.columns().iter().enumerate())
                    .map(|(i, c)| format!("{}@{}", names(c), mid(places.item(i, 0))))
                    .collect();
                format!(
                    "kind=time {} columns={} row={} accept={} dismiss={}",
                    wheel.state(),
                    columns.join(";"),
                    (40.0 * places.k * scale) as i32,
                    mid(places.command(true)),
                    mid(places.command(false)),
                )
            }
        }
    }
}
