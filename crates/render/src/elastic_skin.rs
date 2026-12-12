//! A shallow bevel over the elastic fence plate, painted with the existing D2D device.
use crate::contour::{self, Outline, Point, Pressure, PressureMode, add, dot, mul, sub};
use crate::gpu_bindings as b;
use crate::{ColorF, DrawingSession, RenderStack, Theme};
use std::mem::ManuallyDrop;
use windows_canvas::{GradientStop, Path, Rect};
use windows_core::{Interface, Result};
use windows_numerics::Vector2;

#[derive(PartialEq)]
pub struct Skin {
    pub outline: Vec<Point>,
    inner: Vec<Point>,
    crest: Vec<Point>,
    contacts: Vec<Pressure>,
    bounds: [f32; 4],
    scale: f32,
    shell_depth: f32,
}

pub struct Bevel<'a> {
    skin: &'a Skin,
    outside: Path,
    slope: Path,
    highlight: Path,
}

impl Skin {
    pub fn new(outline: Outline, mut contacts: Vec<Pressure>, scale: f32) -> Self {
        // Keep a shallow surface: the center and its controls stay in place
        // while the displaced material travels along the perimeter.
        for pressure in &mut contacts {
            let low = -13.0 * scale;
            let high = 13.0 * scale;
            pressure.depth = pressure.depth.clamp(low, high);
        }
        let shell_depth = contacts
            .iter()
            .filter(|pressure| pressure.mode != PressureMode::Tap)
            .map(|pressure| pressure.depth.abs())
            .fold(0.0, f32::max);
        let contour = contour::deform(outline, &contacts, scale);
        let mut inner = Vec::with_capacity(contour.len());
        let mut crest = Vec::with_capacity(contour.len());
        let [l, t, r, b] = outline.bounds;
        let max_width = ((r - l).min(b - t) * 0.38).max(0.5);
        for (i, &point) in contour.iter().enumerate() {
            let previous = contour[(i + contour.len() - 1) % contour.len()];
            let next = contour[(i + 1) % contour.len()];
            let tangent = sub(next, previous);
            let denom = dot(tangent, tangent).sqrt().max(0.01);
            let inward = [-tangent[1] / denom, tangent[0] / denom];
            let height = contacts
                .iter()
                .map(|p| p.depth.abs() * p.influence(point, scale))
                .fold(shell_depth * 0.27, f32::max);
            let width = (1.45 * scale + height * 1.12).min(max_width);
            inner.push(add(point, mul(inward, width)));
            crest.push(add(point, mul(inward, (width * 0.3).max(0.7 * scale))));
        }
        Self {
            outline: contour,
            inner,
            crest,
            contacts,
            bounds: outline.bounds,
            scale,
            shell_depth,
        }
    }

    /// Redraw the previous and current rim. The center stays cached even
    /// when an impact ripples through all four sides.
    pub fn damage(&self, next: &Self) -> Option<Vec<[i32; 4]>> {
        if self.bounds != next.bounds || self.scale != next.scale {
            return None;
        }
        let shell_depth = self.shell_depth.max(next.shell_depth);
        if shell_depth > 0.0 {
            let [l, t, r, b] = self.bounds;
            let rim = (shell_depth * 2.25 + 6.0 * self.scale).ceil();
            let top = (t + rim).min(b).ceil() as i32;
            let bottom = (b - rim).max(t + rim).min(b).floor() as i32;
            let left = (l + rim).min(r).ceil() as i32;
            let right = (r - rim).max(l + rim).min(r).floor() as i32;
            let mut strips = vec![
                [
                    l.floor() as i32,
                    (t - rim).max(0.0).floor() as i32,
                    r.ceil() as i32,
                    top,
                ],
                [l.floor() as i32, bottom, r.ceil() as i32, b.ceil() as i32],
                [l.floor() as i32, top, left, bottom],
                [right, top, r.ceil() as i32, bottom],
            ];
            strips.retain(|&[l, t, r, b]| l < r && t < b);
            return Some(strips);
        }
        let mut dirty: Vec<[i32; 4]> = Vec::new();
        for contact in self.contacts.iter().chain(&next.contacts) {
            let [x, y] = contact.point;
            let [nx, ny] = contact.direction;
            let cross = 38.0 * self.scale;
            let along = contact.half_span + 48.0 * self.scale;
            let dx = ny.abs() * along + nx.abs() * cross;
            let dy = nx.abs() * along + ny.abs() * cross;
            let [l, t, r, b] = self.bounds;
            let mut rect = [
                (x - dx).floor().max(l) as i32,
                (y - dy).floor().max(t) as i32,
                (x + dx).ceil().min(r) as i32,
                (y + dy).ceil().min(b) as i32,
            ];
            if rect[0] >= rect[2] || rect[1] >= rect[3] {
                continue;
            }
            let mut at = 0;
            while let Some(&other) = dirty.get(at) {
                if rect[0] <= other[2]
                    && rect[1] <= other[3]
                    && other[0] <= rect[2]
                    && other[1] <= rect[3]
                {
                    rect = [
                        rect[0].min(other[0]),
                        rect[1].min(other[1]),
                        rect[2].max(other[2]),
                        rect[3].max(other[3]),
                    ];
                    dirty.swap_remove(at);
                    at = 0;
                } else {
                    at += 1;
                }
            }
            dirty.push(rect);
        }
        Some(dirty)
    }

    pub fn bevel(&self, stack: &RenderStack) -> Result<Bevel<'_>> {
        let dip = self.scale.recip();
        Ok(Bevel {
            skin: self,
            outside: stack.contour_path(&self.outline, dip)?,
            slope: stack.contour_ring(&self.outline, &self.inner, dip)?,
            highlight: stack.contour_ring(&self.outline, &self.crest, dip)?,
        })
    }
}

/// The portion of a contour's cross section containing the given point.
fn cross_section(points: &[Point], axis: usize, at: f32, center: f32) -> Option<[f32; 2]> {
    let perpendicular = 1 - axis;
    let mut span = [f32::NEG_INFINITY, f32::INFINITY];
    let mut inside = false;
    for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
        if (a[perpendicular] > at) == (b[perpendicular] > at) {
            continue;
        }
        let t = (at - a[perpendicular]) / (b[perpendicular] - a[perpendicular]);
        let edge = a[axis] + (b[axis] - a[axis]) * t;
        if edge <= center {
            span[0] = span[0].max(edge);
        } else {
            span[1] = span[1].min(edge);
            inside = !inside;
        }
    }
    inside.then_some(span)
}

fn fit_decoration(points: &[Point], mut rect: Rect, scale: f32) -> Option<Rect> {
    let x = (rect.left + rect.right) * 0.5 * scale;
    let y = (rect.top + rect.bottom) * 0.5 * scale;
    let quarter = rect.width() * 0.25 * scale;
    let vertical = cross_section(points, 1, x, y)?;
    // The inner samples move a long title pill below a dent on its top edge.
    for [top, bottom] in [x - quarter, x + quarter]
        .into_iter()
        .filter_map(|sample| cross_section(points, 1, sample, y))
        .chain([vertical])
    {
        rect.top = rect.top.max((top + 1.0).ceil() / scale);
        rect.bottom = rect.bottom.min((bottom - 1.0).floor() / scale);
    }
    if rect.height() <= 1.0 {
        return None;
    }
    for sample in [rect.top, (rect.top + rect.bottom) * 0.5, rect.bottom] {
        let [left, right] = cross_section(points, 0, sample * scale, x)?;
        rect.left = rect.left.max((left + 1.0).ceil() / scale);
        rect.right = rect.right.min((right - 1.0).floor() / scale);
    }
    (rect.width() > 1.0).then_some(rect)
}

pub(crate) struct DecorationClip(b::ID2D1DeviceContext);

impl Drop for DecorationClip {
    fn drop(&mut self) {
        // SAFETY: the matching push was made on this live drawing session.
        unsafe { self.0.PopLayer() };
    }
}

fn color(color: ColorF, alpha: f32) -> ColorF {
    ColorF::new(color.r, color.g, color.b, alpha.clamp(0.0, 1.0))
}

impl Bevel<'_> {
    pub(crate) fn fit_decoration(&self, rect: Rect) -> Option<Rect> {
        fit_decoration(&self.skin.outline, rect, self.skin.scale)
    }

    /// The shape can curve between samples. Clip decorative paint to the full
    /// contour as well, outside the draws for the title's text and controls.
    pub(crate) fn clip_decoration(&self, session: &DrawingSession<'_>) -> Result<DecorationClip> {
        let context: b::ID2D1DeviceContext = session.raw().cast()?;
        let bounds = self.outside.compute_bounds();
        let geometry: b::ID2D1Geometry = self.outside.raw().cast()?;
        let params = b::D2D1_LAYER_PARAMETERS1 {
            contentBounds: b::D2D_RECT_F {
                left: bounds.left,
                top: bounds.top,
                right: bounds.right,
                bottom: bounds.bottom,
            },
            geometricMask: ManuallyDrop::new(Some(geometry)),
            maskTransform: windows_numerics::Matrix3x2::identity(),
            opacity: 1.0,
            ..Default::default()
        };
        // SAFETY: the mask and parameters are valid for the push, and the
        // caller keeps the returned guard inside the same drawing session.
        unsafe { context.PushLayer(&params, None::<&b::ID2D1Layer>) };
        drop(ManuallyDrop::into_inner(params.geometricMask));
        Ok(DecorationClip(context))
    }

    pub(crate) fn draw(
        &self,
        session: &DrawingSession<'_>,
        theme: &Theme,
        plate: Rect,
        alpha: f32,
    ) -> Result<()> {
        let lit = theme.glass_rim_top;
        let unlit = theme.glass_rim_bottom;
        if alpha > 0.0 {
            let base = session.create_linear_gradient(
                Vector2::new(plate.left, plate.top),
                Vector2::new(plate.right * 0.6, plate.bottom),
                &[
                    GradientStop::new(0.0, color(lit, lit.a * alpha)),
                    GradientStop::new(0.55, color(theme.stroke, theme.stroke.a * alpha * 0.55)),
                    GradientStop::new(1.0, color(unlit, unlit.a * alpha)),
                ],
            )?;
            session.draw_path(&self.outside, &base, self.skin.scale.recip());
        }
        let px = self.skin.scale.recip();
        let load = (self.skin.shell_depth * px / 11.0).clamp(0.0, 1.0);
        if load > 0.0 {
            let rim = session.create_linear_gradient(
                Vector2::new(plate.left, plate.top),
                Vector2::new(plate.right * 0.64, plate.bottom),
                &[
                    GradientStop::new(0.0, color(lit, 0.41 * load)),
                    GradientStop::new(0.44, color(lit, 0.12 * load)),
                    GradientStop::new(0.72, color(unlit, 0.09 * load)),
                    GradientStop::new(1.0, color(unlit, 0.33 * load)),
                ],
            )?;
            session.fill_path(&self.slope, &rim);
        }
        for pressure in &self.skin.contacts {
            let depth = pressure.depth.abs() * px;
            if depth < 0.025 {
                continue;
            }
            let strength = (depth / 8.0).clamp(0.0, 1.0).sqrt() * alpha.max(0.52);
            let [x, y] = mul(pressure.point, px);
            let [nx, ny] = pressure.direction;
            let span = pressure.half_span * px;
            let size_x = 17.0 + ny.abs() * (span * 1.65 + depth * 1.7);
            let size_y = 17.0 + nx.abs() * (span * 1.65 + depth * 1.7);
            let inside = if pressure.depth >= 0.0 { 1.0 } else { -1.0 };
            let shadow = session.create_radial_gradient(
                Vector2::new(x + nx * depth * inside, y + ny * depth * inside),
                size_x,
                size_y,
                &[
                    GradientStop::new(
                        0.0,
                        color(ColorF::new(0.025, 0.04, 0.075, 1.0), 0.39 * strength),
                    ),
                    GradientStop::new(0.48, color(unlit, 0.35 * strength)),
                    GradientStop::new(1.0, ColorF::TRANSPARENT),
                ],
            )?;
            session.fill_path(&self.slope, &shadow);
            let glint = ColorF::new(
                lit.r + (1.0 - lit.r) * 0.33,
                lit.g + (1.0 - lit.g) * 0.33,
                lit.b + (1.0 - lit.b) * 0.33,
                1.0,
            );
            let gloss = session.create_radial_gradient(
                Vector2::new(x - 4.0 - nx * depth * 0.3, y - 6.0 - ny * depth * 0.3),
                size_x * 0.88,
                size_y * 0.86,
                &[
                    GradientStop::new(0.0, color(glint, 0.92 * strength)),
                    GradientStop::new(0.52, color(lit, 0.39 * strength)),
                    GradientStop::new(1.0, ColorF::TRANSPARENT),
                ],
            )?;
            session.fill_path(&self.highlight, &gloss);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contact(point: Point) -> Pressure {
        Pressure {
            point,
            direction: [0.0, 1.0],
            depth: 9.0,
            half_span: 9.0,
            mode: PressureMode::Tap,
        }
    }

    #[test]
    fn header_decoration_recedes_from_a_side_or_top_dent_at_both_scales() {
        for scale in [1.0, 1.5] {
            let outline = Outline {
                bounds: [0.0, 0.0, 220.0 * scale, 160.0 * scale],
                radii: [12.0 * scale; 4],
            };
            let row = Rect::from_xywh(6.0, 4.0, 208.0, 28.0);
            let fit = |point, direction| {
                let skin = Skin::new(
                    outline,
                    vec![Pressure {
                        point: mul(point, scale),
                        direction,
                        depth: 13.0 * scale,
                        half_span: 70.0 * scale,
                        mode: PressureMode::Push,
                    }],
                    scale,
                );
                fit_decoration(&skin.outline, row, scale).unwrap()
            };
            let side = fit([0.0, 22.0], [1.0, 0.0]);
            assert!(side.left > 10.0 && side.right <= row.right);
            let top = fit([110.0, 0.0], [0.0, 1.0]);
            assert!(top.top > 10.0 && top.bottom <= row.bottom);
        }
    }

    #[test]
    fn a_shell_impact_invalidates_all_four_sides_when_it_releases() {
        let outline = Outline {
            bounds: [0.0, 12.0, 500.0, 310.0],
            radii: [19.0; 4],
        };
        let impact = Skin::new(
            outline,
            vec![Pressure {
                mode: PressureMode::Push,
                half_span: 110.0,
                ..contact([160.0, 12.0])
            }],
            1.0,
        );
        let rest = Skin::new(outline, Vec::new(), 1.0);
        let strips = rest.damage(&impact).unwrap();
        assert_eq!(strips, impact.damage(&rest).unwrap());
        let includes = |x, y| {
            strips
                .iter()
                .any(|&[l, t, r, b]| x >= l && x < r && y >= t && y < b)
        };
        for (x, y) in [(250, 10), (4, 150), (497, 150), (250, 307)] {
            assert!(includes(x, y));
        }
        assert!(!includes(250, 150));
    }

    #[test]
    fn new_and_previous_contact_strips_leave_the_middle_untouched() {
        let outline = Outline {
            bounds: [0.0, 0.0, 500.0, 170.0],
            radii: [12.0; 4],
        };
        let left = Skin::new(outline, vec![contact([70.0, 0.0])], 1.0);
        let right = Skin::new(outline, vec![contact([420.0, 0.0])], 1.0);
        let strips = left.damage(&right).unwrap();
        assert_eq!(strips.len(), 2);
        assert!(strips.iter().all(|r| r[2] < 250 || r[0] > 250));
        assert!(
            left.outline
                .iter()
                .any(|p| (p[0] - 70.0).abs() <= 5.0 && p[1] > 7.0 && p[1] < 20.0)
        );
        let rest = Skin::new(outline, Vec::new(), 1.0);
        assert!(
            rest.outline
                .iter()
                .any(|p| (p[0] - 420.0).abs() < 5.0 && p[1].abs() < 0.01)
        );
        assert!(
            rest.outline
                .iter()
                .zip(&left.outline)
                .filter(|(p, _)| p[0] > 250.0)
                .all(|(a, b)| a == b)
        );
    }
}
