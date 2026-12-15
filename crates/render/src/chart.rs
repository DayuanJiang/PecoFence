//! A light plugin's chart.

use super::*;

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
}
