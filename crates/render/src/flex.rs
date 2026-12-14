//! Containers of a light plugin's view (a row with `children`): a CSS flexbox. The boxes are
//! computed by `pecofence_plugin_host::flex` (taffy); the texts are measured by DirectWrite. A
//! text's layout and sizes are kept by its content, a container's boxes by its content, its
//! width, the text size and the scale: a frame in which none of them changed computes nothing.

use super::*;
use pecofence_plugin_host::flex::{Measure, Node, Placed, place};
use pecofence_plugin_host::view::Len;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

/// Texts kept, by content; past this many all go (and the boxes with them).
const MAX_LEAVES: usize = 4000;
/// Containers' boxes kept: the present width of the containers in view.
const MAX_BOXES: usize = 8;
/// A text box is this wide by itself (172 with its plate), a chart this wide.
const INPUT_W: f32 = 160.0;
const CHART_W: f32 = 200.0;
/// The wheel's stops inside a container: one closer than this under another is left out.
const STOP_GAP: f32 = 12.0;

/// A width to wrap to, in steps of a 64th of a DIP: the same room worked out two ways (by taffy,
/// and from the boxes) is one width.
fn whole(width: f32) -> f32 {
    if width < 1.0e6 {
        (width * 64.0).floor() / 64.0
    } else {
        f32::MAX
    }
}

/// A text, by its content and format: its one DirectWrite layout, which is wrapped to another
/// width in place, and its sizes.
struct Leaf {
    layout: TextLayout,
    /// The width the layout is wrapped to now (f32::MAX: on one line).
    width: f32,
    /// `textAlign`: 0 left, 1 center, 2 right (the lines of a wrapped text).
    align: u8,
    /// On one line: its height, its width (whole device pixels) and how far the pen moves.
    line_h: f32,
    max_w: f32,
    advance: f32,
    /// The widest piece that cannot break: asked only when a text that wraps is sized.
    min_w: Option<f32>,
    /// Heights at the last widths asked: the width's bits and the height.
    heights: Vec<(u32, f32)>,
}

impl Leaf {
    fn min_w(&mut self, scale: f32) -> f32 {
        *self
            .min_w
            .get_or_insert_with(|| (self.layout.min_width() * scale).ceil() / scale)
    }

    /// Wraps the layout to `width` DIPs (f32::MAX: one line).
    fn wrap(&mut self, width: f32) {
        let width = whole(width);
        if self.width.to_bits() == width.to_bits() {
            return;
        }
        // The lines of a wrapped text stand as `textAlign` says inside the width; a text on one
        // line is placed by the drawing.
        let (was, now) = (self.width == f32::MAX, width == f32::MAX);
        if self.align != 0 && was != now {
            self.layout.set_alignment(match (now, self.align) {
                (true, _) => TextAlignment::Leading,
                (false, 1) => TextAlignment::Center,
                (false, _) => TextAlignment::Trailing,
            });
        }
        self.layout.set_max_size(width.max(1.0), f32::MAX);
        self.width = width;
    }

    /// The text's height when it is `width` DIPs wide.
    fn height_at(&mut self, width: f32) -> f32 {
        if width + 0.01 >= self.max_w {
            return self.line_h;
        }
        let bits = whole(width).to_bits();
        if let Some((_, h)) = self.heights.iter().find(|w| w.0 == bits) {
            return *h;
        }
        self.wrap(width);
        let h = self.layout.metrics().height;
        if self.heights.len() >= 4 {
            self.heights.remove(0);
        }
        self.heights.push((bits, h));
        h
    }
}

/// What a row of a container is, with what its measuring needs.
enum Kind {
    Container,
    /// Its text's key, its icon's key with the room it takes, the least height of a line.
    Text {
        leaf: u64,
        icon: Option<(u64, f32)>,
        floor: f32,
    },
    /// A text box, a picture, a chart, a drawing: the height of its content.
    Fixed {
        natural: f32,
        height: f32,
    },
}

/// The leaves' sizes for the placement.
struct Sizes<'a> {
    leaves: &'a mut HashMap<u64, Leaf>,
    kinds: &'a [Kind],
    scale: f32,
}

impl Measure for Sizes<'_> {
    fn natural(&mut self, k: usize) -> f32 {
        match &self.kinds[k] {
            Kind::Text { leaf, icon, .. } => {
                icon.map_or(0.0, |i| i.1) + self.leaves.get(leaf).map_or(0.0, |l| l.max_w)
            }
            Kind::Fixed { natural, .. } => *natural,
            Kind::Container => 0.0,
        }
    }

    fn narrowest(&mut self, k: usize) -> f32 {
        match &self.kinds[k] {
            Kind::Text { leaf, icon, .. } => {
                let scale = self.scale;
                icon.map_or(0.0, |i| i.1)
                    + self.leaves.get_mut(leaf).map_or(0.0, |l| l.min_w(scale))
            }
            // A text box is never narrower than itself; a chart may be.
            Kind::Fixed { natural, .. } if *natural == INPUT_W => INPUT_W,
            _ => 0.0,
        }
    }

    fn height(&mut self, k: usize, width: f32) -> f32 {
        match &self.kinds[k] {
            Kind::Text { leaf, icon, floor } => {
                let room = width - icon.map_or(0.0, |i| i.1);
                (self.leaves.get_mut(leaf)).map_or(*floor, |l| l.height_at(room).max(*floor))
            }
            Kind::Fixed { height, .. } => *height,
            Kind::Container => 0.0,
        }
    }
}

/// A text leaf as drawn: its layout's key, the width it is wrapped to (f32::MAX: one line),
/// how far its alignment moves it right, its icon's key and room, and its lines.
struct TextBox {
    leaf: u64,
    wrap_w: f32,
    shift: f32,
    icon: Option<(u64, f32)>,
    lines: u32,
}

/// One row of a container as laid out.
struct NodeBox {
    placed: Placed,
    /// On a background of half opacity or more: its text has no halo.
    plated: bool,
    text: Option<TextBox>,
}

pub(super) struct Boxes {
    height: f32,
    nodes: Vec<NodeBox>,
}

#[derive(Default)]
pub(super) struct FlexCache {
    leaves: HashMap<u64, Leaf>,
    /// The boxes computed last, the latest first, by content, width, text size and scale.
    boxes: Vec<(u64, Rc<Boxes>)>,
    /// How many times boxes were computed (the tests and the log read it).
    pub(super) computed: u64,
}

/// How opaque a style's colour is, whatever the theme (the system colours of buttons are
/// faint: the glass shows through).
fn css_alpha(color: &str) -> f32 {
    match color.trim().to_ascii_lowercase().as_str() {
        "buttonface" => 0.07,
        "buttonborder" => 0.32,
        "canvastext" | "graytext" | "accentcolor" => 1.0,
        c => pecofence_core::script_output::css_rgba(c, false)
            .map_or(0.0, |c| f32::from(c[3]) / 255.0),
    }
}

/// A style's colour for `theme`: a system colour, or one of `css_rgba`.
fn css_color(theme: &Theme, color: &str) -> Option<ColorF> {
    let dark = theme.text_primary.r > 0.5;
    match color.trim().to_ascii_lowercase().as_str() {
        "buttonface" => Some(with_alpha(theme.text_primary, 0.07)),
        "buttonborder" => Some(with_alpha(theme.text_primary, 0.32)),
        "canvastext" => Some(theme.text_primary),
        "graytext" => Some(theme.text_secondary),
        "accentcolor" => Some(theme.accent),
        c => pecofence_core::script_output::css_rgba(c, dark)
            .map(|[r, g, b, a]| ColorF::from_rgba8(r, g, b, a)),
    }
}

fn leaf_key(text: &str, format: &TextFormat, align: u8, scale: f32) -> u64 {
    let mut h = DefaultHasher::new();
    let id = format.raw().as_raw() as usize;
    (text, id, align, scale.to_bits()).hash(&mut h);
    h.finish()
}

impl FenceChrome {
    /// How many times containers' boxes were computed so far.
    pub fn flex_computed(&self) -> u64 {
        self.flex.borrow().computed
    }

    /// The format of a row's text inside a container: its style's font size and weight, else
    /// the row's `size` and `bold` as a top-level row has them; and the size in DIPs.
    fn flex_format(&self, tt: &ToolText, row: &ScriptRowDraw<'_>) -> Result<(TextFormat, f32)> {
        let rem = TOOL_TEXT_SIZES[1] * tt.k;
        let css = row.style;
        let size = css.map_or(Len::Auto, |s| s.font_size);
        let bold = css.and_then(|s| s.bold);
        let dip = match size {
            Len::Px(v) => v,
            // `em` in a font size is the fence's text size.
            Len::Rem(v) | Len::Em(v) | Len::Percent(v) => v * rem,
            Len::Auto => rem * row.size,
        };
        let format = match (size, bold.unwrap_or(row.bold)) {
            (Len::Auto, false) if row.size == 1.0 => tt.body.clone(),
            (Len::Auto, bold) => self.script_row_format(tt, row.size, bold)?,
            (_, bold) => self.plugin_format(dip, bold, false)?,
        };
        Ok((format, dip))
    }

    /// The kept text `text` in `format` (made now when it is new): its key.
    fn flex_leaf(
        &self,
        leaves: &mut HashMap<u64, Leaf>,
        text: &str,
        format: &TextFormat,
        align: u8,
        scale: f32,
    ) -> Result<u64> {
        let key = leaf_key(text, format, align, scale);
        if let std::collections::hash_map::Entry::Vacant(new) = leaves.entry(key) {
            let layout = TextLayout::new(text, format, f32::MAX, f32::MAX)?;
            let m = layout.metrics();
            new.insert(Leaf {
                layout,
                width: f32::MAX,
                align,
                line_h: m.height,
                max_w: (m.width * scale).ceil() / scale,
                advance: m.width_including_trailing_whitespace,
                min_w: None,
                heights: Vec::new(),
            });
        }
        Ok(key)
    }

    /// The boxes of the container at `first` of `rows` (the rows after it with a parent are its
    /// own) in `width` DIPs: the ones kept for the same content, width, text size and scale,
    /// else computed now.
    fn flex_boxes(
        &self,
        tt: &ToolText,
        rows: &[ScriptRowDraw<'_>],
        first: usize,
        width: f32,
        line_h: f32,
        scale: f32,
    ) -> Result<Rc<Boxes>> {
        let mut h = DefaultHasher::new();
        (
            rows[first].key,
            width.to_bits(),
            tt.k.to_bits(),
            scale.to_bits(),
        )
            .hash(&mut h);
        let key = h.finish();
        let mut cache = self.flex.borrow_mut();
        if let Some(at) = cache.boxes.iter().position(|(k, _)| *k == key) {
            let kept = cache.boxes.remove(at);
            cache.boxes.insert(0, kept);
            return Ok(cache.boxes[0].1.clone());
        }
        let n = 1
            + (rows[first + 1..].iter())
                .take_while(|r| r.parent.is_some())
                .count();
        if cache.leaves.len() + 2 * n > MAX_LEAVES {
            cache.leaves.clear();
            cache.boxes.clear();
        }
        let rem = TOOL_TEXT_SIZES[1] * tt.k;
        let box_y = (4.0 * tt.k).round();
        // What each row is and what its content measures.
        let (mut kinds, mut formats) = (Vec::with_capacity(n), Vec::with_capacity(n));
        let mut nodes = Vec::with_capacity(n);
        for (k, row) in rows[first..first + n].iter().enumerate() {
            let css = row.style;
            let mut node = Node {
                parent: row.parent.filter(|_| k > 0).map(|p| p - first),
                container: row.container,
                style: css,
                em: rem,
                inset: (0.0, 0.0),
                fixed: false,
            };
            let mut format = None;
            let fixed = |natural: f32, height: f32| Kind::Fixed { natural, height };
            let kind = if row.container {
                Kind::Container
            } else if let Some(picture) = &row.image {
                fixed(0.0, picture.height.max(8.0))
            } else if let Some(chart) = row.chart {
                fixed(CHART_W, chart.height.unwrap_or(40.0))
            } else if let Some((canvas, _)) = row.canvas {
                node.fixed = true;
                fixed(0.0, canvas.height)
            } else if let Some((.., lines)) = row.line {
                // A text box: its frame is its content, its plate round it.
                node.inset = (SCRIPT_ROW_PAD_X, SCRIPT_ROW_PAD_Y);
                fixed(INPUT_W, line_h * lines.max(1) as f32 + 2.0 * box_y)
            } else {
                let (f, dip) = self.flex_format(tt, row)?;
                let align = css.map_or(0, |s| s.text_align);
                let text = if row.text.is_empty() { " " } else { row.text };
                let leaf = self.flex_leaf(&mut cache.leaves, text, &f, align, scale)?;
                // A Segoe Fluent Icons character in that font, an emoji in the text's.
                let icon = match row.icon {
                    Some(icon) => {
                        let font = if is_icon_text(icon) {
                            &tt.icon
                        } else {
                            &tt.body
                        };
                        let key = self.flex_leaf(&mut cache.leaves, icon, font, 0, scale)?;
                        let advance = cache.leaves.get(&key).map_or(0.0, |l| l.advance);
                        Some((key, advance + 6.0 * tt.k))
                    }
                    None => None,
                };
                // A row sized by `size` is at least a line of the fence's text tall, as at
                // top level; one with a font size of its own is as tall as its font.
                let own = css.is_some_and(|s| !matches!(s.font_size, Len::Auto));
                let floor = if own { 0.0 } else { line_h };
                (node.em, node.inset) = (dip, (SCRIPT_ROW_PAD_X, SCRIPT_ROW_PAD_Y));
                format = Some(f);
                Kind::Text { leaf, icon, floor }
            };
            kinds.push(kind);
            formats.push(format);
            nodes.push(node);
        }
        let mut sizes = Sizes {
            leaves: &mut cache.leaves,
            kinds: &kinds,
            scale,
        };
        let placed = place(&nodes, width, rem, &mut sizes).ok_or_else(|| {
            windows_core::Error::from(windows_core::HRESULT(0x8000_4005_u32 as i32))
        })?;
        let mut boxes: Vec<NodeBox> = Vec::with_capacity(n);
        for (k, placed) in placed.into_iter().enumerate() {
            let row = &rows[first + k];
            let css = row.style;
            let above = row.parent.filter(|_| k > 0).map(|p| &boxes[p - first]);
            let solid = css
                .and_then(|s| s.background.as_deref())
                .is_some_and(|c| css_alpha(c) >= 0.5);
            let plated = above.is_some_and(|p| p.plated) || solid;
            let text = match (&kinds[k], &formats[k]) {
                (Kind::Text { leaf, icon, .. }, Some(format)) => {
                    let room = placed.inner[2] - placed.inner[0] - icon.map_or(0.0, |i| i.1);
                    let (max_w, nowrap) = (
                        cache.leaves.get(leaf).map_or(0.0, |l| l.max_w),
                        css.is_some_and(|s| s.nowrap),
                    );
                    let cut = css.is_some_and(|s| s.nowrap && s.hidden && s.ellipsis);
                    let (mut leaf, mut wrap_w, mut shift, mut lines) = (*leaf, f32::MAX, 0.0, 1);
                    if room + 0.01 >= max_w {
                        shift = (room - max_w).max(0.0)
                            * css.map_or(0.0, |s| f32::from(s.text_align) / 2.0);
                    } else if cut {
                        // One line that ends with an ellipsis where it leaves its room.
                        let text = if row.text.is_empty() { " " } else { row.text };
                        let fitted = self.fit_width(text, format, room.max(0.0));
                        leaf = self.flex_leaf(&mut cache.leaves, &fitted, format, 0, scale)?;
                    } else if !nowrap && let Some(l) = cache.leaves.get_mut(&leaf) {
                        l.wrap(room);
                        (wrap_w, lines) = (room, l.layout.metrics().line_count.max(1));
                    }
                    Some(TextBox {
                        leaf,
                        wrap_w,
                        shift,
                        icon: *icon,
                        lines,
                    })
                }
                _ => None,
            };
            boxes.push(NodeBox {
                placed,
                plated,
                text,
            });
        }
        cache.computed += 1;
        let boxes = Rc::new(Boxes {
            height: boxes[0].placed.rect[3],
            nodes: boxes,
        });
        cache.boxes.truncate(MAX_BOXES - 1);
        cache.boxes.insert(0, (key, boxes.clone()));
        Ok(boxes)
    }

    /// Draws the container at `first` of `rows` with its top left at `origin`, `width` DIPs
    /// wide: only the rows that meet `band` (top and bottom on the surface). Adds the areas of
    /// its rows that report the pointer to `hits`, the last painted first and each cut to the
    /// boxes above it, and the tops of its rows and text lines (on the surface) to `tops`.
    /// Returns its height.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_container(
        &self,
        session: &DrawingSession<'_>,
        theme: &Theme,
        tt: &ToolText,
        px: Px,
        rows: &[ScriptRowDraw<'_>],
        first: usize,
        origin: (f32, f32),
        size: (f32, f32),
        band: (f32, f32),
        pointer: (&[((usize, usize), f32)], Option<(usize, usize)>),
        fx: (Option<&(Brush, f32)>, &RefCell<crate::bitmaps::BitmapCache>),
        hits: &mut Vec<ScriptHit>,
        tops: &mut Vec<f32>,
    ) -> Result<f32> {
        let (width, line_h) = size;
        let boxes = self.flex_boxes(tt, rows, first, width, line_h, px.scale)?;
        let (ox, oy) = origin;
        let (hover, pressed) = pointer;
        let (halo, bitmaps) = fx;
        let brush = session.create_solid_brush(theme.text_primary)?;
        let (box_x, box_y) = ((6.0 * tt.k).round(), (4.0 * tt.k).round());
        let at = hits.len();
        let mut cache = self.flex.borrow_mut();
        for (k, b) in boxes.nodes.iter().enumerate() {
            if !b.placed.shown {
                continue;
            }
            let (i, row) = (first + k, &rows[first + k]);
            let (r, inner) = (b.placed.rect, b.placed.inner);
            let rect = Rect {
                left: px.snap(ox + r[0]),
                top: px.snap(oy + r[1]),
                right: px.snap(ox + r[2]),
                bottom: px.snap(oy + r[3]),
            };
            let content = Rect {
                left: ox + inner[0],
                top: oy + inner[1],
                right: ox + inner[2],
                bottom: oy + inner[3],
            };
            tops.push(oy + r[1]);
            if let Some(t) = b.text.as_ref().filter(|t| t.lines > 1) {
                let step = (inner[3] - inner[1]) / t.lines as f32;
                tops.extend((1..t.lines).map(|l| oy + r[1] + step * l as f32));
            }
            if row.clickable || row.hover {
                // A text box's area is its frame: its editor opens over it.
                let own = if row.line.is_some() { inner } else { r };
                let c = [
                    own[0].max(b.placed.clip[0]),
                    own[1].max(b.placed.clip[1]),
                    own[2].min(b.placed.clip[2]),
                    own[3].min(b.placed.clip[3]),
                ];
                if c[2] > c[0] && c[3] > c[1] {
                    let area = Rect {
                        left: ox + c[0],
                        top: oy + c[1],
                        right: ox + c[2],
                        bottom: oy + c[3],
                    };
                    hits.push((i, 0, area));
                }
            }
            // Outside the band: nothing of it shows.
            if rect.bottom <= band.0 || rect.top >= band.1 {
                continue;
            }
            let css = row.style;
            let radius = (css.map_or(0.0, |s| s.radius)).min(rect.width().min(rect.height()) / 2.0);
            if let Some(fill) = css.and_then(|s| css_color(theme, s.background.as_deref()?)) {
                brush.set_color(fill);
                session.fill_rounded_rect(&RoundedRect::uniform(rect, radius), &brush);
            }
            if let Some(s) = css.filter(|s| s.border > 0.0) {
                let line = (s.border_color.as_deref())
                    .and_then(|c| css_color(theme, c))
                    .unwrap_or(theme.text_primary);
                brush.set_color(line);
                let half = s.border / 2.0;
                let ring = Rect {
                    left: rect.left + half,
                    top: rect.top + half,
                    right: rect.right - half,
                    bottom: rect.bottom - half,
                };
                let r = (radius - half).max(0.0);
                session.draw_rounded_rect(&RoundedRect::uniform(ring, r), &brush, s.border);
            }
            let hot = if row.clickable {
                fade_of(hover, (i, 0))
            } else {
                0.0
            };
            if let Some((value, hint, lines)) = row.line {
                // A text box as the row loop draws one: a faint field in a hairline frame.
                brush.set_color(with_alpha(theme.text_primary, 0.05 + 0.04 * hot));
                session.fill_rounded_rect(&RoundedRect::uniform(content, 4.0), &brush);
                brush.set_color(with_alpha(theme.text_primary, 0.32));
                session.draw_rounded_rect(&px.ring(content, 4.0), &brush, px.hair());
                let (format, _) = self.flex_format(tt, row)?;
                let text_w = (content.width() - 2.0 * box_x).max(1.0);
                let placeholder = value.is_empty();
                let text = if placeholder { hint } else { value };
                let one_line;
                let text = if lines == 1 {
                    one_line = self.fit_width(text, &format, text_w);
                    one_line.as_str()
                } else {
                    text
                };
                let text = if text.is_empty() { " " } else { text };
                let layout = self.layout_in(text, &format, text_w, f32::MAX)?;
                let spot = Vector2::new(content.left + box_x, content.top + box_y);
                let _clip = if lines > 1 {
                    Some(pecofence_platform::d2d::push_axis_aligned_clip(
                        session.raw(),
                        content.left,
                        content.top,
                        content.right,
                        content.bottom - box_y / 2.0,
                    )?)
                } else {
                    None
                };
                if let (Some((halo, down)), None) = (halo, row.color) {
                    session.draw_text_layout(Vector2::new(spot.x, spot.y + down), &layout, halo);
                }
                brush.set_color(match (row.color, placeholder) {
                    (Some(c), _) => c,
                    (None, true) => theme.text_secondary,
                    (None, false) => theme.text_primary,
                });
                session.draw_text_layout_color(spot, &layout, &brush);
                continue;
            }
            // The plate of a row a click does something on, under what is in it.
            if hot > 0.0 {
                let strength = if pressed == Some((i, 0)) { 0.04 } else { 0.07 };
                brush.set_color(with_alpha(theme.text_primary, strength * hot));
                let r = if radius > 0.0 { radius } else { 4.0 };
                session.fill_rounded_rect(&RoundedRect::uniform(rect, r), &brush);
            }
            if let Some(picture) = &row.image {
                // In its own ratio, as large as its box takes, in the middle of it.
                let ratio = picture.image.width as f32 / picture.image.height.max(1) as f32;
                let (cw, ch) = (content.width(), content.height());
                let (w, h) = if cw / ratio <= ch {
                    (cw, cw / ratio)
                } else {
                    (ch * ratio, ch)
                };
                let to = Rect::from_xywh(
                    content.left + (cw - w) / 2.0,
                    content.top + (ch - h) / 2.0,
                    w,
                    h,
                );
                if let Ok(bitmap) =
                    (bitmaps.borrow_mut()).get_or_upload(session, picture.key, picture.image)
                {
                    session.draw_bitmap(&bitmap, &to, 1.0);
                }
                continue;
            }
            match (row.chart, row.canvas) {
                (Some(chart), _) => self.draw_chart(session, theme, chart, content)?,
                (None, Some((canvas, pictures))) => {
                    self.draw_canvas(session, theme, canvas, pictures, content, bitmaps)?
                }
                _ => {}
            }
            let Some(t) = &b.text else {
                continue;
            };
            let own = css
                .and_then(|s| css_color(theme, s.color.as_deref()?))
                .or(row.color);
            let _clip = if css.is_some_and(|s| s.hidden) {
                Some(pecofence_platform::d2d::push_axis_aligned_clip(
                    session.raw(),
                    content.left,
                    rect.top,
                    content.right,
                    rect.bottom,
                )?)
            } else {
                None
            };
            if let Some(icon) = t.icon.and_then(|(key, _)| cache.leaves.get(&key)) {
                brush.set_color(theme.text_primary);
                session.draw_text_layout_color(
                    Vector2::new(content.left, content.top),
                    &icon.layout,
                    &brush,
                );
            }
            let Some(leaf) = cache.leaves.get_mut(&t.leaf) else {
                continue;
            };
            leaf.wrap(t.wrap_w);
            let x = content.left + t.icon.map_or(0.0, |i| i.1) + t.shift;
            let spot = Vector2::new(x, content.top);
            // A text in a colour of its own, or on a plate, keeps it bare: the halo is the
            // fence text's over the glass.
            if let (Some((halo, down)), None, false) = (halo, own, b.plated) {
                session.draw_text_layout(Vector2::new(spot.x, spot.y + down), &leaf.layout, halo);
            }
            brush.set_color(own.unwrap_or(theme.text_primary));
            session.draw_text_layout_color(spot, &leaf.layout, &brush);
        }
        hits[at..].reverse();
        Ok(boxes.height)
    }
}

/// The wheel's stops of a container, from the tops of its rows and text lines on the surface:
/// as offsets of the band, in order, without one that stands less than [`STOP_GAP`] under another.
pub(super) fn stops(tops: &mut Vec<f32>, from: usize, to_offset: f32) {
    let mut stops: Vec<f32> = tops.drain(from..).map(|t| t + to_offset).collect();
    stops.sort_by(f32::total_cmp);
    let mut last = f32::MIN;
    stops.retain(|s| {
        let keep = *s - last >= STOP_GAP;
        if keep {
            last = *s;
        }
        keep
    });
    tops.extend(stops);
}
