//! A chart by Chart.js's configuration (PecoFence 0.5.7): what is read of it, and its value
//! axis by Chart.js's rules (its linear scale: the range, the ticks and their texts).

use serde::Deserialize;
use serde_json::Value;

/// A chart of a light plugin's row. `values` (`color`, `height`) is the line of 0.5.0; a chart
/// with `data` is read as a part of Chart.js's configuration and stands in `plot`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chart {
    pub values: Vec<f32>,
    pub color: Option<String>,
    pub height: Option<f32>,
    pub plot: Option<Plot>,
    /// The keys that were not read, by their path (`options.animation`).
    pub unknown: Vec<String>,
}

/// What is read of Chart.js's configuration: `type` (`line`, `bar`), `data.labels`, the first
/// dataset (`label`, `data`, `borderColor`, `backgroundColor` also one a bar, `borderWidth`,
/// `fill`), `options.scales.x` and `.y` (`display`, `min`, `max`) and
/// `options.plugins.legend.display`, each with Chart.js's default.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plot {
    pub bar: bool,
    pub labels: Vec<String>,
    pub label: Option<String>,
    /// None: no value at that place (a gap in a line, no bar).
    pub data: Vec<Option<f64>>,
    pub border_color: Option<String>,
    pub background: Vec<String>,
    pub border_width: Option<f32>,
    pub fill: bool,
    pub x: Axis,
    pub y: Axis,
    pub legend: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Axis {
    pub display: bool,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

impl Chart {
    /// How tall the chart is without a style that says it (DIPs).
    pub fn tall(&self) -> f32 {
        (self.height).unwrap_or(if self.plot.is_some() { 120.0 } else { 40.0 })
    }
}

impl<'de> Deserialize<'de> for Chart {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        // The fields of 0.5.0 are read as they were: one of the wrong type refuses the chart.
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct Old {
            values: Vec<f32>,
            color: Option<String>,
            height: Option<f32>,
        }
        let v = Value::deserialize(d)?;
        let old = Old::deserialize(&v).map_err(serde::de::Error::custom)?;
        let mut unknown = Vec::new();
        let top = ["values", "color", "height", "type", "data", "options"];
        known("", &v, &top, &mut unknown);
        let plot = v["data"].is_object().then(|| plot(&v, &mut unknown));
        Ok(Chart {
            values: old.values,
            color: old.color,
            height: old.height,
            plot,
            unknown,
        })
    }
}

/// Names the keys of object `v` that are not among `names`, with `at` before each.
fn known(at: &str, v: &Value, names: &[&str], unknown: &mut Vec<String>) {
    for key in v.as_object().into_iter().flat_map(|o| o.keys()) {
        if !names.contains(&key.as_str()) {
            unknown.push(format!("{at}{key}"));
        }
    }
}

fn plot(v: &Value, unknown: &mut Vec<String>) -> Plot {
    let number = |v: &Value| v.as_f64().filter(|n| n.is_finite());
    let text = |v: &Value| v.as_str().map(str::to_string);
    let (data, options) = (&v["data"], &v["options"]);
    let set = &data["datasets"][0];
    let set_keys = [
        "label",
        "data",
        "borderColor",
        "backgroundColor",
        "borderWidth",
        "fill",
    ];
    known("data.", data, &["labels", "datasets"], unknown);
    known("data.datasets.", set, &set_keys, unknown);
    known("options.", options, &["scales", "plugins"], unknown);
    known("options.scales.", &options["scales"], &["x", "y"], unknown);
    known(
        "options.plugins.",
        &options["plugins"],
        &["legend"],
        unknown,
    );
    let legend = &options["plugins"]["legend"];
    known("options.plugins.legend.", legend, &["display"], unknown);
    if data["datasets"].as_array().is_some_and(|d| d.len() > 1) {
        unknown.push("data.datasets (after the first)".into());
    }
    if !matches!(v["type"].as_str(), None | Some("line" | "bar")) {
        unknown.push(format!("type {}", v["type"]));
    }
    let mut axis = |name: &str| {
        let a = &options["scales"][name];
        let at = format!("options.scales.{name}.");
        known(&at, a, &["display", "min", "max"], unknown);
        Axis {
            display: a["display"].as_bool() != Some(false),
            min: number(&a["min"]),
            max: number(&a["max"]),
        }
    };
    let (x, y) = (axis("x"), axis("y"));
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    Plot {
        bar: v["type"] == "bar",
        labels: (list(&data["labels"]).iter())
            .map(|l| match l {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                _ => String::new(),
            })
            .collect(),
        label: text(&set["label"]),
        data: list(&set["data"]).iter().map(number).collect(),
        border_color: text(&set["borderColor"]),
        background: match &set["backgroundColor"] {
            Value::Array(colors) => colors.iter().filter_map(text).collect(),
            one => text(one).into_iter().collect(),
        },
        border_width: number(&set["borderWidth"]).map(|w| w.clamp(0.0, 100.0) as f32),
        fill: set["fill"].as_bool() == Some(true),
        x,
        y,
        legend: legend["display"].as_bool() != Some(false),
    }
}

/// The value axis of a chart: where it starts and ends, and its ticks from the lowest.
#[derive(Clone, Debug, PartialEq)]
pub struct Scale {
    pub min: f64,
    pub max: f64,
    pub ticks: Vec<f64>,
}

/// JavaScript's `Math.round`: a half goes up.
fn round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// Chart.js's `niceNum`: 1, 2, 5 or 10 times a power of ten, the first that is not under `range`.
fn nice(range: f64) -> f64 {
    let whole = round(range);
    let range = if (range - whole).abs() < range / 1000.0 {
        whole
    } else {
        range
    };
    let power = 10f64.powf(range.log10().floor());
    let nice = match range / power {
        f if f <= 1.0 => 1.0,
        f if f <= 2.0 => 2.0,
        f if f <= 5.0 => 5.0,
        _ => 10.0,
    };
    nice * power
}

/// How many decimal places `x` has (Chart.js's `_decimalPlaces`).
fn places(x: f64) -> i32 {
    let (mut e, mut p) = (1.0, 0);
    while round(x * e) / e != x && p < 20 {
        e *= 10.0;
        p += 1;
    }
    p
}

impl Scale {
    /// The value axis for `data` by the rules of Chart.js's linear scale: a bar chart's axis
    /// reaches zero, one value gets a twentieth of room, `min` and `max` are the chart's own
    /// (`options.scales.y`), and the ticks are round numbers, at most eleven and at most one a
    /// line of text (`room`: the axis' length in lines of its labels).
    pub fn of(
        data: &[Option<f64>],
        bar: bool,
        user_min: Option<f64>,
        user_max: Option<f64>,
        room: f64,
    ) -> Scale {
        let values = || data.iter().flatten().copied();
        let lowest = values().fold(f64::INFINITY, f64::min);
        let highest = values().fold(f64::NEG_INFINITY, f64::max);
        let or = |v: f64, other: f64| if v.is_finite() { v } else { other };
        let mut lo = user_min.unwrap_or(or(lowest, 0.0));
        let mut hi = user_max.unwrap_or(or(highest, 1.0));
        if bar && lo < 0.0 && hi < 0.0 && user_max.is_none() {
            hi = 0.0;
        } else if bar && lo > 0.0 && hi > 0.0 && user_min.is_none() {
            lo = 0.0;
        }
        if lo == hi {
            let offset = if hi == 0.0 { 1.0 } else { (hi * 0.05).abs() };
            if user_max.is_none() {
                hi += offset;
            }
            if !bar && user_min.is_none() {
                lo -= offset;
            }
        }
        let most = room.ceil().clamp(2.0, 11.0);
        let ticks = ticks(lo, hi, user_min, user_max, most, room);
        let first = ticks.iter().copied().fold(f64::INFINITY, f64::min);
        let last = ticks.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        Scale {
            min: or(first, lo),
            max: or(last, hi),
            ticks,
        }
    }

    /// The text of tick `value`, by Chart.js's rule: as many decimals as the step between two
    /// ticks needs, and a comma between the thousands.
    pub fn label(&self, value: f64) -> String {
        if value == 0.0 {
            return "0".into();
        }
        let t = &self.ticks;
        let mut delta = match t.len() {
            0 | 1 => value,
            2 | 3 => t[1] - t[0],
            _ => t[2] - t[1],
        };
        if t.len() > 1 && delta.abs() >= 1.0 && value != value.floor() {
            delta = value - value.floor();
        }
        let log = delta.abs().log10();
        let decimals = if log.is_nan() {
            1.0
        } else {
            (-log.floor()).clamp(0.0, 20.0)
        };
        let text = format!("{:.*}", decimals as usize, value.abs());
        let (whole, rest) = text.split_at(text.find('.').unwrap_or(text.len()));
        let mut out = String::from(if value < 0.0 { "-" } else { "" });
        for (i, c) in whole.chars().enumerate() {
            if i > 0 && (whole.len() - i).is_multiple_of(3) {
                out.push(',');
            }
            out.push(c);
        }
        out + rest
    }
}

/// Chart.js's `generateTicks` for a scale whose ends are ticks: the range `lo` to `hi`, the
/// chart's own `min` and `max`, at most `most` ticks, on an axis `room` lines of text long.
fn ticks(lo: f64, hi: f64, min: Option<f64>, max: Option<f64>, most: f64, room: f64) -> Vec<f64> {
    let spaces = most - 1.0;
    let min_spacing = (hi - lo) / (room + 1.0);
    let mut spacing = nice((hi - lo) / spaces);
    if !spacing.is_finite() || (spacing < 1e-14 && min.is_none() && max.is_none()) {
        return vec![lo, hi];
    }
    let mut n = (hi / spacing).ceil() - (lo / spacing).floor();
    if n > spaces {
        spacing = nice(n * spacing / spaces);
    }
    let or = |v: f64, other: f64| if v.is_finite() { v } else { other };
    let f = 10f64.powi(places(spacing));
    let mut first = or(round((lo / spacing).floor() * spacing * f) / f, lo);
    let mut last = or(round((hi / spacing).ceil() * spacing * f) / f, hi);
    n = (last - first) / spacing;
    let epsilon = ((last.abs() + first.abs()) / spacing * 2.0 * f64::EPSILON).max(1e-14);
    n = if (n - round(n)).abs() <= epsilon {
        round(n)
    } else {
        n.ceil()
    };
    let factor = 10f64.powi(places(spacing).max(places(first)));
    if !n.is_finite() || !(first.abs().max(last.abs()) * factor).is_finite() {
        return vec![first, last];
    }
    (first, last) = (
        round(first * factor) / factor,
        round(last * factor) / factor,
    );
    // Two values that would stand closer than their texts are one tick.
    let near = |a: f64, b: f64| {
        let length = 0.75 * min_spacing * format!("{b}").len() as f64;
        (a - b).abs() < min_spacing.min(length)
    };
    let at = |j: f64| round((first + j * spacing) * factor) / factor;
    let (mut out, mut j) = (Vec::new(), 0.0);
    if let Some(min) = min.filter(|m| *m != first) {
        out.push(min);
        if first < min {
            j += 1.0;
        }
        if near(at(j), min) {
            j += 1.0;
        }
    }
    while j < n {
        if max.is_some_and(|m| at(j) > m) {
            break;
        }
        out.push(at(j));
        j += 1.0;
    }
    match (max.filter(|m| *m != last), out.last().copied()) {
        (Some(max), Some(end)) if near(end, max) => {
            out.pop();
            out.push(max);
        }
        (Some(max), _) => out.push(max),
        (None, end) => {
            if end != Some(last) {
                out.push(last);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chart(json: serde_json::Value) -> Chart {
        Chart::deserialize(json).unwrap()
    }

    #[test]
    fn a_chart_by_chart_js_is_read_with_its_defaults_and_names_what_it_does_not_read() {
        let c = chart(serde_json::json!({
            "type": "bar",
            "data": { "labels": ["Mon", 2], "datasets": [
                { "label": "CPU", "data": [31, null, "x", 58.5], "backgroundColor": ["red", "#00f"],
                  "tension": 0.4 },
                { "data": [1] } ] },
            "options": { "scales": { "y": { "max": 100, "beginAtZero": true } }, "animation": false }
        }));
        let p = c.plot.as_ref().unwrap();
        assert!(p.bar && p.legend && p.x.display && p.y.display && !p.fill);
        assert_eq!(p.labels, ["Mon", "2"]);
        assert_eq!(p.data, [Some(31.0), None, None, Some(58.5)]);
        assert_eq!(p.background, ["red", "#00f"]);
        assert_eq!(
            (p.y.min, p.y.max, p.border_width),
            (None, Some(100.0), None)
        );
        assert_eq!(c.tall(), 120.0);
        assert_eq!(
            c.unknown,
            [
                "data.datasets.tension",
                "options.animation",
                "data.datasets (after the first)",
                "options.scales.y.beginAtZero"
            ]
        );
        // One colour for every bar, a line that is filled, axes and legend switched off.
        let c = chart(serde_json::json!({
            "type": "line", "height": 80,
            "data": { "datasets": [{ "data": [1], "backgroundColor": "teal", "fill": true,
                "borderColor": "navy", "borderWidth": 2 }] },
            "options": { "scales": { "x": { "display": false }, "y": { "display": false, "min": -1 } },
                "plugins": { "legend": { "display": false } } }
        }));
        let p = c.plot.as_ref().unwrap();
        assert!(!p.bar && !p.legend && !p.x.display && !p.y.display && p.fill);
        assert_eq!(
            (p.background.as_slice(), p.y.min),
            (&["teal".to_string()][..], Some(-1.0))
        );
        assert_eq!(
            (p.border_color.as_deref(), p.border_width),
            (Some("navy"), Some(2.0))
        );
        assert!(c.unknown.is_empty() && c.tall() == 80.0);
        // A type that is not read is named, and the chart is a line.
        let c = chart(serde_json::json!({ "type": "pie", "data": { "datasets": [] } }));
        assert_eq!(c.unknown, ["type \"pie\""]);
        assert!(!c.plot.unwrap().bar);
    }

    #[test]
    fn a_chart_of_0_5_0_is_read_as_it_was() {
        let c = chart(serde_json::json!({ "values": [1, 3.5], "color": "red", "height": 50 }));
        assert_eq!(
            (c.values.as_slice(), c.color.as_deref()),
            (&[1.0, 3.5][..], Some("red"))
        );
        assert!(c.plot.is_none() && c.unknown.is_empty() && c.tall() == 50.0);
        assert_eq!(chart(serde_json::json!({})).tall(), 40.0);
        // A field of the wrong type refuses the chart, as before; `data` that is no object is
        // a key that is not read.
        assert!(Chart::deserialize(serde_json::json!({ "values": "1,2" })).is_err());
        assert!(Chart::deserialize(serde_json::json!({ "values": [1, "2"] })).is_err());
        let c = chart(serde_json::json!({ "values": [1], "data": [1, 2], "smooth": true }));
        assert!(c.plot.is_none());
        assert_eq!(c.unknown, ["smooth"]);
    }

    /// The ticks and the texts Chart.js 4.5 gives for the same data, type, `min` and `max`
    /// (`ticks.autoSkip` off) on an axis 59.6 pixels long with lines of 14.4, taken from a run
    /// of Chart.js itself.
    #[test]
    fn the_value_axis_has_chart_js_ticks() {
        let axis = |data: &[f64], bar: bool, min: Option<f64>, max: Option<f64>, room: f64| {
            let data: Vec<Option<f64>> = data.iter().copied().map(Some).collect();
            let s = Scale::of(&data, bar, min, max, room);
            assert_eq!((s.min, s.max), (s.ticks[0], s.ticks[s.ticks.len() - 1]));
            let texts: Vec<String> = s.ticks.iter().map(|t| s.label(*t)).collect();
            (s.ticks, texts.join(" "))
        };
        let room = 59.6 / 14.4;
        let same = |got: (Vec<f64>, String), ticks: &[f64], texts: &str| {
            assert_eq!(got.0, ticks);
            assert_eq!(got.1, texts);
        };
        // Bars start at zero; a line's axis starts at a round number under its lowest value.
        same(
            axis(&[31.0, 58.0], true, None, None, room),
            &[0.0, 20.0, 40.0, 60.0],
            "0 20 40 60",
        );
        same(
            axis(&[31.0, 58.0], false, None, None, room),
            &[30.0, 40.0, 50.0, 60.0],
            "30 40 50 60",
        );
        // `max` and `min` are ticks themselves.
        same(
            axis(&[31.0, 58.0], true, None, Some(100.0), room),
            &[0.0, 50.0, 100.0],
            "0 50 100",
        );
        same(
            axis(&[31.0, 58.0], true, Some(10.0), Some(95.0), room),
            &[10.0, 50.0, 95.0],
            "10 50 95",
        );
        same(
            axis(&[31.0, 58.0], false, Some(25.0), None, room),
            &[25.0, 40.0, 50.0, 60.0],
            "25 40 50 60",
        );
        same(
            axis(&[31.0, 58.0], true, None, Some(50.0), room),
            &[0.0, 20.0, 40.0, 50.0],
            "0 20 40 50",
        );
        same(
            axis(&[31.0, 58.0], false, Some(0.0), Some(60.0), room),
            &[0.0, 20.0, 40.0, 60.0],
            "0 20 40 60",
        );
        // Negative values: bars of both signs, bars under zero alone, a line.
        same(
            axis(&[-12.0, 7.0, 3.0], true, None, None, room),
            &[-20.0, -10.0, 0.0, 10.0],
            "-20 -10 0 10",
        );
        same(
            axis(&[-12.0, -7.0], true, None, None, room),
            &[-15.0, -10.0, -5.0, 0.0],
            "-15 -10 -5 0",
        );
        let both = [-40.0, -20.0, 0.0, 20.0, 40.0];
        same(
            axis(&[-40.0, 25.0, 10.0], false, None, None, room),
            &both,
            "-40 -20 0 20 40",
        );
        // One point and equal values get room round them.
        let one = [4.6, 4.8, 5.0, 5.2, 5.4];
        same(
            axis(&[5.0], false, None, None, room),
            &one,
            "4.6 4.8 5.0 5.2 5.4",
        );
        let zeros = [-1.0, -0.5, 0.0, 0.5, 1.0];
        same(
            axis(&[0.0, 0.0], false, None, None, room),
            &zeros,
            "-1.0 -0.5 0 0.5 1.0",
        );
        // Small and large numbers.
        same(
            axis(&[0.12, 0.31, 0.27], false, None, None, room),
            &[0.1, 0.2, 0.3, 0.4],
            "0.1 0.2 0.3 0.4",
        );
        let small = [0.001, 0.002, 0.003, 0.004];
        same(
            axis(&[0.0012, 0.0031], false, None, None, room),
            &small,
            "0.001 0.002 0.003 0.004",
        );
        let big = [0.0, 2000.0, 4000.0, 6000.0];
        same(
            axis(&[1200.0, 5400.0, 3100.0], false, None, None, room),
            &big,
            "0 2,000 4,000 6,000",
        );
        let powers = [3.0, 9.0, 27.0, 81.0, 243.0, 729.0, 2187.0];
        same(
            axis(&powers, true, None, None, room),
            &[0.0, 1000.0, 2000.0, 3000.0],
            "0 1,000 2,000 3,000",
        );
        // A longer axis has more ticks, eleven at most.
        let tall = [0.0, 10.0, 20.0, 30.0, 40.0, 50.0, 60.0];
        same(
            axis(&[31.0, 58.0], true, None, None, 339.6 / 14.4),
            &tall,
            "0 10 20 30 40 50 60",
        );
        let fine = [
            99.5, 99.6, 99.7, 99.8, 99.9, 100.0, 100.1, 100.2, 100.3, 100.4,
        ];
        let texts = "99.5 99.6 99.7 99.8 99.9 100.0 100.1 100.2 100.3 100.4";
        same(
            axis(&[99.5, 100.4], false, None, None, 339.6 / 14.4),
            &fine,
            texts,
        );
        let halves = [-0.5, 0.0, 0.5, 1.0, 1.5, 2.0, 2.5];
        same(
            axis(&[-0.5, 2.5], false, None, None, 139.6 / 14.4),
            &halves,
            "-0.5 0 0.5 1.0 1.5 2.0 2.5",
        );
        // An axis shorter than a line of text has its two ends.
        same(
            axis(&[31.0, 58.0], true, None, None, 9.6 / 14.4),
            &[0.0, 100.0],
            "0 100",
        );
    }

    #[test]
    fn an_axis_without_values_or_with_ends_the_wrong_way_round_has_two_finite_ends() {
        let s = Scale::of(&[], false, None, None, 4.0);
        assert_eq!((s.min, s.max), (0.0, 1.0));
        let s = Scale::of(&[None, None], true, None, None, 4.0);
        assert_eq!((s.min, s.max), (0.0, 1.0));
        for (min, max) in [
            (5.0, 5.0),
            (9.0, 2.0),
            (f64::MAX, f64::MAX),
            (-1e300, 1e300),
        ] {
            let s = Scale::of(&[Some(3.0)], false, Some(min), Some(max), 4.0);
            assert!(
                s.min.is_finite() && s.max.is_finite() && !s.ticks.is_empty(),
                "{s:?}"
            );
            assert!(s.ticks.iter().all(|t| !s.label(*t).is_empty()));
        }
    }
}
