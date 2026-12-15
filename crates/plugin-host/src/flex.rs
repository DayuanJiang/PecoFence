//! The boxes of a view's containers (a row with `children`): a CSS flexbox, computed by taffy
//! from the rows' styles. What a leaf's content measures (a text's widths and its height at a
//! width) comes from the caller, who draws: PecoFence with DirectWrite, a test with a stand-in.

use crate::view::{Len, Style};
use taffy::prelude::{
    AlignContent, AlignItems, AvailableSpace, Dimension, Display, FlexDirection, FlexWrap,
    LengthPercentage, LengthPercentageAuto, TaffyTree, auto, length, percent,
};

/// One row of a container, in document order: a container's rows follow it.
pub struct Node<'a> {
    /// Its container's place in the list (None: the top-level container, the first).
    pub parent: Option<usize>,
    pub container: bool,
    pub style: Option<&'a Style>,
    /// Its font size in DIPs: what `em` means in its style.
    pub em: f32,
    /// A plate (a text, a text box): its content stands this far inside its box at the sides
    /// and at top and bottom, and its style's padding is added to that.
    pub inset: (f32, f32),
    /// A drawing: it has the width its style says and neither grows nor shrinks.
    pub fixed: bool,
}

/// What a leaf's content measures, by its place in the list.
pub trait Measure {
    /// Its width on one line.
    fn natural(&mut self, leaf: usize) -> f32;
    /// The narrowest it can be made (its widest piece that cannot break).
    fn narrowest(&mut self, leaf: usize) -> f32;
    /// Its height when it is `width` wide (at its natural width or more: on one line).
    fn height(&mut self, leaf: usize, width: f32) -> f32;
}

/// A row as placed, from the top-level container's top left: left, top, right and bottom of its
/// box, of its content box (inside border and padding), and of what the boxes of the
/// containers above it leave of the plane (what overflows them is seen and cannot be clicked).
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub rect: [f32; 4],
    pub inner: [f32; 4],
    pub clip: [f32; 4],
    /// Not `display: none`, nor inside one.
    pub shown: bool,
}

fn meet(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ]
}

/// A row's style in taffy's terms; `rem` is the fence's text size.
fn taffy_style(node: &Node<'_>, rem: f32) -> taffy::Style {
    let none = Style::default();
    let s = node.style.unwrap_or(&none);
    let px = |l: Len| match l {
        Len::Px(v) => Some(v),
        Len::Rem(v) => Some(v * rem),
        Len::Em(v) => Some(v * node.em),
        _ => None,
    };
    let dim = |l: Len| -> Dimension {
        match l {
            Len::Auto => auto(),
            Len::Percent(p) => percent(p),
            l => length(px(l).unwrap_or(0.0)),
        }
    };
    let lpa = |l: Len| -> LengthPercentageAuto {
        match l {
            Len::Auto => auto(),
            Len::Percent(p) => percent(p),
            l => length(px(l).unwrap_or(0.0)),
        }
    };
    let lp = |l: Len, more: f32| -> LengthPercentage {
        match l {
            Len::Percent(p) => percent(p),
            l => length(px(l).unwrap_or(0.0) + more),
        }
    };
    let items = |a: u8| match a {
        1 => Some(AlignItems::FLEX_START),
        2 => Some(AlignItems::FLEX_END),
        3 => Some(AlignItems::CENTER),
        4 => Some(AlignItems::STRETCH),
        _ => None,
    };
    let content = |a: u8| match a {
        1 => AlignContent::FLEX_START,
        2 => AlignContent::FLEX_END,
        3 => AlignContent::CENTER,
        4 => AlignContent::STRETCH,
        5 => AlignContent::SPACE_BETWEEN,
        6 => AlignContent::SPACE_AROUND,
        7 => AlignContent::SPACE_EVENLY,
        _ => AlignContent::NORMAL,
    };
    let (ix, iy) = node.inset;
    // `overflow: hidden` makes a flex item's automatic minimum size 0, as in CSS.
    let overflow = if s.hidden {
        taffy::style::Overflow::Hidden
    } else {
        taffy::style::Overflow::Visible
    };
    let margin = |i: usize| lpa(s.margin[i].unwrap_or(Len::Px(0.0)));
    taffy::Style {
        display: if s.none { Display::None } else { Display::Flex },
        flex_direction: match s.direction {
            1 => FlexDirection::Column,
            2 => FlexDirection::RowReverse,
            3 => FlexDirection::ColumnReverse,
            _ => FlexDirection::Row,
        },
        flex_wrap: match s.wrap {
            1 => FlexWrap::Wrap,
            2 => FlexWrap::WrapReverse,
            _ => FlexWrap::NoWrap,
        },
        gap: taffy::Size {
            width: lp(s.gap[1], 0.0),
            height: lp(s.gap[0], 0.0),
        },
        align_items: items(s.align_items).unwrap_or(AlignItems::NORMAL),
        align_self: items(s.align_self),
        justify_content: content(s.justify),
        align_content: content(s.align_content),
        padding: taffy::Rect {
            top: lp(s.padding[0], iy),
            right: lp(s.padding[1], ix),
            bottom: lp(s.padding[2], iy),
            left: lp(s.padding[3], ix),
        },
        border: taffy::Rect::length(s.border),
        margin: taffy::Rect {
            top: margin(0),
            right: margin(1),
            bottom: margin(2),
            left: margin(3),
        },
        flex_grow: if node.fixed {
            0.0
        } else {
            s.grow.unwrap_or(0.0)
        },
        flex_shrink: if node.fixed {
            0.0
        } else {
            s.shrink.unwrap_or(1.0)
        },
        // A drawing's width is its style's: a basis of `flex: 1` does not replace it.
        flex_basis: if node.fixed { auto() } else { dim(s.basis) },
        size: taffy::Size {
            width: dim(s.width),
            height: dim(s.height),
        },
        min_size: taffy::Size {
            width: lpa(s.min_width),
            height: lpa(s.min_height),
        },
        max_size: taffy::Size {
            width: lpa(s.max_width),
            height: lpa(s.max_height),
        },
        overflow: taffy::Point {
            x: overflow,
            y: overflow,
        },
        ..Default::default()
    }
}

/// The boxes of the top-level container `nodes[0]` and the rows in it (the whole list), the
/// container `width` wide; one box per node, in the list's order. None when the list is not
/// one container's rows in document order.
pub fn place(
    nodes: &[Node<'_>],
    width: f32,
    rem: f32,
    measure: &mut impl Measure,
) -> Option<Vec<Placed>> {
    let n = nodes.len();
    // The tree, children before their container.
    let mut tree: TaffyTree<usize> = TaffyTree::with_capacity(n);
    tree.disable_rounding();
    let mut ids = Vec::with_capacity(n);
    let mut kids: Vec<Vec<taffy::NodeId>> = vec![Vec::new(); n];
    for k in (0..n).rev() {
        let node = &nodes[k];
        let mut style = taffy_style(node, rem);
        if k == 0 {
            style.size.width = length(width);
            style.margin = taffy::Rect::length(0.0);
        }
        let id = if node.container {
            kids[k].reverse();
            tree.new_with_children(style, &kids[k])
        } else {
            tree.new_leaf_with_context(style, k)
        }
        .ok()?;
        ids.push(id);
        if k > 0 {
            kids.get_mut(node.parent.filter(|p| *p < k)?)?.push(id);
        }
    }
    ids.reverse();
    let space = taffy::Size {
        width: AvailableSpace::Definite(width),
        height: AvailableSpace::MaxContent,
    };
    tree.compute_layout_with_measure(*ids.first()?, space, |inputs, _, k, style| {
        let k = k.map_or(0, |k| *k);
        let nowrap = nodes[k].style.is_some_and(|s| s.nowrap);
        taffy::compute_leaf_layout(
            inputs,
            style,
            |_, _| 0.0,
            |known, available| {
                // `available` is the room for the content: taffy has taken padding and border off.
                // `known` is the border box; it only says which side is fixed.
                let natural = measure.natural(k);
                let w = match available.width {
                    AvailableSpace::MaxContent => natural,
                    // (A room that is the natural width less a float's last bits fits it.)
                    AvailableSpace::Definite(a) if nowrap || a + 0.01 >= natural => natural,
                    AvailableSpace::Definite(a) if known.width.is_some() => a,
                    AvailableSpace::Definite(a) => a.max(measure.narrowest(k)),
                    AvailableSpace::MinContent if nowrap => natural,
                    AvailableSpace::MinContent => measure.narrowest(k),
                };
                let h = match known.height {
                    Some(_) => 0.0,
                    None => measure.height(k, if nowrap { natural } else { w }),
                };
                taffy::Size {
                    width: w,
                    height: h,
                }
            },
        )
    })
    .ok()?;
    // The boxes from the container's top left; a row's container stands before it.
    let mut placed: Vec<Placed> = Vec::with_capacity(n);
    for (k, node) in nodes.iter().enumerate() {
        let l = tree.layout(ids[k]).ok()?;
        let parent = node.parent.filter(|_| k > 0).and_then(|p| placed.get(p));
        let (px, py) = parent.map_or((0.0, 0.0), |p| (p.rect[0], p.rect[1]));
        let (x, y) = (px + l.location.x, py + l.location.y);
        let rect = [x, y, x + l.size.width, y + l.size.height];
        let inner = [
            rect[0] + l.border.left + l.padding.left,
            rect[1] + l.border.top + l.padding.top,
            rect[2] - l.border.right - l.padding.right,
            rect[3] - l.border.bottom - l.padding.bottom,
        ];
        let all = [f32::MIN, f32::MIN, f32::MAX, f32::MAX];
        let clip = parent.map_or(all, |p| meet(p.clip, p.rect));
        let shown = parent.is_none_or(|p| p.shown) && !node.style.is_some_and(|s| s.none);
        placed.push(Placed {
            rect,
            inner,
            clip,
            shown,
        });
    }
    Some(placed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::{Row, read};

    /// A text as a stand-in measures it: 7 DIPs a character, 16 a line, broken at spaces.
    struct Chars(Vec<String>);

    impl Measure for Chars {
        fn natural(&mut self, leaf: usize) -> f32 {
            7.0 * self.0[leaf].chars().count() as f32
        }
        fn narrowest(&mut self, leaf: usize) -> f32 {
            let longest = self.0[leaf].split(' ').map(|w| w.chars().count()).max();
            7.0 * longest.unwrap_or(0) as f32
        }
        fn height(&mut self, leaf: usize, width: f32) -> f32 {
            let (mut lines, mut used) = (1, 0.0);
            for word in self.0[leaf].split(' ') {
                let w = 7.0 * word.chars().count() as f32;
                if used > 0.0 && used + 7.0 + w > width {
                    lines += 1;
                    used = w;
                } else {
                    used += if used > 0.0 { 7.0 } else { 0.0 } + w;
                }
            }
            16.0 * lines as f32
        }
    }

    /// The boxes of the view's first row (a container) at `width`, texts as plates (6 and 3
    /// DIPs in), `rem` the fence's text size; and the rows in document order.
    fn boxes_at(json: &str, width: f32, rem: f32) -> (Vec<Placed>, Vec<Row>) {
        fn flatten(row: Row, parent: Option<usize>, out: &mut Vec<(Row, Option<usize>)>) {
            let mut row = row;
            let children = row.children.take();
            let at = out.len();
            let container = children.is_some();
            out.push((row, parent));
            out[at].0.children = container.then(Vec::new);
            for c in children.unwrap_or_default() {
                flatten(c, Some(at), out);
            }
        }
        let (view, dropped) = read(json).expect("a view");
        assert_eq!(dropped, Vec::<String>::new());
        let top = view.rows.into_iter().next().expect("a row");
        assert_eq!(top.refused, None);
        let mut flat = Vec::new();
        flatten(top, None, &mut flat);
        let nodes: Vec<Node<'_>> = (flat.iter())
            .map(|(r, parent)| {
                let container = r.children.is_some();
                Node {
                    parent: *parent,
                    container,
                    style: r.style.as_ref(),
                    em: rem,
                    inset: if container || r.canvas.is_some() {
                        (0.0, 0.0)
                    } else {
                        (6.0, 3.0)
                    },
                    fixed: r.canvas.is_some(),
                }
            })
            .collect();
        let mut texts = Chars(flat.iter().map(|(r, _)| r.text.clone()).collect());
        let placed = place(&nodes, width, rem, &mut texts).expect("boxes");
        (placed, flat.into_iter().map(|(r, _)| r).collect())
    }

    fn boxes(json: &str, width: f32) -> Vec<Placed> {
        boxes_at(json, width, 14.0).0
    }

    fn size(p: &Placed) -> (f32, f32) {
        (p.rect[2] - p.rect[0], p.rect[3] - p.rect[1])
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn a_text_between_the_content_box_and_the_border_box_takes_two_lines() {
        // 28 characters: 196 wide on one line. The column is 200 wide, so the text's box is
        // 200 and its content 188: it wraps. (taffy passes the box as the known size; measuring
        // with that drew two lines in a box of one.)
        let b = boxes(
            r#"{"rows":[{"style":{"flexDirection":"column"},"children":[{"text":"aaaaaaaaaaaaa bbbbbbbbbbbbbb"},{"text":"after"}]}]}"#,
            200.0,
        );
        assert_eq!(size(&b[1]), (200.0, 2.0 * 16.0 + 6.0));
        assert_eq!(b[1].inner, [6.0, 3.0, 194.0, 35.0]);
        assert_eq!((b[2].rect[1], size(&b[2]).1), (38.0, 22.0));
        // One DIP wider than its natural width and the plate: one line.
        let b = boxes(
            r#"{"rows":[{"style":{"flexDirection":"column"},"children":[{"text":"aaaaaaaaaaaaa bbbbbbbbbbbbbb"}]}]}"#,
            209.0,
        );
        assert_eq!(size(&b[1]), (209.0, 22.0));
    }

    #[test]
    fn rows_side_by_side_share_an_edge_and_never_a_pixel() {
        let row = |gap: &str| {
            format!(
                r#"{{"rows":[{{"style":{{"flexDirection":"row"{gap}}},"children":[{{"text":"one","id":"a","style":{{"flex":1}}}},{{"text":"two two","id":"b","style":{{"flex":1}}}}]}}]}}"#
            )
        };
        let b = boxes(&row(""), 300.0);
        assert_eq!(
            (b[1].rect, b[2].rect),
            ([0.0, 0.0, 150.0, 22.0], [150.0, 0.0, 300.0, 22.0])
        );
        let b = boxes(&row(r#","gap":12"#), 300.0);
        assert_eq!((b[1].rect[2], b[2].rect[0]), (144.0, 156.0));
    }

    #[test]
    fn cards_wrap_onto_lines_and_stop_at_their_widest() {
        let card = r#"{"style":{"flex":"1 1 180px","maxWidth":320,"minWidth":0,"flexDirection":"column","padding":6,"border":"1px solid ButtonBorder"},"children":[{"text":"title"},{"text":"a longer text that wraps in a narrow card"}]}"#;
        let view = format!(
            r#"{{"rows":[{{"style":{{"flexWrap":"wrap","gap":8}},"children":[{card},{card},{card}]}}]}}"#
        );
        let b = boxes(&view, 400.0);
        // Two in the first line, 196 each; the third alone, as wide as it may be.
        assert_eq!(
            (size(&b[1]).0, size(&b[4]).0, size(&b[7]).0),
            (196.0, 196.0, 320.0)
        );
        assert_eq!((b[4].rect[0], b[7].rect[0]), (204.0, 0.0));
        assert!(near(b[7].rect[1], b[1].rect[3] + 8.0));
        // A card's text stands inside its border, padding and plate: 1 + 6 + 6.
        assert_eq!(b[2].inner[0], 13.0);
        // One a line where two do not fit.
        let narrow = boxes(&view, 300.0);
        assert_eq!((size(&narrow[1]).0, narrow[4].rect[0]), (300.0, 0.0));
        assert!(narrow[4].rect[1] > narrow[1].rect[3]);
    }

    #[test]
    fn equal_columns_need_a_minimum_of_zero() {
        let days = |style: &str| {
            let cells: Vec<String> = ["1", "22", "333", "4444", "55555555", "6", "7"]
                .iter()
                .map(|t| {
                    format!(r#"{{"text":"{t}","style":{{"flex":1{style},"whiteSpace":"nowrap"}}}}"#)
                })
                .collect();
            format!(r#"{{"rows":[{{"children":[{}]}}]}}"#, cells.join(","))
        };
        let b = boxes(&days(r#","minWidth":0"#), 280.0);
        assert!(b[1..].iter().all(|c| near(size(c).0, 40.0)), "{b:?}");
        // Without it a column is never narrower than its text (56 and the plate's 12): that
        let b = boxes(&days(""), 280.0);
        // one is wider, "4444" keeps its 40, and the other five share the rest.
        assert!(near(size(&b[5]).0, 68.0) && near(size(&b[4]).0, 40.0));
        assert!(near(size(&b[1]).0, (280.0 - 68.0 - 40.0) / 5.0));
        // The same seven in the month grid of the plan: at most 420 wide and centred.
        let grid = format!(
            r#"{{"rows":[{{"style":{{"justifyContent":"center"}},"children":[{{"style":{{"flexDirection":"column","flex":"0 1 420px","minWidth":0}},"children":[{}]}}]}}]}}"#,
            &days(r#","minWidth":0"#)["{\"rows\":[".len()..days(r#","minWidth":0"#).len() - 2]
        );
        let b = boxes(&grid, 500.0);
        assert_eq!((b[1].rect[0], b[1].rect[2]), (40.0, 460.0));
        assert!(b[3..].iter().all(|c| near(size(c).0, 60.0)));
        let b = boxes(&grid, 300.0);
        assert_eq!((b[1].rect[0], b[1].rect[2]), (0.0, 300.0));
    }

    #[test]
    fn lengths_follow_the_text_size_the_font_and_the_container() {
        let view = r#"{"rows":[{"style":{"padding":"1rem 10px","border":"2px solid red","gap":"0.5rem"},"children":[
            {"style":{"width":"2rem","height":"1.5em"},"children":[]},{"style":{"width":"50%","height":10},"children":[]}]}]}"#;
        for rem in [12.0, 14.0, 18.0, 24.0] {
            let (b, _) = boxes_at(view, 300.0, rem);
            assert_eq!(size(&b[1]), (2.0 * rem, 1.5 * rem));
            // The container's content box: 300 less border and padding at both sides.
            assert_eq!(b[0].inner, [12.0, 2.0 + rem, 288.0, 2.0 + rem + 1.5 * rem]);
            assert_eq!(b[2].rect[0], 12.0 + 2.0 * rem + 0.5 * rem);
            assert_eq!(size(&b[2]).0, 138.0);
        }
    }

    #[test]
    fn a_row_that_is_not_displayed_takes_no_room_and_hides_its_rows() {
        let b = boxes(
            r#"{"rows":[{"style":{"flexDirection":"column"},"children":[{"text":"a"},{"style":{"display":"none"},"children":[{"text":"hidden"}]},{"text":"b"}]}]}"#,
            200.0,
        );
        assert_eq!(
            (b[1].shown, b[2].shown, b[3].shown, b[4].shown),
            (true, false, false, true)
        );
        assert_eq!((b[4].rect[1], size(&b[0]).1), (22.0, 44.0));
    }

    #[test]
    fn what_overflows_a_container_is_cut_out_of_what_can_be_clicked() {
        // A container 40 tall holds a text of four lines (70 tall); a row follows it.
        let b = boxes(
            r#"{"rows":[{"style":{"flexDirection":"column"},"children":[
            {"style":{"height":40,"flexDirection":"column"},"children":[{"text":"aaaa bbbb cccc dddd","id":"tall","style":{"width":40,"flexShrink":0}}]},
            {"text":"under","id":"under"}]}]}"#,
            200.0,
        );
        assert_eq!(
            (b[1].rect[3], b[2].rect[3], b[3].rect[1]),
            (40.0, 70.0, 40.0)
        );
        // The tall text is painted over the row under it; what can be clicked of it ends with
        // its container, so the 30 DIPs of overlap are the row's.
        assert_eq!(meet(b[2].clip, b[2].rect)[3], 40.0);
        assert_eq!(meet(b[3].clip, b[3].rect), b[3].rect);
    }

    #[test]
    fn a_text_that_hides_its_overflow_shrinks_and_a_drawing_keeps_its_width() {
        let row = |style: &str| {
            format!(
                r#"{{"rows":[{{"children":[{{"text":"a name that is much too long for its room","style":{{"whiteSpace":"nowrap"{style}}}}},{{"text":"99%","style":{{"whiteSpace":"nowrap"}}}}]}}]}}"#
            )
        };
        // As CSS: without hidden overflow a text is never narrower than its content.
        let b = boxes(&row(""), 200.0);
        assert_eq!(size(&b[1]).0, 41.0 * 7.0 + 12.0);
        let b = boxes(
            &row(r#","overflow":"hidden","textOverflow":"ellipsis""#),
            200.0,
        );
        assert_eq!(
            (size(&b[1]).0, b[2].rect),
            (200.0 - 33.0, [167.0, 0.0, 200.0, 22.0])
        );
        // A canvas is as wide as its style says, whatever its flex.
        let b = boxes(
            r#"{"rows":[{"children":[{"canvas":{"height":46},"style":{"width":46,"flex":1}},{"text":"beside","style":{"flex":1}}]}]}"#,
            300.0,
        );
        assert_eq!(
            (size(&b[1]).0, b[2].rect[0], b[2].rect[2]),
            (46.0, 46.0, 300.0)
        );
    }

    #[test]
    fn neighbours_share_their_edge_on_the_pixel_grid_at_every_scale() {
        let cells: Vec<String> = (1..=7)
            .map(|d| format!(r#"{{"text":"{d}","style":{{"flex":1,"minWidth":0}}}}"#))
            .collect();
        let view = format!(r#"{{"rows":[{{"children":[{}]}}]}}"#, cells.join(","));
        for scale in [1.0f32, 1.25, 1.5, 1.75] {
            let snap = |v: f32| (v * scale).round() / scale;
            for width in [333.0, 280.5, 419.0] {
                let b = boxes(&view, width);
                for pair in b[1..].windows(2) {
                    assert_eq!(
                        snap(pair[0].rect[2]),
                        snap(pair[1].rect[0]),
                        "scale {scale}, width {width}"
                    );
                }
                assert_eq!(snap(b[7].rect[2]), snap(width));
            }
        }
    }

    #[test]
    fn the_translators_two_boxes_stand_side_by_side_from_432_dips() {
        // A text box measures 160 by itself (172 with its plate); here each asks for 200.
        struct Boxes;
        impl Measure for Boxes {
            fn natural(&mut self, _: usize) -> f32 {
                160.0
            }
            fn narrowest(&mut self, _: usize) -> f32 {
                160.0
            }
            fn height(&mut self, _: usize, _: f32) -> f32 {
                104.0
            }
        }
        let style = Style {
            wrap: 1,
            gap: [Len::Px(12.0); 2],
            ..Style::default()
        };
        let side = Style {
            grow: Some(1.0),
            shrink: Some(1.0),
            basis: Len::Px(200.0),
            ..Style::default()
        };
        let node = |parent, container, style| Node {
            parent,
            container,
            style: Some(style),
            em: 14.0,
            inset: if container { (0.0, 0.0) } else { (6.0, 3.0) },
            fixed: false,
        };
        let nodes = [
            node(None, true, &style),
            node(Some(0), false, &side),
            node(Some(0), false, &side),
        ];
        // A fence 432 wide has 412 for the container: two bases of 200 and the gap.
        let b = place(&nodes, 412.0, 14.0, &mut Boxes).expect("boxes");
        assert_eq!(
            (b[1].rect, b[2].rect),
            ([0.0, 0.0, 200.0, 110.0], [212.0, 0.0, 412.0, 110.0])
        );
        // One DIP less: the second box goes under the first, each as wide as the fence allows.
        let b = place(&nodes, 411.0, 14.0, &mut Boxes).expect("boxes");
        assert_eq!(
            (b[1].rect, b[2].rect),
            ([0.0, 0.0, 411.0, 110.0], [0.0, 122.0, 411.0, 232.0])
        );
    }
}
