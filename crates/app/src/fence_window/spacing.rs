//! Distances between facing edges in physical screen pixels.
use super::{RECT, SizingEdges};
use crate::drag_guides::SpacingGuide;

use pecofence_core::SmartSpacing;

/// F8 is sampled only during a fence move or resize.
pub(super) fn equal_key() -> bool {
    pecofence_platform::window::key_down_async(0x77)
}

fn span(r: RECT, vertical: bool) -> [i32; 2] {
    crate::layout::clearance::axis_span(r, usize::from(vertical))
}

fn overlap(a: [i32; 2], b: [i32; 2]) -> Option<[i32; 2]> {
    let band = [a[0].max(b[0]), a[1].min(b[1])];
    (band[0] < band[1]).then_some(band)
}

#[derive(Clone, Copy)]
struct Gap {
    guide: SpacingGuide,
    start_edge: bool,
}

fn gaps(
    rect: RECT,
    peers: &[RECT],
    bounds: Option<RECT>,
    sizing: Option<SizingEdges>,
    dpi: u32,
    prefs: SmartSpacing,
) -> Vec<Gap> {
    let px = |dip| (dip * dpi.max(96) as i32 + 48) / 96;
    let mut result = Vec::new();
    for (vertical, start_edge) in [(false, true), (false, false), (true, true), (true, false)] {
        if sizing.is_some_and(|e| !match (vertical, start_edge) {
            (false, true) => e.left,
            (false, false) => e.right,
            (true, true) => e.top,
            (true, false) => e.bottom,
        }) {
            continue;
        }
        let along = |r| {
            let [a, b] = span(r, vertical);
            if start_edge { [a, b] } else { [-b, -a] }
        };
        let across = |r| span(r, !vertical);
        let origin = along(rect)[0];
        let nearest = |limit: i32, band: [i32; 2]| {
            peers
                .iter()
                .copied()
                .filter_map(|peer| {
                    let end = along(peer)[1];
                    if end > limit {
                        return None;
                    }
                    Some((end, peer, overlap(band, across(peer))?))
                })
                .max_by_key(|(end, _, _)| *end)
        };
        let boundary = bounds
            .and_then(|r| Some((along(r)[0], overlap(across(rect), across(r))?)))
            .filter(|(edge, _)| *edge <= origin);
        let physical = |a: i32, b: i32| if start_edge { [a, b] } else { [-b, -a] };
        let (edge, band, reference) = match nearest(origin, across(rect)) {
            Some((end, near, band)) if boundary.is_none_or(|(edge, _)| end >= edge) => {
                let near_start = along(near)[0];
                let reference = nearest(near_start, band).filter(|(far, _, _)| {
                    ((near_start - far) - (origin - end)).abs()
                        <= px(i32::from(prefs.equal_tolerance))
                });
                match reference {
                    Some((far, _, common)) => (end, common, Some(physical(far, near_start))),
                    None => (end, band, None),
                }
            }
            _ => match boundary {
                Some((edge, band)) => (edge, band, None),
                None => continue,
            },
        };
        if origin - edge <= px(i32::from(prefs.guide_distance)) || reference.is_some() {
            result.push(Gap {
                start_edge,
                guide: SpacingGuide {
                    vertical,
                    at: band[0] + (band[1] - band[0]) / 2,
                    reference,
                    actual: physical(edge, origin),
                    snapped: false,
                },
            });
        }
    }
    result
}

#[cfg(test)]
pub(super) fn measures(
    rect: RECT,
    peers: &[RECT],
    bounds: Option<RECT>,
    sizing: Option<SizingEdges>,
    dpi: u32,
    equal: bool,
) -> Vec<SpacingGuide> {
    measures_with(
        rect,
        peers,
        bounds,
        sizing,
        dpi,
        equal,
        SmartSpacing::default(),
    )
}
fn measures_with(
    rect: RECT,
    peers: &[RECT],
    bounds: Option<RECT>,
    sizing: Option<SizingEdges>,
    dpi: u32,
    equal: bool,
    prefs: SmartSpacing,
) -> Vec<SpacingGuide> {
    gaps(rect, peers, bounds, sizing, dpi, prefs)
        .into_iter()
        .map(|g| {
            let mut guide = g.guide;
            guide.snapped = equal
                && guide
                    .reference
                    .is_some_and(|[a, b]| b - a == guide.actual[1] - guide.actual[0]);
            guide
        })
        .collect()
}

/// A group's frame and its individual panels show the same set of distances.
/// Only direct children participate; no monitor or ancestor margins leak in.
pub(super) fn group_measures(
    host: RECT,
    children: &[RECT],
    edges: SizingEdges,
) -> Vec<SpacingGuide> {
    layout_measures(Some(host), children, edges, None)
}

/// At desktop level only include rows/columns crossing the active window, and
/// only show a monitor edge when it is nearby. Group insets have no distance cap.
fn layout_measures(
    bounds: Option<RECT>,
    children: &[RECT],
    edges: SizingEdges,
    desktop: Option<(RECT, i32)>,
) -> Vec<SpacingGuide> {
    let mut guides = Vec::new();
    for (vertical, active) in [
        (false, edges.left || edges.right),
        (true, edges.top || edges.bottom),
    ] {
        if !active {
            continue;
        }
        let frame = bounds.map(|r| span(r, vertical));
        let mut panels = Vec::new();
        let mut cuts = Vec::new();
        for &r in children {
            let mut along = span(r, vertical);
            let mut across = span(r, !vertical);
            if let Some(host) = bounds {
                let Some(a) = overlap(along, span(host, vertical)) else {
                    continue;
                };
                let Some(b) = overlap(across, span(host, !vertical)) else {
                    continue;
                };
                (along, across) = (a, b);
            }
            if along[0] >= along[1] || across[0] >= across[1] {
                continue;
            }
            panels.push((along, across));
            // End before start at a shared edge: touching rows are separate.
            cuts.extend([(across[0], true), (across[1], false)]);
        }
        cuts.sort_unstable();
        panels.sort_unstable();
        let mut seen = std::collections::BTreeSet::new();
        // Between the last start and the next end the entire row overlaps.
        // Ignore partial strips above/below a slightly recessed neighbour.
        for w in cuts.windows(2) {
            let [(lo, true), (hi, false)] = *w else {
                continue;
            };
            let at = lo + (hi - lo) / 2;
            if let Some((focus, _)) = desktop {
                let [a, b] = span(focus, !vertical);
                if !(a..b).contains(&at) {
                    continue;
                }
            }
            let mut add = |from, to, actual: [i32; 2]| {
                // Only the same two faces can be duplicates. Two columns can
                // have identical top and bottom coordinates and still need
                // their own labels. A tall panel can span multiple rows.
                if seen.insert((from, to)) {
                    guides.push(SpacingGuide {
                        vertical,
                        at,
                        actual,
                        reference: None,
                        snapped: false,
                    });
                }
            };
            let limit = desktop.map_or(i32::MAX, |(_, limit)| limit);
            let mut previous = None;
            for (index, &([start, end], [a, b])) in panels.iter().enumerate() {
                if !(a..b).contains(&at) {
                    continue;
                }
                if let Some((prev, far)) = previous {
                    if start >= far && start - far <= limit {
                        add(Some(prev), Some(index), [far, start]);
                    }
                    if end <= far {
                        continue;
                    }
                } else if let Some([left, _]) = frame
                    && start - left <= limit
                {
                    add(None, Some(index), [left, start]);
                }
                previous = Some((index, end));
            }
            if let (Some((last, end)), Some([_, right])) = (previous, frame)
                && right - end <= limit
            {
                add(Some(last), None, [end, right]);
            }
        }
    }
    guides
}

#[cfg(test)]
pub(super) fn panel_measures(
    panel: RECT,
    siblings: &[RECT],
    bounds: Option<RECT>,
    edges: SizingEdges,
    desktop: bool,
    dpi: u32,
    equal: bool,
) -> Vec<SpacingGuide> {
    panel_measures_with(
        panel,
        siblings,
        bounds,
        edges,
        desktop,
        dpi,
        (equal, SmartSpacing::default()),
    )
}
pub(super) fn panel_measures_with(
    panel: RECT,
    siblings: &[RECT],
    bounds: Option<RECT>,
    edges: SizingEdges,
    desktop: bool,
    dpi: u32,
    (equal, prefs): (bool, SmartSpacing),
) -> Vec<SpacingGuide> {
    let mut children = Vec::with_capacity(siblings.len() + 1);
    children.extend_from_slice(siblings);
    children.push(panel);
    let mut guides = layout_measures(
        bounds,
        &children,
        edges,
        desktop.then_some((
            panel,
            (i32::from(prefs.guide_distance) * dpi.max(96) as i32 + 48) / 96,
        )),
    );
    if equal {
        for local in measures_with(panel, siblings, bounds, Some(edges), dpi, true, prefs) {
            if local.snapped {
                for g in &mut guides {
                    let [lo, hi] = span(panel, !g.vertical);
                    if g.vertical == local.vertical
                        && (lo..hi).contains(&g.at)
                        && (g.actual == local.actual || Some(g.actual) == local.reference)
                    {
                        g.snapped = true;
                    }
                }
            }
        }
    }
    guides
}

/// Keep the opposite edge fixed when sizing. Validate each candidate against
/// the same obstacles and size constraints as the underlying move.
#[cfg(test)]
pub(super) fn equalize(
    rect: &mut RECT,
    peers: &[RECT],
    sizing: Option<SizingEdges>,
    dpi: u32,
    fits: impl Fn(RECT) -> bool,
) {
    equalize_with(rect, peers, sizing, dpi, SmartSpacing::default(), fits)
}
pub(super) fn equalize_with(
    rect: &mut RECT,
    peers: &[RECT],
    sizing: Option<SizingEdges>,
    dpi: u32,
    prefs: SmartSpacing,
    fits: impl Fn(RECT) -> bool,
) {
    for vertical in [false, true] {
        let mut choices: Vec<_> = gaps(*rect, peers, None, sizing, dpi, prefs)
            .into_iter()
            .filter_map(|g| {
                let [a, b] = g.guide.reference?;
                let [c, d] = g.guide.actual;
                (g.guide.vertical == vertical).then_some((
                    (b - a - d + c) * if g.start_edge { 1 } else { -1 },
                    g.start_edge,
                ))
            })
            .collect();
        choices.sort_by_key(|(delta, _)| delta.abs());
        for (delta, start) in choices {
            let mut candidate = *rect;
            let (lo, hi) = if vertical {
                (&mut candidate.top, &mut candidate.bottom)
            } else {
                (&mut candidate.left, &mut candidate.right)
            };
            if start || sizing.is_none() {
                *lo += delta;
            }
            if !start || sizing.is_none() {
                *hi += delta;
            }
            if fits(candidate) {
                *rect = candidate;
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }
    fn labels(guides: Vec<SpacingGuide>) -> Vec<(bool, [i32; 2], i32)> {
        assert!(guides.iter().all(|g| !g.snapped && g.reference.is_none()));
        let mut labels: Vec<_> = guides
            .into_iter()
            .map(|g| (g.vertical, g.actual, g.at))
            .collect();
        labels.sort_unstable();
        labels
    }

    #[test]
    fn resizing_a_group_measures_opposing_insets_for_each_active_axis() {
        let host = rect(-900, 30, 500, 550);
        let panels = [
            rect(80, 90, 343, 500),
            rect(-856, 74, -534, 492),
            rect(-505, 95, 55, 526),
            rect(-310, 600, 450, 660),
        ];
        for code in 1..=8 {
            let edges = SizingEdges::from_wmsz(code);
            let mut expected = Vec::new();
            if edges.left || edges.right {
                for gap in [[-900, -856], [-534, -505], [55, 80], [343, 500]] {
                    expected.push((false, gap, 293));
                }
            }
            if edges.top || edges.bottom {
                for (x, top, bottom) in [(-695, 74, 492), (-225, 95, 526), (211, 90, 500)] {
                    expected.extend([(true, [30, top], x), (true, [bottom, 550], x)]);
                }
            }
            expected.sort_unstable();
            assert_eq!(labels(group_measures(host, &panels, edges)), expected);
            assert!(group_measures(host, &[], edges).is_empty());
        }
        let touching = group_measures(host, &[host], SizingEdges::from_wmsz(5));
        assert_eq!(touching.len(), 4);
        assert!(touching.iter().all(|g| g.actual[0] == g.actual[1]));
    }

    #[test]
    fn all_eight_grips_measure_every_column_including_repeated_insets() {
        // The third panel is 16px lower after a top-right resize. Its column
        // must not replace the two 44px insets or merge the three 22px gaps.
        for transpose in [false, true] {
            for scale in [1.0_f32, 1.5] {
                let px = |n: i32| (n as f32 * scale).round() as i32;
                let mid = |a, b| (px(a) + px(b)) / 2;
                let orient = |l, t, r, b| {
                    if transpose {
                        rect(px(t), px(l), px(b), px(r))
                    } else {
                        rect(px(l), px(t), px(r), px(b))
                    }
                };
                let host = orient(0, 0, 1285, 500);
                let panels = [
                    orient(751, 60, 1256, 478),
                    orient(22, 44, 345, 478),
                    orient(362, 44, 741, 478),
                ];
                for code in 1..=8 {
                    let edges = SizingEdges::from_wmsz(code);
                    let horizontal = matches!(code, 1 | 2 | 4 | 5 | 7 | 8);
                    let vertical = matches!(code, 3..=8);
                    let mut expected = Vec::new();
                    if [horizontal, vertical][usize::from(transpose)] {
                        for [a, b] in [[0, 22], [345, 362], [741, 751], [1256, 1285]] {
                            expected.push((transpose, [px(a), px(b)], mid(60, 478)));
                        }
                    }
                    if [vertical, horizontal][usize::from(transpose)] {
                        for (at, top) in [
                            (mid(22, 345), 44),
                            (mid(362, 741), 44),
                            (mid(751, 1256), 60),
                        ] {
                            expected.extend([
                                (!transpose, [0, px(top)], at),
                                (!transpose, [px(478), px(500)], at),
                            ]);
                        }
                    }
                    expected.sort_unstable();
                    assert_eq!(labels(group_measures(host, &panels, edges)), expected);
                    for pos in 0..3 {
                        let mut rest = panels.to_vec();
                        let panel = rest.remove(pos);
                        let guides = panel_measures(
                            panel,
                            &rest,
                            Some(host),
                            edges,
                            false,
                            px(96) as u32,
                            false,
                        );
                        assert_eq!(
                            labels(guides),
                            expected,
                            "grip {code}, transpose={transpose}, scale={scale}, child={pos}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn an_equal_gap_in_two_rows_needs_two_labels_but_a_shared_panel_has_one_margin() {
        let host = rect(0, 0, 500, 400);
        let peers = [rect(20, 40, 240, 200), rect(20, 220, 240, 380)];
        let tall = rect(260, 40, 480, 380);
        let right = SizingEdges::from_wmsz(2);
        let g = panel_measures(tall, &peers, Some(host), right, false, 96, false);
        assert_eq!(
            labels(g),
            [
                (false, [0, 20], 120),
                (false, [0, 20], 300),
                (false, [240, 260], 120),
                (false, [240, 260], 300),
                (false, [480, 500], 120),
            ]
        );
    }

    #[test]
    fn panel_uses_the_proposed_edge_and_only_desktop_limits_distant_margins() {
        let host = rect(0, 0, 1285, 700);
        let peers = [
            rect(22, 44, 345, 478),
            rect(362, 44, 741, 478),
            rect(50, 500, 640, 680),
        ];
        let moved = rect(751, 44, 1100, 478);
        let right = SizingEdges::from_wmsz(2);
        let gaps = |desktop| {
            labels(panel_measures(
                moved,
                &peers,
                Some(host),
                right,
                desktop,
                96,
                false,
            ))
        };
        assert_eq!(
            gaps(false),
            [
                (false, [0, 22], 261),
                (false, [0, 50], 590),
                (false, [345, 362], 261),
                (false, [640, 1285], 590),
                (false, [741, 751], 261),
                (false, [1100, 1285], 261)
            ]
        );
        assert_eq!(
            gaps(true),
            [
                (false, [0, 22], 261),
                (false, [345, 362], 261),
                (false, [741, 751], 261)
            ]
        );
    }

    #[test]
    fn desktop_guide_range_scales_without_hiding_nested_gaps() {
        let r = rect(0, 0, 100, 100);
        let other = rect(116, 0, 216, 100);
        let prefs = SmartSpacing {
            guide_distance: 12,
            ..Default::default()
        };
        let visible = |desktop, dpi| {
            panel_measures_with(
                r,
                &[other],
                None,
                SizingEdges::from_wmsz(2),
                desktop,
                dpi,
                (false, prefs),
            )
            .len()
        };
        assert_eq!(visible(true, 96), 0);
        assert_eq!(visible(true, 144), 1);
        assert_eq!(visible(false, 96), 1);
    }

    #[test]
    fn distinct_equal_gaps_do_not_duplicate_the_f8_reference() {
        let peers = [rect(20, 40, 180, 240), rect(204, 40, 364, 240)];
        let g = panel_measures(
            rect(388, 40, 548, 240),
            &peers,
            Some(rect(0, 0, 600, 260)),
            SizingEdges::from_wmsz(1),
            false,
            96,
            true,
        );
        assert_eq!(g.len(), 4);
        assert!(g.iter().all(|g| g.reference.is_none()));
        assert_eq!(g.iter().filter(|g| g.snapped).count(), 2);
    }

    #[test]
    fn measures_the_nearest_facing_edges_and_the_parent_in_device_pixels() {
        let r = rect(100, 110, 270, 250);
        let peers = [
            rect(30, 150, 64, 200),
            rect(50, 0, 99, 80),
            rect(0, 140, 58, 170),
        ];
        let area = rect(0, 90, 280, 330);
        for dpi in [96, 144] {
            let g = measures(r, &peers, Some(area), None, dpi, false);
            assert!(
                g.iter()
                    .any(|m| m.actual == [64, 100] && m.reference.is_none())
            );
            assert!(g.iter().any(|m| m.actual == [270, 280]));
            assert!(g.iter().any(|m| m.vertical && m.actual == [90, 110]));
            assert_eq!(g.iter().any(|m| m.actual == [250, 330]), dpi == 144);
            for code in 1..=8 {
                let edges = SizingEdges::from_wmsz(code);
                let m = measures(r, &peers, Some(area), Some(edges), dpi, false);
                assert!(m.iter().all(|g| match (g.vertical, g.actual) {
                    (true, [90, 110]) => edges.top,
                    (true, [250, 330]) => edges.bottom,
                    (false, [64, 100]) => edges.left,
                    (false, [270, 280]) => edges.right,
                    _ => false,
                }));
            }
        }
    }
    #[test]
    fn equality_works_in_both_directions_and_respects_fixed_edges_and_obstacles() {
        for dpi in [96, 144] {
            for vertical in [true, false] {
                for start in [true, false] {
                    let orient = |a: i32, b: i32| {
                        let (a, b) = if start { (a, b) } else { (-b, -a) };
                        if vertical {
                            rect(75, a, 195, b)
                        } else {
                            rect(a, 75, b, 195)
                        }
                    };
                    let peers = [orient(0, 100), orient(136, 236)];
                    let r = orient(273, 373);
                    let guide = measures(r, &peers, None, None, dpi, false);
                    assert_eq!(guide.len(), 1);
                    assert_eq!(guide[0].actual[1] - guide[0].actual[0], 37);
                    let [a, b] = guide[0].reference.unwrap();
                    assert_eq!(b - a, 36);
                    for sizing in [
                        None,
                        Some(SizingEdges {
                            left: !vertical && start,
                            right: !vertical && !start,
                            top: vertical && start,
                            bottom: vertical && !start,
                        }),
                    ] {
                        let mut got = r;
                        equalize(&mut got, &peers, sizing, dpi, |_| false);
                        assert_eq!(got, r);
                        equalize(&mut got, &peers, sizing, dpi, |_| true);
                        assert_eq!(got, orient(272, if sizing.is_some() { 373 } else { 372 }));
                    }
                }
            }
        }
    }
}
