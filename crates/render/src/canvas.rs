//! A light plugin's canvas: its drawing steps.

use super::*;

impl FenceChrome {
    /// A plugin's drawing in `area` (the fence's width, the canvas' height): its steps in
    /// order, in DIPs from the area's top left, clipped to it. `pictures` holds each image
    /// step's picture.
    pub(super) fn draw_canvas(
        &self,
        session: &DrawingSession<'_>,
        theme: &Theme,
        canvas: &Canvas,
        pictures: &[Option<ScriptImageDraw<'_>>],
        area: Rect,
        bitmaps: &RefCell<crate::bitmaps::BitmapCache>,
    ) -> Result<()> {
        let _clip = pecofence_platform::d2d::push_axis_aligned_clip(
            session.raw(),
            area.left,
            area.top,
            area.right,
            area.bottom,
        )?;
        let ink = session.create_solid_brush(theme.text_primary)?;
        let at = |v: &[f32], i: usize| v.get(i).copied().unwrap_or(0.0);
        let p = |v: &[f32], i: usize| Vector2::new(area.left + at(v, i), area.top + at(v, i + 1));
        for (k, step) in canvas.draw.iter().enumerate() {
            let stroke = plugin_color(theme, step.color.as_deref()).unwrap_or(theme.text_primary);
            let fill = plugin_color(theme, step.fill.as_deref());
            let outline = step.color.is_some() || fill.is_none();
            let width = step.width.unwrap_or(1.0).clamp(0.0, 64.0);
            if let Some(v) = &step.line {
                ink.set_color(stroke);
                session.draw_line(p(v, 0), p(v, 2), &ink, width);
            } else if let Some(v) = &step.rect {
                let r = Rect::from_xywh(
                    area.left + at(v, 0),
                    area.top + at(v, 1),
                    at(v, 2),
                    at(v, 3),
                );
                let r = RoundedRect::uniform(r, step.radius.unwrap_or(0.0).max(0.0));
                if let Some(f) = fill {
                    ink.set_color(f);
                    session.fill_rounded_rect(&r, &ink);
                }
                if outline {
                    ink.set_color(stroke);
                    session.draw_rounded_rect(&r, &ink, width);
                }
            } else if let Some(v) = &step.circle {
                let e = Ellipse::circle(p(v, 0), at(v, 2).max(0.0));
                if let Some(f) = fill {
                    ink.set_color(f);
                    session.fill_ellipse(&e, &ink);
                }
                if outline {
                    ink.set_color(stroke);
                    session.draw_ellipse(&e, &ink, width);
                }
            } else if let Some(text) = &step.text {
                let format = self.plugin_format(
                    step.size.unwrap_or(14.0).clamp(4.0, 400.0),
                    step.bold,
                    false,
                )?;
                let room = (area.width() - at(&step.at, 0)).max(1.0);
                let layout = self.layout_in(text, &format, room, f32::MAX)?;
                ink.set_color(stroke);
                session.draw_text_layout_color(p(&step.at, 0), &layout, &ink);
            } else if let Some(Some(picture)) = pictures.get(k)
                && let Ok(bitmap) =
                    bitmaps
                        .borrow_mut()
                        .get_or_upload(session, picture.key, picture.image)
            {
                let (w, h) = (picture.image.width as f32, picture.image.height as f32);
                let (dw, dh) = match step.at.len() {
                    4.. => (at(&step.at, 2), at(&step.at, 3)),
                    _ => (w, h),
                };
                let to = Rect::from_xywh(
                    area.left + at(&step.at, 0),
                    area.top + at(&step.at, 1),
                    dw,
                    dh,
                );
                session.draw_bitmap(&bitmap, &to, 1.0);
            }
        }
        Ok(())
    }
}
