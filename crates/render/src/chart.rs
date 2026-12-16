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
    /// fit), then the bars from the axis' zero, or the line with its points and, with `fill`,
    /// the area down to zero. Colours that the chart does not say are the theme's accent.
    fn draw_plot(
        &self,
        session: &DrawingSession<'_>,
        theme: &Theme,
        chart: &Chart,
        plot: &Plot,
        area: Rect,
    ) -> Result<()> {
        let color = |name: Option<&str>| plugin_color(theme, name);
        let ink = color(plot.border_color.as_deref())
            .or(color(chart.color.as_deref()))
            .unwrap_or(theme.accent);
        let fill = |i: usize| {
            let named = plot.background.get(i % plot.background.len().max(1));
            color(named.map(String::as_str))
        };
        let format = self.plugin_format(11.0, false, false)?;
        let text = |s: &str| self.layout_in(s, &format, f32::MAX, f32::MAX);
        let line_h = text("0")?.metrics().height;
        let quiet = session.create_solid_brush(theme.text_secondary)?;
        let faint = session.create_solid_brush(with_alpha(theme.text_secondary, 0.2))?;
        let brush = session.create_solid_brush(ink)?;
        let soft = fill(0).unwrap_or(with_alpha(ink, 0.25));
        let mut top = area.top;
        if let Some(label) = plot.label.as_deref().filter(|_| plot.legend) {
            let name = text(label)?;
            let (swatch, gap) = (2.0 * line_h, 5.0);
            let room = area.width() - swatch - gap - name.metrics().width;
            let left = area.left + (room / 2.0).max(0.0);
            brush.set_color(if plot.bar {
                fill(0).unwrap_or(ink)
            } else {
                ink
            });
            let mark = Rect::from_xywh(left, top + 3.0, swatch, line_h - 6.0);
            session.fill_rect(&mark, &brush);
            session.draw_text_layout(Vector2::new(left + swatch + gap, top), &name, &quiet);
            top += line_h + 4.0;
        }
        // The plot: half a line over it for the top tick's text, the labels' line under it.
        let top = top + if plot.y.display { line_h / 2.0 } else { 2.0 };
        let (bottom, names_top) = plot_bottom(area.bottom, line_h, plot.x.display, plot.y.display);
        let tall = (bottom - top).max(1.0);
        let (min, max) = (plot.y.min, plot.y.max);
        let scale = Scale::of(&plot.data, plot.bar, min, max, f64::from(tall / line_h));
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
        let n = plot.labels.len().max(plot.data.len());
        if n == 0 {
            return Ok(());
        }
        // A bar stands in the middle of its share of the width; a line goes from edge to edge.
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
                session.draw_text_layout(Vector2::new(x, names_top), &name, &quiet);
            }
        }
        let zero = y_of(0.0);
        let points =
            (plot.data.iter().enumerate()).map(|(i, v)| v.map(|v| Vector2::new(x_of(i), y_of(v))));
        let points: Vec<Option<Vector2>> = points.collect();
        if plot.bar {
            // Chart.js's bar: 0.8 of its share times 0.9.
            let half = wide / n as f32 * 0.36;
            let border = plot.border_width.filter(|w| *w > 0.0);
            for (i, p) in points.iter().enumerate() {
                let Some(p) = p else { continue };
                let bar = Rect {
                    left: p.x - half,
                    top: p.y.min(zero),
                    right: p.x + half,
                    bottom: p.y.max(zero),
                };
                brush.set_color(fill(i).unwrap_or(ink));
                session.fill_rect(&bar, &brush);
                if let Some(width) = border.filter(|_| plot.border_color.is_some()) {
                    brush.set_color(ink);
                    session.draw_rect(&bar, &brush, width);
                }
            }
            return Ok(());
        }
        // A line breaks where a value is missing.
        for run in points.split(Option::is_none) {
            let run: Vec<Vector2> = run.iter().flatten().copied().collect();
            if let (true, [first, .., last]) = (plot.fill, run.as_slice()) {
                let mut figure = (session.path_builder(true)?).begin(Vector2::new(first.x, zero));
                for p in &run {
                    figure = figure.line_to(*p);
                }
                let shape = figure.line_to(Vector2::new(last.x, zero)).close();
                brush.set_color(soft);
                session.fill_path(&shape.build()?, &brush);
            }
            brush.set_color(ink);
            for pair in run.windows(2) {
                session.draw_line(pair[0], pair[1], &brush, plot.border_width.unwrap_or(3.0));
            }
        }
        // Chart.js's points, where they have room.
        if n == 1 || wide / (n - 1) as f32 >= 8.0 {
            for p in points.iter().flatten() {
                session.fill_ellipse(&Ellipse::circle(*p, 3.0), &brush);
            }
        }
        Ok(())
    }
}

/// Where a plot ends and where the row of the labels under it starts, for a chart whose area
/// ends at `area_bottom` (`x`, `y`: the two axes show). The lowest number of the value axis
/// stands half a line under the plot's end, and a line chart's first label stands under that
/// axis, so the labels' row starts under that number: 11 DIPs down, Chart.js's tick mark of 8
/// and its padding of 3, or more for a taller line.
fn plot_bottom(area_bottom: f32, line_h: f32, x: bool, y: bool) -> (f32, f32) {
    let gap = match (x, y) {
        (true, true) => (line_h / 2.0 + 2.0).max(11.0),
        (true, false) | (false, false) => 2.0,
        (false, true) => line_h / 2.0,
    };
    let bottom = area_bottom - gap - if x { line_h } else { 0.0 };
    (bottom, bottom + gap)
}

#[cfg(test)]
mod tests {
    use super::plot_bottom;

    /// A line chart's first label stands under the value axis: it starts under the lowest
    /// number of that axis, whose lower half hangs under the plot's end, and ends at the
    /// area's end. Without the value axis, and without labels, nothing moves.
    #[test]
    fn the_labels_under_a_chart_start_under_the_value_axis_lowest_number() {
        let line_h = 14.6;
        let (bottom, names) = plot_bottom(170.0, line_h, true, true);
        assert!(names >= bottom + line_h / 2.0 + 2.0, "{bottom} {names}");
        assert_eq!(names - bottom, 11.0);
        assert!((names + line_h - 170.0).abs() < 0.001);
        // A taller line: its half and 2 DIPs.
        let (bottom, names) = plot_bottom(170.0, 24.0, true, true);
        assert_eq!(names - bottom, 14.0);
        // No value axis: the labels 2 DIPs under the plot, as before; no labels: half a line
        // for the lowest number, or 2 DIPs.
        assert_eq!(
            plot_bottom(170.0, line_h, true, false),
            (170.0 - line_h - 2.0, 170.0 - line_h)
        );
        assert_eq!(
            plot_bottom(170.0, line_h, false, true).0,
            170.0 - line_h / 2.0
        );
        assert_eq!(plot_bottom(170.0, line_h, false, false).0, 168.0);
    }
}
