//! A light plugin's canvas: its drawing steps.

use super::*;
use crate::HitShape;
use kurbo::{BezPath, PathEl, Shape};
use pecofence_plugin_host::view::Step;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use windows_canvas::{
    CapStyle, DashStyle, LineJoin, Path, PathBuilder, PathFigure, StrokeStyle, StrokeStyleBuilder,
};

/// At most this many geometries, and stroke styles, are kept; one more and all go.
const MAX_KEPT: usize = 4000;

/// What the steps of plugins' canvases were made into, kept by their content: the geometry of
/// a shape (None: a path that does not read) and the stroke style of an outline. A frame in
/// which no step is new builds nothing.
#[derive(Default)]
pub(super) struct CanvasCache {
    paths: HashMap<u64, Option<Shaped>>,
    styles: HashMap<u64, StrokeStyle>,
    /// How many geometries and stroke styles were built so far.
    pub(super) built: u64,
}

/// The outline of a step that is one of SVG's shapes, in the canvas' own DIPs. `ring`: a
/// circle's as well (a dashed one starts at 3 o'clock and runs clockwise, as SVG's).
fn shape(step: &Step, ring: bool) -> Option<BezPath> {
    let pt = |v: &[f32], i: usize| kurbo::Point::new(f64::from(v[i]), f64::from(v[i + 1]));
    let points = |v: &[f32], closed: bool| {
        let mut path = BezPath::new();
        for i in (0..v.len() / 2).map(|i| 2 * i) {
            match i {
                0 => path.move_to(pt(v, i)),
                _ => path.line_to(pt(v, i)),
            }
        }
        if closed && v.len() >= 4 {
            path.close_path();
        }
        path
    };
    let radius = |r: f32| f64::from(r.max(0.0));
    if let Some(d) = &step.path {
        BezPath::from_svg(d).ok()
    } else if let Some(v) = &step.polygon {
        Some(points(v, true))
    } else if let Some(v) = &step.polyline {
        Some(points(v, false))
    } else if let Some(v) = step.ellipse.as_ref().filter(|v| v.len() >= 4) {
        Some(kurbo::Ellipse::new(pt(v, 0), (radius(v[2]), radius(v[3])), 0.0).to_path(0.05))
    } else {
        let v = step.circle.as_ref().filter(|v| ring && v.len() >= 3)?;
        Some(kurbo::Circle::new(pt(v, 0), radius(v[2])).to_path(0.05))
    }
}

/// `shape` as a Direct2D path, filled by the nonzero rule when `winding` (else even-odd).
fn geometry(session: &DrawingSession<'_>, shape: &BezPath, winding: bool) -> Result<Path> {
    enum Pen {
        Up(PathBuilder),
        Down(PathFigure),
    }
    let v = |p: kurbo::Point| Vector2::new(p.x as f32, p.y as f32);
    let mut pen = Pen::Up(session.path_builder(winding)?);
    let mut at = kurbo::Point::ZERO;
    for el in shape.elements() {
        pen = match (pen, *el) {
            (Pen::Up(path), PathEl::MoveTo(p)) => Pen::Down(path.begin(v(p))),
            (Pen::Down(figure), PathEl::MoveTo(p)) => Pen::Down(figure.end_open().begin(v(p))),
            (Pen::Down(figure), PathEl::LineTo(p)) => Pen::Down(figure.line_to(v(p))),
            // A quadratic curve as the cubic one that is the same curve.
            (Pen::Down(figure), PathEl::QuadTo(c, p)) => {
                let (a, b) = (at + (c - at) * (2.0 / 3.0), p + (c - p) * (2.0 / 3.0));
                Pen::Down(figure.bezier_to(v(a), v(b), v(p)))
            }
            (Pen::Down(figure), PathEl::CurveTo(a, b, p)) => {
                Pen::Down(figure.bezier_to(v(a), v(b), v(p)))
            }
            (Pen::Down(figure), PathEl::ClosePath) => Pen::Up(figure.close()),
            (up, _) => up,
        };
        at = el.end_point().unwrap_or(at);
    }
    match pen {
        Pen::Up(path) => path.build(),
        Pen::Down(figure) => figure.end_open().build(),
    }
}

/// A shape as it is drawn and as the pointer finds it: Direct2D's path, its outline, and the
/// outline with every figure closed, as a fill takes it.
#[derive(Clone)]
pub(super) struct Shaped {
    path: Path,
    outline: Rc<BezPath>,
    closed: Rc<BezPath>,
}

/// `shape` with every figure closed.
fn closed(shape: &BezPath) -> BezPath {
    let (mut out, mut open) = (BezPath::new(), false);
    for el in shape.elements() {
        if matches!(el, PathEl::MoveTo(_)) && open {
            out.close_path();
        }
        open = !matches!(el, PathEl::ClosePath);
        out.push(*el);
    }
    if open {
        out.close_path();
    }
    out
}

/// The record of a step that takes the pointer: where it stands on the surface (`area` is the
/// canvas) and its outline, filled (`closed`) or not, with a line `width` DIPs wide.
fn hit_shape(
    outline: Rc<BezPath>,
    closed: Option<(Rc<BezPath>, bool)>,
    width: f32,
    area: Rect,
) -> (Rect, Option<HitShape>) {
    let (b, half) = (outline.bounding_box(), width / 2.0);
    let rect = Rect {
        left: area.left + b.x0 as f32 - half,
        top: area.top + b.y0 as f32 - half,
        right: area.left + b.x1 as f32 + half,
        bottom: area.top + b.y1 as f32 + half,
    };
    let shape = HitShape {
        outline,
        closed,
        stroke: half,
        origin: (area.left, area.top),
    };
    (rect, Some(shape))
}

fn hash_numbers(h: &mut DefaultHasher, numbers: Option<&Vec<f32>>) {
    for n in numbers.into_iter().flatten() {
        h.write_u32(n.to_bits());
    }
    h.write_usize(numbers.map_or(usize::MAX, Vec::len));
}

impl FenceChrome {
    /// How many geometries and stroke styles the canvases built so far.
    pub fn canvas_built(&self) -> u64 {
        self.canvas.borrow().built
    }

    /// The kept geometry of a step that is one of SVG's shapes (`ring`: or a circle), made now
    /// when it is new. None: a path that does not read.
    pub(super) fn canvas_path(
        &self,
        session: &DrawingSession<'_>,
        step: &Step,
        ring: bool,
    ) -> Option<Shaped> {
        let winding = step.fill_rule.as_deref() != Some("evenodd");
        let mut h = DefaultHasher::new();
        (&step.path, winding, ring).hash(&mut h);
        let circle = step.circle.as_ref().filter(|_| ring);
        for numbers in [&step.polygon, &step.polyline, &step.ellipse] {
            hash_numbers(&mut h, numbers.as_ref());
        }
        hash_numbers(&mut h, circle);
        let key = h.finish();
        let mut cache = self.canvas.borrow_mut();
        if !cache.paths.contains_key(&key) {
            if cache.paths.len() >= MAX_KEPT {
                cache.paths.clear();
            }
            let made = shape(step, ring).and_then(|s| {
                Some(Shaped {
                    path: geometry(session, &s, winding).ok()?,
                    closed: Rc::new(closed(&s)),
                    outline: Rc::new(s),
                })
            });
            cache.built += 1;
            cache.paths.insert(key, made);
        }
        cache.paths[&key].clone()
    }

    /// The kept stroke style of a step's outline `width` DIPs wide; None: Direct2D's plain
    /// one. SVG's line ends and joins, and its dashes, which are in the drawing's units where
    /// Direct2D counts in stroke widths; each dash has the line's ends. `svg`: one of SVG's
    /// shapes, whose corners are cut at SVG's miter limit of 4.
    fn canvas_stroke(
        &self,
        session: &DrawingSession<'_>,
        step: &Step,
        width: f32,
        svg: bool,
    ) -> Option<StrokeStyle> {
        let cap = match step.stroke_linecap.as_deref() {
            Some("round") => CapStyle::Round,
            Some("square") => CapStyle::Square,
            _ => CapStyle::Flat,
        };
        let join = match step.stroke_linejoin.as_deref() {
            Some("round") => LineJoin::Round,
            Some("bevel") => LineJoin::Bevel,
            _ => LineJoin::Miter,
        };
        // SVG: a negative length, or lengths that are all 0, mean a solid line; an odd count
        // of lengths is taken twice.
        let mut dashes = step.stroke_dasharray.clone().unwrap_or_default();
        if width <= 0.0 || dashes.iter().any(|d| *d < 0.0) || dashes.iter().all(|d| *d == 0.0) {
            dashes.clear();
        }
        if dashes.len() % 2 == 1 {
            dashes.extend_from_within(..);
        }
        if !svg && cap == CapStyle::Flat && join == LineJoin::Miter && dashes.is_empty() {
            return None;
        }
        dashes.iter_mut().for_each(|d| *d /= width);
        let offset = step
            .stroke_dashoffset
            .filter(|o| o.is_finite())
            .unwrap_or(0.0)
            / width.max(0.01);
        let mut h = DefaultHasher::new();
        (cap as u8, join as u8, svg, offset.to_bits()).hash(&mut h);
        hash_numbers(&mut h, Some(&dashes));
        let key = h.finish();
        let mut cache = self.canvas.borrow_mut();
        if !cache.styles.contains_key(&key) {
            if cache.styles.len() >= MAX_KEPT {
                cache.styles.clear();
            }
            let dash = match dashes.is_empty() {
                true => DashStyle::Solid,
                false => DashStyle::Custom,
            };
            let builder = (StrokeStyleBuilder::new().caps(cap).dash_cap(cap))
                .line_join(join)
                .miter_limit(if svg { 4.0 } else { 10.0 })
                .dash_style(dash)
                .dash_offset(offset);
            cache.built += 1;
            cache
                .styles
                .insert(key, session.stroke_style(&builder, &dashes).ok()?);
        }
        cache.styles.get(&key).cloned()
    }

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
        mut records: Option<(&mut Records, usize, u16, Option<u32>)>,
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
            // A step with an id takes the pointer by itself: where it stands, and its outline.
            let mut hit: Option<(Rect, Option<HitShape>)> = None;
            let takes = step.id.is_some() && records.is_some();
            let n = |v: &[f32], i: usize| f64::from(at(v, i));
            // `stroke` and `strokeWidth` are SVG's names of `color` and `width`.
            let named = step.stroke.as_deref().or(step.color.as_deref());
            let stroke = plugin_color(theme, named).unwrap_or(theme.text_primary);
            let fill = plugin_color(theme, step.fill.as_deref());
            let outline = named.is_some() || fill.is_none();
            let width = (step.stroke_width.or(step.width).unwrap_or(1.0)).clamp(0.0, 64.0);
            let svg = step.path.is_some()
                || step.polygon.is_some()
                || step.polyline.is_some()
                || step.ellipse.is_some();
            // A dashed circle is drawn as its path: its dashes start where SVG's do.
            let ring = !svg && step.circle.is_some() && step.stroke_dasharray.is_some();
            let style = self.canvas_stroke(session, step, width, svg);
            if svg || ring {
                let Some(shaped) = self.canvas_path(session, step, ring) else {
                    continue;
                };
                let path = &shaped.path;
                // SVG's rule for its shapes: filled, in the fence's text colour unless `fill`
                // names one and not at all with `fill: "none"`; an outline only with `stroke`.
                let none =
                    (step.fill.as_deref()).is_some_and(|f| f.trim().eq_ignore_ascii_case("none"));
                let (fill, outline) = match svg {
                    true if none => (None, named.is_some()),
                    true => (Some(fill.unwrap_or(theme.text_primary)), named.is_some()),
                    false => (fill, outline),
                };
                let moved = Matrix3x2::translation(area.left, area.top) * session.transform();
                session.with_transform(&moved, || {
                    if let Some(f) = fill {
                        ink.set_color(f);
                        session.fill_path(path, &ink);
                    }
                    if outline && width > 0.0 {
                        ink.set_color(stroke);
                        match &style {
                            Some(s) => session.draw_path_styled(path, &ink, width, s),
                            None => session.draw_path(path, &ink, width),
                        }
                    }
                });
                if takes {
                    let winding = step.fill_rule.as_deref() != Some("evenodd");
                    let inside = fill.map(|_| (shaped.closed.clone(), winding));
                    let line = if outline { width } else { 0.0 };
                    hit = Some(hit_shape(shaped.outline.clone(), inside, line, area));
                }
            } else if let Some(v) = &step.line {
                if takes {
                    let mut line = BezPath::new();
                    line.move_to((n(v, 0), n(v, 1)));
                    line.line_to((n(v, 2), n(v, 3)));
                    hit = Some(hit_shape(Rc::new(line), None, width, area));
                }
                ink.set_color(stroke);
                match &style {
                    Some(s) => session.draw_line_styled(p(v, 0), p(v, 2), &ink, width, s),
                    None => session.draw_line(p(v, 0), p(v, 2), &ink, width),
                }
            } else if let Some(v) = &step.rect {
                if takes {
                    let (x, y) = (n(v, 0), n(v, 1));
                    let radius = f64::from(step.radius.unwrap_or(0.0).max(0.0));
                    let rect = kurbo::RoundedRect::new(x, y, x + n(v, 2), y + n(v, 3), radius);
                    let path = Rc::new(rect.to_path(0.05));
                    let inside = fill.map(|_| (path.clone(), true));
                    hit = Some(hit_shape(
                        path,
                        inside,
                        if outline { width } else { 0.0 },
                        area,
                    ));
                }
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
                    match &style {
                        Some(s) => session.draw_rounded_rect_styled(&r, &ink, width, s),
                        None => session.draw_rounded_rect(&r, &ink, width),
                    }
                }
            } else if let Some(v) = &step.circle {
                if takes {
                    let circle = kurbo::Circle::new((n(v, 0), n(v, 1)), n(v, 2).max(0.0));
                    let path = Rc::new(circle.to_path(0.05));
                    let inside = fill.map(|_| (path.clone(), true));
                    hit = Some(hit_shape(
                        path,
                        inside,
                        if outline { width } else { 0.0 },
                        area,
                    ));
                }
                let e = Ellipse::circle(p(v, 0), at(v, 2).max(0.0));
                if let Some(f) = fill {
                    ink.set_color(f);
                    session.fill_ellipse(&e, &ink);
                }
                if outline {
                    ink.set_color(stroke);
                    match &style {
                        Some(s) => session.draw_ellipse_styled(&e, &ink, width, s),
                        None => session.draw_ellipse(&e, &ink, width),
                    }
                }
            } else if let Some(text) = &step.text {
                let format = self.plugin_format(
                    step.size.unwrap_or(14.0).clamp(4.0, 400.0),
                    step.bold,
                    false,
                )?;
                // A text with an anchor is one line; else it wraps at the canvas' right edge.
                let room = match step.text_anchor {
                    Some(_) => f32::MAX,
                    None => (area.width() - at(&step.at, 0)).max(1.0),
                };
                let layout = self.layout_in(text, &format, room, f32::MAX)?;
                // What of the text stands at its point: SVG's `textAnchor` across and
                // `dominantBaseline` down. Without them the text hangs from the point.
                let m = layout.metrics();
                let across = match step.text_anchor.as_deref() {
                    Some("middle") => m.width / 2.0,
                    Some("end") => m.width,
                    _ => 0.0,
                };
                let down = match step.dominant_baseline.as_deref() {
                    Some("central" | "middle") => m.height / 2.0,
                    Some("alphabetic") => layout.baseline(),
                    Some("text-bottom") => m.height,
                    _ => 0.0,
                };
                let spot = p(&step.at, 0);
                ink.set_color(stroke);
                let corner = Vector2::new(spot.x - across, spot.y - down);
                session.draw_text_layout_color(corner, &layout, &ink);
                if takes {
                    hit = Some((Rect::from_xywh(corner.x, corner.y, m.width, m.height), None));
                }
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
                if takes {
                    hit = Some((to, None));
                }
            }
            if let (Some((rect, shape)), Some((painted, row, clip, parent))) = (hit, &mut records) {
                painted.push(*row, Part::Shape(k), rect, *clip, *parent);
                if let Some(shape) = shape {
                    painted.shape_last(shape);
                }
            }
        }
        Ok(())
    }
}
