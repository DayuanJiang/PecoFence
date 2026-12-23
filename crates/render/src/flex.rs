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
/// Rows of containers' boxes kept (a container and the rows in it, at one width, text size and
/// scale); past this many the boxes used longest ago go. One `FenceChrome` draws every fence,
/// so the bound is on what is kept and not on a count of containers: a view holds at most
/// 1,000 rows in containers, and the boxes of all that shows stay, in however many containers
/// and fences. (It was 8 containers, for all fences together: a form of nine lines, or three
/// fences with ten containers between them, laid its boxes out again at every frame.)
const MAX_BOX_ROWS: usize = 4000;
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
    /// The range whose underline is off now: a link the pointer is on.
    plain: Option<(u32, u32)>,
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
    /// Its text's key, the room before the text (a to-do's box, an icon), the least height of
    /// a line and the room under the text (a progress bar).
    Text {
        leaf: u64,
        lead: f32,
        floor: f32,
        under: f32,
    },
    /// A row of cells: how wide it is on one line and at its narrowest. Its height follows the
    /// width it is given (cells that do not fit go on to a new line).
    Cells {
        natural: f32,
        narrowest: f32,
    },
    /// A text box, a picture, a chart, a drawing, pieces of one line: what its content
    /// measures by itself.
    Fixed {
        natural: f32,
        narrowest: f32,
        height: f32,
    },
}

/// The leaves' sizes for the placement.
struct Sizes<'a> {
    leaves: &'a mut HashMap<u64, Leaf>,
    kinds: &'a [Kind],
    scale: f32,
    /// The height of the row of cells at a place, in a width.
    cells: &'a dyn Fn(usize, f32) -> f32,
}

impl Measure for Sizes<'_> {
    fn natural(&mut self, k: usize) -> f32 {
        match &self.kinds[k] {
            Kind::Text { leaf, lead, .. } => lead + self.leaves.get(leaf).map_or(0.0, |l| l.max_w),
            Kind::Fixed { natural, .. } | Kind::Cells { natural, .. } => *natural,
            Kind::Container => 0.0,
        }
    }

    fn narrowest(&mut self, k: usize) -> f32 {
        match &self.kinds[k] {
            Kind::Text { leaf, lead, .. } => {
                let scale = self.scale;
                lead + self.leaves.get_mut(leaf).map_or(0.0, |l| l.min_w(scale))
            }
            Kind::Fixed { narrowest, .. } | Kind::Cells { narrowest, .. } => *narrowest,
            Kind::Container => 0.0,
        }
    }

    fn height(&mut self, k: usize, width: f32) -> f32 {
        match &self.kinds[k] {
            Kind::Text {
                leaf,
                lead,
                floor,
                under,
            } => {
                let text = self.leaves.get_mut(leaf).map(|l| l.height_at(width - lead));
                text.map_or(*floor, |h| h.max(*floor)) + under
            }
            Kind::Fixed { height, .. } => *height,
            Kind::Cells { .. } => (self.cells)(k, width),
            Kind::Container => 0.0,
        }
    }
}

/// A text leaf as drawn: its layout's key (None: pieces of one line), the width it is wrapped
/// to (f32::MAX: one line), how far its alignment moves it right, the room before it with
/// its icon's key, its lines, and the text as it shows (what a blur draws: kept for every
/// text, since a later view of the same content may turn the row's blur on).
struct TextBox {
    leaf: Option<u64>,
    wrap_w: f32,
    shift: f32,
    lead: f32,
    icon: Option<u64>,
    lines: u32,
    blurred: String,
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
    /// The order the rows are painted in: a row placed by hand after the rows in the flow.
    order: Vec<usize>,
}

#[derive(Default)]
pub(super) struct FlexCache {
    leaves: HashMap<u64, Leaf>,
    /// The boxes kept, by content, width, text size and scale, each with the count of uses
    /// (`used`) at its last one.
    boxes: HashMap<u64, (Rc<Boxes>, u64)>,
    /// How many rows the kept boxes hold together, and how often boxes were asked for.
    rows: usize,
    used: u64,
    /// How many times boxes were computed (the tests and the log read it).
    pub(super) computed: u64,
}

impl FlexCache {
    /// Past the bound: the boxes used longest ago go, until three quarters of the bound are
    /// kept (the next ones computed do not each drop again).
    fn drop_oldest(&mut self) {
        if self.rows <= MAX_BOX_ROWS {
            return;
        }
        let mut oldest: Vec<(u64, u64, usize)> = (self.boxes.iter())
            .map(|(key, (boxes, used))| (*used, *key, boxes.nodes.len()))
            .collect();
        oldest.sort_unstable();
        for (_, key, rows) in oldest {
            if self.rows <= MAX_BOX_ROWS / 4 * 3 {
                break;
            }
            self.boxes.remove(&key);
            self.rows -= rows;
        }
    }
}

/// How opaque a style's colour is, whatever the theme: a system colour is as opaque as the
/// fainter of its two (a button's face and the chosen one's fill are faint veils).
fn css_alpha(color: &str) -> f32 {
    let least = |shade: look::Shade| shade.of(false).a.min(shade.of(true).a);
    match color.trim().to_ascii_lowercase().as_str() {
        "buttonface" => least(look::CONTROL_FILL_COLOR_DEFAULT),
        "buttonborder" => least(look::CONTROL_STROKE_COLOR_DEFAULT),
        "selecteditem" => least(look::SUBTLE_FILL_COLOR_SECONDARY),
        "scrollbar" => least(look::BAR_GROUND),
        "canvastext" | "graytext" | "accentcolor" | "selecteditemtext" => 1.0,
        c => pecofence_core::script_output::css_rgba(c, false)
            .map_or(0.0, |c| f32::from(c[3]) / 255.0),
    }
}

/// The brush of a CSS gradient over the box `rect`. A linear one runs through the box's middle
/// in its direction, from and to the lines through the corners, as CSS says; a radial one
/// reaches the box's farthest corner from its centre.
pub(super) fn gradient_brush(
    session: &DrawingSession<'_>,
    gradient: &pecofence_core::script_output::CssGradient,
    rect: Rect,
) -> Result<windows_canvas::Gradient> {
    use pecofence_core::script_output::GradientShape;
    let stops: Vec<GradientStop> = (gradient.stops.iter())
        .map(|(at, [r, g, b, a])| GradientStop::new(*at, ColorF::from_rgba8(*r, *g, *b, *a)))
        .collect();
    let (w, h) = (rect.width(), rect.height());
    match gradient.shape {
        GradientShape::Linear(degrees) => {
            let (sin, cos) = degrees.to_radians().sin_cos();
            let half = (w * sin.abs() + h * cos.abs()) / 2.0;
            let (cx, cy) = (rect.left + w / 2.0, rect.top + h / 2.0);
            let from = Vector2::new(cx - sin * half, cy + cos * half);
            let to = Vector2::new(cx + sin * half, cy - cos * half);
            (session.create_linear_gradient(from, to, &stops)).map(windows_canvas::Gradient::Linear)
        }
        GradientShape::Radial { circle, at } => {
            let (cx, cy) = (rect.left + at.0 * w, rect.top + at.1 * h);
            let (dx, dy) = (
                (cx - rect.left).max(rect.right - cx),
                (cy - rect.top).max(rect.bottom - cy),
            );
            let (rx, ry) = match circle {
                true => (dx.hypot(dy), dx.hypot(dy)),
                false => (dx * std::f32::consts::SQRT_2, dy * std::f32::consts::SQRT_2),
            };
            let centre = Vector2::new(cx, cy);
            (session.create_radial_gradient(centre, rx, ry, &stops))
                .map(windows_canvas::Gradient::Radial)
        }
    }
}

/// A style's colour for `theme`: a system colour, or one of `css_rgba`.
fn css_color(theme: &Theme, color: &str) -> Option<ColorF> {
    let dark = theme.text_primary.r > 0.5;
    match color.trim().to_ascii_lowercase().as_str() {
        // A control's face and its border, as a standard button has them (a card or a group
        // drawn with them stands a step off the fence's plate).
        "buttonface" => Some(look::CONTROL_FILL_COLOR_DEFAULT.of(dark)),
        "buttonborder" => Some(look::CONTROL_STROKE_COLOR_DEFAULT.of(dark)),
        // The chosen one of several (a segment, a chip), with the fence's text on it.
        "selecteditem" => Some(controls::selected_fill(theme)),
        // The empty part of a bar that shows how full something is (CSS 2's "scroll bar gray
        // area"): faint, so that the fill is what is read.
        "scrollbar" => Some(look::BAR_GROUND.of(dark)),
        "canvastext" | "selecteditemtext" => Some(theme.text_primary),
        "graytext" => Some(theme.text_secondary),
        "accentcolor" => Some(theme.accent),
        c => pecofence_core::script_output::css_rgba(c, dark)
            .map(|[r, g, b, a]| ColorF::from_rgba8(r, g, b, a)),
    }
}

/// A stretch of a row's text with a look of its own or a click of its own: where it is in the
/// text (UTF-16 units), which of the row's pieces it is, and what differs from the row's
/// format. `tinted`: it has a colour of its own; `takes`: a click on it is its own.
#[derive(Clone, Copy, Hash)]
struct Mark {
    start: u32,
    len: u32,
    at: usize,
    bold: Option<bool>,
    italic: bool,
    /// The font size in 64ths of a DIP.
    size: Option<u32>,
    underline: bool,
    strike: bool,
    tinted: bool,
    takes: bool,
}

/// The text of a row that is drawn as one text with ranges, and its ranges: a row with a piece
/// that takes a click or has a style, and a text that is italic, underlined or struck through
/// as a whole. None: the row is drawn as before PecoFence 0.5.7 (`rem`: the fence's text size).
fn marks(row: &ScriptRowDraw<'_>, rem: f32) -> Option<(String, Vec<Mark>)> {
    let css = row.style;
    let slant = css.and_then(|s| s.italic).unwrap_or(false);
    let lines = css.and_then(|s| s.decoration).unwrap_or(0);
    if !slant && lines == 0 && !row.spans.iter().any(Span::rich) {
        return None;
    }
    let whole = [Span {
        text: row.text.to_string(),
        ..Span::default()
    }];
    let pieces = if row.spans.is_empty() {
        &whole[..]
    } else {
        row.spans
    };
    let (mut text, mut marks) = (String::new(), Vec::with_capacity(pieces.len()));
    let mut start = 0;
    for (at, s) in pieces.iter().enumerate() {
        let own = s.style.as_ref();
        let len = s.text.encode_utf16().count() as u32;
        // A link is underlined, as in a browser, unless its style says otherwise.
        let deco = (own.and_then(|o| o.decoration)).unwrap_or(lines | u8::from(s.href.is_some()));
        let size = own.and_then(|o| match o.font_size {
            Len::Px(v) => Some(v),
            Len::Rem(v) | Len::Em(v) | Len::Percent(v) => Some(v * rem),
            Len::Auto => None,
        });
        marks.push(Mark {
            start,
            len,
            at,
            bold: own.and_then(|o| o.bold).or(s.bold.then_some(true)),
            italic: own.and_then(|o| o.italic).unwrap_or(slant),
            size: size.map(|v| (v.clamp(1.0, 400.0) * 64.0) as u32),
            underline: deco & 1 != 0,
            strike: deco & 2 != 0,
            tinted: s.color.is_some() || s.href.is_some() || own.is_some_and(|o| o.color.is_some()),
            takes: s.id.is_some() || s.href.is_some(),
        });
        text.push_str(&s.text);
        start += len;
    }
    if text.is_empty() {
        text.push(' ');
    }
    Some((text, marks))
}

fn leaf_key(text: &str, format: &TextFormat, align: u8, scale: f32, marks: &[Mark]) -> u64 {
    let mut h = DefaultHasher::new();
    let id = format.raw().as_raw() as usize;
    (text, id, align, scale.to_bits(), marks).hash(&mut h);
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

    /// The kept text `text` in `format` with the ranges `marks` (made now when it is new): its
    /// key.
    fn flex_leaf(
        &self,
        leaves: &mut HashMap<u64, Leaf>,
        text: &str,
        format: &TextFormat,
        (align, scale): (u8, f32),
        marks: &[Mark],
    ) -> Result<u64> {
        let key = leaf_key(text, format, align, scale, marks);
        if let std::collections::hash_map::Entry::Vacant(new) = leaves.entry(key) {
            let layout = TextLayout::new(text, format, f32::MAX, f32::MAX)?;
            for m in marks {
                let weight = m.bold.map(|b| FontWeight(if b { 600 } else { 400 }));
                let size = m.size.map(|s| s as f32 / 64.0);
                layout.set_range_font((m.start, m.len), weight, m.italic, size, m.strike);
                if m.underline {
                    layout.set_range_underline(m.start, m.len);
                }
            }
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
                plain: None,
            });
        }
        Ok(key)
    }

    /// A text box of a container: never narrower than itself, as tall as its lines and its frame.
    fn measure_input(tt: &ToolText, line_h: f32, lines: usize) -> Kind {
        Kind::Fixed {
            natural: INPUT_W,
            narrowest: INPUT_W,
            height: controls::field_size(tt.k, line_h * lines.max(1) as f32, lines, false).0,
        }
    }

    /// A text row of a container (a text or pieces of one line, with a to-do's box, an icon and
    /// a bar): its kind, its format and font size, and the room before the text with the icon's
    /// key.
    fn measure_text(
        &self,
        leaves: &mut HashMap<u64, Leaf>,
        tt: &ToolText,
        row: &ScriptRowDraw<'_>,
        line_h: f32,
        scale: f32,
    ) -> Result<(Kind, TextFormat, f32, (f32, Option<u64>))> {
        let mut icon_key = None;
        let (f, dip) = self.flex_format(tt, row)?;
        // A to-do's box, then an icon: a Segoe Fluent Icons character in that font, an
        // emoji in the text's.
        let mut lead = if row.todo.is_some() {
            tt.todo_room()
        } else {
            0.0
        };
        if let Some(icon) = row.icon {
            let font = if is_icon_text(icon) {
                &tt.icon
            } else {
                &tt.body
            };
            let key = self.flex_leaf(leaves, icon, font, (0, scale), &[])?;
            lead += leaves.get(&key).map_or(0.0, |l| l.advance) + 6.0 * tt.k;
            icon_key = Some(key);
        }
        // A bar under the text.
        let bar = (3.0 * tt.k).round() + (3.0 * tt.k).round().max(2.0);
        let under = if row.progress.is_some() { bar } else { 0.0 };
        // A row sized by `size` is at least a line of the fence's text tall, as at
        // top level; one with a font size of its own is as tall as its font.
        let own = row.style.is_some_and(|s| !matches!(s.font_size, Len::Auto));
        let floor = if own { 0.0 } else { line_h };
        let align = row.style.map_or(0, |s| s.text_align);
        let kind = if let Some((text, marks)) = marks(row, TOOL_TEXT_SIZES[1] * tt.k) {
            // One text with ranges: it wraps as a text does.
            let leaf = self.flex_leaf(leaves, &text, &f, (align, scale), &marks)?;
            Kind::Text {
                leaf,
                lead,
                floor,
                under,
            }
        } else if row.spans.is_empty() {
            let text = if row.text.is_empty() { " " } else { row.text };
            let leaf = self.flex_leaf(leaves, text, &f, (align, scale), &[])?;
            Kind::Text {
                leaf,
                lead,
                floor,
                under,
            }
        } else {
            // Pieces of one line: as wide as they are together.
            let bold = self.plugin_format(dip, true, false)?;
            let (mut w, mut h) = (lead, floor);
            for span in row.spans {
                let font = if span.bold { &bold } else { &f };
                let key = self.flex_leaf(leaves, &span.text, font, (0, scale), &[])?;
                let piece = leaves.get(&key);
                w += piece.map_or(0.0, |l| l.advance);
                h = h.max(piece.map_or(0.0, |l| l.line_h));
            }
            Kind::Fixed {
                natural: w,
                narrowest: w,
                height: h + under,
            }
        };
        Ok((kind, f, dip, (lead, icon_key)))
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
        cache.used += 1;
        let now = cache.used;
        if let Some((kept, used)) = cache.boxes.get_mut(&key) {
            *used = now;
            return Ok(kept.clone());
        }
        let n = 1
            + (rows[first + 1..].iter())
                .take_while(|r| r.parent.is_some())
                .count();
        if cache.leaves.len() + 2 * n > MAX_LEAVES {
            cache.leaves.clear();
            cache.boxes.clear();
            cache.rows = 0;
        }
        let rem = TOOL_TEXT_SIZES[1] * tt.k;
        // What each row is and what its content measures.
        let (mut kinds, mut formats) = (Vec::with_capacity(n), Vec::with_capacity(n));
        // Before each text: the room of a to-do's box and of an icon, and the icon's key.
        let mut heads = vec![(0.0f32, None); n];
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
            let fixed = |natural: f32, height: f32| Kind::Fixed {
                natural,
                narrowest: 0.0,
                height,
            };
            let kind = if row.container {
                Kind::Container
            } else if let Some(picture) = &row.image {
                fixed(0.0, picture.height.max(8.0))
            } else if let Some(chart) = row.chart {
                fixed(CHART_W, chart.tall())
            } else if let Some((canvas, _)) = row.canvas {
                node.fixed = true;
                fixed(0.0, canvas.height)
            } else if !row.cells.is_empty() {
                // Its box is its cells': the container's `gap` is the only distance to the
                // rows beside it.
                let (natural, narrowest) = self.cells_widths(tt, line_h, row.cells)?;
                Kind::Cells { natural, narrowest }
            } else if let Some((.., lines)) = row.line {
                // A text box: its frame is its box.
                Self::measure_input(tt, line_h, lines)
            } else {
                let (kind, f, dip, head) =
                    self.measure_text(&mut cache.leaves, tt, row, line_h, scale)?;
                heads[k] = head;
                node.em = dip;
                format = Some(f);
                kind
            };
            kinds.push(kind);
            formats.push(format);
            nodes.push(node);
        }
        let cells_h = |k: usize, width: f32| {
            let room = cells::CellsRoom::from(0.0, width);
            let laid = self.measure_cells(tt, room, line_h, 0.0, rows[first + k].cells);
            laid.map_or(line_h, |l| l.height)
        };
        let mut sizes = Sizes {
            leaves: &mut cache.leaves,
            kinds: &kinds,
            scale,
            cells: &cells_h,
        };
        let placed = place(&nodes, width, rem, &mut sizes).ok_or_else(|| {
            windows_core::Error::from(windows_core::HRESULT(0x8000_4005_u32 as i32))
        })?;
        let order = pecofence_plugin_host::flex::paint_order(&nodes);
        let mut boxes: Vec<NodeBox> = Vec::with_capacity(n);
        for (k, placed) in placed.into_iter().enumerate() {
            let row = &rows[first + k];
            let css = row.style;
            let above = row.parent.filter(|_| k > 0).map(|p| &boxes[p - first]);
            // A gradient behind a text counts as a plate: the text has no halo on it.
            let solid = css.is_some_and(|s| {
                s.background_image.is_some()
                    || s.background.as_deref().is_some_and(|c| css_alpha(c) >= 0.5)
            });
            let plated = above.is_some_and(|p| p.plated) || solid;
            let (lead, icon) = heads[k];
            let text = match (&kinds[k], &formats[k]) {
                (Kind::Text { leaf, .. }, Some(format)) => {
                    let room = placed.inner[2] - placed.inner[0] - lead;
                    let (max_w, nowrap) = (
                        cache.leaves.get(leaf).map_or(0.0, |l| l.max_w),
                        css.is_some_and(|s| s.nowrap),
                    );
                    let cut = css.is_some_and(|s| s.nowrap && s.hidden && s.ellipsis);
                    let (mut leaf, mut wrap_w, mut shift, mut lines) = (*leaf, f32::MAX, 0.0, 1);
                    // One text with ranges is not cut to an ellipsis: it is clipped.
                    let rich = marks(row, rem).map(|m| m.0);
                    let cut = cut && rich.is_none();
                    let text = match &rich {
                        Some(text) => text.as_str(),
                        None if row.text.is_empty() => " ",
                        None => row.text,
                    };
                    let mut blurred = text.to_string();
                    if room + 0.01 >= max_w {
                        let align = css.map_or(0.0, |s| f32::from(s.text_align) / 2.0);
                        shift = (room - max_w).max(0.0) * align;
                    } else if cut {
                        // One line that ends with an ellipsis where it leaves its room.
                        let fitted = self.fit_width(text, format, room.max(0.0));
                        leaf =
                            self.flex_leaf(&mut cache.leaves, &fitted, format, (0, scale), &[])?;
                        blurred = fitted;
                    } else if !nowrap && let Some(l) = cache.leaves.get_mut(&leaf) {
                        l.wrap(room);
                        (wrap_w, lines) = (room, l.layout.metrics().line_count.max(1));
                    }
                    Some(TextBox {
                        leaf: Some(leaf),
                        wrap_w,
                        shift,
                        lead,
                        icon,
                        lines,
                        blurred,
                    })
                }
                // Pieces of one line.
                (Kind::Fixed { .. }, Some(_)) => Some(TextBox {
                    leaf: None,
                    wrap_w: f32::MAX,
                    shift: 0.0,
                    lead,
                    icon,
                    lines: 1,
                    blurred: String::new(),
                }),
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
            order,
        });
        cache.rows += n;
        cache.boxes.insert(key, (boxes.clone(), now));
        cache.drop_oldest();
        Ok(boxes)
    }

    /// Draws the container at `first` of `rows` with its top left at `origin`, `width` DIPs
    /// wide: only the rows that meet `band` (top and bottom on the surface). Adds a record of
    /// each of its rows that takes the pointer to `painted` (clipped to the boxes above the row,
    /// inside clip `clip`), and the tops of its rows and text lines (on the surface) to `tops`.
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
        fx: (Option<&ToolHalo>, &RefCell<crate::bitmaps::BitmapCache>),
        (painted, clip): (&mut Records, u16),
        (tops, regions, thumbs): (&mut Vec<f32>, &mut Vec<RegionDrawn>, f32),
    ) -> Result<f32> {
        let (width, line_h) = size;
        let boxes = self.flex_boxes(tt, rows, first, width, line_h, px.scale)?;
        let (ox, oy) = origin;
        let (hover, pressed) = pointer;
        let (halo, bitmaps) = fx;
        let brush = session.create_solid_brush(theme.text_primary)?;
        // The record of each row, for the rows in it.
        let mut records: Vec<Option<u32>> = vec![None; boxes.nodes.len()];
        let mut todo = None;
        let mut cache = self.flex.borrow_mut();
        // The containers that cut what overflows them and whose rows are being painted, the
        // innermost last, each with its clip; and the regions that scroll: their place, the
        // clip of their rows' records, how far their content is moved to the left and up (with
        // the regions they stand in), and their place among the regions drawn.
        let mut cuts = Cuts(Vec::new());
        let mut scrolls: Vec<(usize, u16, [f32; 2], usize)> = Vec::new();
        let drawn = regions.len();
        let within_of = |k: usize, c: usize| {
            let up = |k: usize| rows[first + k].parent.filter(|_| k > 0).map(|p| p - first);
            std::iter::successors(up(k), |p| up(*p)).any(|p| p == c)
        };
        // A top-level container that holds one row and has no look of its own: what the view
        // reader makes of a top-level row with a style or with rich text. Its one row is a
        // top-level row to the eye and to the pointer.
        let plain = |s: &pecofence_plugin_host::view::Style| {
            let none = |l: &Len| matches!(l, Len::Auto) || matches!(l, Len::Px(v) if *v == 0.0);
            s.background.is_none() && s.border == 0.0 && s.padding.iter().all(none)
        };
        let lone = boxes.nodes.len() == 2
            && rows[first].parent.is_none()
            && rows[first].style.is_none_or(plain);
        for (k, b) in boxes.order.iter().map(|k| (*k, &boxes.nodes[*k])) {
            if !b.placed.shown {
                continue;
            }
            // The clip of a container whose rows are all painted goes.
            while cuts.0.last().is_some_and(|(c, _)| !within_of(k, *c)) {
                cuts.0.pop();
            }
            // A row inside a region stands where the region's content is moved to, and its
            // records stand in the region's clip.
            let moved = (b.placed.region).and_then(|r| scrolls.iter().find(|s| s.0 == r));
            let moved = moved.copied();
            let (clip, ox, oy) = moved.map_or((clip, ox, oy), |s| (s.1, ox - s.2[0], oy - s.2[1]));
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
            let on = |r: [f32; 4]| Rect {
                left: ox + r[0],
                top: oy + r[1],
                right: ox + r[2],
                bottom: oy + r[3],
            };
            // A region that scrolls: what shows of it (inside its border), how far its content
            // is moved up (as asked, held to what there is; at its end when it follows), and
            // its thumb.
            if let Some((wanted, follows)) = row.scroll.filter(|_| row.container) {
                let edge = row.style.map_or(0.0, |s| s.border);
                let view = on([r[0] + edge, r[1] + edge, r[2] - edge, r[3] - edge]);
                let max = b.placed.scroll;
                let up = if follows {
                    max[1]
                } else {
                    wanted[1].clamp(0.0, max[1])
                };
                let offset = [px.snap(wanted[0].clamp(0.0, max[0])), px.snap(up)];
                let within = painted.clip(PaintClip {
                    rect: view,
                    radius: (row.style.map_or(0.0, |s| s.radius) - edge).max(0.0),
                    region: Some(i),
                    parent: Some(clip),
                });
                // Its rows are moved by it and by the regions it stands in.
                let outer = moved.map_or([0.0, 0.0], |s| s.2);
                let whole = [outer[0] + offset[0], outer[1] + offset[1]];
                scrolls.push((k, within, whole, regions.len()));
                // A thumb at its right edge, and one at its bottom edge for sideways.
                let (w, h) = (view.width(), view.height());
                let part = |room: f32, max: f32| (room * room / (room + max)).max(20.0).min(room);
                let thumb = (max[1] > 0.5).then(|| {
                    let top = view.top + (h - part(h, max[1])) * offset[1] / max[1];
                    Rect::from_xywh(view.right - 5.0, top, 3.0, part(h, max[1]))
                });
                let thumb_x = (max[0] > 0.5).then(|| {
                    let left = view.left + (w - part(w, max[0])) * offset[0] / max[0];
                    Rect::from_xywh(left, view.bottom - 5.0, part(w, max[0]), 3.0)
                });
                regions.push(RegionDrawn {
                    row: i,
                    view,
                    offset,
                    max,
                    thumb,
                    thumb_x,
                    parent: moved.map(|s| s.3),
                });
            }
            // What it stands in: the first row upward that has a record.
            let mut up = row.parent.filter(|_| k > 0).map(|p| p - first);
            while let Some(p) = up.filter(|p| records[*p].is_none()) {
                up = rows[first + p].parent.filter(|_| p > 0).map(|p| p - first);
            }
            let parent = up.and_then(|p| records[p]);
            // A bare text (no background, border or padding of its own) wears its plate round
            // it as a top-level row does, 6 past its box at the sides and 3 over and under it.
            // For a top-level row (`lone`) that plate is its area for the pointer, whatever
            // its text is drawn with (a row of rich text is laid out here: it had its text's
            // box, and two such rows had 6 between them where a click did nothing). Among
            // other rows in a container a row's area stays its box: its neighbours' boxes
            // touch it.
            let bare = !row.container
                && row.line.is_none()
                && row.cells.is_empty()
                && row.style.is_none_or(plain);
            if row.clickable || row.hover {
                // (A text box's area is its frame: its editor opens over it.)
                let own = match bare && lone && k > 0 {
                    true => [
                        r[0] - SCRIPT_ROW_PAD_X,
                        r[1] - SCRIPT_ROW_PAD_Y,
                        r[2] + SCRIPT_ROW_PAD_X,
                        r[3] + SCRIPT_ROW_PAD_Y,
                    ],
                    false => r,
                };
                let c = b.placed.clip;
                let shows =
                    own[2].min(c[2]) > own[0].max(c[0]) && own[3].min(c[3]) > own[1].max(c[1]);
                if shows {
                    let within = painted.clip(PaintClip {
                        rect: on(c),
                        radius: 0.0,
                        region: None,
                        parent: Some(clip),
                    });
                    records[k] = Some(painted.push(i, Part::Row, on(own), within, parent));
                }
            }
            if row.edit.is_some() && row.line.is_some() && !row.dropdown {
                self.edit_row.set(Some((i, rect)));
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
            // A gradient over the background colour, as CSS's `background-image`.
            let blend = css
                .and_then(|s| s.background_image.as_deref())
                .and_then(|g| {
                    let dark = theme.text_primary.r > 0.5;
                    pecofence_core::script_output::css_gradient(g, dark)
                });
            if let Some(blend) = blend {
                let paint = gradient_brush(session, &blend, rect)?;
                session.fill_rounded_rect(&RoundedRect::uniform(rect, radius), &paint);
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
            if !row.cells.is_empty() {
                // A row of cells as the row loop draws one, from its content's left edge; each
                // cell stands in the row's record and in its clip.
                let within = painted.clip(PaintClip {
                    rect: on(b.placed.clip),
                    radius: 0.0,
                    region: None,
                    parent: Some(clip),
                });
                let room = cells::CellsRoom::from(content.left, content.width());
                let laid = self.measure_cells(tt, room, line_h, content.top, row.cells)?;
                self.paint_cells(
                    session,
                    theme,
                    tt,
                    px,
                    line_h,
                    i,
                    row.cells,
                    &laid,
                    (hover, pressed),
                    (bitmaps, halo.filter(|_| !b.plated)),
                    (painted, within, records[k]),
                )?;
                continue;
            }
            let hot = if row.clickable {
                fade_of(hover, (i, 0))
            } else {
                0.0
            };
            let p = RowPaint {
                session,
                theme,
                tt,
                px,
                line_h,
                hover,
                pressed,
                halo,
                bitmaps,
                brush: &brush,
            };
            if let Some(line) = row.line {
                // A box's frame is its whole box: its style's padding at the left and the
                // right is inside the frame and keeps the text that far from it.
                let state = (hot, row.dropdown && pressed == Some((i, 0)));
                let sides = (inner[0] - r[0], r[2] - inner[2]);
                self.paint_input(&p, (i, row), line, (rect, sides), state)?;
                continue;
            }
            // The plate of a row a click does something on, under what is in it. A bare text
            // (no background, border or padding of its own) has its plate round it as a
            // top-level row has: it reaches out of the text's box.
            // (A to-do row answers the pointer with its box, as a check box.)
            if hot > 0.0 && row.todo.is_none() {
                let strength = if pressed == Some((i, 0)) { 0.04 } else { 0.07 };
                brush.set_color(with_alpha(theme.text_primary, strength * hot));
                let r = if radius > 0.0 { radius } else { 4.0 };
                let plate = match bare {
                    true => Rect {
                        left: rect.left - SCRIPT_ROW_PAD_X,
                        top: rect.top - SCRIPT_ROW_PAD_Y,
                        right: rect.right + SCRIPT_ROW_PAD_X,
                        bottom: rect.bottom + SCRIPT_ROW_PAD_Y,
                    },
                    false => rect,
                };
                session.fill_rounded_rect(&RoundedRect::uniform(plate, r), &brush);
            }
            if row.container {
                // A container that cuts what overflows it: its rows are painted inside its
                // border, round with its corners.
                if let Some(s) = css.filter(|s| s.hidden) {
                    let view = Rect {
                        left: rect.left + s.border,
                        top: rect.top + s.border,
                        right: rect.right - s.border,
                        bottom: rect.bottom - s.border,
                    };
                    cuts.0
                        .push((k, push_cut(session, view, (radius - s.border).max(0.0))?));
                }
                continue;
            }
            if let Some(picture) = &row.image {
                Self::paint_picture(&p, picture, content);
            } else if let Some(chart) = row.chart {
                self.draw_chart(session, theme, chart, content)?;
            } else if let Some((canvas, pictures)) = row.canvas {
                // A step with an id stands in its row's record and in its row's clip.
                let within = painted.clip(PaintClip {
                    rect: on(b.placed.clip),
                    radius: 0.0,
                    region: None,
                    parent: Some(clip),
                });
                let records = Some((&mut *painted, i, within, records[k].or(parent)));
                self.draw_canvas(session, theme, canvas, pictures, content, bitmaps, records)?;
            } else if let Some(t) = &b.text {
                let leaves = &mut cache.leaves;
                // A piece that takes a click stands in its row's record and in its row's clip.
                let pieces = if row.spans.iter().any(|s| s.id.is_some() || s.href.is_some()) {
                    let within = painted.clip(PaintClip {
                        rect: on(b.placed.clip),
                        radius: 0.0,
                        region: None,
                        parent: Some(clip),
                    });
                    Some((&mut *painted, within, records[k].or(parent)))
                } else {
                    None
                };
                self.paint_text(
                    &p,
                    (i, row),
                    (b.plated, t),
                    (rect, content),
                    (&mut todo, pieces),
                    leaves,
                )?;
            }
        }
        // The regions' thumbs, over their rows.
        drop(cuts);
        // (A thumb of a region in a region shows where the outer one's view has it.)
        let shows = |t: &Rect, mut up: Option<usize>| {
            while let Some(r) = up.and_then(|at| regions.get(at)) {
                let v = r.view;
                if t.left < v.left || t.top < v.top || t.right > v.right || t.bottom > v.bottom {
                    return false;
                }
                up = r.parent;
            }
            true
        };
        for r in &regions[drawn..] {
            for thumb in [r.thumb, r.thumb_x].into_iter().flatten() {
                if thumbs > 0.0 && shows(&thumb, r.parent) {
                    brush.set_color(with_alpha(theme.text_primary, 0.4 * thumbs));
                    session.fill_rounded_rect(&RoundedRect::uniform(thumb, 1.5), &brush);
                }
            }
        }
        Ok(boxes.height)
    }
}

/// The clips that are on, with the container each belongs to: they go in the order they came
/// in, the last one first, also when the painting ends early.
struct Cuts(Vec<(usize, Cut)>);

impl Drop for Cuts {
    fn drop(&mut self) {
        while self.0.pop().is_some() {}
    }
}

/// A clip that is on until it is dropped: a rectangle, or one with round corners (a layer
/// whose mask is the rounded rectangle).
pub(super) enum Cut {
    Square(#[allow(dead_code)] pecofence_platform::d2d::AxisAlignedClip),
    Round(b::ID2D1DeviceContext),
}

impl Drop for Cut {
    fn drop(&mut self) {
        if let Cut::Round(context) = self {
            // SAFETY: pairs with the PushLayer of `push_cut` on the same context.
            unsafe { context.PopLayer() };
        }
    }
}

/// Clips what is painted from now on to `rect`, round with `radius` at its corners.
fn push_cut(session: &DrawingSession<'_>, rect: Rect, radius: f32) -> Result<Cut> {
    if radius <= 0.0 {
        let (l, t, r, b) = (rect.left, rect.top, rect.right, rect.bottom);
        let clip = pecofence_platform::d2d::push_axis_aligned_clip(session.raw(), l, t, r, b)?;
        return Ok(Cut::Square(clip));
    }
    let (x0, y0) = (f64::from(rect.left), f64::from(rect.top));
    let round = kurbo::RoundedRect::new(
        x0,
        y0,
        f64::from(rect.right),
        f64::from(rect.bottom),
        f64::from(radius),
    );
    let mask = canvas::geometry(session, &kurbo::Shape::to_path(&round, 0.05), true)?;
    push_layer(session, rect, Some(&mask), 1.0)
}

/// A layer of Direct2D that is on until the `Cut` is dropped: what is painted meanwhile is
/// cut to `mask` (None: to nothing) and faded to `opacity` as a whole. `bounds` holds what is
/// painted; both are in the session's units as its transform is now.
pub(super) fn push_layer(
    session: &DrawingSession<'_>,
    bounds: Rect,
    mask: Option<&windows_canvas::Path>,
    opacity: f32,
) -> Result<Cut> {
    let context: b::ID2D1DeviceContext = session.raw().cast()?;
    let geometry = match mask {
        Some(mask) => Some(mask.raw().cast::<b::ID2D1Geometry>()?),
        None => None,
    };
    let params = b::D2D1_LAYER_PARAMETERS1 {
        contentBounds: b::D2D_RECT_F {
            left: bounds.left,
            top: bounds.top,
            right: bounds.right,
            bottom: bounds.bottom,
        },
        geometricMask: ManuallyDrop::new(geometry),
        maskTransform: windows_numerics::Matrix3x2::identity(),
        opacity,
        ..Default::default()
    };
    // SAFETY: inside the session's draw; the layer is popped when the `Cut` is dropped.
    unsafe { context.PushLayer(&params, None::<&b::ID2D1Layer>) };
    drop(ManuallyDrop::into_inner(params.geometricMask));
    Ok(Cut::Round(context))
}

/// The plate of a link under the pointer reaches this far past its text at both sides.
const LINK_PLATE_PAD_X: f32 = 2.0;

/// What the painting of a row of a container has at hand.
struct RowPaint<'a> {
    session: &'a DrawingSession<'a>,
    theme: &'a Theme,
    tt: &'a ToolText,
    px: Px,
    line_h: f32,
    hover: &'a [((usize, usize), f32)],
    pressed: Option<(usize, usize)>,
    halo: Option<&'a ToolHalo>,
    bitmaps: &'a RefCell<crate::bitmaps::BitmapCache>,
    brush: &'a Brush,
}

impl FenceChrome {
    /// A text box in `content`, as the row loop draws one: WinUI's plate with its text or its
    /// hint (the value, the hint and the lines), under the pointer and held as `state` says.
    fn paint_input(
        &self,
        p: &RowPaint<'_>,
        (i, row): (usize, &ScriptRowDraw<'_>),
        (value, hint, lines): (&str, &str, usize),
        (content, sides): (Rect, (f32, f32)),
        state: (f32, bool),
    ) -> Result<()> {
        let box_x = match row.dropdown {
            true => (controls::SELECT_PAD_X * p.tt.k).round(),
            false => (controls::FIELD_PAD_X * p.tt.k).round(),
        };
        // The text's distance from the frame at the left and the right: the box's own, or
        // its style's padding where that is more.
        let (box_l, box_r) = (box_x.max(sides.0), box_x.max(sides.1));
        // One line stands in the middle of its box, several lines under its top padding.
        let text_h = p.line_h * lines.max(1) as f32;
        let box_y = match lines {
            1 => (content.height() - text_h) / 2.0,
            _ => controls::field_size(p.tt.k, text_h, lines, false).1,
        };
        let field = controls::field_plate(row);
        controls::draw_plate(p.session, p.theme, p.px, p.brush, content, field, state)?;
        if row.edit.is_some() && !row.dropdown {
            controls::draw_focus_line(p.session, p.theme, p.px, p.brush, content)?;
        }
        if row.read_only {
        } else if row.dropdown {
            p.brush.set_color(p.theme.text_secondary);
            self.draw_dropdown_chevron(p.session, p.tt, content, p.brush)?;
        } else if row.calendar || row.clock {
            p.brush.set_color(p.theme.text_secondary);
            self.draw_field_glyph(p.session, p.tt, content, p.brush, row.clock)?;
        }
        let (format, _) = self.flex_format(p.tt, row)?;
        // A drop-down's text ends before the column of its glyph, a date's too.
        let chevron = match row.glyph_column() {
            Some(column) => ((column * p.tt.k).round() - box_r).max(0.0),
            None => 0.0,
        };
        let text_w = (content.width() - box_l - box_r - chevron).max(1.0);
        let placeholder = value.is_empty();
        let text = if placeholder { hint } else { value };
        let one_line;
        // A box that is typed in shows its whole line, moved under the caret, not cut.
        let typed = row.edit.as_ref().filter(|_| !row.dropdown);
        let gdi = !(row.dropdown || row.read_only);
        let text = if lines == 1 && typed.is_none() {
            one_line = match gdi {
                true => self.fit_box_line(text, &format, text_w, p.px.scale)?,
                false => self.fit_width(text, &format, text_w),
            };
            one_line.as_str()
        } else {
            text
        };
        let text = if text.is_empty() { " " } else { text };
        let layout = match (typed, gdi) {
            // (One line never goes on under itself.)
            (Some(_), _) | (_, true) if lines == 1 => {
                self.layout_typed(text, &format, box_edit::ONE_LINE, p.px.scale)?
            }
            (None, false) => self.layout_in(text, &format, text_w, f32::MAX)?,
            _ => self.layout_typed(text, &format, text_w, p.px.scale)?,
        };
        let spot = match gdi {
            true => typed_origin(p.px, content.left + box_l, content.top + box_y),
            false => Vector2::new(content.left + box_l, content.top + box_y),
        };
        let _clip = if lines > 1 {
            Some(pecofence_platform::d2d::push_axis_aligned_clip(
                p.session.raw(),
                content.left,
                content.top,
                content.right,
                content.bottom - box_y / 2.0,
            )?)
        } else {
            None
        };
        let color = match (row.color, placeholder) {
            (Some(c), _) => c,
            (None, true) => p.theme.text_secondary,
            (None, false) => p.theme.text_primary,
        };
        if row.blur {
            let reveal = fade_of(p.hover, (i, 0));
            self.draw_text_blurred(p.session, &layout, text, &format, spot, color, reveal)?;
            return Ok(());
        }
        if let Some(edit) = typed {
            // One line shows in the box's whole height, several lines in theirs.
            let room = match lines {
                1 => Rect::from_xywh(spot.x, content.top, text_w, content.height()),
                _ => Rect::from_xywh(spot.x, spot.y, text_w, text_h),
            };
            let rooms = (room, content);
            let looks = (p.theme, p.px);
            return self.paint_edit(p.session, looks, (i, edit), &layout, spot, rooms, color);
        }
        if let (Some(halo), None) = (p.halo, row.color) {
            self.draw_tool_halo(p.session, halo, &layout, text, &format, spot);
        }
        p.brush.set_color(color);
        p.session.draw_text_layout_color(spot, &layout, p.brush);
        Ok(())
    }

    /// A picture in its own ratio, as large as `content` takes, in the middle of it.
    fn paint_picture(p: &RowPaint<'_>, picture: &ScriptImageDraw<'_>, content: Rect) {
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
            (p.bitmaps.borrow_mut()).get_or_upload(p.session, picture.key, picture.image)
        {
            p.session.draw_bitmap(&bitmap, &to, 1.0);
        }
    }

    /// The text of row `i` in `content` (its box is `rect`): a to-do's box, the icon, the text
    /// or its pieces, and a bar under them, as the row loop draws them.
    fn paint_text(
        &self,
        p: &RowPaint<'_>,
        (i, row): (usize, &ScriptRowDraw<'_>),
        (plated, t): (bool, &TextBox),
        (rect, content): (Rect, Rect),
        (todo, pieces): (
            &mut Option<TodoBrushes>,
            Option<(&mut Records, u16, Option<u32>)>,
        ),
        leaves: &mut HashMap<u64, Leaf>,
    ) -> Result<()> {
        let own = (row.style)
            .and_then(|s| css_color(p.theme, s.color.as_deref()?))
            .or(row.color);
        let _clip = if row.style.is_some_and(|s| s.hidden) {
            Some(pecofence_platform::d2d::push_axis_aligned_clip(
                p.session.raw(),
                content.left,
                rect.top,
                content.right,
                rect.bottom,
            )?)
        } else {
            None
        };
        // A to-do's box, then the icon, then the text or its pieces, as the row loop.
        let boxed = if row.todo.is_some() {
            p.tt.todo_room()
        } else {
            0.0
        };
        if let Some(done) = row.todo {
            let boxes = match &todo {
                Some(boxes) => boxes,
                None => todo.insert(TodoBrushes::new(p.session, p.theme)?),
            };
            let spot = (content.left, content.top);
            let state = match row.clickable {
                true => TodoBoxState::of(fade_of(p.hover, (i, 0)), p.pressed == Some((i, 0))),
                false => TodoBoxState::Rest,
            };
            boxes.draw(p.tt, p.session, p.px, spot, p.line_h, done, state);
        }
        if let Some(icon) = t.icon.and_then(|key| leaves.get(&key)) {
            p.brush.set_color(p.theme.text_primary);
            let spot = Vector2::new(content.left + boxed, content.top);
            p.session
                .draw_text_layout_color(spot, &icon.layout, p.brush);
        }
        let x = content.left + t.lead;
        // A text in a colour of its own, or on a plate, keeps it bare: the halo is the
        // fence text's over the glass. A done to-do is grey.
        let bare = p.halo.filter(|_| own.is_none() && !plated);
        let grey = row.todo == Some(true);
        let color = own.unwrap_or(if grey {
            p.theme.text_secondary
        } else {
            p.theme.text_primary
        });
        let reveal = fade_of(p.hover, (i, 0));
        if let Some(leaf) = t.leaf.and_then(|key| leaves.get_mut(&key)) {
            leaf.wrap(t.wrap_w);
            let spot = Vector2::new(x + t.shift, content.top);
            // The ranges of one text with ranges: each piece in a colour of its own has a
            // brush, set on the layout at every painting (the brushes are this session's). A
            // link is in the colour of a link in a note.
            let marks = marks(row, TOOL_TEXT_SIZES[1] * p.tt.k).map_or(Vec::new(), |m| m.1);
            // A link answers the pointer: how far its plate has faded in, and whether it is
            // held. Under the pointer and held its underline is off (the kept layout's, put
            // back when the pointer has left); held, its ink is at 70 %.
            let link = |m: &Mark| m.takes && row.spans.get(m.at).is_some_and(|s| s.href.is_some());
            let pointer = |m: &Mark| {
                let at = (i, row.cells.len() + 1 + m.at);
                (fade_of(p.hover, at), p.pressed == Some(at))
            };
            let on = |m: &&Mark| pointer(m).1 || pointer(m).0 >= 0.5;
            let plain = (marks.iter().filter(|m| link(m) && m.underline).find(on))
                .map(|m| (m.start, m.len));
            if leaf.plain != plain {
                if let Some((start, len)) = leaf.plain {
                    leaf.layout.set_range_underline(start, len);
                }
                if let Some((start, len)) = plain {
                    leaf.layout.clear_range_underline(start, len);
                }
                leaf.plain = plain;
            }
            let mut tints = Vec::new();
            for m in marks.iter().filter(|m| m.tinted) {
                let tint = row.spans.get(m.at).and_then(|s| {
                    (s.style.as_ref())
                        .and_then(|o| css_color(p.theme, o.color.as_deref()?))
                        .or_else(|| plugin_color(p.theme, s.color.as_deref()))
                        .or(s.href.is_some().then(|| p.theme.link_ink()))
                });
                let held = if link(m) && pointer(m).1 { 0.7 } else { 1.0 };
                let tint = with_alpha(tint.unwrap_or(color), held);
                tints.push((m, p.session.create_solid_brush(tint)?));
            }
            if let (Some(halo), false) = (bare, row.blur) {
                // The halo is the fence text's: a piece in a colour of its own has none.
                if !tints.is_empty() {
                    let clear = p.session.create_solid_brush(with_alpha(color, 0.0))?;
                    for (m, _) in &tints {
                        leaf.layout.set_range_brush(m.start, m.len, &clear);
                    }
                }
                // The kept text's own name, and the pieces left out.
                let left_out: Vec<_> = tints.iter().map(|(m, _)| (m.start, m.len)).collect();
                let name = format!("{:?} {left_out:?}", t.leaf);
                self.draw_tool_halo(p.session, halo, &leaf.layout, &name, &p.tt.body, spot);
            }
            for (m, tint) in &tints {
                leaf.layout.set_range_brush(m.start, m.len, tint);
            }
            // A link under the pointer stands on a faint plate, as WinUI's HyperlinkButton
            // (fainter while it is held).
            let light_text = p.theme.text_primary.r > 0.5;
            for m in marks.iter().filter(|m| link(m)) {
                let (hot, held) = pointer(m);
                if hot <= 0.0 && !held {
                    continue;
                }
                let fill = match held {
                    true => look::SUBTLE_FILL_COLOR_TERTIARY.of(light_text),
                    false => look::SUBTLE_FILL_COLOR_SECONDARY.of(light_text),
                };
                p.brush
                    .set_color(with_alpha(fill, if held { 1.0 } else { hot }));
                for r in leaf.layout.range_rects(m.start, m.len) {
                    let on = Rect {
                        left: spot.x + r.left - LINK_PLATE_PAD_X,
                        top: spot.y + r.top,
                        right: spot.x + r.right + LINK_PLATE_PAD_X,
                        bottom: spot.y + r.bottom,
                    };
                    let round = RoundedRect::uniform(on, look::CONTROL_CORNER_RADIUS);
                    p.session.fill_rounded_rect(&round, p.brush);
                }
            }
            if let Some((painted, within, parent)) = pieces {
                for m in marks.iter().filter(|m| m.takes) {
                    for r in leaf.layout.range_rects(m.start, m.len) {
                        let on = Rect {
                            left: spot.x + r.left,
                            top: spot.y + r.top,
                            right: spot.x + r.right,
                            bottom: spot.y + r.bottom,
                        };
                        painted.push(i, Part::Piece(m.at), on, within, parent);
                    }
                }
            }
            if row.blur {
                let (format, _) = self.flex_format(p.tt, row)?;
                self.draw_text_blurred(
                    p.session,
                    &leaf.layout,
                    &t.blurred,
                    &format,
                    spot,
                    color,
                    reveal,
                )?;
            } else {
                p.brush.set_color(color);
                p.session
                    .draw_text_layout_color(spot, &leaf.layout, p.brush);
            }
        } else {
            // Pieces of one line side by side; the one that reaches the edge ends with
            // an ellipsis.
            let (format, dip) = self.flex_format(p.tt, row)?;
            let bold = self.plugin_format(dip, true, false)?;
            let mut sx = x;
            for span in row.spans {
                if sx >= content.right - 1.0 {
                    break;
                }
                let f = if span.bold { &bold } else { &format };
                let shown = self.fit_width(&span.text, f, content.right - sx);
                let l = self.layout_in(&shown, f, f32::MAX, f32::MAX)?;
                let own = plugin_color(p.theme, span.color.as_deref());
                let spot = Vector2::new(sx, content.top);
                if row.blur {
                    let c = own.unwrap_or(color);
                    self.draw_text_blurred(p.session, &l, &shown, f, spot, c, reveal)?;
                } else {
                    if let (Some(halo), None) = (bare, own) {
                        self.draw_tool_halo(p.session, halo, &l, &shown, f, spot);
                    }
                    p.brush.set_color(own.unwrap_or(color));
                    p.session.draw_text_layout_color(spot, &l, p.brush);
                }
                sx += l.metrics().width_including_trailing_whitespace;
            }
        }
        if let Some(done) = row.progress {
            // A thin bar under the text, filled to `done` in the row's colour or the accent.
            let bar_h = (3.0 * p.tt.k).round().max(2.0);
            let bar = |w: f32| {
                let r = Rect::from_xywh(x, content.bottom - bar_h, w, bar_h);
                RoundedRect::uniform(r, bar_h / 2.0)
            };
            let bar_w = (content.right - x).max(1.0);
            let dark = p.theme.text_primary.r > 0.5;
            p.brush.set_color(look::BAR_GROUND.of(dark));
            p.session.fill_rounded_rect(&bar(bar_w), p.brush);
            if done > 0.0 {
                p.brush.set_color(row.color.unwrap_or(p.theme.accent));
                p.session
                    .fill_rounded_rect(&bar((bar_w * done).max(bar_h)), p.brush);
            }
        }
        Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_system_colour_is_drawn_and_a_bars_fill_reads_on_its_ground() {
        let (light, dark) = (Theme::light(), Theme::dark());
        for name in pecofence_core::script_output::SYSTEM_COLORS {
            assert!(
                css_color(&light, name).is_some() && css_alpha(name) > 0.0,
                "{name}"
            );
        }
        // The plate and the accent's fill as measured on the sheets of the review: Fluent
        // light on the Windows 10 kind, glass light, Fluent light, glass dark, Fluent dark.
        let sheets = [
            (&light, 0x51A9EC, 0x005A9E),
            (&light, 0xA9CFE5, 0x0067C0),
            (&light, 0xC0DCEB, 0x0067C0),
            (&dark, 0x091224, 0x4CC2FF),
            (&dark, 0x101828, 0x4CC2FF),
        ];
        for (theme, plate, fill) in sheets {
            let rgb = |c: u32| ColorF::from_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, 0xFF);
            let (plate, ground) = (rgb(plate), css_color(theme, " Scrollbar ").unwrap());
            let mix = |p: f32, g: f32| p + (g - p) * ground.a;
            let (r, g, b) = (
                mix(plate.r, ground.r),
                mix(plate.g, ground.g),
                mix(plate.b, ground.b),
            );
            let reads = crate::theme::contrast(rgb(fill), ColorF::new(r, g, b, 1.0));
            assert!(reads >= 3.0, "{reads} on {plate:?}");
        }
        assert!((css_alpha("Scrollbar") - 41.0 / 255.0).abs() < 0.001);
    }

    #[test]
    fn a_text_is_as_narrow_as_its_widest_piece_that_cannot_break() {
        let _ole = pecofence_platform::com::OleGuard::init().unwrap();
        let chrome = FenceChrome::new().unwrap();
        let body = chrome.tool_text(1).body.clone();
        let mut leaves = HashMap::new();
        // The narrowest and the natural width of a text, and its height on one line.
        let mut sizes = |text: &str| {
            let key = chrome
                .flex_leaf(&mut leaves, text, &body, (0, 1.0), &[])
                .unwrap();
            let leaf = leaves.get_mut(&key).unwrap();
            (leaf.min_w(1.0), leaf.max_w, leaf.line_h)
        };
        // Words: as narrow as the widest word.
        let (min, max, line) = sizes("a wordsworthian piece of text");
        let (_, word, _) = sizes("wordsworthian");
        assert!(
            (min - word).abs() <= 1.0 && max > 1.5 * word,
            "{min} {word} {max}"
        );
        // One piece that cannot break: as narrow as it is wide.
        let (min, max, _) = sizes("unbreakable_token_without_spaces");
        assert!((min - max).abs() <= 1.0, "{min} {max}");
        // Chinese breaks between any two characters.
        let (min, max, _) = sizes("一行比较长的中文，没有空格");
        assert!(min < max / 5.0, "{min} {max}");
        // Wrapped in place to half its width: more lines; back on one line: its line's height.
        let key = chrome.flex_leaf(
            &mut leaves,
            "a wordsworthian piece of text",
            &body,
            (0, 1.0),
            &[],
        );
        let leaf = leaves.get_mut(&key.unwrap()).unwrap();
        let half = leaf.height_at(leaf.max_w / 2.0);
        assert!(
            half >= 2.0 * line - 0.5 && half <= 3.0 * line + 0.5,
            "{half} {line}"
        );
        assert_eq!(leaf.height_at(leaf.max_w), line);
        assert_eq!(leaf.width, whole(leaf.max_w / 2.0));
    }

    #[test]
    fn a_text_with_ranges_is_a_leaf_of_its_own_and_a_piece_on_two_lines_stands_in_two_areas() {
        let _ole = pecofence_platform::com::OleGuard::init().unwrap();
        let chrome = FenceChrome::new().unwrap();
        let body = chrome.tool_text(1).body.clone();
        let mut leaves = HashMap::new();
        let text = "a piece of text that goes on to a second line";
        let mark = Mark {
            start: 2,
            len: 43,
            at: 1,
            bold: Some(true),
            italic: true,
            size: Some(24 * 64),
            underline: true,
            strike: true,
            tinted: false,
            takes: true,
        };
        let mut leaf = |marks: &[Mark]| {
            let key = (chrome.flex_leaf(&mut leaves, text, &body, (0, 1.0), marks)).unwrap();
            (key, leaves[&key].max_w, leaves[&key].line_h)
        };
        // A larger, bold piece makes the text wider and its line taller.
        let (plain, rich) = (leaf(&[]), leaf(&[mark]));
        assert!(plain.0 != rich.0 && rich.1 > 1.3 * plain.1 && rich.2 > 1.3 * plain.2);
        assert_eq!(rich.0, leaf(&[mark]).0);
        // On one line the piece stands in one area, right of the "a " before it; wrapped to
        // half the width in two or more, one under the other.
        let l = leaves.get_mut(&rich.0).unwrap();
        let one = l.layout.range_rects(mark.start, mark.len);
        assert!(one.len() == 1 && one[0].left > 1.0 && one[0].right <= rich.1 + 1.0);
        l.wrap(rich.1 / 2.0);
        let two = l.layout.range_rects(mark.start, mark.len);
        assert!(
            two.len() >= 2 && two[1].top >= two[0].bottom - 0.5,
            "{two:?}"
        );
    }
}
