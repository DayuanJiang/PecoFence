//! Closed convex resting outlines and elastic displacement of their perimeter.
//! Coordinates are device pixels here. The renderer converts the same points to DIPs.
use std::f32::consts::FRAC_PI_2;

pub type Point = [f32; 2];

pub fn add(a: Point, b: Point) -> Point {
    [a[0] + b[0], a[1] + b[1]]
}
pub fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}
pub fn mul(a: Point, k: f32) -> Point {
    [a[0] * k, a[1] * k]
}
pub fn dot(a: Point, b: Point) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}
fn length(p: Point) -> f32 {
    dot(p, p).sqrt()
}
fn perpendicular(p: Point) -> Point {
    [-p[1], p[0]]
}

#[derive(Clone, Copy, Debug)]
pub struct Outline {
    /// Left, top, right and bottom of the painted plate.
    pub bounds: [f32; 4],
    /// Radii clockwise, beginning at the top left. Zero makes a sharp corner.
    pub radii: [f32; 4],
}

impl Outline {
    pub fn points(self) -> Vec<Point> {
        let [l, t, r, b] = self.bounds;
        let radius = self
            .radii
            .map(|v| v.clamp(0.0, ((r - l).min(b - t) * 0.5).max(0.0)));
        let [tl, tr, br, bl] = radius;
        let corners = [
            [l + tl, t + tl],
            [r - tr, t + tr],
            [r - br, b - br],
            [l + bl, b - bl],
        ];
        let mut points = Vec::with_capacity(36);
        for (i, (&center, &radius)) in corners.iter().zip(&radius).enumerate() {
            if radius == 0.0 {
                points.push(center);
                continue;
            }
            // Choose enough chords to keep the arc within a fraction of a pixel.
            let steps = (radius.sqrt() * 1.35).ceil().clamp(3.0, 36.0) as usize;
            for k in 0..=steps {
                let angle = (i as f32 - 2.0 + k as f32 / steps as f32) * FRAC_PI_2;
                let (sin, cos) = angle.sin_cos();
                points.push(add(center, [radius * cos, radius * sin]));
            }
        }
        points
    }

    pub fn translated(mut self, offset: Point) -> Self {
        self.bounds[0] += offset[0];
        self.bounds[2] += offset[0];
        self.bounds[1] += offset[1];
        self.bounds[3] += offset[1];
        self
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Contact {
    /// Unit normal pointing from the moving outline towards the other outline.
    pub normal: Point,
    pub moving: Point,
    pub other: Point,
    pub penetration: f32,
    pub half_span: f32,
}

fn segments(points: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    points
        .iter()
        .copied()
        .zip(points.iter().copied().cycle().skip(1))
}

fn projection(points: &[Point], axis: Point) -> [f32; 2] {
    points
        .iter()
        .fold([f32::INFINITY, f32::NEG_INFINITY], |[lo, hi], &p| {
            let value = dot(p, axis);
            [lo.min(value), hi.max(value)]
        })
}

/// Tests actual outlines, including their corner arcs. The previous translation
/// supplies a swept SAT interval so a pointer sample cannot leap across a corner.
/// A retained normal prevents the response from switching sides deep in a push.
pub fn contact(
    moving: &[Point],
    other: &[Point],
    from_current: Point,
    reach: f32,
    retained: Option<Point>,
) -> Option<Contact> {
    let mut closest = (f32::INFINITY, [0.0, 0.0]);
    let mut entry = (f32::NEG_INFINITY, [0.0, 0.0]);
    let mut exit = f32::INFINITY;
    let mut sweep = from_current != [0.0; 2];
    for (a, b) in segments(moving).chain(segments(other)) {
        let edge = sub(b, a);
        let len = length(edge);
        if len < 0.001 {
            continue;
        }
        let axis = mul(perpendicular(edge), 1.0 / len);
        let [al, ah] = projection(moving, axis);
        let [bl, bh] = projection(other, axis);
        let forward = ah - bl;
        let backward = bh - al;
        let directed = if forward <= backward {
            (forward, axis)
        } else {
            (backward, mul(axis, -1.0))
        };
        if directed.0 < closest.0 {
            closest = directed;
        }

        if sweep {
            let travel = -dot(from_current, axis);
            let at_start = -travel;
            if travel.abs() < 0.0001 {
                sweep = directed.0 >= -reach;
                continue;
            }
            let (enter, leave, toward) = if travel > 0.0 {
                (
                    (bl - reach - ah - at_start) / travel,
                    (bh + reach - al - at_start) / travel,
                    axis,
                )
            } else {
                (
                    (bh + reach - al - at_start) / travel,
                    (bl - reach - ah - at_start) / travel,
                    mul(axis, -1.0),
                )
            };
            if enter > entry.0 {
                entry = (enter, toward);
            }
            exit = exit.min(leave);
        }
    }
    let swept = sweep && entry.0 <= exit && (0.0..=1.0).contains(&entry.0);
    // A fast sample can already be past the far side. Keep the compressed
    // contact there while the pointer is held, until it retreats or slides clear.
    let crossed = retained.filter(|&normal| {
        closest.0 < -reach
            && projection(moving, normal)[0] >= projection(other, normal)[1] - reach
            && {
                let along = perpendicular(normal);
                let [al, ah] = projection(moving, along);
                let [bl, bh] = projection(other, along);
                ah >= bl && bh >= al
            }
    });
    if closest.0 < -reach && !swept && crossed.is_none() {
        return None;
    }
    let normal = match crossed.or(retained) {
        Some(normal) if crossed.is_some() => normal,
        Some(normal) if closest.0 > 4.0 && dot(normal, closest.1) < 0.85 => normal,
        _ if swept && entry.0 > 0.0 && (closest.0 < -reach || dot(entry.1, closest.1) < 0.0) => {
            entry.1
        }
        _ => closest.1,
    };
    if normal == [0.0; 2] {
        return None;
    }
    let along = perpendicular(normal);
    let moving_face = projection(moving, normal)[1];
    let other_face = projection(other, normal)[0];
    let penetration = (moving_face - other_face).max(0.0);
    // Intersect both support bands, including the rising part of each corner
    // as the shells compress. The band broadens only through the shallow rim.
    let band = (penetration * 0.5).clamp(0.75, 8.0);
    let span_a = contact_span(moving, normal, along, moving_face - band, true);
    let span_b = contact_span(other, normal, along, other_face + band, false);
    let left = span_a[0].max(span_b[0]);
    let right = span_a[1].min(span_b[1]);
    let center = (left + right) * 0.5;
    let a = add(
        mul(normal, moving_face),
        mul(along, center.clamp(span_a[0], span_a[1])),
    );
    let b = add(
        mul(normal, other_face),
        mul(along, center.clamp(span_b[0], span_b[1])),
    );
    Some(Contact {
        normal,
        moving: nearest_point(moving, a),
        other: nearest_point(other, b),
        penetration,
        half_span: ((right - left) * 0.5).max(0.0),
    })
}

fn contact_span(
    points: &[Point],
    normal: Point,
    along: Point,
    face: f32,
    maximum: bool,
) -> [f32; 2] {
    let sign = if maximum { 1.0 } else { -1.0 };
    let mut span = [f32::INFINITY, f32::NEG_INFINITY];
    let mut include = |p| {
        let x = dot(p, along);
        span = [span[0].min(x), span[1].max(x)];
    };
    for (a, b) in segments(points) {
        let da = sign * (dot(a, normal) - face);
        let db = sign * (dot(b, normal) - face);
        if da >= 0.0 {
            include(a);
        }
        if (da < 0.0) != (db < 0.0) {
            include(add(a, mul(sub(b, a), da / (da - db))));
        }
    }
    span
}

pub fn nearest_point(points: &[Point], p: Point) -> Point {
    nearest_edge(points, p).0
}

/// The nearest point and the outward normal of its edge or corner arc.
pub fn nearest_edge(points: &[Point], p: Point) -> (Point, Point) {
    segments(points)
        .map(|(a, b)| {
            let edge = sub(b, a);
            let denominator = dot(edge, edge);
            let t = if denominator > 0.0 {
                (dot(sub(p, a), edge) / denominator).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let point = add(a, mul(edge, t));
            let delta = sub(p, point);
            let normal = mul(perpendicular(edge), -length(edge).max(0.001).recip());
            (dot(delta, delta), point, normal)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or((p, [0.0, -1.0]), |(_, point, normal)| (point, normal))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PressureMode {
    Tap,
    Push,
    Pull,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pressure {
    pub point: Point,
    /// Inward normal for pushing, outward for pulling.
    pub direction: Point,
    pub depth: f32,
    pub half_span: f32,
    pub mode: PressureMode,
}

impl Pressure {
    fn footprint(&self, point: Point, scale: f32) -> (f32, f32) {
        let sample = sub(point, self.point);
        let across = dot(sample, self.direction).abs();
        let along = dot(sample, perpendicular(self.direction)).abs();
        let shoulder = (self.depth.abs() * 0.68 + 14.0 * scale).clamp(14.0 * scale, 54.0 * scale);
        let normal = (1.0 - across / (shoulder + 7.0 * scale)).clamp(0.0, 1.0);
        let x = ((along - self.half_span).max(0.0) / shoulder).min(1.0);
        (normal, x)
    }

    pub(crate) fn influence(&self, point: Point, scale: f32) -> f32 {
        let (normal, x) = self.footprint(point, scale);
        normal * (1.0 - x).powi(2) * (1.0 + 2.0 * x)
    }
}

/// A collision applies both contact compression and a smaller displacement
/// through the rest of the shell. The tangent expands at both ends of the
/// contact, which carries the bulge around the neighboring corners.
struct ShellLoad {
    inward: Point,
    tangent: Point,
    depth_span: f32,
    tangent_span: f32,
    tangent_center: f32,
    contact_runout: f32,
    end_runout: f32,
}

impl ShellLoad {
    fn from_pressure(outline: Outline, pressure: Pressure, scale: f32) -> Self {
        let inward = if pressure.mode == PressureMode::Pull {
            mul(pressure.direction, -1.0)
        } else {
            pressure.direction
        };
        let tangent = perpendicular(inward);
        let [l, t, r, b] = outline.bounds;
        let axis_span = |axis: Point| ((r - l) * axis[0].abs() + (b - t) * axis[1].abs()).max(1.0);
        let tangent_span = axis_span(tangent);
        Self {
            inward,
            tangent,
            depth_span: axis_span(inward),
            tangent_span,
            tangent_center: dot([(l + r) * 0.5, (t + b) * 0.5], tangent),
            contact_runout: (pressure.depth.abs() + 18.0 * scale).max(tangent_span * 0.16),
            end_runout: (pressure.depth.abs() + 16.0 * scale).max(tangent_span * 0.20),
        }
    }

    fn displacement(&self, point: Point, pressure: Pressure) -> Point {
        let delta = sub(point, pressure.point);
        let across = dot(delta, self.inward).max(0.0);
        let along = dot(delta, self.tangent);
        let end = ((along.abs() - pressure.half_span).max(0.0) / self.end_runout).min(1.0);
        let depth = (across / self.depth_span).min(1.0);
        let near = smooth_falloff(across / self.contact_runout);
        let contact = near * smooth_falloff(end);
        let bulge = near * (std::f32::consts::PI * end).sin().powi(2);
        let sweep = 0.18 + 0.17 * depth + 0.70 * contact - 0.22 * bulge;

        let from_center =
            (dot(point, self.tangent) - self.tangent_center) / (0.5 * self.tangent_span);
        let spread = from_center * (0.33 - 0.13 * depth) + along.signum() * 0.22 * bulge;
        let polarity = if pressure.mode == PressureMode::Pull {
            -1.0
        } else {
            1.0
        };
        add(
            mul(pressure.direction, pressure.depth * sweep),
            mul(self.tangent, pressure.depth * spread * polarity),
        )
    }
}

fn smooth_falloff(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    (1.0 - x).powi(2) * (1.0 + 2.0 * x)
}

/// Sample the closed perimeter only while an interaction needs deformation.
pub(crate) fn deform(outline: Outline, pressures: &[Pressure], scale: f32) -> Vec<Point> {
    let base = outline.points();
    let [l, t, r, b] = outline.bounds;
    let max = ((r - l).min(b - t) * 0.39).max(0.0);
    let shells: Vec<_> = pressures
        .iter()
        .map(|&pressure| {
            (pressure.mode != PressureMode::Tap)
                .then(|| ShellLoad::from_pressure(outline, pressure, scale))
        })
        .collect();
    segments(&base)
        .flat_map(|(a, b)| {
            let edge = sub(b, a);
            let steps = (length(edge) / 5.0).ceil().max(1.0) as usize;
            let shells = &shells;
            (0..steps).map(move |i| {
                let point = add(a, mul(edge, i as f32 / steps as f32));
                let mut shift = [0.0; 2];
                for (&pressure, shell) in pressures.iter().zip(shells) {
                    let displacement = if let Some(shell) = shell {
                        shell.displacement(point, pressure)
                    } else {
                        let (normal, x) = pressure.footprint(point, scale);
                        if x >= 1.0 || normal == 0.0 {
                            continue;
                        }
                        let wave =
                            smooth_falloff(x) - 0.55 * (std::f32::consts::PI * x).sin().powi(2);
                        mul(pressure.direction, pressure.depth * wave * normal)
                    };
                    shift = add(shift, displacement);
                }
                let magnitude = length(shift);
                add(
                    point,
                    if magnitude > max && magnitude > 0.0 {
                        mul(shift, max / magnitude)
                    } else {
                        shift
                    },
                )
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(x: f32, y: f32, w: f32, h: f32, r: f32) -> Outline {
        Outline {
            bounds: [x, y, x + w, y + h],
            radii: [r; 4],
        }
    }

    #[test]
    fn rounded_corner_space_is_free_and_a_fast_sweep_still_finds_the_arc() {
        let a = shape(0., 0., 80., 80., 24.).points();
        let b = shape(75., 75., 80., 80., 24.).points();
        assert!(contact(&a, &b, [0.; 2], 0., None).is_none());
        let square = shape(75., 75., 80., 80., 0.).points();
        assert!(contact(&a, &square, [0.; 2], 0., None).is_none());
        let passed = shape(180., 180., 80., 80., 24.).points();
        assert!(contact(&passed, &b, [0.; 2], 0., None).is_none());
        let hit = contact(&passed, &b, [-200., -200.], 0., None).unwrap();
        assert!(hit.normal[0] > 0.4 && hit.normal[1] > 0.4);
        let held = contact(&passed, &b, [0.; 2], 0., Some(hit.normal)).unwrap();
        assert_eq!(held.normal, hit.normal);
        let slid_clear = shape(180., 370., 80., 80., 24.).points();
        assert!(contact(&slid_clear, &b, [0.; 2], 0., Some(hit.normal)).is_none());
        assert!(contact(&a, &b, [0.; 2], 0., Some(hit.normal)).is_none());
    }

    #[test]
    fn square_and_curved_corners_have_distinct_contact_points() {
        let a = shape(0., 0., 80., 80., 0.).points();
        let b = shape(76., 76., 80., 80., 0.).points();
        assert!(contact(&a, &b, [0.; 2], 0., None).unwrap().penetration >= 4.);
        let c = shape(68., 68., 80., 80., 24.).points();
        let hit = contact(&a, &c, [0.; 2], 0., None).unwrap();
        assert!(hit.normal[0] > 0.35 && hit.normal[1] > 0.35);
    }

    #[test]
    fn long_contact_moves_both_shells_including_the_ends_and_far_side() {
        for radius in [0., 22.] {
            let a = shape(0., 30., 280., 294., radius);
            let b = shape(269., 0., 330., 350., radius);
            let hit = contact(&a.points(), &b.points(), [0.; 2], 1., None).unwrap();
            assert!(hit.half_span > 100.0, "{hit:?}");
            for (outline, point, direction) in [
                (a, hit.moving, mul(hit.normal, -1.0)),
                (b, hit.other, hit.normal),
            ] {
                let loaded = deform(
                    outline,
                    &[Pressure {
                        point,
                        direction,
                        depth: 12.0,
                        half_span: hit.half_span,
                        mode: PressureMode::Push,
                    }],
                    1.0,
                );
                let rest = deform(outline, &[], 1.0);
                let displacements = || rest.iter().zip(&loaded).map(|(&a, &b)| (a, sub(b, a)));
                for y in [80., 122., 180., 236., 278.] {
                    assert!(
                        displacements().any(|(p, delta)| {
                            (p[1] - y).abs() <= 3.0
                                && (p[0] - point[0]).abs() <= 1.0
                                && dot(delta, direction) > 9.0
                        }),
                        "full contact must compress at y={y}"
                    );
                }
                for end in [outline.bounds[1], outline.bounds[3]] {
                    let sign = (end - point[1]).signum();
                    assert!(
                        displacements().any(|(p, d)| {
                            (p[1] - end).abs() <= 2.0
                                && (p[0] - point[0]).abs() <= 30.0
                                && d[1] * sign > 2.0
                        }),
                        "corner must spread at y={end}"
                    );
                }
                assert!(
                    displacements().any(|(p, d)| {
                        (p[0] - point[0]).abs() > 270.0 && dot(d, direction) > 3.0
                    }),
                    "load must reach the far side"
                );
            }
        }
    }

    #[test]
    fn a_corner_push_and_a_pull_move_the_whole_shell_in_opposite_directions() {
        let outline = shape(0., 0., 200., 180., 20.);
        let diagonal = 0.5_f32.sqrt();
        let point = [20.0 * (1.0 - diagonal); 2];
        let press = Pressure {
            point,
            direction: [diagonal; 2],
            depth: 10.0,
            half_span: 9.0,
            mode: PressureMode::Push,
        };
        let pull = Pressure {
            mode: PressureMode::Pull,
            direction: mul(press.direction, -1.0),
            ..press
        };
        let rest = deform(outline, &[], 1.0);
        let pushed = deform(outline, &[press], 1.0);
        let pulled = deform(outline, &[pull], 1.0);
        for p in [point, [200., 125.], [175., 180.]] {
            let index = rest
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| length(sub(**a, p)).total_cmp(&length(sub(**b, p))))
                .unwrap()
                .0;
            assert!(dot(sub(pushed[index], rest[index]), press.direction) > 1.0);
            assert!(dot(sub(pulled[index], rest[index]), press.direction) < -1.0);
        }
    }

    #[test]
    fn taps_stay_local() {
        let o = shape(0., 0., 180., 140., 0.);
        let points = deform(
            o,
            &[
                Pressure {
                    point: [60., 0.],
                    direction: [0., 1.],
                    depth: 20.,
                    half_span: 6.,
                    mode: PressureMode::Tap,
                },
                Pressure {
                    point: [180., 70.],
                    direction: [-1., 0.],
                    depth: 12.,
                    half_span: 4.,
                    mode: PressureMode::Tap,
                },
            ],
            1.0,
        );
        assert!(points.contains(&[0., 140.]));
        assert!(
            points
                .iter()
                .any(|p| (p[0] - 60.).abs() < 0.1 && p[1] >= 19.0)
        );
        assert!(
            points
                .iter()
                .any(|p| (p[1] - 70.).abs() < 0.1 && p[0] <= 168.1)
        );
    }
}
