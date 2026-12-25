//! What a script fence's or a light plugin's view painted, for the pointer: one record for
//! each painted thing that takes the pointer, in painting order, and the clips they stand in.
//!
//! The thing under a point is the record painted last whose rectangle holds the point inside
//! its clips ([`Records::at`]). Who owns an action there (a click, the hover, a tip, the menu,
//! the wheel) is found for each action by walking up from that record: `parent` leads from a
//! part of a row to its row and from a row to its container, as far as those have a record;
//! the rows of the view carry the whole chain (their own `parent`), which the app walks.
//! Keyboard focus and the place of an open editor are not looked up by a point.

use std::rc::Rc;
use windows_canvas::Rect;

/// The part of a row a record stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The row itself: its plate, or the area behind its cells.
    Row,
    /// A cell of a row of cells.
    Cell(usize),
    /// A piece of a row's text that takes a click (its place in the row's pieces): a record
    /// for each line it is on.
    Piece(usize),
    /// A step of a row's canvas that takes the pointer (its place in the steps).
    Shape(usize),
}

/// The outline of a painted thing that is no rectangle, a shape of a canvas: the point is on
/// it when it is inside its filled area (`closed`: the outline with every figure closed, and
/// whether the nonzero rule fills it, else the even-odd one) or within `stroke` DIPs of its
/// line (half the line's width; a dashed line counts in its gaps too). `origin`: where the
/// outline's (0, 0) is on the surface.
#[derive(Clone, Debug, PartialEq)]
pub struct HitShape {
    pub outline: Rc<kurbo::BezPath>,
    pub closed: Option<(Rc<kurbo::BezPath>, bool)>,
    pub stroke: f32,
    pub origin: (f32, f32),
}

impl HitShape {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        use kurbo::{ParamCurveNearest, Shape};
        let p = kurbo::Point::new(f64::from(x - self.origin.0), f64::from(y - self.origin.1));
        let filled = self.closed.as_ref().is_some_and(|(path, winding)| {
            let turns = path.winding(p);
            if *winding { turns != 0 } else { turns % 2 != 0 }
        });
        let reach = f64::from(self.stroke).powi(2);
        let on_line = || (self.outline.segments()).any(|s| s.nearest(p, 0.1).distance_sq <= reach);
        filled || (self.stroke > 0.0 && on_line())
    }
}

/// One painted thing. A thing painted in several pieces (a text on several lines) has a
/// record for each piece.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Painted {
    /// The row in the view's rows (a container's rows follow it) and the part of it.
    pub row: usize,
    pub part: Part,
    /// Where it was painted (surface DIPs), not cut by its clips.
    pub rect: Rect,
    /// Its clip, in [`Records::clips`].
    pub clip: u16,
    /// The record of what it stands in, when that has one.
    pub parent: Option<u32>,
    /// Its outline inside `rect`, in [`Records::shapes`]; None: the whole rectangle.
    pub shape: Option<u32>,
}

/// A clip: a rectangle with rounded corners, inside its parent clip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaintClip {
    pub rect: Rect,
    pub radius: f32,
    /// The row of the scrolling region that owns the clip; None for the fence's own.
    pub region: Option<usize>,
    pub parent: Option<u16>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Records {
    pub items: Vec<Painted>,
    pub clips: Vec<PaintClip>,
    pub shapes: Vec<HitShape>,
}

impl Records {
    /// Adds a clip (or finds the same one among those added last) and returns its index.
    pub fn clip(&mut self, clip: PaintClip) -> u16 {
        let from = self.clips.len().saturating_sub(8);
        if let Some(at) = self.clips[from..].iter().position(|c| *c == clip) {
            return (from + at) as u16;
        }
        self.clips.push(clip);
        (self.clips.len() - 1) as u16
    }

    /// Adds a record of a thing painted now and returns its index.
    pub fn push(
        &mut self,
        row: usize,
        part: Part,
        rect: Rect,
        clip: u16,
        parent: Option<u32>,
    ) -> u32 {
        self.items.push(Painted {
            row,
            part,
            rect,
            clip,
            parent,
            shape: None,
        });
        (self.items.len() - 1) as u32
    }

    /// Gives the record added last an outline inside its rectangle.
    pub fn shape_last(&mut self, shape: HitShape) {
        if let Some(last) = self.items.last_mut() {
            self.shapes.push(shape);
            last.shape = Some((self.shapes.len() - 1) as u32);
        }
    }

    /// Whether (`x`, `y`) is inside clip `clip` and the clips it stands in.
    fn inside(&self, clip: u16, x: f32, y: f32) -> bool {
        let mut at = Some(clip);
        while let Some(c) = at.and_then(|i| self.clips.get(usize::from(i))) {
            let r = c.rect;
            if !(x >= r.left && x < r.right && y >= r.top && y < r.bottom) {
                return false;
            }
            // In a rounded corner's square, the point is inside when it is inside the circle.
            let rad = c.radius.min(r.width() / 2.0).min(r.height() / 2.0);
            let dx = (r.left + rad - x).max(x - (r.right - rad)).max(0.0);
            let dy = (r.top + rad - y).max(y - (r.bottom - rad)).max(0.0);
            if dx * dx + dy * dy > rad * rad {
                return false;
            }
            at = c.parent;
        }
        true
    }

    /// The record painted last at (`x`, `y`): its index.
    pub fn at(&self, x: f32, y: f32) -> Option<usize> {
        self.items.iter().rposition(|p| {
            let r = p.rect;
            let on = |s: u32| (self.shapes.get(s as usize)).is_some_and(|s| s.contains(x, y));
            x >= r.left
                && x < r.right
                && y >= r.top
                && y < r.bottom
                && self.inside(p.clip, x, y)
                && p.shape.is_none_or(on)
        })
    }

    /// The part of record `index`'s rectangle that its clips leave (their corners not counted);
    /// None when nothing of it shows.
    pub fn shown(&self, index: usize) -> Option<Rect> {
        let p = self.items.get(index)?;
        let mut r = p.rect;
        let mut at = Some(p.clip);
        while let Some(c) = at.and_then(|i| self.clips.get(usize::from(i))) {
            r = Rect {
                left: r.left.max(c.rect.left),
                top: r.top.max(c.rect.top),
                right: r.right.min(c.rect.right),
                bottom: r.bottom.min(c.rect.bottom),
            };
            at = c.parent;
        }
        (r.right > r.left && r.bottom > r.top).then_some(r)
    }

    /// From record `index` upward (itself first), the first record for which `has` holds.
    pub fn up(&self, index: usize, has: impl Fn(&Painted) -> bool) -> Option<usize> {
        let mut at = Some(index);
        while let Some(i) = at {
            let p = self.items.get(i)?;
            if has(p) {
                return Some(i);
            }
            // A thing is painted after what it stands in.
            at = p.parent.map(|p| p as usize).filter(|p| *p < i);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shape_holds_the_points_in_its_fill_and_on_its_line() {
        use kurbo::Shape;
        let path = |d: &str| Rc::new(kurbo::BezPath::from_svg(d).unwrap());
        // A filled triangle that stands at (100, 50) on the surface.
        let triangle = path("M 0 40 L 20 0 L 40 40 Z");
        let filled = HitShape {
            outline: triangle.clone(),
            closed: Some((triangle.clone(), true)),
            stroke: 0.0,
            origin: (100.0, 50.0),
        };
        assert!(filled.contains(120.0, 80.0) && !filled.contains(102.0, 55.0));
        // Its outline alone, 4 DIPs wide: on the line, not inside, not 3 DIPs off the line.
        let line = HitShape {
            closed: None,
            stroke: 2.0,
            ..filled.clone()
        };
        assert!(line.contains(120.0, 91.0) && !line.contains(120.0, 80.0));
        assert!(!line.contains(120.0, 93.5));
        // One square inside another: the nonzero rule fills the middle, the even-odd rule
        // leaves a hole there.
        let squares = path("M 0 0 H 40 V 40 H 0 Z M 10 10 H 30 V 30 H 10 Z");
        let rule = |winding: bool| HitShape {
            outline: squares.clone(),
            closed: Some((squares.clone(), winding)),
            stroke: 0.0,
            origin: (0.0, 0.0),
        };
        assert!(rule(true).contains(20.0, 20.0) && !rule(false).contains(20.0, 20.0));
        assert!(rule(false).contains(5.0, 20.0));
        // A circle as a canvas makes it: the corner of its box is outside.
        let circle = Rc::new(kurbo::Circle::new((20.0, 20.0), 10.0).to_path(0.05));
        let dot = HitShape {
            outline: circle.clone(),
            closed: Some((circle, true)),
            stroke: 0.0,
            origin: (0.0, 0.0),
        };
        assert!(dot.contains(20.0, 20.0) && !dot.contains(11.5, 11.5));
        // Of two records at a point, the one painted last is the thing there; a point in a
        // shape's box and outside the shape belongs to what is under it.
        let mut records = Records::default();
        let whole = records.clip(PaintClip {
            rect: Rect::from_xywh(0.0, 0.0, 200.0, 100.0),
            radius: 0.0,
            region: None,
            parent: None,
        });
        records.push(
            0,
            Part::Row,
            Rect::from_xywh(0.0, 0.0, 200.0, 100.0),
            whole,
            None,
        );
        records.push(
            0,
            Part::Shape(0),
            Rect::from_xywh(10.0, 10.0, 20.0, 20.0),
            whole,
            Some(0),
        );
        records.shape_last(dot);
        let part = |x: f32, y: f32| records.at(x, y).map(|i| records.items[i].part);
        assert_eq!(part(20.0, 20.0), Some(Part::Shape(0)));
        assert_eq!(part(11.5, 11.5), Some(Part::Row));
    }

    fn clip(rect: [f32; 4], radius: f32, parent: Option<u16>) -> PaintClip {
        PaintClip {
            rect: Rect::from_xywh(rect[0], rect[1], rect[2], rect[3]),
            radius,
            region: None,
            parent,
        }
    }

    #[test]
    fn the_thing_under_a_point_is_the_one_painted_last_inside_its_clips() {
        let mut r = Records::default();
        let all = r.clip(clip([0.0, 0.0, 200.0, 200.0], 0.0, None));
        let band = r.clip(clip([0.0, 50.0, 200.0, 100.0], 0.0, Some(all)));
        // A row behind two cells; the second cell is painted over the first one's right half.
        let row = r.push(
            0,
            Part::Row,
            Rect::from_xywh(0.0, 0.0, 200.0, 20.0),
            all,
            None,
        );
        r.push(
            0,
            Part::Cell(0),
            Rect::from_xywh(10.0, 0.0, 40.0, 20.0),
            all,
            Some(row),
        );
        r.push(
            0,
            Part::Cell(1),
            Rect::from_xywh(30.0, 0.0, 40.0, 20.0),
            all,
            Some(row),
        );
        // A row of the band that starts above the band's top.
        r.push(
            1,
            Part::Row,
            Rect::from_xywh(0.0, 40.0, 200.0, 20.0),
            band,
            None,
        );
        let part = |x, y| r.at(x, y).map(|i| (r.items[i].row, r.items[i].part));
        assert_eq!(part(5.0, 5.0), Some((0, Part::Row)));
        assert_eq!(part(15.0, 5.0), Some((0, Part::Cell(0))));
        assert_eq!(
            part(35.0, 5.0),
            Some((0, Part::Cell(1))),
            "the one painted last"
        );
        assert_eq!(
            part(100.0, 45.0),
            None,
            "above the band nothing of the row shows"
        );
        assert_eq!(part(100.0, 55.0), Some((1, Part::Row)));
        assert_eq!(r.shown(3), Some(Rect::from_xywh(0.0, 50.0, 200.0, 10.0)));
        assert_eq!(r.shown(1), Some(Rect::from_xywh(10.0, 0.0, 40.0, 20.0)));
        // The same clip asked for again is the one there.
        assert_eq!(
            r.clip(clip([0.0, 50.0, 200.0, 100.0], 0.0, Some(all))),
            band
        );
        assert_eq!(r.clips.len(), 2);
    }

    #[test]
    fn a_rounded_clip_leaves_its_corners_out_and_the_parents_lead_upward() {
        let mut r = Records::default();
        let all = r.clip(clip([0.0, 0.0, 300.0, 300.0], 0.0, None));
        let card = r.clip(clip([100.0, 100.0, 100.0, 100.0], 20.0, Some(all)));
        let outer = r.push(
            0,
            Part::Row,
            Rect::from_xywh(100.0, 100.0, 100.0, 100.0),
            all,
            None,
        );
        let inner = r.push(
            1,
            Part::Row,
            Rect::from_xywh(100.0, 100.0, 100.0, 100.0),
            card,
            Some(outer),
        );
        let leaf = r.push(
            2,
            Part::Row,
            Rect::from_xywh(120.0, 120.0, 20.0, 20.0),
            card,
            Some(inner),
        );
        let row = |x, y| r.at(x, y).map(|i| r.items[i].row);
        assert_eq!(
            row(102.0, 102.0),
            Some(0),
            "the corner of the rounded clip: the box under it"
        );
        assert_eq!(row(110.0, 110.0), Some(1));
        assert_eq!(row(198.0, 198.0), Some(0));
        assert_eq!(row(125.0, 125.0), Some(2));
        assert_eq!(row(50.0, 50.0), None);
        // Upward from the leaf: itself, then what it stands in.
        assert_eq!(r.up(leaf as usize, |p| p.row == 2), Some(2));
        assert_eq!(r.up(leaf as usize, |p| p.row == 0), Some(0));
        assert_eq!(r.up(leaf as usize, |p| p.row == 7), None);
        assert_eq!(r.up(outer as usize, |p| p.row == 1), None);
    }
}
