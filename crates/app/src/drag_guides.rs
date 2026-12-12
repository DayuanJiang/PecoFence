//! Alignment guides while a fence is dragged or resized (`snapping.guideLines`): thin
//! click-through layered windows along the edges it lines up with and the screen centre lines
//! it snapped to. Lines and gap labels share a layer above the instance's visible fences.
//! Alignment lines fade in and out over 83 ms (`layer_fade`).

use crate::layer_fade::FadingLayer;
use pecofence_platform::frameclock::FrameClock;
use pecofence_platform::layered::LayeredImage;
use pecofence_platform::window::{self, ClassOptions, WindowClass};
use pecofence_platform::{HWND, desktop};
use pecofence_render::{
    ColorF, ParagraphAlignment, Rect, RenderStack, RoundedRect, TextAlignment, TextFormat,
};
use std::rc::Rc;
use std::time::Instant;
use windows_core::Result;

pub const DRAG_GUIDE_CLASS: &str = "PecoFence.DragGuide";

/// How far a guide runs past the edges it joins, fading out, in DIPs.
const OVERHANG_DIP: f32 = 12.0;

/// One guide in screen px: a vertical line at x = `at` (horizontal at y = `at` otherwise),
/// running from `from` to `to` along it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GuideLine {
    pub vertical: bool,
    pub at: i32,
    pub from: i32,
    pub to: i32,
}

/// The reference gap and the actual gap on one row or column of a group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SpacingGuide {
    pub vertical: bool,
    pub at: i32,
    pub reference: Option<[i32; 2]>,
    pub actual: [i32; 2],
    pub snapped: bool,
}

impl SpacingGuide {
    fn paint(self, scale: f32, stack: &RenderStack) -> Result<(LayeredImage, i32, i32)> {
        let format = TextFormat::new("Segoe UI", 11.0 * scale)?
            .with_alignment(TextAlignment::Center)
            .with_paragraph_alignment(ParagraphAlignment::Center);
        let spans: Vec<_> = self.reference.into_iter().chain([self.actual]).collect();
        let labels: Vec<_> = spans.iter().map(|[a, b]| format_gap(b - a)).collect();
        let width = labels
            .iter()
            .map(|label| pecofence_render::text::measure_width(label, &format))
            .fold(0.0, f32::max)
            + 10.0 * scale;
        let height = (17.0 * scale).ceil();
        let first = self
            .reference
            .map_or(self.actual[0], |r| r[0].min(self.actual[0]));
        let last = self
            .reference
            .map_or(self.actual[1], |r| r[1].max(self.actual[1]));
        let pad = if self.vertical { height } else { width }.ceil() as i32 / 2 + 2;
        let start = first - pad;
        let length = last - first + pad * 2;
        let gap_from_line = 5.0 * scale;
        let (w, h, x, y) = if self.vertical {
            (
                (width + gap_from_line + 3.0).ceil() as i32,
                length,
                self.at - 2,
                start,
            )
        } else {
            (
                length,
                (height + gap_from_line + 3.0).ceil() as i32,
                start,
                self.at - (height + gap_from_line).ceil() as i32,
            )
        };
        let canvas = stack.create_render_target(w as u32, h as u32)?;
        canvas.draw(|session| {
            session.clear(ColorF::TRANSPARENT);
            let ink = session.create_solid_brush(ColorF::from_rgba8(255, 255, 255, 255))?;
            let fill = session.create_solid_brush(ColorF::from_rgba8(27, 35, 44, 245))?;
            let color = if self.snapped {
                ColorF::from_rgba8(123, 220, 255, 255)
            } else {
                ColorF::from_rgba8(255, 255, 255, 220)
            };
            let line = session.create_solid_brush(color)?;
            let pixel = scale.round();
            for ([a, b], label) in spans.into_iter().zip(&labels) {
                let a = (a - start) as f32;
                let b = (b - start) as f32;
                let center = (a + b) * 0.5;
                let chip = if self.vertical {
                    session.fill_rect(&Rect::from_xywh(2.0, a, pixel, (b - a).max(pixel)), &line);
                    for edge in [a, b] {
                        session.fill_rect(&Rect::from_xywh(0.0, edge, 5.0, pixel), &line);
                    }
                    Rect::from_xywh(2.0 + gap_from_line, center - height * 0.5, width, height)
                } else {
                    let row = (self.at - y) as f32;
                    session.fill_rect(&Rect::from_xywh(a, row, (b - a).max(pixel), pixel), &line);
                    for edge in [a, b] {
                        session.fill_rect(&Rect::from_xywh(edge, row - 2.0, pixel, 5.0), &line);
                    }
                    Rect::from_xywh(center - width * 0.5, 0.0, width, height)
                };
                session.fill_rounded_rect(&RoundedRect::uniform(chip, 4.0 * scale), &fill);
                session.draw_text(label, &format, &chip, &ink);
            }
            Ok(())
        })?;
        Ok((LayeredImage::new(w, h, &canvas.read_pixels()?)?, x, y))
    }
}

fn format_gap(px: i32) -> String {
    format!("{px} px")
}

struct SpacingWindow {
    layer: FadingLayer,
    last: Option<(SpacingGuide, u32)>,
}

/// Window bounds (x, y, w, h) of `line` and the width of its dark edges, at `scale`: a 1 DIP
/// white core centred on the edge between a dark hairline on each side.
fn bounds(line: &GuideLine, scale: f32) -> ((i32, i32, i32, i32), i32, i32) {
    let core = scale.round().max(1.0) as i32;
    let hair = (scale * 0.5).round().max(1.0) as i32;
    let overhang = (OVERHANG_DIP * scale).round() as i32;
    let across = line.at - core / 2 - hair;
    let thick = core + 2 * hair;
    let along = line.from - overhang;
    let len = line.to - line.from + 2 * overhang;
    let rect = if line.vertical {
        (across, along, thick, len)
    } else {
        (along, across, len, thick)
    };
    (rect, hair, overhang)
}

/// Premultiplied BGRA for a `w` x `h` px guide: white core, dark edges, ends fading out over
/// `fade` px.
fn render(w: i32, h: i32, vertical: bool, hair: i32, fade: i32) -> Vec<u8> {
    let (across, along) = if vertical { (w, h) } else { (h, w) };
    let mut bgra = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let (a, l) = if vertical { (x, y) } else { (y, x) };
            let end = ((l.min(along - 1 - l) as f32 + 0.5) / fade.max(1) as f32).min(1.0);
            let core = a >= hair && a < across - hair;
            let (c, alpha) = if core {
                (1.0, 0.9 * end)
            } else {
                (0.0, 0.4 * end)
            };
            let i = ((y * w + x) * 4) as usize;
            let v = (c * alpha * 255.0f32).round() as u8;
            bgra[i] = v;
            bgra[i + 1] = v;
            bgra[i + 2] = v;
            bgra[i + 3] = (alpha * 255.0).round() as u8;
        }
    }
    bgra
}

struct LineWindow {
    layer: FadingLayer,
    /// Size and direction of the presented bitmap; a pure move only repositions the window.
    last: Option<(i32, i32, bool)>,
}

impl LineWindow {
    fn create(class: &WindowClass, frames: Rc<FrameClock>) -> Result<Self> {
        Ok(Self {
            layer: FadingLayer::create(class, "drag guide", frames)?,
            last: None,
        })
    }

    fn show(&mut self, line: &GuideLine, scale: f32) {
        let ((x, y, w, h), hair, fade) = bounds(line, scale);
        if w <= 0 || h <= 0 {
            self.hide();
            return;
        }
        let window = self.layer.window();
        if self.last == Some((w, h, line.vertical)) {
            let _ = window.set_bounds_z(x, y, w, h, window::ZOrder::Keep, window::swp::NOSIZE);
        } else {
            let presented = LayeredImage::new(w, h, &render(w, h, line.vertical, hair, fade))
                .and_then(|img| img.present(window.hwnd(), x, y, self.layer.alpha()));
            if let Err(e) = presented {
                tracing::warn!(error = %e, "drag guide present failed");
                return;
            }
            self.last = Some((w, h, line.vertical));
        }
        self.layer.show();
    }

    fn hide(&mut self) {
        self.layer.hide();
    }
}

pub struct DragGuides {
    class: WindowClass,
    /// One window per guide on screen, created on first use and reused.
    lines: Vec<LineWindow>,
    spacing: Vec<SpacingWindow>,
    margins: Vec<SpacingWindow>,
    /// The app's frame clock: the guides' fades are ticked on it (`tick`).
    frames: Rc<FrameClock>,
}

impl DragGuides {
    pub fn create(frames: Rc<FrameClock>) -> Result<Self> {
        Ok(Self {
            class: WindowClass::register(DRAG_GUIDE_CLASS, ClassOptions::default())?,
            lines: Vec::new(),
            spacing: Vec::new(),
            margins: Vec::new(),
            frames,
        })
    }

    /// One frame of the guides' fades. Returns true while one is still on its way.
    pub fn tick(&mut self, now: Instant) -> bool {
        let mut more = false;
        for w in &mut self.lines {
            more |= w.layer.tick(now);
        }
        for spacing in self.spacing.iter_mut().chain(&mut self.margins) {
            more |= spacing.layer.tick(now);
        }
        more
    }

    /// Updates the alignment lines for this drag.
    pub fn show(&mut self, lines: &[GuideLine], dpi: u32) {
        while self.lines.len() < lines.len() {
            match LineWindow::create(&self.class, self.frames.clone()) {
                Ok(w) => self.lines.push(w),
                Err(e) => {
                    tracing::warn!(error = %e, "drag guide window unavailable");
                    break;
                }
            }
        }
        let scale = dpi.max(96) as f32 / 96.0;
        for (i, w) in self.lines.iter_mut().enumerate() {
            match lines.get(i) {
                Some(line) => w.show(line, scale),
                None => w.hide(),
            }
        }
    }

    pub(super) fn show_spacing(
        &mut self,
        measures: &[SpacingGuide],
        stack: Option<&RenderStack>,
        dpi: u32,
    ) {
        render_spacing(
            &self.class,
            &self.frames,
            &mut self.spacing,
            "spacing guide",
            measures,
            stack,
            dpi,
        );
    }

    pub(super) fn show_margins(
        &mut self,
        measures: &[SpacingGuide],
        stack: Option<&RenderStack>,
        dpi: u32,
    ) {
        render_spacing(
            &self.class,
            &self.frames,
            &mut self.margins,
            "group spacing guide",
            measures,
            stack,
            dpi,
        );
    }

    /// Stack from bottom to top so that a label wider than its gap can cross either fence.
    /// Following the front fence also keeps the guides in its native z-order band.
    pub(super) fn restack(&self, is_fence: impl Fn(HWND) -> bool) {
        let mut visible = self
            .lines
            .iter()
            .map(|w| &w.layer)
            .chain(self.spacing.iter().chain(&self.margins).map(|w| &w.layer))
            .filter(|layer| layer.is_shown())
            .peekable();
        if visible.peek().is_none() {
            return;
        }
        let Some(mut below) = desktop::top_level_windows()
            .into_iter()
            .find(|&w| is_fence(w) && desktop::has_visible_surface(w))
        else {
            return;
        };
        for layer in visible {
            let guide = layer.window().hwnd();
            desktop::insert_each_directly_above(&[(guide, below)]);
            below = guide;
        }
    }

    pub(super) fn shown_spacing(&self) -> Vec<SpacingGuide> {
        self.spacing
            .iter()
            .chain(&self.margins)
            .filter(|w| w.layer.is_shown())
            .filter_map(|w| w.last.map(|(guide, _)| guide))
            .collect()
    }

    pub fn hide(&mut self) {
        for w in &mut self.lines {
            w.hide();
        }
        for spacing in self.spacing.iter_mut().chain(&mut self.margins) {
            spacing.layer.hide_now();
        }
    }

    /// Window rects of the guides on screen, for test dumps.
    pub fn shown(&self) -> Vec<pecofence_platform::RECT> {
        self.lines
            .iter()
            .filter(|w| w.layer.is_shown())
            .map(|w| w.layer.window().window_rect())
            .collect()
    }
}

fn render_spacing(
    class: &WindowClass,
    frames: &Rc<FrameClock>,
    windows: &mut Vec<SpacingWindow>,
    title: &str,
    measures: &[SpacingGuide],
    stack: Option<&RenderStack>,
    dpi: u32,
) {
    let wanted = if stack.is_some() { measures.len() } else { 0 };
    for (i, &guide) in measures.iter().enumerate() {
        let Some(stack) = stack else { break };
        if i == windows.len() {
            let Ok(layer) = FadingLayer::create(class, title, frames.clone()) else {
                break;
            };
            windows.push(SpacingWindow { layer, last: None });
        }
        let window = &mut windows[i];
        let hwnd = window.layer.window().hwnd();
        if window.last != Some((guide, dpi)) || !window.layer.is_shown() {
            let painted = guide
                .paint(dpi.max(96) as f32 / 96.0, stack)
                .and_then(|(image, x, y)| image.present(hwnd, x, y, u8::MAX));
            if let Err(error) = painted {
                tracing::warn!(%error,"spacing guide present failed");
                window.layer.hide_now();
                continue;
            }
            window.last = Some((guide, dpi));
        }
        window.layer.show_with_animation(false);
    }
    for unused in windows.iter_mut().skip(wanted) {
        unused.layer.hide_now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gap_labels_stay_above_sibling_fences_and_below_unrelated_windows() -> Result<()> {
        let frames = Rc::new(FrameClock::start(|| {}));
        let mut guides = DragGuides::create(frames.clone())?;
        let fixture = |title| -> Result<_> {
            let w = window::create_click_through(&guides.class, title)?;
            w.set_bounds(-10000, -10000, 20, 20)?;
            w.show_no_activate();
            Ok(w)
        };
        let a = fixture("left fence")?;
        let b = fixture("right fence")?;
        let app = fixture("unrelated window")?;
        for (pool, name) in [
            (&mut guides.spacing, "spacing"),
            (&mut guides.margins, "margin"),
        ] {
            let mut layer = FadingLayer::create(&guides.class, name, frames.clone())?;
            layer.window().set_bounds(-10000, -10000, 20, 20)?;
            layer.show_with_animation(false);
            pool.push(SpacingWindow { layer, last: None });
        }
        let spacing = guides.spacing[0].layer.window().hwnd();
        let margin = guides.margins[0].layer.window().hwnd();
        for (front, back) in [(a.hwnd(), b.hwnd()), (b.hwnd(), a.hwnd())] {
            desktop::insert_after(front, app.hwnd())?;
            desktop::insert_after(back, front)?;
            desktop::insert_after(spacing, back)?;
            desktop::insert_after(margin, spacing)?;
            guides.restack(|w| w == front || w == back);
            let expected = [app.hwnd(), margin, spacing, front, back];
            let actual: Vec<_> = desktop::top_level_windows()
                .into_iter()
                .filter(|w| expected.contains(w))
                .collect();
            assert_eq!(actual, expected);
        }
        Ok(())
    }

    #[test]
    fn spacing_labels_preserve_a_pixel_of_manual_adjustment_at_high_dpi() {
        assert_eq!(format_gap(36), "36 px");
        assert_eq!(format_gap(37), "37 px");
        assert_eq!(format_gap(35), "35 px");
    }

    /// At 200 % the core is 2 px straddling the edge with a 1 px dark hairline each side, and
    /// the line runs 24 px past both ends.
    #[test]
    fn guide_straddles_the_edge_and_overhangs_both_ends() {
        let line = GuideLine {
            vertical: true,
            at: 100,
            from: 50,
            to: 250,
        };
        let ((x, y, w, h), hair, fade) = bounds(&line, 2.0);
        assert_eq!((x, w, hair), (98, 4, 1));
        assert_eq!((y, h, fade), (26, 248, 24));
        let px = render(w, h, true, hair, fade);
        let at = |x: i32, y: i32| px[((y * w + x) * 4 + 3) as usize];
        assert_eq!(at(1, h / 2), 230, "white core");
        assert_eq!(at(0, h / 2), 102, "dark hairline");
        assert!(at(1, 0) < 10, "fades out at the end");
        let flat = GuideLine {
            vertical: false,
            ..line
        };
        let ((_, fy, fw, fh), _, _) = bounds(&flat, 1.0);
        assert_eq!((fy, fw, fh), (99, 224, 3));
    }
}
