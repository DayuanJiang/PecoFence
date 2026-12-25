//! A light plugin's canvas: its drawing steps.

use super::*;
use crate::HitShape;
use kurbo::{BezPath, PathEl, Shape};
use pecofence_core::script_output::css_gradient;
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
    /// The clips of groups: Direct2D's path of a `clipPath` measured from a box, and the box
    /// round it.
    masks: HashMap<u64, Option<(Path, kurbo::Rect)>>,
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
pub(super) fn geometry(
    session: &DrawingSession<'_>,
    shape: &BezPath,
    winding: bool,
) -> Result<Path> {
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

/// A shape as it is drawn and as the pointer finds it: Direct2D's path, its outline, the
/// outline with every figure closed, as a fill takes it, and the box round the outline.
#[derive(Clone)]
pub(super) struct Shaped {
    path: Path,
    outline: Rc<BezPath>,
    closed: Rc<BezPath>,
    bounds: kurbo::Rect,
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
    turned: Option<kurbo::Affine>,
) -> (Rect, Option<HitShape>) {
    // A step with a transform answers where it is drawn.
    let turn = |path: Rc<BezPath>| match turned {
        Some(t) => Rc::new(t * (*path).clone()),
        None => path,
    };
    let (outline, closed) = (turn(outline), closed.map(|(path, rule)| (turn(path), rule)));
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

/// CSS's `clipPath` of a group, one of the basic shapes `inset()`, `circle()` and `path()`, as
/// an outline in the canvas' units. Its lengths (px, or % of the box) are measured from `r`,
/// the box round what the group holds, as CSS Masking says for an element of an SVG.
fn clip_shape(text: &str, r: kurbo::Rect) -> Option<BezPath> {
    let (name, rest) = text.trim().split_once('(')?;
    let inside = rest.trim().strip_suffix(')')?.trim();
    let len = |word: &str, of: f64| {
        let word = word.trim();
        let n: Option<f64> = match word.strip_suffix('%') {
            Some(part) => part.parse().ok().map(|p: f64| p / 100.0 * of),
            None => word.strip_suffix("px").unwrap_or(word).parse().ok(),
        };
        n.filter(|n| n.is_finite())
    };
    let (w, h) = (r.width(), r.height());
    match name.trim() {
        // From the top, the right, the bottom and the left; fewer stand for the others.
        "inset" => {
            let (sides, round) = match inside.split_once("round") {
                Some((sides, round)) => (sides, len(round, w)?.max(0.0)),
                None => (inside, 0.0),
            };
            let s: Vec<&str> = sides.split_whitespace().collect();
            let top = len(s.first()?, h)?;
            let right = len(s.get(1).unwrap_or(&s[0]), w)?;
            let bottom = len(s.get(2).unwrap_or(&s[0]), h)?;
            let left = len(s.get(3).or(s.get(1)).unwrap_or(&s[0]), w)?;
            let cut = kurbo::Rect::new(r.x0 + left, r.y0 + top, r.x1 - right, r.y1 - bottom);
            let any = cut.x1 > cut.x0 && cut.y1 > cut.y0;
            any.then(|| kurbo::RoundedRect::from_rect(cut, round).to_path(0.05))
        }
        // A radius in % is of the box's diagonal over the root of two; none is the nearer side.
        "circle" => {
            let (radius, at) = match inside.split_once("at") {
                Some((radius, at)) => (radius.trim(), Some(at)),
                None => (inside, None),
            };
            let radius = match radius {
                "" | "closest-side" => w.min(h) / 2.0,
                word => len(word, ((w * w + h * h) / 2.0).sqrt())?,
            };
            let at: Vec<&str> = at.unwrap_or("50% 50%").split_whitespace().collect();
            let [x, y] = at[..] else { return None };
            let centre = (r.x0 + len(x, w)?, r.y0 + len(y, h)?);
            Some(kurbo::Circle::new(centre, radius.max(0.0)).to_path(0.05))
        }
        "path" => {
            let d = inside.trim_matches(|c| c == '"' || c == '\'');
            Some(kurbo::Affine::translate((r.x0, r.y0)) * BezPath::from_svg(d).ok()?)
        }
        _ => None,
    }
}

/// A group that is open while its steps are drawn: the step it ends before, the whole turn of
/// its steps, the clip its steps answer the pointer in, and what is taken back when it ends
/// (its layer, then the session's transform).
struct Group<'a, 'b> {
    end: usize,
    turn: kurbo::Affine,
    clip: Option<u16>,
    _layer: Option<super::flex::Cut>,
    _back: Option<Restored<'a, 'b>>,
}

/// The open groups: they end innermost first, also when the drawing ends early.
struct Groups<'a, 'b>(Vec<Group<'a, 'b>>);

impl Drop for Groups<'_, '_> {
    fn drop(&mut self) {
        while self.0.pop().is_some() {}
    }
}

/// Puts a session's transform back when a step is done.
struct Restored<'a, 'b>(&'a DrawingSession<'b>, Matrix3x2);

impl Drop for Restored<'_, '_> {
    fn drop(&mut self) {
        self.0.set_transform(&self.1);
    }
}

/// SVG's `transform`: `translate`, `scale`, `rotate` (about a point when it names one) and
/// `matrix`, several in a row, the first one outermost. None for anything else.
fn svg_transform(text: &str) -> Option<kurbo::Affine> {
    use kurbo::Affine;
    let mut all = Affine::IDENTITY;
    for part in text.split(')').map(str::trim).filter(|p| !p.is_empty()) {
        let (name, numbers) = part.split_once('(')?;
        let n: Vec<f64> = (numbers.split(|c: char| c == ',' || c.is_whitespace()))
            .filter(|n| !n.is_empty())
            .map(|n| n.parse().ok().filter(|n: &f64| n.is_finite()))
            .collect::<Option<_>>()?;
        all *= match (
            name.trim_matches(|c: char| c == ',' || c.is_whitespace()),
            &n[..],
        ) {
            ("translate", [x]) => Affine::translate((*x, 0.0)),
            ("translate", [x, y]) => Affine::translate((*x, *y)),
            ("scale", [s]) => Affine::scale(*s),
            ("scale", [x, y]) => Affine::scale_non_uniform(*x, *y),
            ("rotate", [a]) => Affine::rotate(a.to_radians()),
            ("rotate", [a, x, y]) => Affine::rotate_about(a.to_radians(), (*x, *y)),
            ("matrix", [a, b, c, d, e, f]) => Affine::new([*a, *b, *c, *d, *e, *f]),
            _ => return None,
        };
    }
    Some(all)
}

/// Runs a drawing call with the paint of a fill or of a line: its gradient over the box
/// `$bounds` when it has one, else the brush `$ink` in `$color`.
macro_rules! dyed {
    ($session:expr, $blend:expr, $bounds:expr, $ink:expr, $color:expr, |$paint:ident| $draw:expr) => {
        match ($blend.as_ref()).and_then(|g| super::flex::gradient_brush($session, g, $bounds).ok())
        {
            Some(blend) => {
                let $paint = &blend;
                $draw
            }
            None => {
                $ink.set_color($color);
                let $paint = &$ink;
                $draw
            }
        }
    };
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

    /// The box round what the steps of a group draw, in the group's own units: the outlines of
    /// shapes (without their lines' widths), a text's box hanging from its point, a picture's
    /// place. None for a group that draws nothing.
    /// The kept clip of a group: its `clipPath` measured from `around`, made now when it is
    /// new. None: a shape that does not read.
    fn canvas_clip(
        &self,
        session: &DrawingSession<'_>,
        text: &str,
        around: kurbo::Rect,
    ) -> Option<(Path, kurbo::Rect)> {
        let mut h = DefaultHasher::new();
        text.hash(&mut h);
        for edge in [around.x0, around.y0, around.x1, around.y1] {
            h.write_u64(edge.to_bits());
        }
        let key = h.finish();
        let mut cache = self.canvas.borrow_mut();
        if !cache.masks.contains_key(&key) {
            if cache.masks.len() >= MAX_KEPT {
                cache.masks.clear();
            }
            let made = clip_shape(text, around)
                .and_then(|s| Some((geometry(session, &s, true).ok()?, s.bounding_box())));
            cache.built += 1;
            cache.masks.insert(key, made);
        }
        cache.masks[&key].clone()
    }

    pub(super) fn group_box(
        &self,
        session: &DrawingSession<'_>,
        steps: &[Step],
    ) -> Option<kurbo::Rect> {
        let n = |v: &[f32], i: usize| f64::from(v.get(i).copied().unwrap_or(0.0));
        let (mut all, mut k) = (None::<kurbo::Rect>, 0);
        while let Some(step) = steps.get(k) {
            k += 1;
            let own = if let Some(span) = step.span {
                let inner = &steps[k.min(steps.len())..(k + span).min(steps.len())];
                k += span;
                self.group_box(session, inner)
            } else if let Some(shaped) = self.canvas_path(session, step, false) {
                // (The geometry the step is drawn with: nothing is built for the box alone.)
                Some(shaped.bounds)
            } else if let Some(v) = step.circle.as_ref().filter(|v| v.len() >= 3) {
                let r = n(v, 2).max(0.0);
                Some(kurbo::Rect::new(
                    n(v, 0) - r,
                    n(v, 1) - r,
                    n(v, 0) + r,
                    n(v, 1) + r,
                ))
            } else if let Some(v) = &step.line {
                Some(kurbo::Rect::new(n(v, 0), n(v, 1), n(v, 2), n(v, 3)).abs())
            } else if let Some(text) = &step.text {
                let size = step.size.unwrap_or(14.0).clamp(4.0, 400.0);
                let format = self.plugin_format(size, step.bold, false).ok()?;
                let m = (self.layout_in(text, &format, f32::MAX, f32::MAX).ok()?).metrics();
                let (x, y) = (n(&step.at, 0), n(&step.at, 1));
                Some(kurbo::Rect::new(
                    x,
                    y,
                    x + f64::from(m.width),
                    y + f64::from(m.height),
                ))
            } else {
                // A rect, or a picture with its place.
                let v = step
                    .rect
                    .as_ref()
                    .or(Some(&step.at).filter(|at| at.len() >= 4))?;
                Some(kurbo::Rect::new(
                    n(v, 0),
                    n(v, 1),
                    n(v, 0) + n(v, 2),
                    n(v, 1) + n(v, 3),
                ))
            };
            let turn = step.transform.as_deref().and_then(svg_transform);
            let own = own.map(|b| turn.map_or(b, |t| t.transform_rect_bbox(b)));
            all = match (all, own) {
                (Some(a), Some(b)) => Some(a.union(b)),
                (a, b) => a.or(b),
            };
        }
        all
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
                    bounds: s.bounding_box(),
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
        let dark = theme.text_primary.r > 0.5;
        let mut open = Groups(Vec::new());
        for (k, step) in canvas.draw.iter().enumerate() {
            while open.0.last().is_some_and(|g| g.end <= k) {
                open.0.pop();
            }
            // A step with an id takes the pointer by itself: where it stands, and its outline.
            let mut hit: Option<(Rect, Option<HitShape>)> = None;
            let takes = step.id.is_some() && records.is_some();
            let n = |v: &[f32], i: usize| f64::from(at(v, i));
            // SVG's `transform`: the step is drawn moved, scaled or turned, in the canvas' own
            // units; the session has its transform back when the step is done.
            let own = step.transform.as_deref().and_then(svg_transform);
            let back = own.map(|t| {
                let before = session.transform();
                let c = t.as_coeffs().map(|v| v as f32);
                let own = Matrix3x2 {
                    m11: c[0],
                    m12: c[1],
                    m21: c[2],
                    m22: c[3],
                    m31: c[4],
                    m32: c[5],
                };
                let to = Matrix3x2::translation(-area.left, -area.top);
                let from = Matrix3x2::translation(area.left, area.top);
                session.set_transform(&(to * own * from * before));
                Restored(session, before)
            });
            // The whole turn of the step, for where it answers the pointer: its groups' turns
            // and its own.
            let around = open.0.last().map(|g| g.turn);
            let turned = match (around, own) {
                (Some(around), own) => Some(around * own.unwrap_or_default()),
                (None, own) => own,
            };
            // A group: its transform stays on until its steps are drawn, and a layer cuts them
            // to its `clipPath` and fades them as a whole.
            if let Some(span) = step.span {
                let last = canvas.draw.len();
                let inner = &canvas.draw[(k + 1).min(last)..(k + 1 + span).min(last)];
                let mask = (step.clip_path.as_deref()).and_then(|text| {
                    self.canvas_clip(session, text, self.group_box(session, inner)?)
                });
                let turn = turned.unwrap_or_default();
                let mut clip = open.0.last().and_then(|g| g.clip);
                if let (Some((_, cut)), Some((painted, _, canvas_clip, _))) = (&mask, &mut records)
                {
                    let b = turn.transform_rect_bbox(*cut);
                    let parent = clip.unwrap_or(*canvas_clip);
                    let region = painted
                        .clips
                        .get(usize::from(parent))
                        .and_then(|c| c.region);
                    clip = Some(painted.clip(PaintClip {
                        rect: Rect {
                            left: area.left + b.x0 as f32,
                            top: area.top + b.y0 as f32,
                            right: area.left + b.x1 as f32,
                            bottom: area.top + b.y1 as f32,
                        },
                        radius: 0.0,
                        region,
                        parent: Some(parent),
                    }));
                }
                // The layer is as large as the clip, or as what a faded group holds with room
                // for the widest line: a layer over the whole canvas costs its size.
                let held = match &mask {
                    Some((_, cut)) => Some(*cut),
                    None if step.opacity.is_none() => None,
                    None => (self.group_box(session, inner)).map(|b| b.inflate(64.0, 64.0)),
                };
                let mut layer = None;
                if let Some(b) = held {
                    let now = session.transform();
                    session.set_transform(&(Matrix3x2::translation(area.left, area.top) * now));
                    let bounds = Rect {
                        left: b.x0 as f32,
                        top: b.y0 as f32,
                        right: b.x1 as f32,
                        bottom: b.y1 as f32,
                    };
                    // A group cut by a plain `inset()` that is not faded or turned needs no
                    // layer: a clip does it.
                    let square = (step.clip_path.as_deref())
                        .is_some_and(|c| c.trim().starts_with("inset") && !c.contains("round"))
                        && step.opacity.is_none()
                        && now.m12 == 0.0
                        && now.m21 == 0.0;
                    layer = match square {
                        true => (pecofence_platform::d2d::push_axis_aligned_clip(
                            session.raw(),
                            bounds.left,
                            bounds.top,
                            bounds.right,
                            bounds.bottom,
                        ))
                        .ok()
                        .map(super::flex::Cut::Square),
                        false => {
                            let (shape, fade) = (mask.as_ref().map(|m| &m.0), step.opacity);
                            super::flex::push_layer(session, bounds, shape, fade.unwrap_or(1.0))
                                .ok()
                        }
                    };
                    session.set_transform(&now);
                }
                open.0.push(Group {
                    end: k + 1 + span,
                    turn,
                    clip,
                    _layer: layer,
                    _back: back,
                });
                continue;
            }
            // `stroke` and `strokeWidth` are SVG's names of `color` and `width`. A fill or a
            // line may be a CSS gradient, which runs over the shape's box.
            let named = step.stroke.as_deref().or(step.color.as_deref());
            // CSS's `transparent` and SVG's `none` are an outline that does not show; another
            // colour that is not read is the fence's text colour (the view's reader names it).
            let clear = named.is_some_and(|n| {
                let n = n.trim();
                n.eq_ignore_ascii_case("transparent") || n.eq_ignore_ascii_case("none")
            });
            let stroke = match clear {
                true => ColorF::TRANSPARENT,
                false => plugin_color(theme, named).unwrap_or(theme.text_primary),
            };
            let fill = plugin_color(theme, step.fill.as_deref());
            let blend = |text: Option<&str>| text.and_then(|t| css_gradient(t, dark));
            let (fill_blend, stroke_blend) = (blend(step.fill.as_deref()), blend(named));
            let filled = fill.is_some() || fill_blend.is_some();
            let outline = named.is_some() || !filled;
            let width = (step.stroke_width.or(step.width).unwrap_or(1.0)).clamp(0.0, 64.0);
            let line = if outline { width } else { 0.0 };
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
                let (filled, line) = match svg {
                    true => (!none, if named.is_some() { width } else { 0.0 }),
                    false => (filled, line),
                };
                let b = shaped.bounds;
                let bounds = Rect {
                    left: b.x0 as f32,
                    top: b.y0 as f32,
                    right: b.x1 as f32,
                    bottom: b.y1 as f32,
                };
                let moved = Matrix3x2::translation(area.left, area.top) * session.transform();
                session.with_transform(&moved, || {
                    if filled {
                        let color = fill.unwrap_or(theme.text_primary);
                        dyed!(session, fill_blend, bounds, ink, color, |b| session
                            .fill_path(path, b));
                    }
                    if line > 0.0 {
                        dyed!(
                            session,
                            stroke_blend,
                            bounds,
                            ink,
                            stroke,
                            |b| match &style {
                                Some(s) => session.draw_path_styled(path, b, width, s),
                                None => session.draw_path(path, b, width),
                            }
                        );
                    }
                });
                if takes {
                    let winding = step.fill_rule.as_deref() != Some("evenodd");
                    let inside = filled.then(|| (shaped.closed.clone(), winding));
                    hit = Some(hit_shape(
                        shaped.outline.clone(),
                        inside,
                        line,
                        area,
                        turned,
                    ));
                }
            } else if let Some(v) = &step.line {
                if takes {
                    let mut line = BezPath::new();
                    line.move_to((n(v, 0), n(v, 1)));
                    line.line_to((n(v, 2), n(v, 3)));
                    hit = Some(hit_shape(Rc::new(line), None, width, area, turned));
                }
                let (a, b) = (p(v, 0), p(v, 2));
                let bounds = Rect {
                    left: a.x.min(b.x),
                    top: a.y.min(b.y),
                    right: a.x.max(b.x),
                    bottom: a.y.max(b.y),
                };
                dyed!(
                    session,
                    stroke_blend,
                    bounds,
                    ink,
                    stroke,
                    |paint| match &style {
                        Some(s) => session.draw_line_styled(a, b, paint, width, s),
                        None => session.draw_line(a, b, paint, width),
                    }
                );
            } else if let Some(v) = &step.rect {
                if takes {
                    let (x, y) = (n(v, 0), n(v, 1));
                    let radius = f64::from(step.radius.unwrap_or(0.0).max(0.0));
                    let rect = kurbo::RoundedRect::new(x, y, x + n(v, 2), y + n(v, 3), radius);
                    let path = Rc::new(rect.to_path(0.05));
                    let inside = filled.then(|| (path.clone(), true));
                    hit = Some(hit_shape(path, inside, line, area, turned));
                }
                let bounds = Rect::from_xywh(
                    area.left + at(v, 0),
                    area.top + at(v, 1),
                    at(v, 2),
                    at(v, 3),
                );
                let r = RoundedRect::uniform(bounds, step.radius.unwrap_or(0.0).max(0.0));
                if filled {
                    let color = fill.unwrap_or(theme.text_primary);
                    dyed!(session, fill_blend, bounds, ink, color, |b| session
                        .fill_rounded_rect(&r, b));
                }
                if outline {
                    dyed!(
                        session,
                        stroke_blend,
                        bounds,
                        ink,
                        stroke,
                        |b| match &style {
                            Some(s) => session.draw_rounded_rect_styled(&r, b, width, s),
                            None => session.draw_rounded_rect(&r, b, width),
                        }
                    );
                }
            } else if let Some(v) = &step.circle {
                if takes {
                    let circle = kurbo::Circle::new((n(v, 0), n(v, 1)), n(v, 2).max(0.0));
                    let path = Rc::new(circle.to_path(0.05));
                    let inside = filled.then(|| (path.clone(), true));
                    hit = Some(hit_shape(path, inside, line, area, turned));
                }
                let (centre, radius) = (p(v, 0), at(v, 2).max(0.0));
                let e = Ellipse::circle(centre, radius);
                let bounds = Rect::from_xywh(
                    centre.x - radius,
                    centre.y - radius,
                    2.0 * radius,
                    2.0 * radius,
                );
                if filled {
                    let color = fill.unwrap_or(theme.text_primary);
                    dyed!(session, fill_blend, bounds, ink, color, |b| session
                        .fill_ellipse(&e, b));
                }
                if outline {
                    dyed!(
                        session,
                        stroke_blend,
                        bounds,
                        ink,
                        stroke,
                        |b| match &style {
                            Some(s) => session.draw_ellipse_styled(&e, b, width, s),
                            None => session.draw_ellipse(&e, b, width),
                        }
                    );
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
                let clip = open.0.last().and_then(|g| g.clip).unwrap_or(*clip);
                painted.push(*row, Part::Shape(k), rect, clip, *parent);
                if let Some(shape) = shape {
                    painted.shape_last(shape);
                }
            }
        }
        Ok(())
    }
}
