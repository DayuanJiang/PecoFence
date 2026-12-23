//! Shared snap targets for desktop windows, carried sets and hosted panels.
//! Distances are measured against the unmodified pointer proposal each frame.
use super::*;
use crate::drag_guides::GuideLine;
use pecofence_core::{EqualSpacing, ResolvedSpacing, SnappingSettings};
use std::cell::{Cell, RefCell};

#[derive(Default)]
pub(crate) struct Magnets {
    pub settings: Cell<SnappingSettings>,
    pub windows: RefCell<HashMap<isize, ResolvedSpacing>>,
    held: Cell<Option<Held>>,
}

#[derive(Clone, Copy, PartialEq)]
struct Held {
    owner: isize,
    dpi: u32,
    edges: Option<SizingEdges>,
    target: [Option<i32>; 2],
}

impl Magnets {
    pub fn new(settings: SnappingSettings) -> Self {
        Self {
            settings: Cell::new(settings),
            ..Default::default()
        }
    }
    pub fn reset(&self) {
        self.held.set(None)
    }
    pub fn spacing(&self, hwnd: HWND) -> ResolvedSpacing {
        self.windows
            .borrow()
            .get(&(hwnd.0 as isize))
            .copied()
            .unwrap_or_else(|| self.settings.get().global_spacing())
    }
    pub fn obstacle(&self, source: HWND, target: HWND, r: RECT, scale: f32) -> RECT {
        expand(r, self.spacing(source).pair(self.spacing(target), scale))
    }
    pub fn screen(&self, work: RECT, scale: f32) -> RECT {
        let margin = (self.settings.get().margin_dip() * scale).round() as i32;
        expand(work, [-margin; 2])
    }

    /// Used by both the outline and the drop. Keep any legal manual placement,
    /// then try the requested clearance before falling back to physical bounds.
    #[allow(clippy::too_many_arguments)]
    pub fn landing(
        &self,
        hwnd: HWND,
        rest: RECT,
        hang: crate::layout::clearance::OpenHang,
        others: &[(HWND, RECT)],
        work: RECT,
        on_screen: bool,
        previous: Option<RECT>,
    ) -> Option<RECT> {
        use crate::layout::clearance;
        if on_screen
            && others
                .iter()
                .all(|(_, r)| !clearance::overlaps(&rest, r, 0))
        {
            return None;
        }
        let scale = monitors::dpi_for_window(hwnd).max(96) as f32 / 96.;
        let padded: Vec<_> = others
            .iter()
            .map(|&(w, r)| self.obstacle(hwnd, w, r, scale))
            .collect();
        let area = self.screen(clearance::opening_room(&rest, hang, &work), scale);
        if let Some(spot) = clearance::nearest_free(&rest, &padded, &area, 0) {
            return (spot != rest).then_some(spot);
        }
        let rects: Vec<_> = others.iter().map(|(_, r)| *r).collect();
        if let Some(start) = previous {
            clearance::rebound_spot(&rest, hang, &rects, &work, on_screen, 0, start)
        } else {
            clearance::landing_spot(&rest, hang, &rects, &work, on_screen, 0)
        }
    }
    pub fn equal(&self) -> bool {
        match self.settings.get().smart.equal {
            EqualSpacing::Automatic => true,
            EqualSpacing::Shortcut => spacing::equal_key(),
            EqualSpacing::Off => false,
        }
    }
    pub(super) fn plan(
        &self,
        hwnd: HWND,
        dpi: u32,
        members: &[GroupMember],
        targets: impl Iterator<Item = HWND>,
    ) -> Plan<'_> {
        let mut source = self.spacing(hwnd);
        for m in members {
            source.gap = source.pair_dip(self.spacing(m.hwnd));
        }
        let scale = dpi.max(96) as f32 / 96.;
        Plan {
            magnets: self,
            owner: hwnd.0 as isize,
            dpi,
            gaps: targets
                .map(|w| source.pair(self.spacing(w), scale))
                .collect(),
            equal: self.equal(),
        }
    }
}

pub(super) struct Plan<'a> {
    pub magnets: &'a Magnets,
    pub owner: isize,
    pub dpi: u32,
    pub gaps: Vec<[i32; 2]>,
    pub equal: bool,
}

use crate::layout::clearance::axis_span as bounds;
pub(crate) use crate::layout::clearance::expand;
fn moving(edges: Option<SizingEdges>, axis: usize) -> [bool; 2] {
    edges.map_or([true, true], |e| {
        if axis == 0 {
            [e.left, e.right]
        } else {
            [e.top, e.bottom]
        }
    })
}
fn coordinate(r: RECT, axis: usize, edges: Option<SizingEdges>) -> i32 {
    bounds(r, axis)[usize::from(!moving(edges, axis)[0])]
}
fn shift(r: &mut RECT, axis: usize, edges: Option<SizingEdges>, delta: i32) {
    let [start, end] = moving(edges, axis);
    let (lo, hi) = if axis == 0 {
        (&mut r.left, &mut r.right)
    } else {
        (&mut r.top, &mut r.bottom)
    };
    if start {
        *lo += delta
    }
    if end {
        *hi += delta
    }
}

impl Plan<'_> {
    #[allow(clippy::too_many_arguments)]
    pub fn resize(
        &self,
        raw: RECT,
        bounded: &mut RECT,
        edges: SizingEdges,
        rules: &SizeRules,
        peers: &[RECT],
        frame: Option<RECT>,
        hosted: bool,
        fits: impl Fn(RECT) -> bool,
    ) -> Vec<GuideLine> {
        let edges = if rules.rolled_h.is_some() {
            SizingEdges {
                top: false,
                bottom: false,
                ..edges
            }
        } else {
            edges
        };
        // Compare the pointer, not the rounded column, with a magnetic target.
        let mut proposal = *bounded;
        for axis in 0..2 {
            if moving(Some(edges), axis) == [false, false] {
                continue;
            }
            let delta =
                coordinate(raw, axis, Some(edges)) - coordinate(proposal, axis, Some(edges));
            shift(&mut proposal, axis, Some(edges), delta);
        }
        let valid = |r: RECT| {
            r.right - r.left >= rules.min_w
                && rules
                    .rolled_h
                    .map_or(r.bottom - r.top >= rules.min_h, |h| r.bottom - r.top == h)
                && fits(r)
        };
        if !valid(proposal) {
            proposal = *bounded;
        }
        if let Some(fit) = rules.fit_h
            && (edges.top || edges.bottom)
            && self.magnets.settings.get().smart.edges
            && rules.rolled_h.is_none()
            && (raw.bottom - raw.top - fit).abs() <= self.capture()
        {
            let mut fitted = proposal;
            if edges.bottom {
                fitted.bottom = fitted.top + fit;
            } else if edges.top {
                fitted.top = fitted.bottom - fit;
            }
            if valid(fitted) {
                proposal = fitted;
                bounded.top = fitted.top;
                bounded.bottom = fitted.bottom;
            }
        }
        let initial = proposal;
        let lines = self.solve(
            &mut proposal,
            peers,
            frame,
            hosted,
            Some(edges),
            [rules.cols.is_some(), rules.rows.is_some()],
            valid,
        );
        let held = self.magnets.held.get();
        for axis in 0..2 {
            if bounds(proposal, axis) == bounds(initial, axis)
                && held.is_none_or(|s| s.target[axis].is_none())
            {
                let delta = coordinate(*bounded, axis, Some(edges))
                    - coordinate(proposal, axis, Some(edges));
                shift(&mut proposal, axis, Some(edges), delta);
            }
        }
        if valid(proposal) {
            *bounded = proposal;
            lines
        } else {
            self.magnets.reset();
            Vec::new()
        }
    }
    pub fn scale(&self) -> f32 {
        self.dpi.max(96) as f32 / 96.
    }
    pub fn capture(&self) -> i32 {
        (self.magnets.settings.get().smart.capture as f32 * self.scale()).round() as i32
    }
    // A match survives beyond capture only if the same target is still offered.
    // Candidate offsets are independent, so gripping one side cannot move its opposite.
    pub fn apply(
        &self,
        rect: &mut RECT,
        peers: &[RECT],
        frame: Option<RECT>,
        hosted: bool,
        edges: Option<SizingEdges>,
        fits: impl Fn(RECT) -> bool,
    ) -> Vec<GuideLine> {
        self.solve(rect, peers, frame, hosted, edges, [false; 2], fits)
    }
    #[allow(clippy::too_many_arguments)]
    fn solve(
        &self,
        rect: &mut RECT,
        peers: &[RECT],
        frame: Option<RECT>,
        hosted: bool,
        edges: Option<SizingEdges>,
        cells: [bool; 2],
        fits: impl Fn(RECT) -> bool,
    ) -> Vec<GuideLine> {
        let settings = self.magnets.settings.get();
        let prefs = settings.smart;
        let raw = *rect;
        let capture = self.capture();
        let release = (prefs.release.max(prefs.capture) as f32 * self.scale()).round() as i32;
        let margin = if hosted {
            0
        } else {
            (settings.margin_dip() * self.scale()).round() as i32
        };
        let mut held = Held {
            owner: self.owner,
            dpi: self.dpi,
            edges,
            target: [None; 2],
        };
        let previous = self
            .magnets
            .held
            .get()
            .filter(|s| s.owner == held.owner && s.dpi == held.dpi && s.edges == edges);
        let mut lines = Vec::new();
        for axis in 0..2 {
            let [first, last] = moving(edges, axis);
            if !first && !last {
                continue;
            }
            let [lo, hi] = bounds(raw, axis);
            let [a, b] = bounds(raw, 1 - axis);
            let origin = coordinate(raw, axis, edges);
            let old = previous.and_then(|p| p.target[axis]);
            let mut best = None;
            let mut matching = Vec::<GuideLine>::new();
            let mut consider = |delta: i32, guide: Option<GuideLine>| {
                let latched = old == Some(origin + delta);
                if delta.abs() > if latched { release } else { capture } {
                    return;
                }
                let rank = (!latched, delta.abs());
                if best.is_some_and(|(key, offset, _)| rank > key || rank == key && offset != delta)
                {
                    return;
                }
                if best.is_none_or(|(_, offset, _)| offset != delta) {
                    let mut candidate = *rect;
                    shift(&mut candidate, axis, edges, delta);
                    if !fits(candidate) {
                        return;
                    }
                    best = Some((rank, delta, candidate));
                    matching.clear();
                }
                if let Some(line) = guide {
                    if let Some(existing) = matching.iter_mut().find(|g| g.at == line.at) {
                        existing.from = existing.from.min(line.from);
                        existing.to = existing.to.max(line.to);
                    } else {
                        matching.push(line);
                    }
                }
            };
            let mut align = |r: RECT, inset: i32, boundary: bool| {
                let [x, y] = bounds(r, axis);
                let [start, end] = bounds(r, 1 - axis);
                let line = |at| {
                    Some(GuideLine {
                        vertical: axis == 0,
                        at,
                        from: start.min(a),
                        to: end.max(b),
                    })
                };
                if prefs.edges {
                    let inset = if boundary { inset } else { 0 };
                    if first {
                        consider(x + inset - lo, line(x + inset));
                    }
                    if last {
                        consider(y - inset - hi, line(y - inset));
                    }
                }
                if prefs.centers
                    && edges.is_none()
                    && (boundary || (a - end).max(start - b) <= inset.abs() + release)
                {
                    let c = (x + y) / 2;
                    consider(c - (hi - lo) / 2 - lo, line(c));
                }
                if !boundary
                    && prefs.gaps
                    && a < end + inset.abs() + release
                    && b > start - inset.abs() - release
                {
                    // Keep the outer side of a manually chosen wider gap free.
                    if first
                        && (cells[axis] || lo <= y + inset || old == Some(origin + y + inset - lo))
                    {
                        consider(y + inset - lo, None);
                    }
                    if last
                        && (cells[axis] || hi >= x - inset || old == Some(origin + x - inset - hi))
                    {
                        consider(x - inset - hi, None);
                    }
                }
            };
            for (&r, &gap) in peers.iter().zip(&self.gaps) {
                align(r, gap[axis], false);
            }
            if let Some(frame) = frame {
                align(frame, margin, true);
            }
            if let Some((_, _, candidate)) = best {
                *rect = candidate;
                held.target[axis] = Some(coordinate(candidate, axis, edges));
                lines.extend(matching);
            }
        }
        if self.equal {
            let before = *rect;
            spacing::equalize_with(rect, peers, edges, self.dpi, prefs, &fits);
            for (axis, target) in held.target.iter_mut().enumerate() {
                if bounds(before, axis) != bounds(*rect, axis) {
                    *target = None;
                    lines.retain(|line| line.vertical != (axis == 0));
                }
            }
        }
        if self.owner != 0 {
            self.magnets.held.set(Some(held));
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn r(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }
    fn plan(m: &Magnets, dpi: u32, gaps: Vec<[i32; 2]>) -> Plan<'_> {
        Plan {
            magnets: m,
            owner: 1,
            dpi,
            gaps,
            equal: false,
        }
    }
    #[test]
    fn capture_release_and_cancel_are_independent_on_both_axes() {
        for dpi in [96, 120, 144, 168, 192] {
            let m = Magnets::default();
            let px = |v: f32| (v * dpi as f32 / 96.).round() as i32;
            let p = plan(&m, dpi, vec![[px(9.5), px(4.)]]);
            let x = 400 + px(9.5);
            let place = |x, y| {
                let mut f = r(x, y, x + 140, y + 130);
                p.apply(&mut f, &[r(200, 200, 400, 400)], None, false, None, |_| {
                    true
                });
                (f.left, f.top)
            };
            assert_eq!(place(x - px(3.), 201), (x, 200));
            assert_eq!(place(x + px(6.), 215), (x, 215));
            assert_eq!(place(x + px(6.) + 1, 218), (x + px(6.) + 1, 218));
            assert_eq!(place(x - 1, 217), (x, 217));
            m.reset();
            assert_eq!(place(x + 1, 217), (x + 1, 217));
        }
    }
    #[test]
    fn resize_all_grips_preserve_the_opposite_face_at_every_scale() {
        let rules = SizeRules {
            cols: None,
            rows: None,
            min_w: 80,
            min_h: 80,
            fit_h: None,
            rolled_h: None,
        };
        for dpi in [96, 120, 144, 168, 192] {
            for hosted in [false, true] {
                for grip in 1..=8 {
                    let m = Magnets::default();
                    let p = plan(&m, dpi, vec![]);
                    let frame = r(20, 40, 820, 640);
                    let margin = if hosted {
                        0
                    } else {
                        (8. * p.scale()).round() as i32
                    };
                    let edge = expand(frame, [-margin; 2]);
                    let e = SizingEdges::from_wmsz(grip);
                    let mut expected = r(160, 180, 600, 520);
                    if e.left {
                        expected.left = edge.left
                    }
                    if e.right {
                        expected.right = edge.right
                    }
                    if e.top {
                        expected.top = edge.top
                    }
                    if e.bottom {
                        expected.bottom = edge.bottom
                    }
                    let mut actual = expected;
                    for axis in 0..2 {
                        let d = if moving(Some(e), axis)[0] { 2 } else { -2 };
                        shift(&mut actual, axis, Some(e), d);
                    }
                    let lines = p.resize(
                        actual,
                        &mut actual,
                        e,
                        &rules,
                        &[],
                        Some(frame),
                        hosted,
                        |_| true,
                    );
                    assert_eq!(actual, expected, "grip {grip} at {dpi}, hosted={hosted}");
                    assert_eq!(
                        lines.len(),
                        usize::from(e.left || e.right) + usize::from(e.top || e.bottom)
                    );
                }
            }
        }
    }
    #[test]
    fn rolled_and_content_height_do_not_override_whole_columns() {
        let m = Magnets::default();
        let p = plan(&m, 96, vec![]);
        for (grip, rolled_h) in [(2, None), (8, Some(36))] {
            let rules = SizeRules {
                cols: Some(Cells {
                    fixed: 0.,
                    step: 80.,
                }),
                rows: None,
                min_w: 80,
                min_h: 80,
                fit_h: Some(200),
                rolled_h,
            };
            let raw = r(100, 100, 338, 300);
            let mut rect = raw;
            let edges = SizingEdges::from_wmsz(grip);
            bound_size(&mut rect, edges, &rules);
            p.resize(raw, &mut rect, edges, &rules, &[], None, false, |_| true);
            assert_eq!(rect, r(100, 100, 340, 100 + rolled_h.unwrap_or(200)));
        }
    }
    #[test]
    fn only_requested_equal_spacing_overrides_a_manual_gap() {
        let m = Magnets::default();
        let mut p = plan(&m, 96, vec![[8; 2]; 2]);
        let peers = [r(10, 20, 110, 120), r(132, 20, 232, 120)];
        let mut f = r(250, 20, 350, 120);
        p.apply(&mut f, &peers, None, false, None, |_| true);
        assert_eq!(f.left, 250);
        p.equal = true;
        let mut settings = m.settings.get();
        settings.smart.equal_tolerance = 3;
        m.settings.set(settings);
        p.apply(&mut f, &peers, None, false, None, |_| true);
        assert_eq!(f.left, 250);
        settings.smart.equal_tolerance = 4;
        m.settings.set(settings);
        p.apply(&mut f, &peers, None, false, None, |_| true);
        assert_eq!(f.left, 254);
    }
    #[test]
    fn rolled_preview_and_drop_reserve_room_on_both_sides_and_below() {
        use crate::layout::clearance::OpenHang;
        let mut prefs = SnappingSettings::default();
        prefs.smart.screen_margin = Some(12.);
        let m = Magnets::new(prefs);
        let hwnd = HWND::default();
        let work = r(0, 0, 800, 600);
        let inside = |x, y| (0..800).contains(&x) && (0..600).contains(&y);
        for (left, right, x) in [(240, 0, 5), (120, 120, 710), (0, 240, 710)] {
            let hang = OpenHang {
                left,
                right,
                below: 180,
            };
            let held = r(x, 560, x + 80, 590);
            assert!(!hang.fits_on_screen(&held, inside));
            let preview = m.landing(hwnd, held, hang, &[], work, false, None).unwrap();
            let start = r(300, 100, 380, 130);
            assert_eq!(
                m.landing(hwnd, held, hang, &[], work, false, Some(start)),
                Some(preview)
            );
            assert!(hang.fits_on_screen(&preview, inside));
            assert!(preview.left - left >= 12 && preview.right + right <= 788);
            assert!(preview.bottom + hang.below <= 588);
            assert_eq!(m.landing(hwnd, preview, hang, &[], work, true, None), None);
        }
    }

    #[test]
    fn independent_alignment_targets_and_pressure_free_manual_landing() {
        let m = Magnets::default();
        let p = plan(&m, 96, vec![[14, 9]]);
        let mut settings = m.settings.get();
        settings.smart.gaps = false;
        settings.smart.centers = false;
        m.settings.set(settings);
        let mut f = r(212, 103, 312, 203);
        p.apply(&mut f, &[r(100, 100, 200, 200)], None, false, None, |_| {
            true
        });
        assert_eq!(f, r(212, 100, 312, 200));
        settings.smart.gaps = true;
        settings.smart.edges = false;
        m.settings.set(settings);
        f = r(212, 103, 312, 203);
        p.apply(&mut f, &[r(100, 100, 200, 200)], None, false, None, |_| {
            true
        });
        assert_eq!(f, r(214, 103, 314, 203));
        let hwnd = HWND::default();
        for gap in [0, 1, 7, 9] {
            let placed = r(200 + gap, 100, 300 + gap, 200);
            assert_eq!(
                m.landing(
                    hwnd,
                    placed,
                    Default::default(),
                    &[(hwnd, r(100, 100, 200, 200))],
                    r(0, 0, 600, 600),
                    true,
                    Some(f)
                ),
                None
            );
        }
    }
}
