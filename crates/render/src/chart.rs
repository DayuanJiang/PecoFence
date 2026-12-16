//! A light plugin's chart.

use super::*;
use pecofence_plugin_host::chart::{Plot, Scale};

impl FenceChrome {
    /// A plugin's chart: its values as a line through `area`, the lowest at the bottom and the
    /// highest at the top, in its colour or the accent.
    pub(super) fn draw_chart(
        &self,
        session: &DrawingSession<'_>,
        theme: &Theme,
        chart: &Chart,
        area: Rect,
    ) -> Result<()> {
        if let Some(plot) = &chart.plot {
            return self.draw_plot(session, theme, chart, plot, area);
        }
        let values = &chart.values;
        let (lo, hi) = values
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
        let color = plugin_color(theme, chart.color.as_deref()).unwrap_or(theme.accent);
        let brush = session.create_solid_brush(color)?;
        let n = values.len();
        let point = |i: usize| {
            let x = if n > 1 {
                i as f32 / (n - 1) as f32
            } else {
                0.5
            };
            let y = if hi > lo {
                (values[i] - lo) / (hi - lo)
            } else {
                0.5
            };
            Vector2::new(
                area.left + x * area.width(),
                area.bottom - 1.0 - y * (area.height() - 2.0),
            )
        };
        for i in 1..n {
            session.draw_line(point(i - 1), point(i), &brush, 1.5);
        }
        if n == 1 {
            session.fill_ellipse(&Ellipse::circle(point(0), 2.0), &brush);
        }
        Ok(())
    }

    /// A chart by Chart.js's configuration (PecoFence 0.5.7) in `area`: the legend, the value
    /// axis with round ticks and a faint line at each, the labels under the chart (as many as
    /// fit), then each dataset's bars, or its line with its points and, with `fill`, the
    /// area down to zero. A colour that the chart does not say is the theme's accent for one
    /// dataset and Chart.js's own seven colours in turn for several.
    fn draw_plot(
        &self,
        session: &DrawingSession<'_>,
        theme: &Theme,
        chart: &Chart,
        plot: &Plot,
        area: Rect,
    ) -> Result<()> {
        // (Chart.js's colours of datasets, from its Colors plugin.)
        const SEVEN: [u32; 7] = [
            0x36A2EB, 0xFF6384, 0xFF9F40, 0xFFCD56, 0x4BC0C0, 0x9966FF, 0xC9CBCF,
        ];
        let color = |name: Option<&str>| plugin_color(theme, name);
        let own = |c: u32| ColorF::from_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, 255);
        let ink = |s: usize| {
            let series = &plot.sets[s];
            let plain = match plot.sets.len() {
                1 => color(chart.color.as_deref()).unwrap_or(theme.accent),
                _ => own(SEVEN[s % 7]),
            };
            color(series.border_color.as_deref()).unwrap_or(plain)
        };
        let fill = |s: usize, i: usize| {
            let colors = &plot.sets[s].background;
            color(colors.get(i % colors.len().max(1)).map(String::as_str))
        };
        let format = self.plugin_format(11.0, false, false)?;
        let text = |s: &str| self.layout_in(s, &format, f32::MAX, f32::MAX);
        let line_h = text("0")?.metrics().height;
        let quiet = session.create_solid_brush(theme.text_secondary)?;
        let faint = session.create_solid_brush(with_alpha(theme.text_secondary, 0.2))?;
        let brush = session.create_solid_brush(theme.accent)?;
        // The legend: each dataset's colour and label, in one line in the middle.
        let mut top = area.top;
        let (swatch, gap) = (2.0 * line_h, 5.0);
        let mut names = Vec::new();
        for (s, series) in plot.sets.iter().enumerate().filter(|_| plot.legend) {
            if let Some(label) = &series.label {
                names.push((s, text(label)?));
            }
        }
        let widths = names.iter().map(|(_, n)| swatch + gap + n.metrics().width);
        let all = widths.sum::<f32>() + 12.0 * names.len().saturating_sub(1) as f32;
        let mut left = area.left + ((area.width() - all) / 2.0).max(0.0);
        for (s, name) in &names {
            brush.set_color(match plot.bar {
                true => fill(*s, 0).unwrap_or(ink(*s)),
                false => ink(*s),
            });
            session.fill_rect(
                &Rect::from_xywh(left, top + 3.0, swatch, line_h - 6.0),
                &brush,
            );
            session.draw_text_layout(Vector2::new(left + swatch + gap, top), name, &quiet);
            left += swatch + gap + name.metrics().width + 12.0;
        }
        if !names.is_empty() {
            top += line_h + 4.0;
        }
        // The plot: half a line over it for the top tick's text, the labels' line under it.
        let top = top + if plot.y.display { line_h / 2.0 } else { 2.0 };
        let bottom = area.bottom
            - match (plot.x.display, plot.y.display) {
                (true, _) => line_h + 2.0,
                (false, true) => line_h / 2.0,
                (false, false) => 2.0,
            };
        let tall = (bottom - top).max(1.0);
        // The axis spans where the values end, stacked ones on the ones before them.
        let marks = plot.marks();
        let ends: Vec<Option<f64>> = marks.iter().map(|m| Some(m.y[1])).collect();
        let (min, max) = (plot.y.min, plot.y.max);
        let scale = Scale::of(&ends, plot.bar, min, max, f64::from(tall / line_h));
        let span = if scale.max > scale.min {
            scale.max - scale.min
        } else {
            1.0
        };
        let y_of = |v: f64| {
            let part = (v.clamp(scale.min, scale.max.max(scale.min)) - scale.min) / span;
            bottom - part as f32 * tall
        };
        // A tick whose text has no line of its own is left out, with its line.
        let every = ((scale.ticks.len() as f32 * line_h / tall).ceil() as usize).max(1);
        let mut ticks = Vec::new();
        for t in scale.ticks.iter().step_by(every).filter(|_| plot.y.display) {
            ticks.push((y_of(*t), text(&scale.label(*t))?));
        }
        let column = (ticks.iter()).fold(0.0, |w: f32, (_, l)| w.max(l.metrics().width));
        // A line's points stand on the plot's edges: room for half a point there.
        let inset: f32 = if plot.bar { 0.0 } else { 4.0 };
        let left = area.left + inset.max(if plot.y.display { column + 6.0 } else { 0.0 });
        let wide = (area.right - inset - left).max(1.0);
        for (y, label) in &ticks {
            let (from, to) = (Vector2::new(left, *y), Vector2::new(left + wide, *y));
            session.draw_line(from, to, &faint, 1.0);
            let m = label.metrics();
            let corner = Vector2::new(left - 6.0 - m.width, y - m.height / 2.0);
            session.draw_text_layout(corner, label, &quiet);
        }
        let n = plot.places();
        if n == 0 {
            return Ok(());
        }
        // A label stands under the middle of its place; a line's places go from edge to edge.
        let x_of = |i: usize| match (plot.bar, n) {
            (true, _) => left + wide * (i as f32 + 0.5) / n as f32,
            (false, 1) => left,
            (false, _) => left + wide * i as f32 / (n - 1) as f32,
        };
        // The labels under the plot: every one when the longest fits its share, else every
        // second, third and so on.
        let longest = plot.labels.iter().max_by_key(|l| l.chars().count());
        if let Some(longest) = longest.filter(|_| plot.x.display) {
            let widest = text(longest)?.metrics().width;
            let every = ((n as f32 * (widest + 6.0) / wide).ceil() as usize).max(1);
            for (i, label) in plot.labels.iter().enumerate().step_by(every) {
                let name = text(label)?;
                let w = name.metrics().width;
                let x = (x_of(i) - w / 2.0).min(area.right - w).max(area.left);
                session.draw_text_layout(Vector2::new(x, bottom + 2.0), &name, &quiet);
            }
        }
        let zero = y_of(0.0);
        let at = |part: f64| left + wide * part as f32;
        if plot.bar {
            for m in &marks {
                let (from, to) = (y_of(m.y[0]), y_of(m.y[1]));
                let bar = Rect {
                    left: at(m.x[0]),
                    top: from.min(to),
                    right: at(m.x[1]),
                    bottom: from.max(to),
                };
                brush.set_color(fill(m.set, m.at).unwrap_or(ink(m.set)));
                session.fill_rect(&bar, &brush);
                let series = &plot.sets[m.set];
                let border = series.border_width.filter(|w| *w > 0.0);
                if let Some(width) = border.filter(|_| series.border_color.is_some()) {
                    brush.set_color(ink(m.set));
                    session.draw_rect(&bar, &brush, width);
                }
            }
            return Ok(());
        }
        // The lines, the first dataset's last, as Chart.js: it lies over the others.
        for s in (0..plot.sets.len()).rev() {
            let mut points: Vec<Option<Vector2>> = vec![None; n];
            for m in marks.iter().filter(|m| m.set == s) {
                points[m.at] = Some(Vector2::new(at(m.x[0]), y_of(m.y[1])));
            }
            let series = &plot.sets[s];
            // A line breaks where a value is missing.
            for run in points.split(Option::is_none) {
                let run: Vec<Vector2> = run.iter().flatten().copied().collect();
                if let (true, [first, .., last]) = (series.fill, run.as_slice()) {
                    let mut figure =
                        (session.path_builder(true)?).begin(Vector2::new(first.x, zero));
                    for p in &run {
                        figure = figure.line_to(*p);
                    }
                    let shape = figure.line_to(Vector2::new(last.x, zero)).close();
                    brush.set_color(fill(s, 0).unwrap_or(with_alpha(ink(s), 0.25)));
                    session.fill_path(&shape.build()?, &brush);
                }
                brush.set_color(ink(s));
                for pair in run.windows(2) {
                    let width = series.border_width.unwrap_or(3.0);
                    session.draw_line(pair[0], pair[1], &brush, width);
                }
            }
            // Chart.js's points, where they have room.
            if n == 1 || wide / (n - 1) as f32 >= 8.0 {
                for p in points.iter().flatten() {
                    session.fill_ellipse(&Ellipse::circle(*p, 3.0), &brush);
                }
            }
        }
        Ok(())
    }
}
