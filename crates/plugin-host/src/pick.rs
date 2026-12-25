//! The model of the flyouts of a light plugin's `date` and `time` inputs: what the keys, the
//! pointer and the wheel do, with no window and no drawing. Behaviour after WinUI's
//! CalendarView and TimePicker (microsoft/microsoft-ui-xaml, MIT:
//! dxaml/xcp/dxaml/lib/CalendarView_Partial_Interaction.cpp, CalendarView_Partial.cpp,
//! dxaml/phone/lib/LoopingSelector_Partial.cpp, TimePickerFlyoutPresenter_Partial.cpp); a
//! month added keeps the day or takes the month's last one, as Fluent UI's dateMath.ts
//! (microsoft/fluentui, MIT). Sizes after CalendarView_themeresources.xaml and
//! TimePicker_themeresources.xaml.

/// A day of the Gregorian calendar: year, month, day (they compare in that order).
pub type Day = [u16; 3];

/// The first and the last day a date input takes (`view::date_of`).
pub const FIRST: Day = [1601, 1, 1];
pub const LAST: Day = [9999, 12, 31];

pub fn days_in(year: u16, month: u16) -> u16 {
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    match month {
        4 | 6 | 9 | 11 => 30,
        2 => 28 + u16::from(leap),
        _ => 31,
    }
}

/// The days from 1970-01-01 to `d`, and the day of such a number.
fn number(d: Day) -> i32 {
    let (y, m, day) = (i32::from(d[0]), i32::from(d[1]), i32::from(d[2]));
    let y = if m <= 2 { y - 1 } else { y };
    let (era, in_era) = (y.div_euclid(400), y.rem_euclid(400));
    let in_year = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day - 1;
    era * 146_097 + in_era * 365 + in_era / 4 - in_era / 100 + in_year - 719_468
}

fn of_number(n: i32) -> Day {
    let z = n + 719_468;
    let (era, in_era) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let y = (in_era - in_era / 1460 + in_era / 36_524 - in_era / 146_096) / 365;
    let in_year = in_era - (365 * y + y / 4 - y / 100);
    let mp = (5 * in_year + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + era * 400 + i32::from(m <= 2);
    [
        year as u16,
        m as u16,
        (in_year - (153 * mp + 2) / 5 + 1) as u16,
    ]
}

/// The day of the week as Windows numbers it for a region's first day: 0 is Monday, 6 Sunday.
pub fn weekday(d: Day) -> u16 {
    (number(d) + 3).rem_euclid(7) as u16
}

/// `d` moved by `months`: the same day, or the month's last one where it has no such day;
/// never out of the calendar.
pub fn add_months(d: Day, months: i32) -> Day {
    let at = i32::from(d[0]) * 12 + i32::from(d[1]) - 1 + months;
    let at = at.clamp(i32::from(FIRST[0]) * 12, i32::from(LAST[0]) * 12 + 11);
    let (year, month) = ((at / 12) as u16, (at % 12) as u16 + 1);
    [year, month, d[2].min(days_in(year, month))]
}

/// HTML's `YYYY-MM-DD` of a day.
pub fn day_text(d: Day) -> String {
    format!("{:04}-{:02}-{:02}", d[0], d[1], d[2])
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum View {
    Month,
    Year,
    Decade,
}

/// A part of the calendar the pointer can be on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Header,
    Prev,
    Next,
    Cell(usize),
    Clear,
    None,
}

/// How a flyout ends: with a value for its input, or left.
#[derive(Clone, Debug, PartialEq)]
pub enum Done {
    Value(String),
    Leave,
}

/// One place of the grid: its first day, the number it shows (a day, a month, a year), and
/// its states: of a neighbouring month, year or decade; today's; the chosen day; one that
/// cannot be chosen (outside `min` and `max`); the keys' place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub day: Day,
    pub shows: u16,
    pub out: bool,
    pub today: bool,
    pub chosen: bool,
    pub blocked: bool,
    pub focus: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Calendar {
    pub view: View,
    /// The keys' day. Its month, year or decade is the one shown.
    pub focus: Day,
    pub chosen: Option<Day>,
    pub today: Day,
    pub min: Day,
    pub max: Day,
    /// The week's first day, 0 for Monday.
    pub first: u16,
    /// The input has a value: the flyout has a button that takes it away, and the keys
    /// stand on it (Tab).
    pub clear: bool,
    pub on_clear: bool,
    /// The keys moved last: their place is marked.
    pub keys: bool,
}

impl Calendar {
    /// The calendar as it opens for an input with `value`: on the value's month, without a
    /// value on today's; outside `min` and `max` on the nearest day that can be chosen. A
    /// `max` before `min` counts as `min` (our rule, as a number's span).
    pub fn open(
        value: Option<Day>,
        range: (Option<Day>, Option<Day>),
        today: Day,
        first: u16,
    ) -> Self {
        let min = range.0.unwrap_or(FIRST).clamp(FIRST, LAST);
        let max = range.1.unwrap_or(LAST).clamp(min, LAST);
        Self {
            view: View::Month,
            focus: value.unwrap_or(today).clamp(min, max),
            chosen: value,
            today,
            min,
            max,
            first: first % 7,
            clear: value.is_some(),
            on_clear: false,
            keys: false,
        }
    }

    /// The first and the last day of what is shown: a month, a year, a decade.
    pub fn scope(&self) -> (Day, Day) {
        let [y, m, _] = self.focus;
        match self.view {
            View::Month => ([y, m, 1], [y, m, days_in(y, m)]),
            View::Year => ([y, 1, 1], [y, 12, 31]),
            View::Decade => ([y - y % 10, 1, 1], [(y - y % 10 + 9).min(LAST[0]), 12, 31]),
        }
    }

    /// Whether a day that can be chosen lies before (after) what is shown: else the arrow
    /// is off.
    pub fn can_page(&self, forward: bool) -> bool {
        let (from, to) = self.scope();
        if forward {
            self.max > to
        } else {
            self.min < from
        }
    }

    /// One focus rule for every move: the target day, brought into `min` and `max`.
    fn go(&mut self, to: Day) {
        self.focus = to.clamp(self.min, self.max);
        self.on_clear = false;
    }

    /// The keys' day in another month: the same day, or the month's last.
    fn at(&self, year: u16, month: u16) -> Day {
        [year, month, self.focus[2].min(days_in(year, month))]
    }

    /// The keys' day a month, a year or a decade back or on, by the view.
    fn paged(&self, pages: i32) -> Day {
        let months = match self.view {
            View::Month => 1,
            View::Year => 12,
            View::Decade => 120,
        };
        add_months(self.focus, pages * months)
    }

    /// The arrows and the wheel: what is shown goes back or on.
    pub fn page(&mut self, pages: i32) {
        self.go(self.paged(pages));
    }

    /// The grid: 42 days from the week's first day on or before the first of the month; in
    /// the year view the twelve months and four of the next year; in the decade view ten
    /// years and six of the next decade (our layout: WinUI's panel starts at its first year).
    pub fn cells(&self) -> Vec<Cell> {
        let [fy, fm, _] = self.focus;
        // A place stands for the days from `day` to `last`.
        let cell = |day: Day, last: Day, shows: u16, out: bool| Cell {
            day,
            shows,
            out,
            today: (day..=last).contains(&self.today),
            chosen: self.view == View::Month && Some(day) == self.chosen,
            blocked: last < self.min || day > self.max,
            focus: (day..=last).contains(&self.focus),
        };
        let first = number([fy, fm, 1]) - i32::from((weekday([fy, fm, 1]) + 7 - self.first) % 7);
        let place = |i: u16| match self.view {
            View::Month => {
                let day = of_number(first + i32::from(i));
                cell(day, day, day[2], (day[0], day[1]) != (fy, fm))
            }
            View::Year => {
                let (y, m) = (fy + i / 12, i % 12 + 1);
                cell([y, m, 1], [y, m, days_in(y, m)], m, i >= 12)
            }
            View::Decade => cell(
                [fy - fy % 10 + i, 1, 1],
                [fy - fy % 10 + i, 12, 31],
                fy - fy % 10 + i,
                i >= 10,
            ),
        };
        (0..if self.view == View::Month { 42 } else { 16 })
            .map(place)
            .collect()
    }

    /// A click on `part` (a release where the press began).
    pub fn click(&mut self, part: Part) -> Option<Done> {
        match (part, self.view) {
            (Part::Header, View::Month) => self.view = View::Year,
            (Part::Header, View::Year) => self.view = View::Decade,
            (Part::Prev, _) if self.can_page(false) => self.page(-1),
            (Part::Next, _) if self.can_page(true) => self.page(1),
            (Part::Clear, _) if self.clear => return Some(Done::Value(String::new())),
            (Part::Cell(i), view) => {
                let cell = *self.cells().get(i).filter(|c| !c.blocked)?;
                match view {
                    // The chosen day too: the value is the same and nothing is sent.
                    View::Month => return Some(Done::Value(day_text(cell.day))),
                    // The month or the year changes; the day stays where it exists.
                    View::Year => self.go(self.at(cell.day[0], cell.shows)),
                    View::Decade => self.go(self.at(cell.shows, self.focus[1])),
                }
                self.view = if view == View::Year {
                    View::Month
                } else {
                    View::Year
                };
            }
            _ => {}
        }
        None
    }

    /// A key (its virtual key code) with or without Ctrl.
    pub fn key(&mut self, vk: u32, ctrl: bool) -> Option<Done> {
        let ((from, to), [fy, fm, _]) = (self.scope(), self.focus);
        // A step sideways and a step up or down: days in the month view, else months.
        let by = |days: i32, months: i32| match self.view {
            View::Month => of_number(number(self.focus) + days),
            View::Year => add_months(self.focus, months),
            View::Decade => add_months(self.focus, months * 12),
        };
        // The first (last) day, month or year of what is shown.
        let end = |last: bool| match self.view {
            View::Month => {
                if last {
                    to
                } else {
                    from
                }
            }
            View::Year => self.at(fy, if last { 12 } else { 1 }),
            View::Decade => self.at(if last { to[0] } else { from[0] }, fm),
        };
        let next = match (vk, ctrl, self.view) {
            (0x1B, ..) => return Some(Done::Leave),
            (0x0D | 0x20, ..) if self.on_clear => return self.click(Part::Clear),
            (0x0D | 0x20, ..) => {
                let at = self.cells().iter().position(|c| c.focus)?;
                return self.click(Part::Cell(at));
            }
            (0x26, true, View::Month) | (0x28, true, View::Decade) => Err(View::Year),
            (0x26, true, View::Year) => Err(View::Decade),
            (0x28, true, View::Year) => Err(View::Month),
            (0x09, ..) | (0x26 | 0x28, true, _) => Err(self.view),
            (0x25, ..) => Ok(by(-1, -1)),
            (0x27, ..) => Ok(by(1, 1)),
            (0x26, ..) => Ok(by(-7, -4)),
            (0x28, ..) => Ok(by(7, 4)),
            (0x24, ..) => Ok(end(false)),
            (0x23, ..) => Ok(end(true)),
            (0x21, ..) => Ok(self.paged(-1)),
            (0x22, ..) => Ok(self.paged(1)),
            _ => return None,
        };
        match next {
            // Tab: between the grid and the button that takes the value away.
            _ if vk == 0x09 => self.on_clear = self.clear && !self.on_clear,
            Ok(day) => self.go(day),
            Err(view) => self.view = view,
        }
        self.keys = true;
        None
    }

    /// The state in one line, for the test script's dump.
    pub fn state(&self) -> String {
        format!(
            "view={:?} from={} focus={} chosen={} today={} keys={} on_clear={} back={} on={}",
            self.view,
            day_text(self.cells()[0].day),
            day_text(self.focus),
            self.chosen.map_or("-".into(), day_text),
            day_text(self.today),
            self.keys,
            self.on_clear,
            self.can_page(false),
            self.can_page(true),
        )
    }
}

/// Wheel deltas summed to whole notches of 120 (a precision touchpad sends parts of one).
#[derive(Default)]
pub struct WheelSum(i32);

impl WheelSum {
    pub fn add(&mut self, delta: i32) -> i32 {
        self.0 += delta;
        let steps = self.0 / 120;
        self.0 -= steps * 120;
        steps
    }
}

/// Whether a region's short time pattern (`h:mm tt`, `H:mm`, `tt h:mm`) has a clock of twelve
/// hours, and whether AM and PM stand before the hour. Text in single quotes is not read.
pub fn clock_form(pattern: &str) -> (bool, bool) {
    let mut quoted = false;
    let (mut hour, mut period) = (None, None);
    for (i, c) in pattern.char_indices() {
        match c {
            '\'' => quoted = !quoted,
            'h' | 'H' if !quoted && hour.is_none() => hour = Some((i, c == 'h')),
            't' if !quoted && period.is_none() => period = Some(i),
            _ => {}
        }
    }
    let twelve = hour.is_some_and(|h| h.1);
    (
        twelve,
        twelve && period.zip(hour).is_some_and(|(p, h)| p < h.0),
    )
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Column {
    Hour,
    Minute,
    Period,
}

/// The time flyout: an hour and a minute, the clock's form, and the column the keys stand on.
#[derive(Clone, Debug, PartialEq)]
pub struct TimeWheel {
    pub hour: u16,
    pub minute: u16,
    pub twelve: bool,
    pub period_first: bool,
    pub column: usize,
    pub keys: bool,
    /// The digits typed one after the other so far.
    typed: String,
}

impl TimeWheel {
    pub fn open(hour: u16, minute: u16, (twelve, period_first): (bool, bool)) -> Self {
        Self {
            hour: hour % 24,
            minute: minute % 60,
            twelve,
            period_first: twelve && period_first,
            column: usize::from(twelve && period_first),
            keys: false,
            typed: String::new(),
        }
    }

    /// The columns from left to right.
    pub fn columns(&self) -> Vec<Column> {
        match (self.twelve, self.period_first) {
            (false, _) => vec![Column::Hour, Column::Minute],
            (true, false) => vec![Column::Hour, Column::Minute, Column::Period],
            (true, true) => vec![Column::Period, Column::Hour, Column::Minute],
        }
    }

    /// How many items `column` has, which one is chosen, and whether it goes round.
    pub fn span(&self, column: Column) -> (i32, i32, bool) {
        match (column, self.twelve) {
            (Column::Hour, false) => (24, i32::from(self.hour), true),
            (Column::Hour, true) => (12, i32::from(self.hour % 12), true),
            (Column::Minute, _) => (60, i32::from(self.minute), true),
            (Column::Period, _) => (2, i32::from(self.hour / 12), false),
        }
    }

    /// The number item `index` of `column` shows: an hour of twelve begins with 12.
    pub fn shows(&self, column: Column, index: i32) -> u16 {
        match (column, self.twelve, index) {
            (Column::Hour, true, 0) => 12,
            _ => index as u16,
        }
    }

    /// The item `steps` after the chosen one of `column` becomes the chosen one: an hour and
    /// a minute go round, AM and PM stop at their ends, and the other columns stay.
    pub fn step(&mut self, column: Column, steps: i32) {
        let (count, at, round) = self.span(column);
        let to = match round {
            true => (at + steps).rem_euclid(count),
            false => (at + steps).clamp(0, count - 1),
        } as u16;
        match (column, self.twelve) {
            (Column::Hour, false) => self.hour = to,
            (Column::Hour, true) => self.hour = self.hour / 12 * 12 + to,
            (Column::Minute, _) => self.minute = to,
            (Column::Period, _) => self.hour = self.hour % 12 + 12 * to,
        }
    }

    /// A typed digit goes to the item that begins with what was typed in the keys' column
    /// (`fresh`: the digit before it is more than a second old and does not count).
    pub fn digit(&mut self, digit: char, fresh: bool) {
        let column = self.columns()[self.column];
        if fresh {
            self.typed.clear();
        }
        self.typed.push(digit);
        let (count, at, _) = self.span(column);
        let text = |me: &Self, i: i32| match column {
            Column::Minute => format!("{:02}", me.shows(column, i)),
            _ => me.shows(column, i).to_string(),
        };
        // The item that reads as typed, else the first that begins with it (3 is 30 among
        // the minutes), else the one of that number (7 is 07); a digit that fits none starts
        // anew.
        let find = |me: &Self, typed: &str| {
            let items = || (0..count).map(|i| (i, text(me, i)));
            let number = typed.parse::<u16>().ok();
            (items().find(|t| t.1 == typed))
                .or_else(|| items().find(|t| t.1.starts_with(typed)))
                .or_else(|| items().find(|t| Some(me.shows(column, t.0)) == number))
                .map(|t| t.0)
        };
        let hit = find(self, &self.typed).or_else(|| {
            self.typed = digit.to_string();
            find(self, &self.typed)
        });
        if let (Some(to), true) = (hit, column != Column::Period) {
            self.step(column, to - at);
            self.keys = true;
        }
    }

    pub fn value(&self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }

    /// A key with or without Alt.
    pub fn key(&mut self, vk: u32, alt: bool) -> Option<Done> {
        let column = self.columns()[self.column];
        let (count, at, _) = self.span(column);
        match vk {
            0x1B => return Some(Done::Leave),
            0x0D | 0x20 => return Some(Done::Value(self.value())),
            0x26 | 0x28 if alt => return Some(Done::Value(self.value())),
            0x26 => self.step(column, -1),
            0x28 => self.step(column, 1),
            // Half of the rows in sight.
            0x21 => self.step(column, -4),
            0x22 => self.step(column, 4),
            0x24 => self.step(column, -at),
            0x23 => self.step(column, count - 1 - at),
            0x25 => self.column = self.column.saturating_sub(1),
            0x27 => self.column = (self.column + 1).min(self.columns().len() - 1),
            _ => return None,
        }
        self.keys = true;
        None
    }

    pub fn state(&self) -> String {
        format!(
            "value={} twelve={} period_first={} column={} keys={}",
            self.value(),
            self.twelve,
            self.period_first,
            self.column,
            self.keys
        )
    }
}

/// Where the calendar's parts stand, in DIPs from the flyout's left top corner, at `k` times
/// the standard text size: [left, top, right, bottom]. A frame of 1, a header row of 48, a
/// line of 1, the day names (42 high, 2 in), the grid (cells of 40, 42 apart, 2 in), and
/// with `clear` a foot row of 41.
#[derive(Clone, Copy, Debug)]
pub struct CalendarPlaces {
    pub k: f32,
    pub clear: bool,
}

pub type Place = [f32; 4];

fn inside(p: Place, x: f32, y: f32) -> bool {
    x >= p[0] && x < p[2] && y >= p[1] && y < p[3]
}

impl CalendarPlaces {
    fn at(&self, p: Place) -> Place {
        p.map(|v| v * self.k)
    }

    pub fn size(&self) -> (f32, f32) {
        (
            300.0 * self.k,
            (if self.clear { 392.0 } else { 351.0 }) * self.k,
        )
    }

    pub fn header(&self) -> Place {
        self.at([8.0, 7.0, 216.0, 42.0])
    }

    pub fn arrow(&self, forward: bool) -> Place {
        let left = if forward { 260.0 } else { 222.0 };
        self.at([left, 7.0, left + 32.0, 42.0])
    }

    /// The line under the header (its top; it is a hairline).
    pub fn line(&self) -> f32 {
        49.0 * self.k
    }

    pub fn day_name(&self, column: usize) -> Place {
        let left = 3.0 + 42.0 * column as f32;
        self.at([left, 52.0, left + 42.0, 94.0])
    }

    /// The disc of place `i`: of the 7 by 6 days, or of the 4 by 4 months or years, which
    /// share the room of the day names and the days.
    pub fn cell(&self, view: View, i: usize) -> Place {
        match view {
            View::Month => {
                let (left, top) = (4.0 + 42.0 * (i % 7) as f32, 97.0 + 42.0 * (i / 7) as f32);
                self.at([left, top, left + 40.0, top + 40.0])
            }
            _ => {
                let (w, h) = (294.0 / 4.0, 296.0 / 4.0);
                let side = YEAR_DISC;
                let left = 3.0 + w * (i % 4) as f32 + (w - side) / 2.0;
                let top = 52.0 + h * (i / 4) as f32 + (h - side) / 2.0;
                self.at([left, top, left + side, top + side])
            }
        }
    }

    /// The foot row (its top is a hairline) and the button in it.
    pub fn foot(&self) -> f32 {
        350.0 * self.k
    }

    pub fn clear_button(&self) -> Place {
        self.at([5.0, 355.0, 295.0, 387.0])
    }

    /// The part at a point. A disc's box counts as the disc.
    pub fn part_at(&self, view: View, x: f32, y: f32) -> Part {
        let count = if view == View::Month { 42 } else { 16 };
        if inside(self.header(), x, y) {
            Part::Header
        } else if inside(self.arrow(false), x, y) {
            Part::Prev
        } else if inside(self.arrow(true), x, y) {
            Part::Next
        } else if self.clear && inside(self.clear_button(), x, y) {
            Part::Clear
        } else {
            (0..count)
                .find(|i| inside(self.cell(view, *i), x, y))
                .map_or(Part::None, Part::Cell)
        }
    }
}

/// How wide the disc of a month or a year is in the year and decade views (measured on
/// Windows' own calendar: 96 px at 150 %).
pub const YEAR_DISC: f32 = 64.0;

/// A part of the time flyout: an item of a column (its place from the chosen one, which is
/// 0), a column's arrow buttons, the tick and the cross.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TimePart {
    Item(usize, i32),
    Up(usize),
    Down(usize),
    Accept,
    Dismiss,
    None,
}

/// Where the time flyout's parts stand: `width` wide (its field's width, at least 242) and
/// `height` tall (398 where there is room), both already at `k`; a frame of 1, columns with
/// a line of 1 between them, items of 40 with the chosen one in the middle, arrow buttons of
/// 34 at a column's ends, and a row of 41 for the tick and the cross.
#[derive(Clone, Copy, Debug)]
pub struct TimePlaces {
    pub k: f32,
    pub columns: usize,
    pub width: f32,
    pub height: f32,
}

impl TimePlaces {
    pub fn size(&self) -> (f32, f32) {
        (self.width, self.height)
    }

    /// The room of column `c`'s items.
    pub fn column(&self, c: usize) -> Place {
        let n = self.columns as f32;
        let w = (self.width - (n + 1.0) * self.k) / n;
        let left = self.k + (w + self.k) * c as f32;
        [left, self.k, left + w, self.height - 42.0 * self.k]
    }

    /// The item `from_chosen` places under the chosen one of column `c`.
    pub fn item(&self, c: usize, from_chosen: i32) -> Place {
        let [left, top, right, bottom] = self.column(c);
        let middle = (top + bottom) / 2.0 + 40.0 * self.k * from_chosen as f32;
        [left, middle - 20.0 * self.k, right, middle + 20.0 * self.k]
    }

    /// The tick's (true) and the cross's half of the foot row.
    pub fn command(&self, accept: bool) -> Place {
        let (w, top) = (self.width, self.height - 41.0 * self.k);
        match accept {
            true => [self.k, top, w / 2.0, self.height - self.k],
            false => [w / 2.0, top, w - self.k, self.height - self.k],
        }
    }

    /// The part at a point: the ends of a column are its arrow buttons.
    pub fn part_at(&self, x: f32, y: f32) -> TimePart {
        let column = (0..self.columns).find(|c| inside(self.column(*c), x, y));
        match column.map(|c| (c, self.column(c))) {
            _ if inside(self.command(true), x, y) => TimePart::Accept,
            _ if inside(self.command(false), x, y) => TimePart::Dismiss,
            None => TimePart::None,
            Some((c, [_, top, ..])) if y < top + 34.0 * self.k => TimePart::Up(c),
            Some((c, [.., bottom])) if y >= bottom - 34.0 * self.k => TimePart::Down(c),
            Some((c, [_, top, _, bottom])) => TimePart::Item(
                c,
                ((y - (top + bottom) / 2.0) / (40.0 * self.k)).round() as i32,
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cal(value: Option<Day>, min: Option<Day>, max: Option<Day>) -> Calendar {
        Calendar::open(value, (min, max), [2026, 12, 17], 6)
    }

    #[test]
    fn days_and_weekdays_of_known_dates() {
        // 0 is Monday, as Windows numbers a region's first day (LOCALE_IFIRSTDAYOFWEEK).
        assert_eq!(weekday([1601, 1, 1]), 0);
        assert_eq!(weekday([2000, 2, 29]), 1);
        assert_eq!(weekday([2026, 12, 17]), 3);
        assert_eq!(weekday([9999, 12, 31]), 4);
        assert_eq!(weekday([1970, 1, 1]), 3);
        let feb = |y| days_in(y, 2);
        assert_eq!(
            (feb(1900), feb(2000), feb(2024), feb(2100)),
            (28, 29, 29, 28)
        );
        for day in [FIRST, [1900, 2, 28], [2000, 2, 29], [2026, 12, 17], LAST] {
            assert_eq!(of_number(number(day)), day);
        }
        assert_eq!(of_number(number([2026, 12, 31]) + 1), [2027, 1, 1]);
        assert_eq!(of_number(number([2024, 3, 1]) - 1), [2024, 2, 29]);
    }

    #[test]
    fn a_month_added_keeps_the_day_or_takes_the_months_last() {
        assert_eq!(add_months([2026, 1, 31], 1), [2026, 2, 28]);
        assert_eq!(add_months([2024, 1, 31], 1), [2024, 2, 29]);
        assert_eq!(add_months([2026, 3, 31], -1), [2026, 2, 28]);
        assert_eq!(add_months([2026, 12, 17], 1), [2027, 1, 17]);
        assert_eq!(add_months([2026, 1, 17], -1), [2025, 12, 17]);
        assert_eq!(add_months([2024, 2, 29], 12), [2025, 2, 28]);
        // Never out of the calendar.
        assert_eq!(add_months([1601, 1, 15], -1), [1601, 1, 15]);
        assert_eq!(add_months([9999, 12, 15], 120), [9999, 12, 15]);
    }

    #[test]
    fn the_month_grid_holds_the_whole_month_from_the_weeks_first_day() {
        // Every month of two years, Monday first and Sunday first.
        for first in [0, 6] {
            for month in 0..24 {
                let c = Calendar::open(
                    Some(add_months([2026, 1, 1], month)),
                    (None, None),
                    [2026, 12, 17],
                    first,
                );
                let cells = c.cells();
                assert_eq!(cells.len(), 42);
                assert_eq!(weekday(cells[0].day), first);
                let own = cells.iter().filter(|c| !c.out).count();
                assert_eq!(own, usize::from(days_in(c.focus[0], c.focus[1])));
                assert!(
                    cells.iter().take(7).any(|c| !c.out),
                    "the first row has a day of the month"
                );
            }
        }
        // December 2026 begins on a Tuesday.
        let monday = Calendar::open(Some([2026, 12, 24]), (None, None), [2026, 12, 17], 0);
        assert_eq!(monday.cells()[0].day, [2026, 11, 30]);
        let sunday = cal(Some([2026, 12, 24]), None, None);
        assert_eq!(sunday.cells()[0].day, [2026, 11, 29]);
        let marks = |c: &Calendar, day: Day| *c.cells().iter().find(|x| x.day == day).unwrap();
        assert!(marks(&sunday, [2026, 12, 17]).today && marks(&sunday, [2026, 12, 24]).chosen);
        assert!(marks(&sunday, [2026, 12, 24]).focus && marks(&sunday, [2026, 11, 30]).out);
    }

    #[test]
    fn the_first_and_the_last_month_have_places_that_cannot_be_chosen() {
        let mut first = cal(Some([1601, 1, 20]), None, None);
        let cells = first.cells();
        assert_eq!(cells[0].day, [1600, 12, 31]);
        assert!(cells[0].blocked && !cells[1].blocked);
        assert_eq!(first.click(Part::Cell(0)), None);
        assert!(!first.can_page(false) && first.can_page(true));
        first.key(0x21, false);
        assert_eq!(first.focus, [1601, 1, 20]);
        let mut last = cal(Some([9999, 12, 20]), None, None);
        let cells = last.cells();
        assert_eq!(cells[41].day, [10000, 1, 8]);
        assert!(cells[41].blocked && !cells.iter().any(|c| c.day == LAST && c.blocked));
        assert!(last.can_page(false) && !last.can_page(true));
        last.key(0x23, false);
        last.key(0x27, false);
        assert_eq!(last.focus, LAST);
        last.view = View::Decade;
        assert!(last.cells()[10].blocked && last.scope() == ([9990, 1, 1], [9999, 12, 31]));
    }

    #[test]
    fn the_keys_of_the_month_view() {
        let keys = |from: Day, vk: u32| {
            let mut c = cal(Some(from), None, None);
            assert_eq!(c.key(vk, false), None);
            assert!(c.keys);
            c.focus
        };
        assert_eq!(keys([2026, 12, 24], 0x25), [2026, 12, 23]);
        assert_eq!(keys([2026, 12, 24], 0x27), [2026, 12, 25]);
        assert_eq!(keys([2026, 12, 24], 0x26), [2026, 12, 17]);
        assert_eq!(keys([2026, 12, 24], 0x28), [2026, 12, 31]);
        // Into the neighbouring month, which is then the one shown.
        assert_eq!(keys([2026, 12, 31], 0x27), [2027, 1, 1]);
        assert_eq!(keys([2026, 12, 1], 0x25), [2026, 11, 30]);
        assert_eq!(keys([2026, 12, 28], 0x28), [2027, 1, 4]);
        assert_eq!(keys([2026, 12, 24], 0x24), [2026, 12, 1]);
        assert_eq!(keys([2026, 12, 24], 0x23), [2026, 12, 31]);
        assert_eq!(keys([2026, 3, 31], 0x21), [2026, 2, 28]);
        assert_eq!(keys([2026, 1, 31], 0x22), [2026, 2, 28]);
        assert_eq!(keys([2026, 12, 24], 0x22), [2027, 1, 24]);
        let mut c = cal(Some([2026, 12, 31]), None, None);
        c.key(0x27, false);
        assert_eq!(c.scope(), ([2027, 1, 1], [2027, 1, 31]));
    }

    #[test]
    fn the_views_by_the_header_by_ctrl_and_by_a_choice() {
        let mut c = cal(Some([2026, 12, 24]), None, None);
        c.click(Part::Header);
        assert_eq!(
            (c.view, c.scope()),
            (View::Year, ([2026, 1, 1], [2026, 12, 31]))
        );
        let months = c.cells();
        assert_eq!(months.len(), 16);
        assert!(months[11].focus && months[11].today && !months[11].out);
        assert_eq!((months[12].day, months[12].out), ([2027, 1, 1], true));
        c.click(Part::Header);
        assert_eq!(
            (c.view, c.scope()),
            (View::Decade, ([2020, 1, 1], [2029, 12, 31]))
        );
        let years = c.cells();
        assert!(years[6].focus && years[6].today && years[10].out && years[10].shows == 2030);
        // The header does nothing more in the decade view.
        c.click(Part::Header);
        assert_eq!(c.view, View::Decade);
        // A year, then a month: the day stays.
        assert_eq!(c.click(Part::Cell(8)), None);
        assert_eq!((c.view, c.focus), (View::Year, [2028, 12, 24]));
        assert_eq!(c.click(Part::Cell(1)), None);
        assert_eq!((c.view, c.focus), (View::Month, [2028, 2, 24]));
        c.key(0x26, true);
        c.key(0x26, true);
        c.key(0x26, true);
        assert_eq!(c.view, View::Decade);
        c.key(0x28, true);
        assert_eq!(c.view, View::Year);
        c.key(0x28, true);
        c.key(0x28, true);
        assert_eq!(c.view, View::Month);
    }

    #[test]
    fn the_keys_of_the_year_and_the_decade_views() {
        let mut c = cal(Some([2026, 6, 15]), None, None);
        c.view = View::Year;
        let mut go = |vk: u32| {
            c.key(vk, false);
            c.focus
        };
        assert_eq!(go(0x27), [2026, 7, 15]);
        assert_eq!(go(0x28), [2026, 11, 15]);
        assert_eq!(go(0x28), [2027, 3, 15]);
        assert_eq!(go(0x26), [2026, 11, 15]);
        assert_eq!(go(0x24), [2026, 1, 15]);
        assert_eq!(go(0x25), [2025, 12, 15]);
        assert_eq!(go(0x23), [2025, 12, 15]);
        assert_eq!(go(0x22), [2026, 12, 15]);
        assert_eq!(go(0x21), [2025, 12, 15]);
        c.view = View::Decade;
        let mut go = |vk: u32| {
            c.key(vk, false);
            c.focus
        };
        assert_eq!(go(0x27), [2026, 12, 15]);
        assert_eq!(go(0x28), [2030, 12, 15]);
        assert_eq!(go(0x24), [2030, 12, 15]);
        assert_eq!(go(0x23), [2039, 12, 15]);
        assert_eq!(go(0x21), [2029, 12, 15]);
        assert_eq!(go(0x22), [2039, 12, 15]);
        // Enter on a year, then on a month.
        assert_eq!(c.key(0x0D, false), None);
        assert_eq!(c.view, View::Year);
        assert_eq!(c.key(0x20, false), None);
        assert_eq!((c.view, c.focus), (View::Month, [2039, 12, 15]));
    }

    #[test]
    fn the_29th_of_february_through_the_year_and_the_decade_views() {
        let mut c = cal(Some([2024, 2, 29]), None, None);
        c.view = View::Decade;
        c.click(Part::Cell(5));
        assert_eq!((c.view, c.focus), (View::Year, [2025, 2, 28]));
        let mut c = cal(Some([2024, 2, 29]), None, None);
        c.view = View::Year;
        c.key(0x22, false);
        assert_eq!(c.focus, [2025, 2, 28]);
        // From a month of 31 days to February in the year view.
        let mut c = cal(Some([2026, 1, 31]), None, None);
        c.view = View::Year;
        c.click(Part::Cell(1));
        assert_eq!((c.view, c.focus), (View::Month, [2026, 2, 28]));
    }

    #[test]
    fn a_range_holds_the_keys_and_the_arrows_and_blocks_its_outside() {
        let mut c = cal(
            Some([2026, 12, 24]),
            Some([2026, 12, 10]),
            Some([2027, 1, 5]),
        );
        assert!(!c.can_page(false) && c.can_page(true));
        for vk in [0x24, 0x21, 0x25, 0x26] {
            c.key(vk, false);
            assert_eq!(c.focus, [2026, 12, 10], "key {vk:#x}");
        }
        c.click(Part::Prev);
        assert_eq!(c.focus, [2026, 12, 10]);
        let blocked =
            |c: &Calendar, day: Day| c.cells().iter().find(|x| x.day == day).unwrap().blocked;
        assert!(blocked(&c, [2026, 12, 9]) && !blocked(&c, [2026, 12, 10]));
        let at = c
            .cells()
            .iter()
            .position(|x| x.day == [2026, 12, 9])
            .unwrap();
        assert_eq!(c.click(Part::Cell(at)), None);
        c.click(Part::Next);
        assert_eq!(c.focus, [2027, 1, 5]);
        assert!(c.can_page(false) && !c.can_page(true));
        c.key(0x22, false);
        c.key(0x23, false);
        assert_eq!(c.focus, [2027, 1, 5]);
        // The months and the years outside the range cannot be chosen.
        c.view = View::Year;
        assert!(c.cells()[1].blocked && !c.cells()[0].blocked);
        c.view = View::Decade;
        assert!(c.cells()[5].blocked && !c.cells()[6].blocked && !c.cells()[7].blocked);
    }

    #[test]
    fn a_value_outside_the_range_a_range_of_one_day_and_a_reversed_range() {
        // The nearest month of the range, the keys on the nearest day; the value stays.
        let c = cal(Some([2020, 5, 5]), Some([2026, 12, 10]), Some([2027, 1, 5]));
        assert_eq!((c.focus, c.chosen), ([2026, 12, 10], Some([2020, 5, 5])));
        let c = cal(None, None, Some([2026, 6, 30]));
        assert_eq!(c.focus, [2026, 6, 30]);
        let mut one = cal(None, Some([2026, 12, 20]), Some([2026, 12, 20]));
        for vk in [0x25, 0x27, 0x26, 0x28, 0x24, 0x23, 0x21, 0x22] {
            one.key(vk, false);
            assert_eq!(one.focus, [2026, 12, 20]);
        }
        assert!(!one.can_page(false) && !one.can_page(true));
        assert_eq!(one.key(0x0D, false), Some(Done::Value("2026-12-20".into())));
        // A max before min counts as min.
        let reversed = cal(None, Some([2026, 12, 20]), Some([2026, 1, 1]));
        assert_eq!(
            (reversed.min, reversed.max),
            ([2026, 12, 20], [2026, 12, 20])
        );
        // No range: what the reader takes.
        assert_eq!(
            (cal(None, None, None).min, cal(None, None, None).max),
            (FIRST, LAST)
        );
    }

    #[test]
    fn today_the_keys_day_and_the_chosen_day_are_three_things() {
        // An empty field whose range lies in the future: the keys on the nearest day that
        // can be chosen, nothing chosen, and today's mark where today is.
        let mut c = cal(None, Some([2027, 3, 10]), Some([2027, 3, 20]));
        assert_eq!((c.focus, c.chosen, c.clear), ([2027, 3, 10], None, false));
        assert!(!c.cells().iter().any(|x| x.today || x.chosen));
        assert_eq!(c.cells().iter().filter(|x| x.focus).count(), 1);
        c.view = View::Decade;
        let years = c.cells();
        assert!(years[6].today && years[6].blocked && years[7].focus && !years[7].today);
        // A value, today and the keys in one month.
        let mut c = cal(Some([2026, 12, 24]), None, None);
        c.key(0x25, false);
        let marks = |c: &Calendar, day: Day| *c.cells().iter().find(|x| x.day == day).unwrap();
        let (today, chosen, keys) = (
            marks(&c, [2026, 12, 17]),
            marks(&c, [2026, 12, 24]),
            marks(&c, [2026, 12, 23]),
        );
        assert!(today.today && !today.chosen && !today.focus);
        assert!(chosen.chosen && !chosen.today && !chosen.focus);
        assert!(keys.focus && !keys.today && !keys.chosen);
    }

    #[test]
    fn how_the_calendar_ends() {
        let mut c = cal(Some([2026, 12, 24]), None, None);
        let at = |c: &Calendar, day: Day| c.cells().iter().position(|x| x.day == day).unwrap();
        assert_eq!(
            c.click(Part::Cell(at(&c, [2026, 12, 25]))),
            Some(Done::Value("2026-12-25".into()))
        );
        // The chosen day: the same value (nothing is sent for it).
        assert_eq!(
            c.click(Part::Cell(at(&c, [2026, 12, 24]))),
            Some(Done::Value("2026-12-24".into()))
        );
        // A day of the neighbouring month.
        assert_eq!(
            c.click(Part::Cell(at(&c, [2027, 1, 2]))),
            Some(Done::Value("2027-01-02".into()))
        );
        assert_eq!(c.key(0x1B, false), Some(Done::Leave));
        assert_eq!(c.key(0x20, false), Some(Done::Value("2026-12-24".into())));
        // The button that takes the value away: by the pointer, and by Tab and Enter.
        assert_eq!(c.click(Part::Clear), Some(Done::Value(String::new())));
        c.key(0x09, false);
        assert!(c.on_clear);
        assert_eq!(c.key(0x0D, false), Some(Done::Value(String::new())));
        c.key(0x09, false);
        assert!(!c.on_clear);
        // An arrow key takes the keys back to the grid.
        c.key(0x09, false);
        c.key(0x27, false);
        assert!(!c.on_clear);
        // Without a value there is no such button.
        let mut empty = cal(None, None, None);
        assert_eq!(empty.click(Part::Clear), None);
        empty.key(0x09, false);
        assert!(!empty.on_clear);
        assert_eq!(
            empty.key(0x0D, false),
            Some(Done::Value("2026-12-17".into()))
        );
        // Other keys are not the calendar's.
        assert_eq!(empty.key(0x41, false), None);
        assert!(empty.keys);
    }

    #[test]
    fn the_wheel_pages_and_its_deltas_are_summed() {
        let mut c = cal(Some([2026, 12, 24]), None, None);
        c.page(1);
        assert_eq!(c.focus, [2027, 1, 24]);
        c.page(-2);
        assert_eq!(c.focus, [2026, 11, 24]);
        c.view = View::Year;
        c.page(1);
        assert_eq!(c.focus, [2027, 11, 24]);
        c.view = View::Decade;
        c.page(-1);
        assert_eq!(c.focus, [2017, 11, 24]);
        let mut sum = WheelSum::default();
        let steps: Vec<i32> = [30, 30, 30, 30, 120, -60, -60, 240, 15]
            .into_iter()
            .map(|d| sum.add(d))
            .collect();
        assert_eq!(steps, [0, 0, 0, 1, 1, 0, -1, 2, 0]);
    }

    #[test]
    fn the_clocks_form_from_the_regions_pattern() {
        assert_eq!(clock_form("h:mm tt"), (true, false));
        assert_eq!(clock_form("H:mm"), (false, false));
        assert_eq!(clock_form("HH:mm"), (false, false));
        assert_eq!(clock_form("tt h:mm"), (true, true));
        assert_eq!(clock_form("hh:mm tt"), (true, false));
        // Quoted text is not read: "14 h 05".
        assert_eq!(clock_form("H 'h' mm"), (false, false));
        assert_eq!(clock_form("'at' h:mm tt"), (true, false));
        assert_eq!(clock_form(""), (false, false));
        // One t is AM and PM too (A, P), also before the hour; a quoted t or h is text.
        assert_eq!(clock_form("t h:mm"), (true, true));
        assert_eq!(clock_form("h:mm t"), (true, false));
        assert_eq!(clock_form("'t' h:mm tt"), (true, false));
        assert_eq!(clock_form("H:mm 'h'"), (false, false));
    }

    #[test]
    fn a_clock_of_twelve_hours() {
        let twelve = |h, m| TimeWheel::open(h, m, (true, false));
        let shown = |t: &TimeWheel| {
            let (_, hour, _) = t.span(Column::Hour);
            (
                t.shows(Column::Hour, hour),
                t.minute,
                t.span(Column::Period).1,
            )
        };
        assert_eq!(shown(&twelve(0, 30)), (12, 30, 0));
        assert_eq!(shown(&twelve(12, 0)), (12, 0, 1));
        assert_eq!(shown(&twelve(12, 30)), (12, 30, 1));
        assert_eq!(shown(&twelve(23, 59)), (11, 59, 1));
        assert_eq!(shown(&twelve(9, 5)), (9, 5, 0));
        // The hours read 12, 1 ... 11.
        let t = twelve(9, 30);
        let hours: Vec<u16> = (0..12).map(|i| t.shows(Column::Hour, i)).collect();
        assert_eq!(hours, [12, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
        // AM to PM keeps the hour's number, and an hour's step keeps AM or PM.
        let mut t = twelve(9, 30);
        t.step(Column::Period, 1);
        assert_eq!(t.value(), "21:30");
        t.step(Column::Period, 1);
        assert_eq!(t.value(), "21:30");
        t.step(Column::Hour, 3);
        assert_eq!(t.value(), "12:30");
        t.step(Column::Hour, -1);
        assert_eq!(t.value(), "23:30");
        t.step(Column::Period, -5);
        assert_eq!(t.value(), "11:30");
        assert_eq!(
            twelve(9, 30).columns(),
            [Column::Hour, Column::Minute, Column::Period]
        );
        let first = TimeWheel::open(9, 30, (true, true));
        assert_eq!(
            first.columns(),
            [Column::Period, Column::Hour, Column::Minute]
        );
        assert_eq!(first.column, 1);
    }

    #[test]
    fn the_keys_of_the_time_flyout() {
        let mut t = TimeWheel::open(23, 59, (false, false));
        assert_eq!(t.columns(), [Column::Hour, Column::Minute]);
        t.key(0x28, false);
        assert_eq!(t.value(), "00:59");
        t.key(0x26, false);
        assert_eq!(t.value(), "23:59");
        t.key(0x27, false);
        t.key(0x28, false);
        assert_eq!(t.value(), "23:00");
        t.key(0x21, false);
        assert_eq!(t.value(), "23:56");
        t.key(0x22, false);
        t.key(0x22, false);
        assert_eq!(t.value(), "23:04");
        t.key(0x24, false);
        assert_eq!(t.value(), "23:00");
        t.key(0x23, false);
        assert_eq!(t.value(), "23:59");
        t.key(0x27, false);
        assert_eq!(t.column, 1);
        t.key(0x25, false);
        t.key(0x25, false);
        assert_eq!(t.column, 0);
        assert_eq!(t.key(0x0D, false), Some(Done::Value("23:59".into())));
        assert_eq!(t.key(0x20, false), Some(Done::Value("23:59".into())));
        assert_eq!(t.key(0x26, true), Some(Done::Value("23:59".into())));
        assert_eq!(t.key(0x28, true), Some(Done::Value("23:59".into())));
        assert_eq!(t.key(0x1B, false), Some(Done::Leave));
        assert_eq!(t.key(0x09, false), None);
        // AM and PM do not go round.
        let mut t = TimeWheel::open(9, 30, (true, false));
        t.key(0x27, false);
        t.key(0x27, false);
        t.key(0x27, false);
        assert_eq!(t.column, 2);
        t.key(0x26, false);
        assert_eq!(t.value(), "09:30");
        t.key(0x28, false);
        t.key(0x28, false);
        assert_eq!(t.value(), "21:30");
    }

    #[test]
    fn typed_digits_go_to_the_item_that_begins_with_them() {
        let mut t = TimeWheel::open(9, 30, (false, false));
        t.digit('1', true);
        assert_eq!(t.value(), "01:30");
        t.digit('4', false);
        assert_eq!(t.value(), "14:30");
        // A third digit that fits nothing starts anew.
        t.digit('7', false);
        assert_eq!(t.value(), "07:30");
        // After a pause a digit counts alone.
        t.digit('2', true);
        t.digit('3', true);
        assert_eq!(t.value(), "03:30");
        t.key(0x27, false);
        t.digit('3', true);
        assert_eq!(t.value(), "03:30");
        t.digit('5', false);
        assert_eq!(t.value(), "03:35");
        t.digit('0', true);
        t.digit('7', false);
        assert_eq!(t.value(), "03:07");
        t.digit('7', true);
        assert_eq!(t.value(), "03:07");
        t.digit('4', true);
        assert_eq!(t.value(), "03:40");
        // Twelve hours: 1, then 12; PM stays.
        let mut t = TimeWheel::open(15, 0, (true, false));
        t.digit('1', true);
        assert_eq!(t.value(), "13:00");
        t.digit('2', false);
        assert_eq!(t.value(), "12:00");
        t.digit('9', true);
        assert_eq!(t.value(), "21:00");
        // On AM and PM a digit does nothing.
        t.key(0x27, false);
        t.key(0x27, false);
        t.digit('1', true);
        assert_eq!(t.value(), "21:00");
    }

    #[test]
    fn a_point_gives_its_part_at_both_scales() {
        for k in [1.0, 1.5] {
            let p = CalendarPlaces { k, clear: true };
            let mid = |r: Place| ((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0);
            let at = |view, (x, y): (f32, f32)| p.part_at(view, x, y);
            assert_eq!(at(View::Month, mid(p.header())), Part::Header);
            assert_eq!(at(View::Month, mid(p.arrow(false))), Part::Prev);
            assert_eq!(at(View::Month, mid(p.arrow(true))), Part::Next);
            assert_eq!(at(View::Month, mid(p.clear_button())), Part::Clear);
            for i in [0, 6, 7, 20, 41] {
                assert_eq!(at(View::Month, mid(p.cell(View::Month, i))), Part::Cell(i));
            }
            for i in [0, 3, 5, 15] {
                assert_eq!(at(View::Year, mid(p.cell(View::Year, i))), Part::Cell(i));
                assert_eq!(
                    at(View::Decade, mid(p.cell(View::Decade, i))),
                    Part::Cell(i)
                );
            }
            // Between two days, on the day names and on the frame: nothing.
            let a = p.cell(View::Month, 0);
            assert_eq!(p.part_at(View::Month, a[2] + k, a[1] + 5.0), Part::None);
            assert_eq!(at(View::Month, mid(p.day_name(3))), Part::None);
            assert_eq!(p.part_at(View::Month, 0.5, 0.5), Part::None);
            assert_eq!(p.size(), (300.0 * k, 392.0 * k));
            let bare = CalendarPlaces { k, clear: false };
            assert_eq!(bare.size(), (300.0 * k, 351.0 * k));
            assert_eq!(bare.part_at(View::Month, 150.0 * k, 370.0 * k), Part::None);
            // The last row of days ends inside the frame.
            assert!(bare.cell(View::Month, 41)[3] < bare.size().1 - k);

            let t = TimePlaces {
                k,
                columns: 3,
                width: 300.0 * k,
                height: 398.0 * k,
            };
            let at = |(x, y): (f32, f32)| t.part_at(x, y);
            assert_eq!(at(mid(t.command(true))), TimePart::Accept);
            assert_eq!(at(mid(t.command(false))), TimePart::Dismiss);
            for c in 0..3 {
                for j in [-3, -1, 0, 2, 3] {
                    assert_eq!(at(mid(t.item(c, j))), TimePart::Item(c, j));
                }
                let [left, top, _, bottom] = t.column(c);
                assert_eq!(t.part_at(left + 5.0, top + 5.0), TimePart::Up(c));
                assert_eq!(t.part_at(left + 5.0, bottom - 5.0), TimePart::Down(c));
            }
            // The columns fill the width with a line between them.
            assert!((t.column(2)[2] - 299.0 * k).abs() < 0.01);
            assert!((t.column(1)[0] - t.column(0)[2] - k).abs() < 0.01);
            assert_eq!(t.part_at(0.2, 100.0), TimePart::None);
        }
    }

    #[test]
    fn the_state_line_names_the_view_and_the_days() {
        let c = cal(Some([2026, 12, 24]), None, None);
        assert_eq!(
            c.state(),
            "view=Month from=2026-11-29 focus=2026-12-24 chosen=2026-12-24 today=2026-12-17 keys=false on_clear=false back=true on=true"
        );
        assert_eq!(
            cal(None, None, None).state().split(' ').nth(3),
            Some("chosen=-")
        );
        let t = TimeWheel::open(9, 30, (true, true));
        assert_eq!(
            t.state(),
            "value=09:30 twelve=true period_first=true column=1 keys=false"
        );
    }
}
