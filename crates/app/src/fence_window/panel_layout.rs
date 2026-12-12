//! Resize an arranged group without changing its rows, columns or gutters.
//! Shared edges are a single coordinate, so adjacent rows stay aligned at any size.
use super::{FenceId, RECT};

#[derive(Clone, Debug)]
pub(crate) struct Panel {
    pub id: FenceId,
    pub preferred: RECT,
    pub minimum: [i32; 2],
}

#[derive(Clone, Debug, Default)]
pub(crate) struct PanelLayout {
    pub panels: Vec<Panel>,
    axes: [Axis; 2],
}

#[derive(Clone, Debug, Default)]
struct Axis {
    edges: Vec<i32>,
    compact: Vec<i32>,
    indices: Vec<(usize, usize)>,
}

use crate::layout::clearance::axis_span as span;

impl Axis {
    fn new(panels: &[Panel], axis: usize) -> Self {
        let mut edges: Vec<_> = panels
            .iter()
            .flat_map(|p| span(p.preferred, axis))
            .collect();
        edges.sort_unstable();
        edges.dedup();
        let indices: Vec<_> = panels
            .iter()
            .map(|p| {
                let [lo, hi] = span(p.preferred, axis);
                (
                    edges.binary_search(&lo).unwrap(),
                    edges.binary_search(&hi).unwrap(),
                )
            })
            .collect();
        // Forward constraints on the ordered edges. Each panel needs its own
        // minimum, and each clear run between columns/rows keeps its actual gap.
        let mut constraints = vec![Vec::new(); edges.len()];
        for (p, &(lo, hi)) in panels.iter().zip(&indices) {
            constraints[hi].push((lo, p.minimum[axis]));
            let cross = span(p.preferred, 1 - axis);
            let near = panels
                .iter()
                .zip(&indices)
                .filter(|(q, (_, end))| {
                    let other = span(q.preferred, 1 - axis);
                    *end < lo && cross[0] < other[1] && other[0] < cross[1]
                })
                .map(|(_, (_, end))| *end)
                .max();
            if let Some(end) = near {
                constraints[lo].push((end, edges[lo] - edges[end]));
            }
        }
        let mut compact = vec![0; edges.len()];
        let mut preferred = edges.clone();
        for i in 1..edges.len() {
            let occupied = indices.iter().any(|&(lo, hi)| lo < i && hi >= i);
            compact[i] = compact[i - 1] + if occupied { 0 } else { edges[i] - edges[i - 1] };
            preferred[i] = preferred[i].max(preferred[i - 1] + edges[i] - edges[i - 1]);
            for &(from, distance) in &constraints[i] {
                preferred[i] = preferred[i].max(preferred[from] + distance);
                compact[i] = compact[i].max(compact[from] + distance);
            }
        }
        Self {
            edges: preferred,
            compact,
            indices,
        }
    }

    fn minimum(&self) -> i32 {
        self.compact.last().copied().unwrap_or(0)
    }

    fn project(&self, lo: i32, hi: i32, offset: i32) -> Vec<i32> {
        let Some(&first) = self.edges.first() else {
            return Vec::new();
        };
        let width = self.edges.last().unwrap() - first;
        let available = (hi - lo).max(self.minimum());
        let used = width.min(available);
        let start = (first + offset).clamp(lo, lo + available - used);
        let spare = width - self.minimum();
        self.edges
            .iter()
            .zip(&self.compact)
            .map(|(&edge, &min)| {
                if spare <= 0 {
                    return start + min;
                }
                let extra = i64::from(edge - first - min) * i64::from(used - self.minimum());
                start + min + extra.div_euclid(i64::from(spare)) as i32
            })
            .collect()
    }
}

impl PanelLayout {
    pub fn new(panels: Vec<Panel>) -> Self {
        let axes = [Axis::new(&panels, 0), Axis::new(&panels, 1)];
        Self { panels, axes }
    }

    pub fn minimum(&self) -> [i32; 2] {
        [self.axes[0].minimum(), self.axes[1].minimum()]
    }

    pub fn fit(&self, area: RECT, offset: [i32; 2]) -> Vec<(FenceId, RECT)> {
        let xs = self.axes[0].project(area.left, area.right, offset[0]);
        let ys = self.axes[1].project(area.top, area.bottom, offset[1]);
        self.panels
            .iter()
            .enumerate()
            .map(|(i, panel)| {
                let (l, r) = self.axes[0].indices[i];
                let (t, b) = self.axes[1].indices[i];
                (
                    panel.id,
                    RECT {
                        left: xs[l],
                        right: xs[r],
                        top: ys[t],
                        bottom: ys[b],
                    },
                )
            })
            .collect()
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

    #[test]
    fn three_arranged_panels_keep_gutters_minima_and_restore_their_bounds() {
        for scale in [1.0_f32, 1.5] {
            let px = |n: i32| (n as f32 * scale).round() as i32;
            let make = |l, r, w| Panel {
                id: FenceId::new_v4(),
                preferred: rect(px(l), px(80), px(r), px(280)),
                minimum: [px(w), px(120)],
            };
            let layout = PanelLayout::new(vec![
                make(100, 300, 90),
                make(320, 620, 110),
                make(656, 906, 100),
            ]);
            let min = layout.minimum();
            assert_eq!(min, [px(356), px(120)]);
            let original = layout.fit(rect(0, 0, px(1020), px(450)), [0, 0]);
            assert_eq!(
                original,
                layout.fit(rect(px(40), px(30), px(996), px(372)), [0, 0])
            );
            for width in min[0]..=px(1020) {
                let left = px(1020) - width;
                let results = layout.fit(rect(left, px(100), px(1020), px(220)), [0, 0]);
                for (i, (id, r)) in results.iter().enumerate() {
                    assert_eq!(*id, layout.panels[i].id);
                    assert!(r.left >= left && r.right <= px(1020));
                    assert!(r.right - r.left >= layout.panels[i].minimum[0]);
                    assert_eq!((r.top, r.bottom), (px(100), px(220)));
                }
                assert_eq!(results[1].1.left - results[0].1.right, px(20));
                assert_eq!(results[2].1.left - results[1].1.right, px(36));
            }
            assert_eq!(
                original.iter().map(|(_, r)| *r).collect::<Vec<_>>(),
                layout
                    .panels
                    .iter()
                    .map(|p| p.preferred)
                    .collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn stacked_panels_and_a_spanning_panel_share_their_original_edges() {
        let make = |r, minimum| Panel {
            id: FenceId::new_v4(),
            preferred: r,
            minimum,
        };
        let l = PanelLayout::new(vec![
            make(rect(0, 0, 200, 200), [90, 70]),
            make(rect(0, 222, 200, 460), [90, 80]),
            make(rect(222, 0, 600, 460), [100, 120]),
        ]);
        assert_eq!(l.minimum(), [212, 172]);
        let p = l.fit(rect(-400, -200, -188, -28), [0, 0]);
        assert_eq!(p[0].1, rect(-400, -200, -310, -130));
        assert_eq!(p[1].1, rect(-400, -108, -310, -28));
        assert_eq!(p[2].1, rect(-288, -200, -188, -28));
    }
}
