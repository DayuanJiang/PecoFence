//! White outline while a fence is dragged: the spot it will land on when let go over another
//! fence (`FenceDropped` moves it to the nearest free spot), or the fence it will join as a tab
//! when its title is over that fence's title. A click-through layered window placed directly
//! below the dragged fence (so above the fence it outlines). It fades in and out (83 ms,
//! `layer_fade`).

use crate::fence_window::jelly::{DragPressure, Jelly};
use crate::layer_fade::FadingLayer;
use pecofence_platform::frameclock::FrameClock;
use pecofence_platform::layered::LayeredImage;
use pecofence_platform::window::{self, ClassOptions, WindowClass};
use pecofence_platform::{HWND, RECT, desktop};
use pecofence_render::{
    ColorF, ParagraphAlignment, Rect, RenderStack, RoundedRect, TextFormat, Theme,
};
use std::rc::Rc;
use std::time::Instant;
use windows_core::Result;

pub const DROP_PREVIEW_CLASS: &str = "PecoFence.DropPreview";

pub struct DropPreview {
    _class: WindowClass,
    layer: FadingLayer,
    /// Size, DPI and corner radius of the presented outline; a pure move only repositions the
    /// window.
    last: Option<(i32, i32, u32, f32)>,
    tile: Option<DraggedTile>,
    structure: Option<StructurePreview>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CardKind {
    Tab,
    Group,
    Child,
}

#[derive(Debug, PartialEq)]
pub(crate) struct PreviewCard {
    pub rect: RECT,
    pub name: String,
    pub kind: CardKind,
}

#[derive(PartialEq)]
struct StructurePreview {
    cards: Vec<PreviewCard>,
    dpi: u32,
    light: ColorF,
    fill: ColorF,
    text: ColorF,
}

impl StructurePreview {
    fn paint(&self, stack: &RenderStack) -> Result<(LayeredImage, i32, i32)> {
        let Some(bounds) = self.cards.iter().map(|card| card.rect).reduce(|a, b| RECT {
            left: a.left.min(b.left),
            top: a.top.min(b.top),
            right: a.right.max(b.right),
            bottom: a.bottom.max(b.bottom),
        }) else {
            return Err(windows_core::Error::empty());
        };
        let (w, h) = (bounds.right - bounds.left, bounds.bottom - bounds.top);
        let scale = self.dpi.max(96) as f32 / 96.0;
        let canvas = stack.create_render_target(w as u32, h as u32)?;
        canvas.draw(|session| {
            session.clear(ColorF::TRANSPARENT);
            let ink = session.create_solid_brush(self.text)?;
            let accent = session.create_solid_brush(self.light)?;
            let text = TextFormat::new("Segoe UI", 12.0 * scale)?
                .with_paragraph_alignment(ParagraphAlignment::Center);
            let heading = TextFormat::new_bold("Segoe UI", 14.0 * scale)?
                .with_paragraph_alignment(ParagraphAlignment::Center);
            for card in &self.cards {
                let pad = if card.kind == CardKind::Group {
                    11.0
                } else {
                    1.15
                } * scale;
                let width = (card.rect.right - card.rect.left) as f32 - pad * 2.0;
                let group_title = card.kind == CardKind::Group;
                let y_inset = if group_title { 5.0 * scale } else { pad };
                let height = (card.rect.bottom - card.rect.top) as f32 - y_inset * 2.0;
                let height = if group_title {
                    height.min(26.0 * scale)
                } else {
                    height
                };
                if width < 2.0 || height < 2.0 {
                    continue;
                }
                let rect = Rect::from_xywh(
                    (card.rect.left - bounds.left) as f32 + pad,
                    (card.rect.top - bounds.top) as f32 + y_inset,
                    width,
                    height,
                );
                let radius = if card.kind == CardKind::Tab { 5.0 } else { 8.0 } * scale;
                let body = RoundedRect::uniform(rect, radius.min(height * 0.5));
                let alpha = match card.kind {
                    CardKind::Group => 1.0,
                    CardKind::Child => 0.86,
                    CardKind::Tab => 0.89,
                };
                let background = session.create_solid_brush(ColorF::new(
                    self.fill.r,
                    self.fill.g,
                    self.fill.b,
                    alpha,
                ))?;
                // The destination's own rim frames the group. Filled child
                // cards show nesting without tracing another set of outlines.
                session.fill_rounded_rect(&body, &background);
                if card.kind == CardKind::Tab {
                    let slot = Rect::from_xywh(
                        rect.left + 5.0 * scale,
                        rect.bottom - 3.0 * scale,
                        (width - 10.0 * scale).max(0.0),
                        1.4 * scale,
                    );
                    session.fill_rect(&slot, &accent);
                }
                let width = width - 12.0 * scale;
                if width >= 8.0 * scale && height >= 13.0 * scale {
                    let format = if group_title { &heading } else { &text };
                    let label = pecofence_render::text::fit_width(&card.name, format, width);
                    let pos = Rect::from_xywh(
                        rect.left + 6.0 * scale,
                        rect.top,
                        width,
                        height.min(26.0 * scale),
                    );
                    session.draw_text(&label, format, &pos, &ink);
                }
            }
            Ok(())
        })?;
        Ok((
            LayeredImage::new(w, h, &canvas.read_pixels()?)?,
            bounds.left,
            bounds.top,
        ))
    }
}

struct DraggedTile {
    icon: Rc<pecofence_render::Image>,
    at: (i32, i32),
    image: Option<([i32; 6], LayeredImage)>,
    jelly: Jelly,
    last_frame: Instant,
}

impl DraggedTile {
    fn paint(&mut self, window: &window::Window, alpha: u8) -> Result<()> {
        let (w, h) = (self.icon.width, self.icon.height);
        let ([px, py], [sx, sy], [left, top, right, bottom]) = self.jelly.pose(w as f32, h as f32);
        let w_scaled = (sx * w as f32).round().max(1.0) as i32;
        let h_scaled = (sy * h as f32).round().max(1.0) as i32;
        let x0 = ((left * sx).round() as i32).min(w_scaled - 1);
        let y0 = ((top * sy).round() as i32).min(h_scaled - 1);
        let x1 = (w_scaled - (right * sx).round() as i32).max(x0 + 1);
        let y1 = (h_scaled - (bottom * sy).round() as i32).max(y0 + 1);
        let key = [w_scaled, h_scaled, x0, y0, x1, y1];
        if self.image.as_ref().is_none_or(|(cached, _)| *cached != key) {
            let mut pixels = Vec::with_capacity(((x1 - x0) * (y1 - y0) * 4) as usize);
            for y in y0 as u32..y1 as u32 {
                for x in x0 as u32..x1 as u32 {
                    let pixel =
                        (y * h / h_scaled as u32 * w + x * w / w_scaled as u32) as usize * 4;
                    pixels.extend_from_slice(&self.icon.bgra[pixel..pixel + 4]);
                }
            }
            self.image = Some((key, LayeredImage::new(x1 - x0, y1 - y0, &pixels)?));
        }
        if let Some((_, image)) = &self.image {
            image.present(
                window.hwnd(),
                self.at.0 - w as i32 / 2 + (px * (1.0 - sx)).round() as i32 + x0,
                self.at.1 - h as i32 / 2 + (py * (1.0 - sy)).round() as i32 + y0,
                alpha,
            )?;
        }
        Ok(())
    }
}

/// Premultiplied BGRA outline for a `w` x `h` px rectangle with `radius_dip` corners (the
/// fences' own): a light wash, a white 2 DIP stroke and a dark 1 DIP hairline outside it,
/// readable on light and dark wallpapers.
fn render(w: i32, h: i32, scale: f32, radius_dip: f32) -> Vec<u8> {
    let radius = (radius_dip * scale).min(w.min(h) as f32 * 0.5);
    let stroke = 2.0 * scale;
    let hair = 1.0 * scale;
    let mut bgra = vec![0u8; (w * h * 4) as usize];
    // Signed distance to the rounded rectangle's edge (negative inside).
    let sdf = |fx: f32, fy: f32| -> f32 {
        let dx = (fx - w as f32 / 2.0).abs() - (w as f32 / 2.0 - radius);
        let dy = (fy - h as f32 / 2.0).abs() - (h as f32 / 2.0 - radius);
        (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - radius
    };
    let band = |d: f32, from: f32, to: f32| {
        ((d - from + 0.5).clamp(0.0, 1.0)) * ((to - d + 0.5).clamp(0.0, 1.0))
    };
    for y in 0..h {
        for x in 0..w {
            let d = sdf(x as f32 + 0.5, y as f32 + 0.5);
            // Inside out: wash, then the white stroke, then the dark hairline at the edge.
            let hairline = band(d, -hair, 0.0);
            let white = band(d, -hair - stroke, -hair);
            let wash = band(d, f32::MIN / 2.0, -hair - stroke);
            let (mut r, mut a) = (0.0f32, 0.0f32);
            let mut over = |c: f32, alpha: f32| {
                r = c * alpha + r * (1.0 - alpha);
                a = alpha + a * (1.0 - alpha);
            };
            over(1.0, 0.14 * wash);
            over(1.0, 0.92 * white);
            over(0.0, 0.45 * hairline);
            let i = ((y * w + x) * 4) as usize;
            let c = (r * 255.0).round() as u8;
            bgra[i] = c;
            bgra[i + 1] = c;
            bgra[i + 2] = c;
            bgra[i + 3] = (a * 255.0).round() as u8;
        }
    }
    bgra
}

impl DropPreview {
    pub fn create(frames: Rc<FrameClock>) -> Result<Self> {
        let class = WindowClass::register(DROP_PREVIEW_CLASS, ClassOptions::default())?;
        let layer = FadingLayer::create(&class, "drop preview", frames)?;
        Ok(Self {
            _class: class,
            layer,
            last: None,
            tile: None,
            structure: None,
        })
    }

    /// Shows the outline at `rect` (screen px), directly below `dragged` in the z-order.
    pub fn show_at(&mut self, rect: RECT, dpi: u32, radius_dip: f32, dragged: HWND) {
        self.structure = None;
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        if w <= 0 || h <= 0 {
            return;
        }
        let window = self.layer.window();
        if self.last == Some((w, h, dpi, radius_dip)) {
            let _ = window.set_bounds_z(
                rect.left,
                rect.top,
                w,
                h,
                window::ZOrder::Keep,
                window::swp::NOSIZE,
            );
        } else {
            let scale = dpi.max(96) as f32 / 96.0;
            let presented =
                LayeredImage::new(w, h, &render(w, h, scale, radius_dip)).and_then(|img| {
                    img.present(window.hwnd(), rect.left, rect.top, self.layer.alpha())
                });
            if let Err(e) = presented {
                tracing::warn!(error = %e, "drop preview present failed");
                return;
            }
            self.last = Some((w, h, dpi, radius_dip));
        }
        let _ = desktop::insert_after(window.hwnd(), dragged);
        self.layer.show();
    }

    pub(crate) fn show_structure(
        &mut self,
        cards: Vec<PreviewCard>,
        dpi: u32,
        theme: &Theme,
        stack: &RenderStack,
        underneath: HWND,
    ) {
        if cards.is_empty() {
            self.clear_structure();
            return;
        }
        // A new group's opaque caption replaces the old one as soon as it
        // appears. A shared alpha fade would show both captions in the same slot.
        let animate = !cards.iter().any(|card| card.kind == CardKind::Group);
        let picture = StructurePreview {
            cards,
            dpi,
            light: theme.accent,
            fill: theme.solid_fill,
            text: theme.text_primary,
        };
        if self.structure.as_ref() != Some(&picture) || !self.layer.is_shown() {
            let alpha = if animate { self.layer.alpha() } else { u8::MAX };
            let rendered = picture
                .paint(stack)
                .and_then(|(image, x, y)| image.present(self.layer.window().hwnd(), x, y, alpha));
            if let Err(error) = rendered {
                tracing::warn!(%error, "fence drop structure preview failed");
                self.clear_structure();
                return;
            }
            self.last = None;
            self.structure = Some(picture);
        }
        self.layer.show_with_animation(animate);
        desktop::insert_each_directly_above(&[(self.layer.window().hwnd(), underneath)]);
    }

    pub(crate) fn clear_structure(&mut self) {
        if let Some(preview) = self.structure.take() {
            if preview
                .cards
                .iter()
                .any(|card| card.kind == CardKind::Group)
            {
                self.layer.hide_now();
            } else {
                self.layer.hide();
            }
        }
    }

    pub(crate) fn structure_cards(&self) -> &[PreviewCard] {
        if self.layer.is_shown() {
            self.structure
                .as_ref()
                .map_or(&[], |picture| picture.cards.as_slice())
        } else {
            &[]
        }
    }

    pub fn hide(&mut self) {
        let structure = self.structure.take().is_some();
        if self.tile.take().is_some() || structure {
            self.last = None;
        }
        if structure {
            self.layer.hide_now();
        } else {
            self.layer.hide();
        }
    }

    pub fn start_tile(&mut self, icon: Rc<pecofence_render::Image>, source: HWND, at: (i32, i32)) {
        self.last = None;
        self.structure = None;
        self.tile = Some(DraggedTile {
            icon,
            at,
            image: None,
            jelly: Jelly::default(),
            last_frame: Instant::now(),
        });
        let _ = desktop::insert_above(self.layer.window().hwnd(), source);
        self.layer.show();
    }

    pub(crate) fn reset_tile_jelly(&mut self) {
        if let Some(tile) = self.tile.as_mut() {
            tile.jelly = Jelly::default();
            let _ = tile.paint(self.layer.window(), self.layer.alpha());
        }
    }

    pub fn move_tile(&mut self, at: (i32, i32), pressure: Option<DragPressure>) -> bool {
        let Some(tile) = self.tile.as_mut() else {
            return false;
        };
        tile.at = at;
        if let Some(pressure) = pressure {
            tile.jelly.set_drag(pressure);
        } else {
            tile.jelly = Jelly::default();
        }
        let _ = tile.paint(self.layer.window(), self.layer.alpha());
        true
    }

    pub fn tile_rect(&self, at: (i32, i32)) -> Option<RECT> {
        let tile = self.tile.as_ref()?;
        let (w, h) = (tile.icon.width as i32, tile.icon.height as i32);
        let (left, top) = (at.0 - w / 2, at.1 - h / 2);
        Some(RECT {
            left,
            top,
            right: left + w,
            bottom: top + h,
        })
    }

    /// One frame of the outline's fade. Returns true while it is still on its way.
    pub fn tick(&mut self, now: Instant) -> bool {
        let fading = self.layer.tick(now);
        if let Some(tile) = self.tile.as_mut() {
            let seconds = now.saturating_duration_since(tile.last_frame).as_secs_f32();
            tile.last_frame = now;
            let moving = tile.jelly.step(seconds);
            let _ = tile.paint(self.layer.window(), self.layer.alpha());
            return fading || moving;
        }
        fading
    }

    /// The outline's window rect while it is on screen, for test dumps.
    pub fn shown(&self) -> Option<RECT> {
        self.layer
            .is_shown()
            .then(|| self.layer.window().window_rect())
    }
}
