//! What a light plugin shows (`pf.show(view)`): rows from the top, read from the JSON the
//! plugin passed and cut to PecoFence's limits. All text is plain text. The app turns the rows
//! into script fence rows and draws them.

use pecofence_core::plugins::valid_plain_name;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::hash::{DefaultHasher, Hash, Hasher};

/// At most this many rows; the rest are dropped.
pub const MAX_ROWS: usize = 300;
/// The longest text of a row, span, cell or drawing step (characters); longer text is cut.
const MAX_TEXT: usize = 4096;
/// At most this many spans or cells in a row.
const MAX_PARTS: usize = 64;
/// At most this many values in a chart and steps in a canvas.
const MAX_VALUES: usize = 1000;
/// The regions that scroll by themselves in one view.
pub const MAX_REGIONS: usize = 8;
/// The steps of one canvas that take the pointer by themselves.
const MAX_STEP_IDS: usize = 200;
/// The texts of the paths of one canvas, in bytes.
const MAX_PATH_TEXT: usize = 64 * 1024;
/// The tallest picture, chart or canvas (DIPs).
const MAX_HEIGHT: f32 = 2000.0;
/// A picture may have at most this many pixels on a side, and this many bytes.
pub const MAX_IMAGE_SIDE: u32 = 4096;
pub const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;

/// What a plugin shows: rows from the top.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct View {
    pub rows: Vec<Row>,
    /// The plugin's entries in its fence menu: a click sends `command` {id, via: "menu"}.
    pub menu: Vec<MenuItem>,
    /// What the fence's title row shows in place of its name while the fence is rolled up (a
    /// clock's time, the days to a date): one line of at most [`MAX_CAPTION`] characters.
    pub caption: Option<String>,
    /// Made in a run that the user's action started (a click, a menu entry, a shortcut), or in
    /// place of such a view that had not gone out yet: a box with `autofocus` may open. Set by
    /// the plugin host, never read from the plugin.
    #[serde(skip)]
    pub user: bool,
}

/// The longest `view.caption` (characters); the rest is cut.
pub const MAX_CAPTION: usize = 24;

/// At most this many menu entries, the entries of submenus counted, each of at most this many
/// characters (one line). (8 before PecoFence 0.5.7, which had no submenus.)
pub const MAX_MENU: usize = 64;
const MAX_MENU_TEXT: usize = 40;

/// One entry of `view.menu`: plain text, or a separator line.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct MenuItem {
    pub id: String,
    pub title: String,
    pub checked: bool,
    pub disabled: bool,
    pub separator: bool,
    /// The entries under this one (PecoFence 0.5.7; the word of Electron's menus). The entry
    /// itself needs no `id` then. One level: an entry of a submenu has none of its own.
    pub submenu: Vec<MenuItem>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Row {
    pub text: String,
    /// What shows when `text` is too wide for the fence (a `fit` row).
    pub short: Option<String>,
    /// `small`, `normal`, `large`, `xlarge`, `huge`, or `fit` (scaled with the fence).
    pub size: Option<String>,
    pub bold: bool,
    pub color: Option<String>,
    /// An emoji or a Segoe Fluent Icons character before the text.
    pub icon: Option<String>,
    pub tip: Option<String>,
    /// The row is clickable: `click` and `dblclick` get `{ id }`.
    pub id: Option<String>,
    /// Pieces of one line, each in its own colour and weight (in place of `text`).
    pub spans: Vec<Span>,
    /// The text or picture is blurred until the pointer is on it ([`blur`]).
    #[serde(deserialize_with = "blur")]
    pub blur: bool,
    /// A to-do: its check box, ticked or not (a click sends `change`).
    pub todo: Option<bool>,
    pub separator: bool,
    pub cells: Vec<Cell>,
    /// A picture: the name of a file in the plugin's data folder.
    pub image: Option<String>,
    /// How tall a picture is drawn at most (DIPs).
    pub height: Option<f32>,
    /// 0 to 1: a thin bar under the text.
    pub progress: Option<f32>,
    pub chart: Option<Chart>,
    pub canvas: Option<Canvas>,
    pub input: Option<Input>,
    /// As a script fence's `pane=` and `follow=`: the rows above the first `pane` row stay,
    /// the others scroll; the row after a `follow` row is kept in view.
    pub pane: Option<String>,
    pub follow: Option<String>,
    /// A right-click on the row: these entries in the plugin's part of the fence menu (in place
    /// of `view.menu`); a click sends `command` {id, via: "menu", row: the row's id}.
    pub menu: Vec<MenuItem>,
    /// The row's look under the pointer, or `"event"`: the plugin hears `enter` and `leave`.
    pub hover: Option<Hover>,
    /// The wheel over the row goes to the plugin (`wheel` {id, steps}), the fence does not scroll.
    pub wheel: bool,
    /// What a drag of the row carries out (PecoFence starts it, then sends `dragend`).
    pub drag: Option<Drag>,
    /// HTML's `draggable`: the user may drag the row to another place among the rows beside
    /// it (`reorder` {id, before}). A row needs an `id` for it.
    pub draggable: bool,
    /// A container (the key is there, also with an empty list): its rows, laid out as a CSS
    /// flexbox (PecoFence 0.5.7). `style`: CSS properties in camelCase, on a container and on
    /// a row inside one.
    pub children: Option<Vec<Row>>,
    pub style: Option<Style>,
    /// A top-level container: a number worked out from everything that decides its boxes (the
    /// texts, sizes and styles of all its rows), so the boxes are computed once per content.
    #[serde(skip)]
    pub key: u64,
    /// A top-level container that is not shown, and why (what a row inside it carries that a
    /// container cannot hold yet, or a limit): the fence says so in its place.
    #[serde(skip)]
    pub refused: Option<String>,
}

/// At most this many rows of containers in a view (the containers and the rows in them), and
/// this many levels from a top-level container down.
pub const MAX_NODES: usize = 1000;
pub const MAX_DEPTH: usize = 8;

/// A CSS length: a number or `"12px"` (DIPs), `"1.2rem"` (the fence's text size), `"1.2em"`
/// (the row's font size), `"50%"` (0.5), or `"auto"`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Len {
    #[default]
    Auto,
    Px(f32),
    Rem(f32),
    Em(f32),
    Percent(f32),
}

impl Len {
    fn hash(self, h: &mut impl Hasher) {
        let (tag, v) = match self {
            Len::Auto => (0u8, 0.0),
            Len::Px(v) => (1, v),
            Len::Rem(v) => (2, v),
            Len::Em(v) => (3, v),
            Len::Percent(v) => (4, v),
        };
        h.write_u8(tag);
        h.write_u32(v.to_bits());
    }

    fn read(v: &Value) -> Option<Len> {
        // From 0 to 10,000: a negative length is not read.
        let limit = |n: f32| (n.is_finite() && n >= 0.0).then(|| n.min(10_000.0));
        match v {
            Value::Number(n) => Some(Len::Px(limit(n.as_f64()? as f32)?)),
            Value::String(s) => {
                let s = s.trim().to_ascii_lowercase();
                if s == "auto" {
                    return Some(Len::Auto);
                }
                let at = s
                    .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+'))
                    .unwrap_or(s.len());
                let n = limit(s[..at].parse().ok()?)?;
                match &s[at..] {
                    "" | "px" => Some(Len::Px(n)),
                    "rem" => Some(Len::Rem(n)),
                    "em" => Some(Len::Em(n)),
                    "%" => Some(Len::Percent(n / 100.0)),
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

/// One track of a grid: a length, a share of the room that is left (`fr`), a size taken from
/// what is in it, or `minmax(least, most)`.
#[derive(Clone, Debug, PartialEq)]
pub enum Track {
    Len(Len),
    Fr(f32),
    Auto,
    MinContent,
    MaxContent,
    MinMax(Box<Track>, Box<Track>),
}

/// An entry of a grid's track list: one track, or `repeat(auto-fill, …)`: as many of these
/// tracks as fit. (A `repeat` with a count is written out when it is read.)
#[derive(Clone, Debug, PartialEq)]
pub enum Tracks {
    One(Track),
    AutoFill(Vec<Track>),
}

/// One end of `gridColumn` or `gridRow`: a line (from 1; negative: from the end), `span n`, or
/// left to the grid.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum GridLine {
    #[default]
    Auto,
    Line(i16),
    Span(u16),
}

/// A grid has at most this many tracks a side that its style writes out.
pub const MAX_TRACKS: usize = 64;

/// The parts of a CSS value between the spaces that stand in no parentheses.
fn css_words(text: &str) -> Vec<&str> {
    let (mut out, mut depth, mut from) = (Vec::new(), 0i32, None);
    for (i, c) in text.char_indices() {
        depth += i32::from(c == '(') - i32::from(c == ')');
        match (c.is_whitespace() && depth == 0, from) {
            (true, Some(start)) => {
                out.push(&text[start..i]);
                from = None;
            }
            (false, None) => from = Some(i),
            _ => {}
        }
    }
    out.extend(from.map(|start| &text[start..]));
    out
}

/// One track as CSS writes it: a length of ours (px, rem, em, %), `fr`, `auto`, `min-content`,
/// `max-content`, `minmax(a, b)`.
fn track(word: &str) -> Option<Track> {
    let fr = |w: &str| {
        w.strip_suffix("fr")?
            .parse::<f32>()
            .ok()
            .filter(|f| f.is_finite() && *f >= 0.0)
    };
    if let Some(inner) = word
        .strip_prefix("minmax(")
        .and_then(|w| w.strip_suffix(')'))
    {
        let (least, most) = inner.split_once(',')?;
        let (least, most) = (track(least.trim())?, track(most.trim())?);
        let simple = |t: &Track| !matches!(t, Track::MinMax(..));
        return (simple(&least) && simple(&most) && !matches!(least, Track::Fr(_)))
            .then(|| Track::MinMax(Box::new(least), Box::new(most)));
    }
    Some(match word {
        "auto" => Track::Auto,
        "min-content" => Track::MinContent,
        "max-content" => Track::MaxContent,
        w => match fr(w) {
            Some(f) => Track::Fr(f),
            None => Track::Len(Len::read(&Value::String(w.into())).filter(|l| *l != Len::Auto)?),
        },
    })
}

/// `gridAutoRows` and `gridAutoColumns`: tracks without `repeat`.
fn plain_tracks(value: &Value) -> Option<Vec<Track>> {
    let text = match value {
        Value::Number(n) => format!("{n}px"),
        other => other.as_str()?.trim().to_ascii_lowercase(),
    };
    let tracks = css_words(&text)
        .into_iter()
        .map(track)
        .collect::<Option<Vec<_>>>()?;
    (!tracks.is_empty() && tracks.len() <= MAX_TRACKS).then_some(tracks)
}

/// `gridTemplateColumns` and `gridTemplateRows`: tracks, `repeat(n, …)` (written out) and one
/// `repeat(auto-fill, …)` of tracks with a least size that is a length. At most
/// [`MAX_TRACKS`] tracks. None for named lines, `fit-content()`, `auto-fit` and what else it
/// does not know.
fn track_list(value: &Value) -> Option<Vec<Tracks>> {
    let text = match value {
        Value::Number(n) => format!("{n}px"),
        other => other.as_str()?.trim().to_ascii_lowercase(),
    };
    let mut out = Vec::new();
    for word in css_words(&text) {
        let Some(inner) = word
            .strip_prefix("repeat(")
            .and_then(|w| w.strip_suffix(')'))
        else {
            out.push(Tracks::One(track(word)?));
            continue;
        };
        let (count, tracks) = inner.split_once(',')?;
        let tracks = css_words(tracks.trim())
            .into_iter()
            .map(track)
            .collect::<Option<Vec<_>>>()?;
        match count.trim() {
            "auto-fill" => {
                // As many as fit: each track's least size must say how much room it takes.
                let sized = |t: &Track| match t {
                    Track::Len(_) => true,
                    Track::MinMax(least, _) => matches!(**least, Track::Len(_)),
                    _ => false,
                };
                let first = !out.iter().any(|t| matches!(t, Tracks::AutoFill(_)));
                (first && !tracks.is_empty() && tracks.iter().all(sized)).then_some(())?;
                out.push(Tracks::AutoFill(tracks));
            }
            n => {
                let n = n
                    .parse::<usize>()
                    .ok()
                    .filter(|n| (1..=MAX_TRACKS).contains(n))?;
                (n * tracks.len() <= MAX_TRACKS).then_some(())?;
                (0..n).for_each(|_| out.extend(tracks.iter().cloned().map(Tracks::One)));
            }
        }
    }
    (!out.is_empty() && out.len() <= MAX_TRACKS).then_some(out)
}

/// `gridColumn` and `gridRow`: `2`, `span 2`, `1 / 3`, `2 / span 2`, `auto`.
fn grid_place(value: &Value) -> Option<[GridLine; 2]> {
    let text = match value {
        Value::Number(n) => n.to_string(),
        other => other.as_str()?.trim().to_ascii_lowercase(),
    };
    let end = |part: &str| match part.split_whitespace().collect::<Vec<_>>()[..] {
        ["auto"] => Some(GridLine::Auto),
        ["span", n] => Some(GridLine::Span(
            n.parse().ok().filter(|n| (1..=64).contains(n))?,
        )),
        [n] => Some(GridLine::Line(
            n.parse().ok().filter(|n: &i16| *n != 0 && n.abs() <= 65)?,
        )),
        _ => None,
    };
    match text.split_once('/') {
        Some((start, stop)) => Some([end(start)?, end(stop)?]),
        None => Some([end(&text)?, GridLine::Auto]),
    }
}

/// A row's `style`: the CSS flexbox properties PecoFence knows, by CSS's names in camelCase and
/// with CSS's values. A property or value it does not know is left out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    /// `display: "none"`.
    pub none: bool,
    /// `flexDirection`: 0 row, 1 column, 2 row-reverse, 3 column-reverse.
    pub direction: u8,
    /// `flexWrap`: 0 nowrap, 1 wrap, 2 wrap-reverse.
    pub wrap: u8,
    /// `rowGap` and `columnGap`.
    pub gap: [Len; 2],
    /// `alignItems`, `alignSelf`, `justifyContent`, `alignContent`: 0 not set, 1 flex-start,
    /// 2 flex-end, 3 center, 4 stretch, 5 space-between, 6 space-around, 7 space-evenly.
    pub align_items: u8,
    pub align_self: u8,
    pub justify: u8,
    pub align_content: u8,
    /// Top, right, bottom, left.
    pub padding: [Len; 4],
    pub margin: [Option<Len>; 4],
    pub border: f32,
    pub border_color: Option<String>,
    pub radius: f32,
    pub background: Option<String>,
    /// `backgroundImage`: a CSS gradient (`pecofence_core::script_output::css_gradient`).
    pub background_image: Option<String>,
    pub grow: Option<f32>,
    pub shrink: Option<f32>,
    pub basis: Len,
    pub width: Len,
    pub height: Len,
    pub min_width: Len,
    pub max_width: Len,
    pub min_height: Len,
    pub max_height: Len,
    /// `textAlign`: 0 left, 1 center, 2 right.
    pub text_align: u8,
    pub color: Option<String>,
    pub font_size: Len,
    pub bold: Option<bool>,
    /// `fontStyle`: italic or normal. `textDecoration`: 1 underline, 2 line-through, 3 both,
    /// 0 none.
    pub italic: Option<bool>,
    pub decoration: Option<u8>,
    /// `display: "grid"` (PecoFence 0.5.7): the tracks of `gridTemplateColumns` and
    /// `gridTemplateRows`, of `gridAutoColumns` and `gridAutoRows`, `gridAutoFlow` (0 row,
    /// 1 column, 2 row dense, 3 column dense), a child's `gridColumn` and `gridRow` (start and
    /// end), `justifyItems` and `justifySelf` (as `alignItems`).
    pub grid: bool,
    pub columns: Vec<Tracks>,
    pub rows: Vec<Tracks>,
    pub auto_columns: Vec<Track>,
    pub auto_rows: Vec<Track>,
    pub auto_flow: u8,
    pub grid_column: [GridLine; 2],
    pub grid_row: [GridLine; 2],
    pub justify_items: u8,
    pub justify_self: u8,
    /// `position: "absolute"` with `top`, `right`, `bottom`, `left` (or `inset`): the row is
    /// placed against its container's box and takes no room among the rows.
    pub absolute: bool,
    pub inset: [Option<Len>; 4],
    /// `aspectRatio`: width over height.
    pub aspect: Option<f32>,
    /// `overflow: "hidden"`, `whiteSpace: "nowrap"`, `textOverflow: "ellipsis"`.
    pub hidden: bool,
    /// `overflowY: "auto"` or `"scroll"` on a container (PecoFence 0.5.7): a region that
    /// scrolls by itself. It is `hidden` too. `scroll_x`: `overflowX`, sideways.
    pub scroll: bool,
    pub scroll_x: bool,
    pub nowrap: bool,
    pub ellipsis: bool,
    /// The properties that were not read (a name or a value PecoFence does not know).
    pub unknown: Vec<String>,
}

impl Style {
    /// A region that scrolls by itself, up and down or sideways.
    pub fn region(&self) -> bool {
        self.scroll || self.scroll_x
    }
}

impl<'de> Deserialize<'de> for Style {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let map = serde_json::Map::<String, Value>::deserialize(d)?;
        let mut style = Style::default();
        for (name, value) in &map {
            // Each read alone: what does not read is left out and named, the rest counts. CSS's
            // own dashed names are read too.
            let camel = if name.contains('-') {
                let mut parts = name.split('-');
                let first = parts.next().unwrap_or_default().to_string();
                parts.fold(first, |s, p| {
                    let mut c = p.chars();
                    s + &c
                        .next()
                        .map_or(String::new(), |f| f.to_ascii_uppercase().to_string())
                        + c.as_str()
                })
            } else {
                name.clone()
            };
            if style.set(&camel, value).is_none() {
                style.unknown.push(name.clone());
            }
        }
        Ok(style)
    }
}

/// A colour a style may name: one of [`pecofence_core::script_output::css_rgba`] or a system
/// colour.
fn known_color(value: &Value) -> Option<String> {
    use pecofence_core::script_output::{SYSTEM_COLORS, css_rgba};
    let c = value.as_str()?.trim();
    let known =
        SYSTEM_COLORS.contains(&c.to_ascii_lowercase().as_str()) || css_rgba(c, false).is_some();
    known.then(|| c.to_string())
}

/// The CSS properties a [`Style`] reads, for a checker that names the nearest one.
pub const STYLE_NAMES: &str = "display flexDirection flexWrap gap rowGap columnGap alignItems \
    alignSelf justifyContent alignContent padding paddingTop paddingRight paddingBottom \
    paddingLeft margin marginTop marginRight marginBottom marginLeft border borderWidth \
    borderColor borderStyle borderRadius backgroundColor backgroundImage flex flexGrow \
    flexShrink flexBasis width height minWidth maxWidth minHeight maxHeight textAlign color \
    fontSize fontWeight fontStyle textDecoration overflow overflowX overflowY whiteSpace \
    textOverflow position top right bottom left inset aspectRatio gridTemplateColumns \
    gridTemplateRows gridAutoColumns gridAutoRows gridAutoFlow gridColumn gridRow justifyItems \
    justifySelf";

impl Style {
    /// Sets CSS property `name` from `value`; None for a name or a value it does not know.
    fn set(&mut self, name: &str, value: &Value) -> Option<()> {
        let word = value.as_str().map(|s| s.trim().to_ascii_lowercase());
        let word = word.as_deref();
        let number = || value.as_f64().map(|n| n as f32).filter(|n| n.is_finite());
        let parts = || -> Vec<Value> {
            match value {
                Value::String(s) => s
                    .split_whitespace()
                    .map(|p| Value::String(p.into()))
                    .collect(),
                other => vec![other.clone()],
            }
        };
        let align = |w: Option<&str>| match w? {
            "flex-start" | "start" => Some(1),
            "flex-end" | "end" => Some(2),
            "center" => Some(3),
            "stretch" => Some(4),
            "space-between" => Some(5),
            "space-around" => Some(6),
            "space-evenly" => Some(7),
            "normal" | "auto" => Some(0),
            _ => None,
        };
        let sides = |list: Vec<Value>| -> Option<[Len; 4]> {
            let l: Vec<Len> = list.iter().map(Len::read).collect::<Option<_>>()?;
            match l[..] {
                [a] => Some([a; 4]),
                [a, b] => Some([a, b, a, b]),
                [a, b, c] => Some([a, b, c, b]),
                [a, b, c, d] => Some([a, b, c, d]),
                _ => None,
            }
        };
        match name {
            "display" => {
                (self.none, self.grid) = match word? {
                    "none" => (true, self.grid),
                    "flex" => (false, false),
                    "grid" => (false, true),
                    _ => return None,
                }
            }
            "flexDirection" => {
                self.direction = match word? {
                    "row" => 0,
                    "column" => 1,
                    "row-reverse" => 2,
                    "column-reverse" => 3,
                    _ => return None,
                }
            }
            "flexWrap" => {
                self.wrap = match word? {
                    "nowrap" => 0,
                    "wrap" => 1,
                    "wrap-reverse" => 2,
                    _ => return None,
                }
            }
            "gap" => {
                let l: Vec<Len> = parts().iter().map(Len::read).collect::<Option<_>>()?;
                self.gap = match l[..] {
                    [a] => [a, a],
                    [row, column] => [row, column],
                    _ => return None,
                };
            }
            "rowGap" => self.gap[0] = Len::read(value)?,
            "columnGap" => self.gap[1] = Len::read(value)?,
            "alignItems" => self.align_items = align(word)?,
            "alignSelf" => self.align_self = align(word)?,
            "justifyContent" => self.justify = align(word)?,
            "alignContent" => self.align_content = align(word)?,
            "padding" => self.padding = sides(parts())?,
            "paddingTop" => self.padding[0] = Len::read(value)?,
            "paddingRight" => self.padding[1] = Len::read(value)?,
            "paddingBottom" => self.padding[2] = Len::read(value)?,
            "paddingLeft" => self.padding[3] = Len::read(value)?,
            "margin" => self.margin = sides(parts())?.map(Some),
            "marginTop" => self.margin[0] = Some(Len::read(value)?),
            "marginRight" => self.margin[1] = Some(Len::read(value)?),
            "marginBottom" => self.margin[2] = Some(Len::read(value)?),
            "marginLeft" => self.margin[3] = Some(Len::read(value)?),
            "border" => {
                // "1px solid #ccc": a width, a style, and the rest is the colour.
                let text = value.as_str()?.trim();
                let mut it = text.splitn(3, char::is_whitespace);
                let Some(Len::Px(w)) = Len::read(&Value::String(it.next()?.into())) else {
                    return None;
                };
                self.border = match it.next().map(str::to_ascii_lowercase).as_deref() {
                    Some("none") => 0.0,
                    Some("solid") | None => w,
                    _ => return None,
                };
                self.border_color = match it.next() {
                    Some(c) => Some(known_color(&Value::String(c.into()))?),
                    None => None,
                };
            }
            "borderWidth" => {
                let Len::Px(w) = Len::read(value)? else {
                    return None;
                };
                self.border = w;
            }
            "borderColor" => self.border_color = Some(known_color(value)?),
            "borderStyle" => match word? {
                "solid" => {}
                "none" => self.border = 0.0,
                _ => return None,
            },
            "borderRadius" => {
                let Len::Px(r) = Len::read(value)? else {
                    return None;
                };
                self.radius = r;
            }
            "backgroundColor" => self.background = Some(known_color(value)?),
            "backgroundImage" => {
                let text = value.as_str()?;
                pecofence_core::script_output::css_gradient(text, false)?;
                self.background_image = Some(text.to_string());
            }
            "flex" => match value {
                Value::Number(_) => {
                    (self.grow, self.shrink, self.basis) =
                        (Some(number()?.max(0.0)), Some(1.0), Len::Px(0.0));
                }
                _ => match word? {
                    "none" => {
                        (self.grow, self.shrink, self.basis) = (Some(0.0), Some(0.0), Len::Auto)
                    }
                    "auto" => {
                        (self.grow, self.shrink, self.basis) = (Some(1.0), Some(1.0), Len::Auto)
                    }
                    text => {
                        let p: Vec<&str> = text.split_whitespace().collect();
                        let n =
                            |s: &str| s.parse::<f32>().ok().filter(|n| n.is_finite() && *n >= 0.0);
                        let l = |s: &str| Len::read(&Value::String(s.into()));
                        (self.grow, self.shrink, self.basis) = match p[..] {
                            [g] => (Some(n(g)?), Some(1.0), Len::Px(0.0)),
                            [g, b] => match n(b) {
                                Some(s) => (Some(n(g)?), Some(s), Len::Px(0.0)),
                                None => (Some(n(g)?), Some(1.0), l(b)?),
                            },
                            [g, s, b] => (Some(n(g)?), Some(n(s)?), l(b)?),
                            _ => return None,
                        };
                    }
                },
            },
            "flexGrow" => self.grow = Some(number()?.max(0.0)),
            "flexShrink" => self.shrink = Some(number()?.max(0.0)),
            "flexBasis" => self.basis = Len::read(value)?,
            "width" => self.width = Len::read(value)?,
            "height" => self.height = Len::read(value)?,
            "minWidth" => self.min_width = Len::read(value)?,
            "maxWidth" => self.max_width = Len::read(value)?,
            "minHeight" => self.min_height = Len::read(value)?,
            "maxHeight" => self.max_height = Len::read(value)?,
            "textAlign" => {
                self.text_align = match word? {
                    "left" | "start" => 0,
                    "center" => 1,
                    "right" | "end" => 2,
                    _ => return None,
                }
            }
            "color" => self.color = Some(known_color(value)?),
            "fontSize" => self.font_size = Len::read(value)?,
            "fontWeight" => {
                self.bold = Some(match (word, number()) {
                    (Some("bold"), _) => true,
                    (Some("normal"), _) => false,
                    (_, Some(n)) => n >= 600.0,
                    _ => return None,
                })
            }
            "fontStyle" => {
                self.italic = Some(match word? {
                    "italic" => true,
                    "normal" => false,
                    _ => return None,
                })
            }
            "textDecoration" => {
                let mut lines = 0;
                for w in word?.split_whitespace() {
                    lines |= match w {
                        "none" => 0,
                        "underline" => 1,
                        "line-through" => 2,
                        _ => return None,
                    };
                }
                self.decoration = Some(lines);
            }
            // `auto` and `scroll` make a container a region that scrolls: `overflowY` up and
            // down, `overflowX` sideways, `overflow` both ways.
            axis @ ("overflow" | "overflowY" | "overflowX") => {
                let (hidden, scroll) = match word? {
                    "visible" => (false, false),
                    "hidden" => (true, false),
                    "auto" | "scroll" => (true, true),
                    _ => return None,
                };
                match axis {
                    "overflowX" => (self.scroll_x, self.hidden) = (scroll, self.hidden || hidden),
                    "overflowY" => (self.scroll, self.hidden) = (scroll, hidden || self.scroll_x),
                    _ => (self.scroll, self.scroll_x, self.hidden) = (scroll, scroll, hidden),
                }
            }
            "whiteSpace" => {
                self.nowrap = match word? {
                    "nowrap" => true,
                    "normal" => false,
                    _ => return None,
                }
            }
            "textOverflow" => {
                self.ellipsis = match word? {
                    "ellipsis" => true,
                    "clip" => false,
                    _ => return None,
                }
            }
            // Read, and neither moves anything.
            "position" => match word? {
                "static" | "relative" => self.absolute = false,
                "absolute" => self.absolute = true,
                _ => return None,
            },
            "top" => self.inset[0] = Some(Len::read(value)?),
            "right" => self.inset[1] = Some(Len::read(value)?),
            "bottom" => self.inset[2] = Some(Len::read(value)?),
            "left" => self.inset[3] = Some(Len::read(value)?),
            "inset" => self.inset = sides(parts())?.map(Some),
            "aspectRatio" => {
                // A number, or a width and a height: "16 / 9".
                let ratio = match (number(), word.and_then(|w| w.split_once('/'))) {
                    (Some(n), _) => n,
                    (None, Some((w, h))) => {
                        w.trim().parse::<f32>().ok()? / h.trim().parse::<f32>().ok()?
                    }
                    (None, None) => word?.parse().ok()?,
                };
                self.aspect = Some(ratio).filter(|r| r.is_finite() && *r > 0.0);
                self.aspect?;
            }
            "gridTemplateColumns" => self.columns = track_list(value)?,
            "gridTemplateRows" => self.rows = track_list(value)?,
            "gridAutoColumns" => self.auto_columns = plain_tracks(value)?,
            "gridAutoRows" => self.auto_rows = plain_tracks(value)?,
            "gridAutoFlow" => {
                self.auto_flow = match word? {
                    "row" => 0,
                    "column" => 1,
                    "dense" | "row dense" => 2,
                    "column dense" => 3,
                    _ => return None,
                }
            }
            "gridColumn" => self.grid_column = grid_place(value)?,
            "gridRow" => self.grid_row = grid_place(value)?,
            "justifyItems" => self.justify_items = align(word)?,
            "justifySelf" => self.justify_self = align(word)?,
            _ => return None,
        }
        Some(())
    }

    /// Everything of the style that places a box or sizes a text.
    fn hash(&self, h: &mut impl Hasher) {
        h.write(&[
            u8::from(self.none),
            self.direction,
            self.wrap,
            self.align_items,
            self.align_self,
            self.justify,
            self.align_content,
            self.text_align,
            u8::from(self.hidden) + 2 * u8::from(self.scroll) + 4 * u8::from(self.scroll_x),
            u8::from(self.nowrap),
            match self.bold {
                None => 0,
                Some(false) => 1,
                Some(true) => 2,
            },
            self.italic.map_or(0, |i| 1 + u8::from(i)),
            self.decoration.map_or(0, |d| 1 + d),
        ]);
        let lens = [
            self.basis,
            self.width,
            self.height,
            self.min_width,
            self.max_width,
            self.min_height,
            self.max_height,
            self.font_size,
        ];
        for l in (self.gap.iter()).chain(&self.padding).chain(&lens) {
            l.hash(h);
        }
        for m in self.margin {
            m.unwrap_or(Len::Px(-1.0)).hash(h);
        }
        for n in [Some(self.border), self.grow, self.shrink] {
            h.write_u32(n.unwrap_or(-1.0).to_bits());
        }
        // A grid's tracks and a child's place in them, a row placed by hand, a ratio.
        let grid = (
            &self.columns,
            &self.rows,
            &self.auto_columns,
            &self.auto_rows,
        );
        let place = (self.grid_column, self.grid_row, self.inset, self.aspect);
        let plain = !self.grid && !self.absolute && place == Default::default();
        if !plain {
            let marks = (
                self.grid,
                self.auto_flow,
                self.justify_items,
                self.justify_self,
            );
            format!("{grid:?} {place:?} {marks:?} {}", self.absolute).hash(h);
        }
        // A background decides whether the text has a halo: kept with the boxes.
        self.background.hash(h);
        self.background_image.is_some().hash(h);
    }
}

/// A row's drag: one of a file (a name in the plugin's data folder, or a path in a folder the
/// user picked), a text or an http or https link. The app checks the file and the link.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Drag {
    pub file: Option<String>,
    pub text: Option<String>,
    pub url: Option<String>,
}

/// A row's or a cell's look under the pointer (`{color, text}`), drawn by PecoFence; or, on a
/// row, `"event"`: `enter` and `leave` {row} go to the plugin.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hover {
    pub color: Option<String>,
    pub text: Option<String>,
    pub event: bool,
}

impl<'de> Deserialize<'de> for Hover {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Form {
            Event(String),
            Look {
                #[serde(default)]
                color: Option<String>,
                #[serde(default)]
                text: Option<String>,
            },
        }
        match Form::deserialize(d)? {
            Form::Event(e) if e == "event" => Ok(Hover {
                event: true,
                ..Hover::default()
            }),
            Form::Event(e) => Err(serde::de::Error::custom(format!("hover {e:?}"))),
            Form::Look { color, text } => Ok(Hover {
                color,
                text,
                event: false,
            }),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Span {
    pub text: String,
    pub color: Option<String>,
    pub bold: bool,
    /// The piece takes a click (PecoFence 0.5.7): `id` names it in `click`, `href` is an http
    /// or https address a click opens (a host of `network` or `links`), as an `a` of HTML.
    pub id: Option<String>,
    pub href: Option<String>,
    /// The piece's own `color`, `fontWeight`, `fontSize`, `fontStyle` and `textDecoration`.
    pub style: Option<Style>,
}

impl Span {
    /// It has what a piece gained with PecoFence 0.5.7: its row is one text with ranges.
    pub fn rich(&self) -> bool {
        self.id.is_some() || self.href.is_some() || self.style.is_some()
    }
}

/// One cell of a row of cells: a button (with an `id`), an icon button (`icon`), a check box
/// (`check`), a slider (`slider`, 0 to 1), a picture or text.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Cell {
    pub id: Option<String>,
    pub text: String,
    pub icon: Option<String>,
    pub tip: Option<String>,
    pub color: Option<String>,
    pub bold: bool,
    pub check: Option<bool>,
    /// A button that is on (its plate stays in the accent colour).
    pub checked: bool,
    pub slider: Option<f32>,
    pub image: Option<String>,
    pub height: Option<f32>,
    /// A fixed width in DIPs, and where the text sits in it: `left`, `center`, `right`.
    pub width: Option<f32>,
    pub align: Option<String>,
    pub fill: bool,
    pub under: bool,
    #[serde(deserialize_with = "blur")]
    pub blur: bool,
    pub hover: Option<Hover>,
    pub wheel: bool,
    /// CSS's `appearance`: `"none"` keeps PecoFence's own shape off a cell with an `id` (the
    /// quiet button of a command, the square of a glyph under the pointer). PecoFence 0.5.7.
    pub appearance: Option<String>,
}

/// `blur` may hide a password: anything but `false` (`1`, `"yes"`, `null`) blurs.
fn blur<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(Value::deserialize(d)?.as_bool() != Some(false))
}

pub use crate::chart::Chart;

/// A drawing as wide as the fence and `height` DIPs tall: its steps in order.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Canvas {
    pub height: f32,
    pub draw: Vec<Step>,
    /// What was not read of the steps' groups, for the log.
    #[serde(skip)]
    pub unread: Vec<String>,
}

/// Groups stand in groups this deep.
const MAX_GROUP_DEPTH: usize = 4;
/// A canvas has at most this many groups that clip or fade: each is a layer of Direct2D, about
/// 40 microseconds a frame on a PC without a graphics card (26 to 44 measured). A group past
/// them is drawn without its clip and its fade and is named in the log; the checker warns.
pub const MAX_LAYERS: usize = 8;

/// The steps of a canvas in one row: a group (`g`) stands before the steps it holds, and its
/// `span` says how many those are. A group deeper than four is left out with its steps.
fn flatten(steps: Vec<Step>, level: usize, out: &mut Vec<Step>, unread: &mut Vec<String>) {
    for mut step in steps {
        let Some(inner) = step.g.take() else {
            out.push(step);
            continue;
        };
        if level >= MAX_GROUP_DEPTH {
            unread.push(format!("g (more than {MAX_GROUP_DEPTH} levels of groups)"));
            continue;
        }
        let at = out.len();
        out.push(step);
        flatten(inner, level + 1, out, unread);
        out[at].span = Some(out.len() - at - 1);
    }
}

impl Canvas {
    /// The colours of the steps that the drawing does not read, by their property
    /// (`canvas.color`): such an outline or text is drawn in the fence's text colour, such a
    /// fill not at all. A colour reads as one of `plugin_rgba` or as a CSS gradient; an
    /// outline also as `transparent` or `none` (none shows), a fill as `none`.
    fn unread_colors(&self) -> Vec<String> {
        use pecofence_core::script_output::{css_gradient, plugin_rgba};
        let reads = |c: &str, also: &[&str]| {
            plugin_rgba(c, false).is_some()
                || css_gradient(c, false).is_some()
                || also.iter().any(|a| c.trim().eq_ignore_ascii_case(a))
        };
        let mut names = Vec::new();
        for step in &self.draw {
            let outline = ["transparent", "none"];
            let colors = [
                ("color", &step.color, &outline[..]),
                ("stroke", &step.stroke, &outline[..]),
                ("fill", &step.fill, &["none"][..]),
            ];
            for (name, value, also) in colors {
                let name = format!("canvas.{name}");
                if value.as_deref().is_some_and(|c| !reads(c, also)) && !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        names
    }
}

/// One drawing step, in DIPs from the canvas' top left: `line: [x1, y1, x2, y2]`,
/// `rect: [x, y, w, h]` (`radius`), `circle: [x, y, r]`, `text` at `at: [x, y]` (`size`, `bold`),
/// or `image` (a file in the data folder) at `at: [x, y, w, h]`. `color` draws the outline or
/// the text, `fill` fills a rect or a circle, `width` is the outline's.
///
/// PecoFence 0.5.7, by SVG's names: `path` (its `d`), `polygon` and `polyline` (their points,
/// as a text or as numbers) and `ellipse: [cx, cy, rx, ry]` are filled and have no outline
/// unless `fill` and `stroke` say otherwise (`fillRule`: nonzero or evenodd); `stroke` and
/// `strokeWidth` are `color` and `width` by SVG's names; `strokeLinecap`, `strokeLinejoin`,
/// `strokeDasharray` and `strokeDashoffset` shape an outline; `textAnchor` and
/// `dominantBaseline` say what of a text stands at its point.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Step {
    pub path: Option<String>,
    #[serde(deserialize_with = "numbers")]
    pub polygon: Option<Vec<f32>>,
    #[serde(deserialize_with = "numbers")]
    pub polyline: Option<Vec<f32>>,
    pub ellipse: Option<Vec<f32>>,
    pub stroke: Option<String>,
    pub stroke_width: Option<f32>,
    pub fill_rule: Option<String>,
    pub stroke_linecap: Option<String>,
    pub stroke_linejoin: Option<String>,
    #[serde(deserialize_with = "numbers")]
    pub stroke_dasharray: Option<Vec<f32>>,
    pub stroke_dashoffset: Option<f32>,
    pub text_anchor: Option<String>,
    pub dominant_baseline: Option<String>,
    /// SVG's `transform`: `translate`, `scale`, `rotate` and `matrix`, several in a row.
    pub transform: Option<String>,
    /// A step with an `id` takes the pointer by itself (PecoFence 0.5.7), as an element of an
    /// SVG: a click on it is `click` with its id, and `tip` is its tooltip.
    pub id: Option<String>,
    pub tip: Option<String>,
    /// SVG's `g` (PecoFence 0.5.7): a step that holds steps. Its `transform` turns them all;
    /// `opacity` fades the group as a whole; CSS's `clipPath` (`inset()`, `circle()`,
    /// `path()`) cuts it, measured from the box round what the group holds. When the view is
    /// read the steps of a group stand after it in the canvas' one row of steps, and `span`
    /// says how many they are.
    pub g: Option<Vec<Step>>,
    pub clip_path: Option<String>,
    pub opacity: Option<f32>,
    #[serde(skip)]
    pub span: Option<usize>,
    pub line: Option<Vec<f32>>,
    pub rect: Option<Vec<f32>>,
    pub circle: Option<Vec<f32>>,
    pub text: Option<String>,
    pub image: Option<String>,
    pub at: Vec<f32>,
    pub color: Option<String>,
    pub fill: Option<String>,
    pub width: Option<f32>,
    pub radius: Option<f32>,
    pub size: Option<f32>,
    pub bold: bool,
}

/// Numbers written as an array or as one text, apart by commas or spaces (SVG's `points` and
/// `stroke-dasharray`).
fn numbers<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Vec<f32>>, D::Error> {
    let read: Option<Vec<f32>> = match Value::deserialize(d)? {
        Value::Null => return Ok(None),
        Value::String(text) => (text.split(|c: char| c == ',' || c.is_whitespace()))
            .filter(|part| !part.is_empty())
            .map(|part| part.parse().ok())
            .collect(),
        Value::Array(list) => list.iter().map(|n| Some(n.as_f64()? as f32)).collect(),
        _ => None,
    };
    let finite = read.filter(|list| list.iter().all(|n| n.is_finite()));
    finite
        .map(Some)
        .ok_or_else(|| serde::de::Error::custom("not numbers"))
}

/// `type: "note"`: the fence's note, which PecoFence edits and keeps; `type: "line"`: a one-line
/// box with `value` and a grey `placeholder` while it is empty; `type: "text"`: a box of `lines`
/// lines (2 to 12) that takes at most `max` characters, whose text the plugin keeps.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Input {
    #[serde(rename = "type", alias = "kind")]
    pub kind: String,
    pub id: Option<String>,
    #[serde(deserialize_with = "value_text")]
    pub value: String,
    pub placeholder: String,
    pub lines: usize,
    /// The most a box holds, in UTF-16 units: set from `max` when the view is read.
    #[serde(skip)]
    pub max: Option<usize>,
    /// `type: "select"`: the choices of a drop-down; `value` is the chosen one's.
    pub options: Vec<SelectOption>,
    /// HTML's `autofocus` on a box to type in: it opens when it comes into the view, in a view
    /// that the user's action made.
    pub autofocus: bool,
    /// HTML's `readOnly`: the box shows its value on a fainter plate and does not open.
    #[serde(rename = "readOnly", alias = "readonly")]
    pub read_only: bool,
    /// What a field shows when that is not its value: a date or a time as Windows' region
    /// writes it. The app sets it.
    #[serde(skip)]
    pub region: Option<String>,
    /// PecoFence 0.5.7, HTML's input types `checkbox`, `radio` (`checked`, and `name`: of the
    /// radios of one name one is chosen), `range` and `number` (`min`, `max`, `step`) and
    /// `color` (its value `#rrggbb`). A number may be written as a number or as a text.
    pub checked: bool,
    /// `switch` on a `checkbox` (PecoFence 0.5.7, as WebKit's `<input type="checkbox" switch>`):
    /// it is drawn as a switch and sends what a check box sends. `disabled`: a switch that
    /// takes no click and is drawn pale.
    pub switch: bool,
    pub disabled: bool,
    pub name: Option<String>,
    #[serde(deserialize_with = "number")]
    pub min: Option<f64>,
    #[serde(rename = "max", deserialize_with = "number")]
    pub greatest: Option<f64>,
    #[serde(deserialize_with = "number")]
    pub step: Option<f64>,
}

/// A number written as a number or as a text of one (HTML's attributes are texts).
fn number<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
    let read = match Value::deserialize(d)? {
        Value::Null => return Ok(None),
        Value::Number(n) => n.as_f64(),
        // A day (`min` and `max` of a date) is the number its digits make: 20261224.
        Value::String(text) => (text.trim().parse().ok())
            .or_else(|| date_of(&text).map(|[y, m, d]| day_number(y, m, d))),
        _ => None,
    };
    let finite = read.filter(|n| n.is_finite());
    finite
        .map(Some)
        .ok_or_else(|| serde::de::Error::custom("not a number"))
}

/// HTML's date `YYYY-MM-DD`: its year, month and day when it is a day of the calendar.
pub fn date_of(text: &str) -> Option<[u16; 3]> {
    let digits = |part: &str, len: usize| {
        (part.len() == len && part.bytes().all(|b| b.is_ascii_digit()))
            .then(|| part.parse().ok())?
    };
    let mut parts = text.split('-');
    let (y, m, d): (u16, u16, u16) = (
        digits(parts.next()?, 4)?,
        digits(parts.next()?, 2)?,
        digits(parts.next()?, 2)?,
    );
    let leap = y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
    let days = match m {
        4 | 6 | 9 | 11 => 30,
        2 => 28 + u16::from(leap),
        _ => 31,
    };
    // (Windows' calendar starts in 1601.)
    let real =
        parts.next().is_none() && y >= 1601 && (1..=12).contains(&m) && (1..=days).contains(&d);
    real.then_some([y, m, d])
}

/// A day as one number, and the day of such a number (`min` and `max` of a date).
fn day_number(y: u16, m: u16, d: u16) -> f64 {
    f64::from(u32::from(y) * 10_000 + u32::from(m) * 100 + u32::from(d))
}

pub fn day_of(number: f64) -> Option<[u16; 3]> {
    let n = number as u32;
    date_of(&format!(
        "{:04}-{:02}-{:02}",
        n / 10_000,
        n / 100 % 100,
        n % 100
    ))
}

/// HTML's time `HH:MM` (seconds after it are passed over): its hour and minute.
pub fn time_of(text: &str) -> Option<[u16; 2]> {
    let mut parts = text.split(':');
    let two = |part: Option<&str>, most: u16| {
        let part = part.filter(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_digit()))?;
        part.parse().ok().filter(|n| *n <= most)
    };
    Some([two(parts.next(), 23)?, two(parts.next(), 59)?])
}

/// A number as JavaScript writes it, to six decimal places at most: `40`, `0.5`.
pub fn number_text(n: f64) -> String {
    let rounded = (n * 1e6).round() / 1e6;
    if rounded.fract() == 0.0 && rounded.abs() < 1e15 {
        format!("{}", rounded as i64)
    } else {
        format!("{rounded}")
    }
}

/// An input's value written as a text or as a number: its text.
fn value_text<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    match Value::deserialize(d)? {
        Value::String(text) => Ok(text),
        Value::Number(n) => Ok(n.to_string()),
        Value::Null => Ok(String::new()),
        _ => Err(serde::de::Error::custom("not a text")),
    }
}

/// One choice of a drop-down, as HTML's `option`: its value, the text shown for it (the value
/// when it has none) and whether it can be chosen.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct SelectOption {
    pub value: String,
    pub label: Option<String>,
    pub disabled: bool,
}

/// A drop-down holds at most this many choices, each label at most this many characters.
pub const MAX_OPTIONS: usize = 200;
pub const MAX_OPTION_TEXT: usize = 80;

impl SelectOption {
    pub fn label(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.value)
    }
}

impl Input {
    /// A field PecoFence draws in the row and a click acts on: a box to type in or a drop-down.
    pub fn is_field(&self) -> bool {
        let kind = self.kind.as_str();
        matches!(kind, "line" | "text" | "select" | "number") || self.picked()
    }

    /// HTML's `date` or `time` (PecoFence 0.5.7): a field with Windows' picker, whose value
    /// is `YYYY-MM-DD` (or empty: no date) or `HH:MM`.
    pub fn picked(&self) -> bool {
        matches!(self.kind.as_str(), "date" | "time")
    }

    /// One of HTML's inputs that is drawn as a cell: a check box, a slider, a radio button, a
    /// colour.
    pub fn is_control(&self) -> bool {
        matches!(self.kind.as_str(), "checkbox" | "range" | "radio" | "color")
    }

    /// HTML's `button`, or `submit` (a form's default button, drawn in the accent colour):
    /// its `value` is the text on it and a click is a `click` with its `id`.
    pub fn is_button(&self) -> bool {
        matches!(self.kind.as_str(), "button" | "submit")
    }

    /// A `range`'s or a `number`'s least value, greatest value and step, as HTML's defaults
    /// are: a range runs from 0 to 100, both step by 1.
    pub fn span(&self) -> (f64, f64, f64) {
        let range = self.kind == "range";
        let min = self.min.unwrap_or(if range { 0.0 } else { f64::MIN });
        let max = (self
            .greatest
            .unwrap_or(if range { 100.0 } else { f64::MAX }))
        .max(min);
        (min, max, self.step.filter(|s| *s > 0.0).unwrap_or(1.0))
    }

    /// `value` as a number, and whether it is one inside `min` and `max` and on a `step`.
    pub fn number_of(&self, value: &str) -> (Option<f64>, bool) {
        let (min, max, step) = self.span();
        let Some(n) = value.trim().parse::<f64>().ok().filter(|n| n.is_finite()) else {
            return (None, false);
        };
        let base = if min == f64::MIN { 0.0 } else { min };
        let steps = (n - base) / step;
        (
            Some(n),
            n >= min && n <= max && (steps - steps.round()).abs() < 1e-6,
        )
    }

    /// What the field shows: a box its text, a drop-down the label of the choice whose value it
    /// has (nothing when no choice has it).
    pub fn shown(&self) -> &str {
        match (self.kind.as_str(), &self.region) {
            ("select", _) => {
                (self.options.iter().find(|o| o.value == self.value)).map_or("", |o| o.label())
            }
            (_, Some(region)) => region,
            _ => &self.value,
        }
    }
}

/// The most a multi-line box holds, and what a one-line box holds: UTF-16 units, as the edit
/// control counts them (an emoji takes two). What the box let the user type is kept whole.
pub const MAX_INPUT: usize = 64 * 1024;
pub const MAX_LINE: usize = 4096;

/// `text` cut to at most `max` UTF-16 units, at a character's end.
pub fn cut_input(text: &mut String, max: usize) {
    let mut units = 0;
    let over = text.char_indices().find(|(_, c)| {
        units += c.len_utf16();
        units > max
    });
    if let Some((at, _)) = over {
        text.truncate(at);
    }
}

fn limit_menu(menu: &mut Vec<MenuItem>) {
    limit_entries(menu, &mut { MAX_MENU }, true);
}

/// The entries of one menu that can be shown, while `left` of the menu's [`MAX_MENU`] are left:
/// a separator, an entry with a title and an `id`, or (at the `top`) one with a title and a
/// submenu that has entries.
fn limit_entries(menu: &mut Vec<MenuItem>, left: &mut usize, top: bool) {
    menu.retain_mut(|m| {
        if !top {
            m.submenu.clear();
        }
        limit_entries(&mut m.submenu, left, false);
        let chosen = !m.id.is_empty() || !m.submenu.is_empty();
        let keep = *left > 0 && (m.separator || (chosen && !m.title.trim().is_empty()));
        *left -= usize::from(keep);
        let line = m.title.lines().next().unwrap_or_default();
        m.title = line.chars().take(MAX_MENU_TEXT).collect();
        keep
    });
}

/// `view.caption` as the title row shows it: its first line, trimmed and cut to
/// [`MAX_CAPTION`] characters; None when nothing is left.
fn caption(text: &str) -> Option<String> {
    let line = text.lines().next().unwrap_or_default().trim();
    let line: String = line.chars().take(MAX_CAPTION).collect();
    let line = line.trim_end().to_string();
    (!line.is_empty()).then_some(line)
}

fn cut(text: &mut String) {
    if let Some((at, _)) = text.char_indices().nth(MAX_TEXT) {
        text.truncate(at);
    }
}

fn cut_some(text: &mut Option<String>) {
    if let Some(t) = text {
        cut(t);
    }
}

fn unit(v: Option<f32>) -> Option<f32> {
    v.filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 1.0))
}

fn height(v: Option<f32>) -> Option<f32> {
    v.filter(|v| v.is_finite())
        .map(|v| v.clamp(1.0, MAX_HEIGHT))
}

fn name(n: Option<String>) -> Option<String> {
    n.filter(|n| valid_plain_name(n))
}

/// What a row inside a container, or a container, carries that a container cannot hold yet: the
/// field's name.
fn refused_field(r: &Row) -> Option<&'static str> {
    let note = r.input.as_ref().is_some_and(|i| i.kind == "note");
    // The pointer over a container may tell the plugin (`hover: "event"`); a look under the
    // pointer, and `hover` on a row in a container, are not there yet.
    let hover = (r.hover.as_ref()).is_some_and(|h| !h.event || r.children.is_none());
    [(note, "a note"), (hover, "hover")]
        .iter()
        .find(|(on, _)| *on)
        .map(|(_, name)| *name)
}

impl Row {
    /// What decides the boxes of this row and the rows in it.
    fn hash_layout(&self, h: &mut DefaultHasher) {
        (&self.text, &self.icon, self.bold, &self.size).hash(h);
        (self.todo.is_some(), self.progress.is_some()).hash(h);
        for s in &self.spans {
            (&s.text, s.bold, s.id.is_some() || s.href.is_some()).hash(h);
            if let Some(style) = &s.style {
                h.write_u8(1);
                style.hash(h);
            }
        }
        (&self.image, self.height.map(f32::to_bits)).hash(h);
        let chart = self.chart.as_ref().map(|c| c.height.map(f32::to_bits));
        let canvas = self.canvas.as_ref().map(|c| c.height.to_bits());
        let input = self.input.as_ref().map(|i| (&i.kind, i.lines));
        (chart, canvas, input).hash(h);
        // A row of cells: what decides where each cell stands.
        for c in &self.cells {
            (
                &c.text,
                &c.icon,
                c.bold,
                c.check.is_some(),
                c.slider.is_some(),
            )
                .hash(h);
            (
                &c.image,
                c.height.map(f32::to_bits),
                c.width.map(f32::to_bits),
            )
                .hash(h);
            (c.fill, c.under).hash(h);
        }
        h.write_usize(self.cells.len());
        if let Some(style) = &self.style {
            h.write_u8(1);
            style.hash(h);
        }
        if let Some(children) = &self.children {
            h.write_usize(children.len());
            children.iter().for_each(|c| c.hash_layout(h));
        }
    }

    /// A container, or a row inside one at `level` (a top-level container is level 1), cut to
    /// the limits: `left` rows of containers more in the view. What only places a top-level
    /// row is left out and named in `dropped`. Err: why the top-level container is not shown.
    /// The regions that scroll among a container's rows: only a container is one (also inside
    /// another), and a view has at most [`MAX_REGIONS`]; what is past that is cut where it
    /// overflows and named. A `follow` row keeps the region it stands in at its end; in a
    /// container outside a region it is left out, as before.
    fn regions(&mut self, top: bool, inside: bool, left: &mut usize, dropped: &mut Vec<String>) {
        let mut region = false;
        if let Some(s) = self.style.as_mut().filter(|s| s.region()) {
            region = *left > 0 && self.children.is_some();
            match region {
                true => *left -= 1,
                false => {
                    (s.scroll, s.scroll_x) = (false, false);
                    dropped.push("style.overflow (a container alone scrolls, 8 in a view)".into());
                }
            }
        }
        if !top && !inside && self.follow.take().is_some() {
            dropped.push("follow (inside a container)".into());
        }
        for row in self.children.iter_mut().flatten() {
            row.regions(false, inside || region, left, dropped);
        }
    }

    /// Names the keys of the row's chart that were not read, what was not read of its canvas'
    /// groups, the colours of its drawing's steps that are not read, and what is not read of a
    /// date's or a time's value: a text that is no day is no date, a time's seconds are left out.
    fn chart_unknown(&mut self, dropped: &mut Vec<String>) {
        let unknown = self.chart.iter_mut().flat_map(|c| c.unknown.drain(..));
        dropped.extend(unknown.map(|name| format!("chart.{name}")));
        let unread = self.canvas.iter_mut().flat_map(|c| c.unread.drain(..));
        dropped.extend(unread.map(|name| format!("canvas.draw.{name}")));
        for name in self.canvas.iter().flat_map(Canvas::unread_colors) {
            if !dropped.contains(&name) {
                dropped.push(name);
            }
        }
        let Some(input) = self.input.as_mut().filter(|i| i.picked()) else {
            return;
        };
        let read = match input.kind.as_str() {
            "date" => date_of(&input.value).map(|_| input.value.clone()),
            _ => time_of(&input.value).map(|[h, m]| format!("{h:02}:{m:02}")),
        };
        let read = read.unwrap_or_default();
        if read != input.value && !input.value.is_empty() {
            let what = if read.is_empty() {
                ""
            } else {
                " (its seconds)"
            };
            dropped.push(format!("input.value of a {}{what}", input.kind));
            input.value = read;
        }
    }

    fn nest(
        &mut self,
        level: usize,
        left: &mut usize,
        dropped: &mut Vec<String>,
    ) -> Result<(), String> {
        if *left == 0 {
            return Err(format!("more than {MAX_NODES} rows in containers"));
        }
        *left -= 1;
        if level > MAX_DEPTH {
            return Err(format!("more than {MAX_DEPTH} levels of containers"));
        }
        if let Some(field) = refused_field(self) {
            return Err(format!("{field} inside a container"));
        }
        let mut leave = |on: bool, name: &str| {
            if on {
                dropped.push(format!("{name} (inside a container)"));
            }
        };
        if level > 1 {
            self.limit();
            leave(self.pane.take().is_some(), "pane");
            leave(std::mem::take(&mut self.separator), "separator");
            leave(self.size.as_deref() == Some("fit"), "size \"fit\"");
            self.size = self.size.take().filter(|s| s != "fit");
        }
        if let Some(style) = &mut self.style {
            for name in style.unknown.drain(..) {
                dropped.push(format!("style.{name}"));
            }
        }
        self.chart_unknown(dropped);
        for style in self.spans.iter_mut().filter_map(|s| s.style.as_mut()) {
            for name in style.unknown.drain(..) {
                dropped.push(format!("spans.style.{name}"));
            }
        }
        let width = (self.style.as_ref()).is_some_and(|s| !matches!(s.width, Len::Auto));
        let Some(children) = &mut self.children else {
            // A picture and a drawing have the width their style says.
            return match (self.image.is_some() || self.canvas.is_some(), width) {
                (true, false) => Err("an image or a canvas without style.width".into()),
                _ => Ok(()),
            };
        };
        // A container shows its rows: what it carries of a row's own content is left out.
        let own = !self.text.is_empty()
            || self.icon.is_some()
            || self.image.is_some()
            || self.chart.is_some()
            || self.canvas.is_some()
            || self.input.is_some();
        if own {
            dropped.push("a container's own text, icon, image, chart, canvas or input".into());
            (self.text, self.icon, self.image) = (String::new(), None, None);
            (self.chart, self.canvas, self.input) = (None, None, None);
        }
        // `enter` and `leave` name the container by its id.
        if self.id.is_none() && self.hover.take().is_some() {
            dropped.push("hover \"event\" (the row has no id)".into());
        }
        children
            .iter_mut()
            .try_for_each(|c| c.nest(level + 1, left, dropped))
    }

    fn limit(&mut self) {
        cut(&mut self.text);
        cut_some(&mut self.short);
        cut_some(&mut self.tip);
        self.spans.truncate(MAX_PARTS);
        for s in &mut self.spans {
            cut(&mut s.text);
            cut_some(&mut s.id);
            cut_some(&mut s.href);
        }
        self.cells.truncate(MAX_PARTS);
        for c in &mut self.cells {
            cut(&mut c.text);
            cut_some(&mut c.tip);
            c.slider = unit(c.slider);
            c.image = name(c.image.take());
            c.height = height(c.height);
            c.width = c
                .width
                .filter(|w| w.is_finite())
                .map(|w| w.clamp(0.0, 4096.0));
        }
        self.image = name(self.image.take());
        self.height = height(self.height);
        self.progress = unit(self.progress);
        if let Some(chart) = &mut self.chart {
            chart.values.truncate(MAX_VALUES);
            chart.values.retain(|v| v.is_finite());
            chart.height = height(chart.height);
            if let Some(plot) = &mut chart.plot {
                plot.labels.truncate(MAX_VALUES);
                plot.labels.iter_mut().for_each(cut);
                for set in &mut plot.sets {
                    set.data.truncate(MAX_VALUES);
                    cut_some(&mut set.label);
                }
            }
        }
        if let Some(canvas) = &mut self.canvas {
            canvas.height = height(Some(canvas.height)).unwrap_or(1.0);
            let steps = std::mem::take(&mut canvas.draw);
            flatten(steps, 0, &mut canvas.draw, &mut canvas.unread);
            canvas.draw.truncate(MAX_VALUES);
            let (count, mut layers) = (canvas.draw.len(), 0);
            // The texts of a canvas' paths: 64 KB in all, a path past that is left out; a
            // shape of points has at most 4,096 numbers.
            let mut room = MAX_PATH_TEXT;
            let mut ids = 0;
            for (k, step) in canvas.draw.iter_mut().enumerate() {
                // A group ends with the canvas' steps. Its `clipPath` is one of three shapes,
                // and 8 groups of a canvas clip or fade: the ones after them are drawn whole.
                step.span = step.span.map(|span| span.min(count - k - 1));
                step.opacity = step.opacity.filter(|o| o.is_finite() && *o < 1.0);
                step.opacity = step.opacity.map(|o| o.max(0.0));
                let shape = |c: &String| {
                    ["inset(", "circle(", "path("]
                        .iter()
                        .any(|s| c.trim().starts_with(s))
                };
                if step.clip_path.as_ref().is_some_and(|c| !shape(c)) {
                    canvas.unread.push("clipPath".into());
                    step.clip_path = None;
                }
                let layer =
                    step.span.is_some() && (step.clip_path.is_some() || step.opacity.is_some());
                layers += usize::from(layer);
                if layer && layers > MAX_LAYERS {
                    canvas.unread.push(format!(
                        "g (more than {MAX_LAYERS} groups that clip or fade)"
                    ));
                    (step.clip_path, step.opacity) = (None, None);
                }
                // At most 200 steps of a canvas take the pointer; the ones after them are drawn.
                ids += usize::from(step.id.is_some());
                if ids > MAX_STEP_IDS {
                    step.id = None;
                }
                cut_some(&mut step.tip);
                cut_some(&mut step.text);
                step.image = name(step.image.take());
                step.path = step.path.take().filter(|d| d.len() <= room);
                room -= step.path.as_ref().map_or(0, String::len);
                for points in [&mut step.polygon, &mut step.polyline]
                    .into_iter()
                    .flatten()
                {
                    points.truncate(4096);
                }
                if let Some(dashes) = &mut step.stroke_dasharray {
                    dashes.truncate(16);
                }
            }
        }
        if let Some(input) = &mut self.input {
            cut(&mut input.placeholder);
            // The value as the box would let the user type it (a one-line box always 4096).
            let max = match input.kind.as_str() {
                "text" => {
                    let most = input.greatest.map(|g| g.max(0.0) as usize);
                    most.unwrap_or(MAX_INPUT).clamp(1, MAX_INPUT)
                }
                _ => MAX_LINE,
            };
            if input.kind == "text" {
                input.lines = input.lines.clamp(2, 12);
            }
            input.max = Some(max);
            cut_input(&mut input.value, max);
            input.options.truncate(MAX_OPTIONS);
            for option in &mut input.options {
                cut(&mut option.value);
                if let Some((at, _)) = option.label().char_indices().nth(MAX_OPTION_TEXT) {
                    option.label = Some(option.label()[..at].to_string());
                }
            }
        }
        limit_menu(&mut self.menu);
        if let Some(Drag { text: Some(t), .. }) = &mut self.drag {
            cut_input(t, MAX_INPUT);
        }
        let looks = (self.cells.iter_mut().map(|c| &mut c.hover)).chain([&mut self.hover]);
        for hover in looks.flatten() {
            cut_some(&mut hover.text);
        }
    }
}

/// The view in `json`, cut to the limits above.
pub fn parse(json: &str) -> serde_json::Result<View> {
    read(json).map(|(view, _)| view)
}

/// [`parse`], and the fields left out because they were of the wrong type (`bold`,
/// `cells.id`, ...): the rest of their row, span, cell or drawing step shows. A row that is no
/// object is left out whole.
pub fn read(json: &str) -> serde_json::Result<(View, Vec<String>)> {
    let value: Value = serde_json::from_str(json)?;
    let rows = value.get("rows").and_then(|r| r.as_array());
    let (mut view, mut dropped) = (View::default(), Vec::new());
    let (mut left, mut regions) = (MAX_NODES, MAX_REGIONS);
    for row in rows.into_iter().flatten().take(MAX_ROWS) {
        let row = Row::deserialize(row).ok().or_else(|| {
            let row = without_wrong_fields(row, &mut dropped)?;
            Row::deserialize(&row).ok()
        });
        if let Some(mut row) = row {
            row.limit();
            row.chart_unknown(&mut dropped);
            // A top-level row with a style is a container of that one row, so `style` means
            // the same everywhere; so is one with a piece that takes a click or has a style
            // (one text with ranges is a container's). A row that only the top level has takes
            // no style.
            let rich = row.spans.iter().any(Span::rich);
            if row.children.is_none() && (row.style.is_some() || rich) {
                let own = !row.cells.is_empty()
                    || row.separator
                    || row.size.as_deref() == Some("fit")
                    || row.input.as_ref().is_some_and(|i| i.kind == "note");
                if own && row.style.take().is_some() {
                    dropped
                        .push("style (on a row of cells, a separator, a fit row or a note)".into());
                } else if !own {
                    let (pane, follow) = (row.pane.take(), row.follow.take());
                    let column = Style {
                        direction: 1,
                        ..Style::default()
                    };
                    row = Row {
                        pane,
                        follow,
                        style: Some(column),
                        children: Some(vec![row]),
                        ..Row::default()
                    };
                }
            }
            if row.children.is_some() {
                match row.nest(1, &mut left, &mut dropped) {
                    Ok(()) => {
                        row.regions(true, false, &mut regions, &mut dropped);
                        let mut h = DefaultHasher::new();
                        row.hash_layout(&mut h);
                        row.key = h.finish();
                    }
                    Err(why) => {
                        row.children = Some(Vec::new());
                        row.refused = Some(why);
                    }
                }
            }
            // `enter` and `leave` name the row by its id: a row without one tells nothing.
            if row.id.is_none() && row.hover.as_ref().is_some_and(|h| h.event) {
                row.hover = None;
                dropped.push("hover \"event\" (the row has no id)".into());
            }
            let kinds = row.drag.as_ref().map(|d| {
                [d.file.is_some(), d.text.is_some(), d.url.is_some()]
                    .iter()
                    .filter(|k| **k)
                    .count()
            });
            if kinds.is_some_and(|n| n != 1) {
                row.drag = None;
                dropped.push("drag (one of file, text or url)".into());
            }
            view.rows.push(row);
        }
    }
    let menu = value.get("menu").cloned().unwrap_or_default();
    view.menu = Vec::<MenuItem>::deserialize(menu).unwrap_or_default();
    limit_menu(&mut view.menu);
    match value.get("caption") {
        None | Some(Value::Null) => {}
        Some(Value::String(text)) => view.caption = caption(text),
        Some(_) => dropped.push("caption".into()),
    }
    dropped.sort();
    dropped.dedup();
    Ok((view, dropped))
}

/// `row` (one that does not read) without its fields of the wrong type, in its cells, spans
/// and drawing steps too.
fn without_wrong_fields(row: &Value, dropped: &mut Vec<String>) -> Option<Value> {
    let mut row = row.clone();
    // The rows inside a container, at every depth.
    if let Some(list) = row.get_mut("children").and_then(Value::as_array_mut) {
        *list = (list.iter())
            .filter_map(|c| match Row::deserialize(c) {
                Ok(_) => Some(c.clone()),
                Err(_) => without_wrong_fields(c, dropped),
            })
            .collect();
    }
    if let Some(list) = row.get_mut("cells").and_then(Value::as_array_mut) {
        *list = (list.iter())
            .filter_map(|c| readable::<Cell>(c, "cells.", dropped))
            .collect();
    }
    if let Some(list) = row.get_mut("spans").and_then(Value::as_array_mut) {
        *list = (list.iter())
            .filter_map(|s| readable::<Span>(s, "spans.", dropped))
            .collect();
    }
    let draw = row.get_mut("canvas").and_then(|c| c.get_mut("draw"));
    if let Some(list) = draw.and_then(Value::as_array_mut) {
        *list = (list.iter())
            .filter_map(|s| readable::<Step>(s, "canvas.draw.", dropped))
            .collect();
    }
    readable::<Row>(&row, "", dropped)
}

/// `value` as a `T` reads it: whole when it does, else without the fields that do not read
/// (their names, after `path`, go into `dropped`); None when it is no object.
fn readable<T: DeserializeOwned>(
    value: &Value,
    path: &str,
    dropped: &mut Vec<String>,
) -> Option<Value> {
    if T::deserialize(value).is_ok() {
        return Some(value.clone());
    }
    let Some(fields) = value.as_object() else {
        let part = if path.is_empty() {
            "row"
        } else {
            path.trim_end_matches('.')
        };
        dropped.push(format!("{part} (not an object)"));
        return None;
    };
    let mut kept = serde_json::Map::new();
    for (k, v) in fields {
        let alone = Value::Object([(k.clone(), v.clone())].into_iter().collect());
        if T::deserialize(&alone).is_ok() {
            kept.insert(k.clone(), v.clone());
        } else {
            dropped.push(format!("{path}{k}"));
        }
    }
    Some(Value::Object(kept))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_of_the_styles_list_is_read_with_some_value() {
        let values = "1 auto center row red nowrap bold italic underline ellipsis relative 1fr \
                      flex wrap hidden solid";
        let mut values: Vec<Value> = values.split(' ').map(Value::from).collect();
        values.extend(["1px solid red", "linear-gradient(red, blue)"].map(Value::from));
        values.push(Value::from(1));
        for name in STYLE_NAMES.split_whitespace() {
            let read = |v: &Value| Style::default().set(name, v).is_some();
            assert!(values.iter().any(read), "{name}");
        }
    }

    /// A drawing step's colour that is not read is named for the log by its property, once a
    /// view; `transparent` and `none` are an outline that does not show, a gradient and a
    /// colour with alpha read, and a short opaque form of a fill is not read (as before).
    #[test]
    fn a_canvas_steps_colour_that_is_not_read_is_named() {
        let draw = |steps: &str| {
            let json = format!(r#"{{"rows":[{{"canvas":{{"height":40,"draw":[{steps}]}}}}]}}"#);
            read(&json).unwrap().1
        };
        let fine = r##"{"rect":[0,0,9,9],"fill":"linear-gradient(90deg, #ff0000, #0000ff)","color":"transparent"},
            {"circle":[5,5,3],"stroke":"none","fill":"#ff000080"},{"path":"M0 0 L5 5","stroke":"red","fill":"none"}"##;
        assert_eq!(draw(fine), Vec::<String>::new());
        let bad = r##"{"rect":[0,0,9,9],"color":"bogus"},{"rect":[0,0,9,9],"color":"also bogus"},
            {"circle":[5,5,3],"stroke":"hotpink","fill":"#f00"}"##;
        assert_eq!(draw(bad), ["canvas.color", "canvas.fill", "canvas.stroke"]);
        // Inside a container too.
        let inside = r##"{"rows":[{"children":[{"canvas":{"height":20,"draw":[{"rect":[0,0,5,5],"fill":"transparent"}]},"style":{"width":40}}]}]}"##;
        assert_eq!(read(inside).unwrap().1, ["canvas.fill"]);
    }

    #[test]
    fn every_part_of_a_row_is_read() {
        let view = parse(
            r##"{ "rows": [
            { "text": "12:00", "short": "12", "size": "fit", "bold": true, "color": "#ff0000",
              "icon": "\uE768", "tip": "a tip", "id": "t", "blur": true, "todo": false,
              "progress": 0.5, "pane": "p", "follow": "f" },
            { "spans": [{ "text": "a", "color": "red" }, { "text": "b", "bold": true }] },
            { "cells": [{ "id": "b", "text": "Go", "width": 40, "align": "right", "fill": true },
                        { "id": "c", "check": true, "text": "On", "under": true },
                        { "id": "s", "slider": 0.25 }, { "id": "i", "icon": "\uE768", "checked": true }] },
            { "image": "pic.png", "height": 80, "blur": true },
            { "chart": { "values": [1, 3, 2], "color": "blue", "height": 30 } },
            { "canvas": { "height": 50, "draw": [{ "line": [0, 0, 10, 10], "color": "red", "width": 2 },
               { "rect": [1, 2, 3, 4], "fill": "#00ff00", "radius": 2 }, { "circle": [5, 5, 4] },
               { "text": "hi", "at": [1, 1], "size": 12 }, { "image": "a.png", "at": [0, 0, 8, 8] }] } },
            { "input": { "id": "n", "type": "note" } },
            { "input": { "id": "q", "kind": "line", "value": "v", "placeholder": "Search" } },
            { "separator": true }
        ] }"##,
        )
        .unwrap();
        let r = &view.rows;
        assert_eq!(r.len(), 9);
        assert_eq!(
            (
                r[0].size.as_deref(),
                r[0].short.as_deref(),
                r[0].id.as_deref()
            ),
            (Some("fit"), Some("12"), Some("t"))
        );
        assert!(r[0].bold && r[0].blur && r[0].todo == Some(false));
        assert_eq!(
            (r[0].progress, r[0].pane.as_deref()),
            (Some(0.5), Some("p"))
        );
        assert_eq!(r[1].spans[1].text, "b");
        assert!(r[1].spans[1].bold && r[1].spans[0].color.as_deref() == Some("red"));
        let c = &r[2].cells;
        assert_eq!(
            (c[0].width, c[0].align.as_deref(), c[1].check, c[2].slider),
            (Some(40.0), Some("right"), Some(true), Some(0.25))
        );
        assert!(c[0].fill && c[1].under && c[3].checked && c[3].icon.is_some());
        assert_eq!(
            (r[3].image.as_deref(), r[3].height),
            (Some("pic.png"), Some(80.0))
        );
        assert_eq!(r[4].chart.as_ref().unwrap().values, vec![1.0, 3.0, 2.0]);
        let canvas = r[5].canvas.as_ref().unwrap();
        assert_eq!((canvas.height, canvas.draw.len()), (50.0, 5));
        assert_eq!(canvas.draw[3].text.as_deref(), Some("hi"));
        assert_eq!(r[6].input.as_ref().unwrap().kind, "note");
        let line = r[7].input.as_ref().unwrap();
        assert_eq!(
            (
                line.kind.as_str(),
                line.value.as_str(),
                line.placeholder.as_str()
            ),
            ("line", "v", "Search")
        );
        assert!(r[8].separator);
    }

    #[test]
    fn views_are_cut_to_the_limits() {
        let rows: Vec<String> = (0..400).map(|i| format!(r#"{{"text":"{i}"}}"#)).collect();
        let view = parse(&format!(r#"{{"rows":[{}]}}"#, rows.join(","))).unwrap();
        assert_eq!(
            (view.rows.len(), view.rows[299].text.as_str()),
            (300, "299")
        );
        let long = "字".repeat(5000);
        let values: Vec<String> = (0..1500).map(|i| i.to_string()).collect();
        let json = format!(
            r#"{{"rows":[{{"text":"{long}","progress":3,"height":99999,
                "cells":[{{"slider":-2}},{{"slider":7}}],"chart":{{"values":[{}]}},
                "canvas":{{"height":-5,"draw":[{{"text":"{long}"}}]}}}}]}}"#,
            values.join(",")
        );
        let view = parse(&json).unwrap();
        let r = &view.rows[0];
        assert_eq!(r.text.chars().count(), 4096);
        assert_eq!((r.progress, r.height), (Some(1.0), Some(2000.0)));
        assert_eq!(
            (r.cells[0].slider, r.cells[1].slider),
            (Some(0.0), Some(1.0))
        );
        assert_eq!(r.chart.as_ref().unwrap().values.len(), 1000);
        let canvas = r.canvas.as_ref().unwrap();
        assert_eq!(canvas.height, 1.0);
        assert_eq!(canvas.draw[0].text.as_ref().unwrap().chars().count(), 4096);
        let cells: Vec<String> = (0..100).map(|_| r#"{"text":"x"}"#.to_string()).collect();
        let view = parse(&format!(
            r#"{{"rows":[{{"cells":[{}]}}]}}"#,
            cells.join(",")
        ))
        .unwrap();
        assert_eq!(view.rows[0].cells.len(), 64);
    }

    #[test]
    fn pictures_come_from_the_data_folder_only() {
        for (name, ok) in [
            ("clip-1.png", true),
            ("a_b.v2.jpg", true),
            ("../config.json", false),
            ("C:\\Windows\\a.png", false),
            (".hidden.png", false),
            ("sub/a.png", false),
            ("", false),
            (&"a".repeat(65), false),
            (&"a".repeat(64), true),
        ] {
            assert_eq!(valid_plain_name(name), ok, "{name}");
            let json = format!(
                r#"{{"rows":[{{"image":{0:?},"cells":[{{"image":{0:?}}}],
                    "canvas":{{"height":9,"draw":[{{"image":{0:?}}}]}}}}]}}"#,
                name
            );
            let row = &parse(&json).unwrap().rows[0];
            let kept = name.to_string();
            let expect = ok.then_some(&kept);
            assert_eq!(row.image.as_ref(), expect, "{name}");
            assert_eq!(row.cells[0].image.as_ref(), expect, "{name}");
            assert_eq!(row.canvas.as_ref().unwrap().draw[0].image.as_ref(), expect);
        }
    }

    #[test]
    fn a_field_of_the_wrong_type_is_left_out_and_the_rest_shows() {
        let (view, dropped) = read(
            r#"{"rows":[{"text":"a","id":5,"bold":null,"color":"red"},{"bold":"yes"},7,
                {"text":"c","cells":[{"id":"b","text":"Go","fill":"yes"},{"id":1,"text":"x"},3],
                 "spans":[{"text":"s","bold":1}],"canvas":{"height":9,"draw":[{"line":[0,0,1,1]},{"text":"t","at":"x"}]}}]}"#,
        )
        .unwrap();
        let texts: Vec<&str> = view.rows.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(texts, ["a", "", "c"]);
        let (a, c) = (&view.rows[0], &view.rows[2]);
        assert_eq!(
            (a.id.as_deref(), a.bold, a.color.as_deref()),
            (None, false, Some("red"))
        );
        let cells: Vec<(Option<&str>, &str)> = c
            .cells
            .iter()
            .map(|c| (c.id.as_deref(), c.text.as_str()))
            .collect();
        assert_eq!(cells, [(Some("b"), "Go"), (None, "x")]);
        assert_eq!(c.spans[0].text, "s");
        let draw = &c.canvas.as_ref().unwrap().draw;
        assert_eq!((draw.len(), draw[1].text.as_deref()), (2, Some("t")));
        assert_eq!(
            dropped,
            [
                "bold",
                "canvas.draw.at",
                "cells (not an object)",
                "cells.fill",
                "cells.id",
                "id",
                "row (not an object)",
                "spans.bold"
            ]
        );
        assert!(parse("not json").is_err());
        assert!(parse("{}").unwrap().rows.is_empty());
    }

    /// `view.caption`, the rolled title row's text (feedback #175 for the 时钟 plugin): one
    /// line, trimmed, at most 24 characters; empty or no string is none.
    #[test]
    fn the_caption_is_one_short_line() {
        let shown = |json: &str| read(json).unwrap();
        assert_eq!(
            shown(r#"{"rows":[],"caption":"  9:41 "}"#)
                .0
                .caption
                .as_deref(),
            Some("9:41")
        );
        let long = shown(&format!(
            r#"{{"caption":"{}\nsecond line"}}"#,
            "長".repeat(40)
        ))
        .0;
        assert_eq!(long.caption.unwrap().chars().count(), MAX_CAPTION);
        assert_eq!(shown(r#"{"caption":"   "}"#).0.caption, None);
        assert_eq!(shown(r#"{"caption":null}"#).0.caption, None);
        assert_eq!(shown(r#"{"rows":[{"text":"a"}]}"#).0.caption, None);
        let (view, dropped) = shown(r#"{"rows":[{"text":"a"}],"caption":12}"#);
        assert_eq!((view.caption, view.rows.len()), (None, 1));
        assert_eq!(dropped, vec!["caption".to_string()]);
    }

    #[test]
    fn row_menus_hover_wheel_and_the_text_box_are_read_to_their_limits() {
        let items: Vec<String> = (0..70)
            .map(|i| format!(r#"{{"id":"m{i}","title":"{}"}}"#, "字".repeat(50)))
            .collect();
        let long = "長".repeat(70_000);
        let (view, dropped) = read(&format!(
            r#"{{"rows":[
            {{"id":"r1","menu":[{0},{{"title":"no id"}},{{"separator":true}}],
              "hover":{{"color":"red","text":"Open"}},"wheel":true}},
            {{"id":"r2","hover":"event","cells":[{{"id":"v","wheel":true,"hover":{{"text":"x"}}}}]}},
            {{"text":"a","hover":"wave","menu":3}},
            {{"input":{{"type":"text","id":"t","lines":40,"max":0,"value":"vw"}}}},
            {{"input":{{"type":"text","id":"t","value":"{long}"}}}},
            {{"input":{{"type":"line","max":5,"value":"{long}"}}}},
            {{"hover":"event","text":"no id"}}
        ]}}"#,
            items.join(",")
        ))
        .unwrap();
        let r = &view.rows;
        assert_eq!(r[0].menu.len(), MAX_MENU);
        assert!(r[0].menu.iter().all(|m| m.title.chars().count() == 40));
        let look = r[0].hover.as_ref().unwrap();
        assert_eq!(
            (look.color.as_deref(), look.text.as_deref(), look.event),
            (Some("red"), Some("Open"), false)
        );
        assert!(r[0].wheel && r[1].hover.as_ref().unwrap().event && r[1].cells[0].wheel);
        assert_eq!(
            r[1].cells[0].hover.as_ref().unwrap().text.as_deref(),
            Some("x")
        );
        // A hover of another word and a menu that is no list are left out; the row shows.
        assert_eq!(r[2].text, "a");
        assert!(r[2].hover.is_none() && r[2].menu.is_empty());
        // A row that tells the pointer needs an id; the log says so.
        assert!(r[6].hover.is_none() && r[6].text == "no id");
        assert_eq!(
            dropped,
            ["hover", "hover \"event\" (the row has no id)", "menu"]
        );
        // `max: 0` is one character, and the value is cut by it.
        let small = r[3].input.as_ref().unwrap();
        assert_eq!((small.lines, small.max, &*small.value), (12, Some(1), "v"));
        // 64 K units of a multi-line box, 4096 of a one-line one whatever its `max`.
        let big = r[4].input.as_ref().unwrap();
        let chars = big.value.chars().count();
        assert_eq!((big.lines, big.max, chars), (2, Some(MAX_INPUT), MAX_INPUT));
        let line = r[5].input.as_ref().unwrap();
        assert_eq!(
            (line.max, line.value.chars().count()),
            (Some(MAX_LINE), MAX_LINE)
        );
        let mut text = "ab長c".to_string();
        cut_input(&mut text, 3);
        assert_eq!(text, "ab長");
        // As the edit control counts: an emoji is two units.
        let mut text = "ab😀c".to_string();
        cut_input(&mut text, 3);
        assert_eq!(text, "ab");
    }

    #[test]
    fn a_row_drags_one_thing_out() {
        let long = "長".repeat(70_000);
        let (view, dropped) = read(&format!(
            r#"{{"rows":[
            {{"id":"f","drag":{{"file":"a.png"}}}},
            {{"id":"t","drag":{{"text":"{long}"}}}},
            {{"id":"u","drag":{{"url":"https://example.com/"}}}},
            {{"id":"two","drag":{{"text":"a","url":"https://example.com/"}}}},
            {{"id":"none","drag":{{}}}},
            {{"id":"bad","drag":"a.png"}}
        ]}}"#
        ))
        .unwrap();
        let r = &view.rows;
        assert_eq!(r[0].drag.as_ref().unwrap().file.as_deref(), Some("a.png"));
        let text = r[1].drag.as_ref().unwrap().text.as_ref().unwrap();
        assert_eq!(text.chars().count(), MAX_INPUT);
        assert!(r[2].drag.as_ref().unwrap().url.is_some());
        // Two kinds or none: no drag, the row shows; the log says so.
        assert!(r[3..].iter().all(|r| r.drag.is_none()) && r.len() == 6);
        assert_eq!(dropped, ["drag", "drag (one of file, text or url)"]);
    }

    fn rows(json: &str) -> (Vec<Row>, Vec<String>) {
        let (view, dropped) = read(json).expect("a view");
        (view.rows, dropped)
    }

    #[test]
    fn a_container_and_its_style_are_read() {
        let (r, dropped) = rows(
            r##"{"rows":[{"id":"card","tip":"t","hover":"event","menu":[{"id":"m","title":"M"}],
              "style":{"flexDirection":"Column","flex-wrap":"wrap","gap":"8px 4px","padding":"1 2 3","margin":"auto",
                "border":"1px solid rgba(0, 0, 0, 0.2)","borderRadius":10,"backgroundColor":"ButtonFace",
                "alignItems":"CENTER","justifyContent":"space-between","flex":"1 1 180px","maxWidth":"50%","minWidth":0},
              "children":[
                {"text":"a","style":{"fontSize":"0.85rem","fontWeight":"bold","color":"#1e90ff80","textAlign":"center",
                  "overflow":"hidden","whiteSpace":"nowrap","textOverflow":"ellipsis","width":"1.5em","flex":1}},
                {"style":{"height":1,"backgroundColor":"GrayText"},"children":[]},
                {"text":"b","style":{"flex":"none","display":"none"}}]}]}"##,
        );
        assert_eq!(dropped, Vec::<String>::new());
        let c = &r[0];
        let s = c.style.as_ref().expect("its style");
        assert_eq!(
            (s.direction, s.wrap, s.gap),
            (1, 1, [Len::Px(8.0), Len::Px(4.0)])
        );
        let px = Len::Px;
        assert_eq!(s.padding, [px(1.0), px(2.0), px(3.0), px(2.0)]);
        assert_eq!(s.margin, [Some(Len::Auto); 4]);
        assert_eq!(
            (s.border, s.border_color.as_deref()),
            (1.0, Some("rgba(0, 0, 0, 0.2)"))
        );
        assert_eq!(
            (s.radius, s.background.as_deref()),
            (10.0, Some("ButtonFace"))
        );
        assert_eq!((s.align_items, s.justify), (3, 5));
        assert_eq!(
            (s.grow, s.shrink, s.basis),
            (Some(1.0), Some(1.0), px(180.0))
        );
        assert_eq!((s.max_width, s.min_width), (Len::Percent(0.5), px(0.0)));
        assert!(c.refused.is_none() && c.key != 0 && c.hover.as_ref().is_some_and(|h| h.event));
        let kids = c.children.as_ref().expect("its rows");
        let a = kids[0].style.as_ref().expect("a style");
        assert_eq!(
            (a.font_size, a.bold, a.text_align),
            (Len::Rem(0.85), Some(true), 1)
        );
        assert_eq!(
            (a.hidden, a.nowrap, a.ellipsis, a.width),
            (true, true, true, Len::Em(1.5))
        );
        assert_eq!((a.grow, a.shrink, a.basis), (Some(1.0), Some(1.0), px(0.0)));
        // An empty list is a container too (a rule line).
        assert_eq!(kids[1].children.as_ref().map(Vec::len), Some(0));
        let b = kids[2].style.as_ref().expect("a style");
        assert_eq!(
            (b.grow, b.shrink, b.basis, b.none),
            (Some(0.0), Some(0.0), Len::Auto, true)
        );
    }

    #[test]
    fn what_a_style_does_not_know_is_left_out_and_named() {
        let (r, dropped) = rows(
            r##"{"rows":[{"style":{"gap":-4,"color":"teal","position":"fixed","zIndex":2,"width":"3vw","flexWrap":"wrap"},
              "children":[{"text":"a","pane":"p","follow":"f","separator":true,"size":"fit","style":{"overflow":"clip"}}]}]}"##,
        );
        let names = [
            "follow (inside a container)",
            "pane (inside a container)",
            "separator (inside a container)",
            "size \"fit\" (inside a container)",
            "style.color",
            "style.gap",
            "style.overflow",
            "style.position",
            "style.width",
            "style.zIndex",
        ];
        assert_eq!(dropped, names);
        let s = r[0].style.as_ref().expect("its style");
        assert_eq!((s.wrap, s.gap, s.width), (1, [Len::Auto; 2], Len::Auto));
        let kid = &r[0].children.as_ref().expect("its rows")[0];
        assert!(kid.pane.is_none() && kid.follow.is_none() && !kid.separator && kid.size.is_none());
        assert_eq!(kid.text, "a");
    }

    #[test]
    fn a_row_a_container_cannot_hold_refuses_it_and_the_rest_shows() {
        for (field, name) in [
            (r#""input":{"type":"note"}"#, "a note"),
            (r#""hover":{"color":"red"}"#, "hover"),
            (r#""id":"x","hover":"event""#, "hover"),
        ] {
            let json = format!(
                r#"{{"rows":[{{"text":"before"}},{{"children":[{{"children":[{{"text":"deep",{field}}}]}}]}},{{"text":"after"}}]}}"#
            );
            let (r, _) = rows(&json);
            assert_eq!(
                r[1].refused,
                Some(format!("{name} inside a container")),
                "{field}"
            );
            assert_eq!(r[1].children.as_ref().map(Vec::len), Some(0));
            assert_eq!(
                (r[0].text.as_str(), r[2].text.as_str()),
                ("before", "after")
            );
        }
        // A text in a container may be blurred, a to-do, have a bar under it or be pieces.
        let (r, dropped) = rows(
            r#"{"rows":[{"children":[{"text":"a","blur":true,"id":"t","todo":false,"progress":0.5},{"spans":[{"text":"s","bold":true}]}]}]}"#,
        );
        let kids = r[0].children.as_ref().expect("its rows");
        assert!(r[0].refused.is_none() && dropped.is_empty());
        assert!(kids[0].blur && kids[0].todo == Some(false) && kids[0].progress == Some(0.5));
        assert_eq!(kids[1].spans.len(), 1);
        // A row of cells, the wheel and a drag out are read in a container, and on one.
        let (r, dropped) = rows(
            r#"{"rows":[{"wheel":true,"id":"card","children":[
                {"cells":[{"text":"Mute","id":"mute"},{"slider":0.4,"id":"vol","wheel":true}]},
                {"text":"5","id":"n","wheel":true},{"text":"a file","drag":{"text":"t"}}]}]}"#,
        );
        let kids = r[0].children.as_ref().expect("its rows");
        assert!(
            r[0].refused.is_none() && r[0].wheel && dropped.is_empty(),
            "{dropped:?}"
        );
        assert!(
            kids[0].cells.len() == 2 && kids[0].cells[1].wheel && kids[0].cells[1].slider.is_some()
        );
        assert!(kids[1].wheel && kids[2].drag.is_some());
        // A picture and a drawing have the width their style says.
        let (r, _) = rows(
            r#"{"rows":[{"children":[{"image":"a.png"}]},{"children":[{"canvas":{"height":20},"style":{"width":46}}]}]}"#,
        );
        assert_eq!(
            r[0].refused.as_deref(),
            Some("an image or a canvas without style.width")
        );
        assert!(r[1].refused.is_none());
    }

    #[test]
    fn containers_are_cut_to_a_thousand_rows_and_eight_levels() {
        let leaves = |n: usize| vec![r#"{"text":"x"}"#; n].join(",");
        // The container and 999 rows in it: the 1,000th row of containers.
        let (r, _) = rows(&format!(r#"{{"rows":[{{"children":[{}]}}]}}"#, leaves(999)));
        assert_eq!(
            (
                r[0].refused.as_deref(),
                r[0].children.as_ref().map(Vec::len)
            ),
            (None, Some(999))
        );
        // The 1,001st, in a second container: that one is refused, the first one shows.
        let (r, _) = rows(&format!(
            r#"{{"rows":[{{"children":[{}]}},{{"children":[{{"text":"x"}}]}},{{"text":"plain"}}]}}"#,
            leaves(998)
        ));
        assert_eq!(r[0].refused, None);
        assert_eq!(
            r[1].refused.as_deref(),
            Some("more than 1000 rows in containers")
        );
        assert_eq!(r[2].text, "plain");
        let nested = |levels: usize| {
            format!(
                r#"{{"rows":[{}{{"text":"x"}}{}]}}"#,
                r#"{"children":["#.repeat(levels - 1),
                "]}".repeat(levels - 1)
            )
        };
        assert_eq!(rows(&nested(8)).0[0].refused, None);
        let nine = rows(&nested(9)).0;
        assert_eq!(
            nine[0].refused.as_deref(),
            Some("more than 8 levels of containers")
        );
    }

    #[test]
    fn a_wrong_field_deep_in_a_container_is_left_out_and_its_siblings_show() {
        let (r, dropped) = rows(
            r#"{"rows":[{"children":[{"text":"a"},{"children":[{"text":"b","bold":"yes","style":7},17,{"text":"c"}]},{"text":"d"}]}]}"#,
        );
        assert_eq!(dropped, ["bold", "row (not an object)", "style"]);
        let kids = r[0].children.as_ref().expect("its rows");
        let inner = kids[1].children.as_ref().expect("the inner rows");
        let texts: Vec<&str> = inner.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(texts, ["b", "c"]);
        assert_eq!((kids[0].text.as_str(), kids[2].text.as_str()), ("a", "d"));
        assert!(r[0].refused.is_none());
    }

    #[test]
    fn a_top_level_row_with_a_style_is_a_container_of_itself() {
        let (r, dropped) = rows(
            r#"{"rows":[{"text":"a","id":"x","pane":"p","style":{"textAlign":"center"}},
              {"cells":[{"text":"b"}],"style":{"padding":4}},{"text":"plain"}]}"#,
        );
        assert_eq!(
            dropped,
            ["style (on a row of cells, a separator, a fit row or a note)"]
        );
        let kids = r[0].children.as_ref().expect("a container");
        assert_eq!(
            (
                r[0].pane.as_deref(),
                r[0].style.as_ref().map(|s| s.direction)
            ),
            (Some("p"), Some(1))
        );
        assert_eq!(
            (
                kids[0].text.as_str(),
                kids[0].id.as_deref(),
                kids[0].pane.as_deref()
            ),
            ("a", Some("x"), None)
        );
        assert_eq!(kids[0].style.as_ref().map(|s| s.text_align), Some(1));
        assert!(r[1].children.is_none() && r[1].style.is_none() && r[1].cells.len() == 1);
        assert!(r[2].children.is_none() && r[2].key == 0);
    }

    #[test]
    fn regions_that_scroll_are_containers_also_inside_one_another_and_eight_in_a_view() {
        let region = |inner: &str| {
            format!(r#"{{"style":{{"height":40,"overflowY":"auto"}},"children":[{inner}]}}"#)
        };
        let nine: Vec<String> = (0..9).map(|_| region(r#"{"text":"a"}"#)).collect();
        let (r, dropped) = rows(&format!(
            r#"{{"rows":[{{"style":{{"flexDirection":"column"}},"children":[{},
              {{"text":"no container","style":{{"overflow":"scroll"}}}},{{"text":"b","follow":"x"}}]}},
              {{"children":[{}]}},{{"children":[{{"style":{{"overflow":"hidden","overflowX":"auto"}},"children":[]}}]}}]}}"#,
            region(&format!(
                r#"{{"text":"kept","follow":"log"}},{}"#,
                region(r#"{"text":"inner"}"#)
            )),
            nine.join(",")
        ));
        let scrolls = |row: &Row| row.style.as_ref().is_some_and(|s| s.scroll);
        let sideways = |row: &Row| row.style.as_ref().is_some_and(|s| s.scroll_x);
        let kids = |row: &Row| row.children.clone().unwrap_or_default();
        // A region; a followed row in it is kept; a region in it is one too; a text that
        // says so is cut where it overflows, and named; a followed row outside a region is
        // left out.
        let first = &kids(&r[0])[0];
        assert!(scrolls(first) && kids(first)[0].follow.is_some());
        let inner = &kids(first)[1];
        assert!(scrolls(inner) && !sideways(inner));
        let text = &kids(&r[0])[1];
        assert!(!scrolls(text) && !sideways(text) && text.style.as_ref().is_some_and(|s| s.hidden));
        assert!(kids(&r[0])[2].follow.is_none());
        // Eight regions in a view: the two above and six of these nine.
        assert_eq!(kids(&r[1]).iter().filter(|k| scrolls(k)).count(), 6);
        // The ninth region of the view, one that would scroll sideways: cut, as the others
        // past the eighth.
        let last = &kids(&r[2])[0];
        assert!(!sideways(last) && !scrolls(last) && last.style.as_ref().is_some_and(|s| s.hidden));
        assert_eq!(
            dropped,
            [
                "follow (inside a container)",
                "style.overflow (a container alone scrolls, 8 in a view)"
            ]
        );
        // `overflowX` scrolls sideways, `overflow` both ways, and a later `overflowY` keeps
        // what `overflowX` said.
        let (r, _) = rows(
            r#"{"rows":[{"style":{"overflowX":"auto"},"children":[]},
                {"style":{"overflow":"auto"},"children":[]},
                {"style":{"overflowX":"scroll","overflowY":"visible"},"children":[]},
                {"style":{"overflow":"auto","overflowX":"hidden"},"children":[]}]}"#,
        );
        let ways = |i: usize| {
            let s = r[i].style.as_ref().unwrap();
            (s.scroll_x, s.scroll, s.hidden)
        };
        assert_eq!(ways(0), (true, false, true));
        assert_eq!(ways(1), (true, true, true));
        assert_eq!(ways(2), (true, false, true));
        assert_eq!(ways(3), (false, true, true));
    }

    #[test]
    fn a_grid_a_row_placed_by_hand_and_a_ratio_are_read() {
        let style = |json: &str| -> (Style, Vec<String>) {
            let (r, dropped) = rows(&format!(r#"{{"rows":[{{"style":{json},"children":[]}}]}}"#));
            (r[0].style.clone().expect("a style"), dropped)
        };
        let one = |t: Track| Tracks::One(t);
        let (s, dropped) = style(
            r#"{"display":"grid","gridTemplateColumns":"repeat(2, 1fr) 40px minmax(2rem, 1fr) auto",
               "gridTemplateRows":"min-content max-content 50%","gridAutoRows":"minmax(20px, auto)",
               "gridAutoFlow":"column dense","justifyItems":"center","gap":2}"#,
        );
        assert!(s.grid && dropped.is_empty(), "{dropped:?}");
        let fr = || Track::Fr(1.0);
        let least = Track::MinMax(Box::new(Track::Len(Len::Rem(2.0))), Box::new(fr()));
        assert_eq!(
            s.columns,
            [
                one(fr()),
                one(fr()),
                one(Track::Len(Len::Px(40.0))),
                one(least),
                one(Track::Auto)
            ]
        );
        assert_eq!(
            s.rows,
            [
                one(Track::MinContent),
                one(Track::MaxContent),
                one(Track::Len(Len::Percent(0.5)))
            ]
        );
        let auto = Track::MinMax(Box::new(Track::Len(Len::Px(20.0))), Box::new(Track::Auto));
        assert_eq!(
            (s.auto_rows, s.auto_flow, s.justify_items),
            (vec![auto], 3, 3)
        );
        // As many as fit: of tracks whose least size is a length.
        let (s, _) = style(
            r#"{"display":"grid","gridTemplateColumns":"repeat(auto-fill, minmax(120px, 1fr))"}"#,
        );
        assert!(matches!(&s.columns[..], [Tracks::AutoFill(t)] if t.len() == 1));
        // A child's place, a row placed by hand, a ratio.
        let (s, dropped) = style(
            r#"{"gridColumn":"2 / span 2","gridRow":3,"justifySelf":"end","position":"absolute","top":0,
               "right":"1rem","aspectRatio":"16 / 9"}"#,
        );
        assert!(dropped.is_empty(), "{dropped:?}");
        assert_eq!(s.grid_column, [GridLine::Line(2), GridLine::Span(2)]);
        assert_eq!(s.grid_row, [GridLine::Line(3), GridLine::Auto]);
        assert_eq!((s.justify_self, s.absolute), (2, true));
        assert_eq!(
            s.inset,
            [Some(Len::Px(0.0)), Some(Len::Rem(1.0)), None, None]
        );
        assert!((s.aspect.unwrap() - 16.0 / 9.0).abs() < 1e-5);
        let (s, _) = style(r#"{"inset":"1px 2px","aspectRatio":1.5}"#);
        assert_eq!(
            s.inset.map(|l| l.unwrap()),
            [Len::Px(1.0), Len::Px(2.0), Len::Px(1.0), Len::Px(2.0)]
        );
        assert_eq!(s.aspect, Some(1.5));
        // Not read, and named: 65 tracks, named lines, fit-content(), auto-fit, auto-fill of
        // tracks without a size, a line 0, a ratio of 0.
        for (name, value) in [
            ("gridTemplateColumns", "repeat(65, 1fr)"),
            ("gridTemplateColumns", "[start] 1fr [end]"),
            ("gridTemplateColumns", "fit-content(100px)"),
            ("gridTemplateColumns", "repeat(auto-fit, 100px)"),
            ("gridTemplateColumns", "repeat(auto-fill, 1fr)"),
            ("gridTemplateRows", "minmax(1fr, 10px)"),
            ("gridColumn", "0"),
            ("gridRow", "a / b"),
            ("aspectRatio", "0"),
            ("gridAutoFlow", "diagonal"),
        ] {
            let (_, dropped) = style(&format!(r#"{{"{name}":"{value}"}}"#));
            assert_eq!(dropped, [format!("style.{name}")], "{value}");
        }
        // The key of the boxes follows the tracks and a child's place.
        let key = |inner: &str| {
            rows(&format!(
                r#"{{"rows":[{{"style":{inner},"children":[{{"text":"a"}}]}}]}}"#
            ))
            .0[0]
                .key
        };
        let base = key(r#"{"display":"grid","gridTemplateColumns":"1fr 1fr"}"#);
        assert_ne!(
            base,
            key(r#"{"display":"grid","gridTemplateColumns":"1fr 2fr"}"#)
        );
        assert_ne!(base, key(r#"{"gridTemplateColumns":"1fr 1fr"}"#));
    }

    #[test]
    fn a_menu_has_submenus_of_one_level_and_64_entries_in_all() {
        let many: Vec<String> = (0..70)
            .map(|i| format!(r#"{{"id":"e{i}","title":"E{i}"}}"#))
            .collect();
        let view = parse(&format!(
            r#"{{"rows":[],"menu":[{{"title":"Sort by","submenu":[{{"id":"name","title":"Name","checked":true}},
              {{"separator":true}},{{"id":"date","title":"Date","submenu":[{{"id":"deep","title":"Deep"}}]}},{{"title":"no id"}}]}},
              {{"title":"Empty","submenu":[]}},{{"id":"plain","title":"Plain"}},{many}]}}"#,
            many = many.join(",")
        ))
        .unwrap();
        let sort = &view.menu[0];
        assert_eq!(
            (sort.title.as_str(), sort.id.as_str(), sort.submenu.len()),
            ("Sort by", "", 3)
        );
        assert!(sort.submenu[0].checked && sort.submenu[1].separator);
        // A submenu's entry has no submenu of its own; one without an id is left out, and so
        // is an entry without an id whose submenu is empty.
        assert!(sort.submenu[2].id == "date" && sort.submenu[2].submenu.is_empty());
        assert_eq!(view.menu[1].id, "plain");
        // 64 in all: the submenu's three, its own entry, "plain" and 59 of the 70.
        let all: usize = view.menu.iter().map(|m| 1 + m.submenu.len()).sum();
        assert_eq!((all, view.menu.len()), (MAX_MENU, 61));
        assert_eq!(view.menu[60].id, "e58");
    }

    /// SVG's groups in a canvas (PecoFence 0.5.7): a group stands before the steps it holds,
    /// four levels deep, with a `clipPath` of one of three shapes; 8 groups clip or fade.
    #[test]
    fn a_canvas_group_stands_before_its_steps_and_is_held_to_its_limits() {
        let (r, dropped) = rows(
            r##"{"rows":[{"canvas":{"height":50,"draw":[
              {"rect":[0,0,5,5]},
              {"g":[{"circle":[1,1,1],"id":"a"},{"g":[{"line":[0,0,1,1]}],"opacity":0.5},{"text":"t"}],
               "transform":"translate(5 5)","clipPath":"circle(20px at 30px 30px)","opacity":2},
              {"g":[],"clipPath":"ellipse(1px 2px)"},
              {"g":[{"g":[{"g":[{"g":[{"g":[{"rect":[0,0,1,1]}]}]}]}]}]},
              {"rect":[9,9,1,1]}]}}]}"##,
        );
        assert_eq!(
            dropped,
            [
                "canvas.draw.clipPath",
                "canvas.draw.g (more than 4 levels of groups)"
            ]
        );
        let draw = &r[0].canvas.as_ref().unwrap().draw;
        let spans: Vec<Option<usize>> = draw.iter().map(|s| s.span).collect();
        let (g, no) = (Some, None);
        assert_eq!(
            spans,
            [no, g(4), no, g(1), no, no, g(0), g(3), g(2), g(1), g(0), no]
        );
        assert!(draw.iter().all(|s| s.g.is_none()));
        assert_eq!(draw[2].id.as_deref(), Some("a"));
        // An opacity of 1 or more is none; a shape that is not read is no clip.
        assert_eq!((draw[1].opacity, draw[3].opacity), (None, Some(0.5)));
        assert!(draw[1].clip_path.is_some() && draw[6].clip_path.is_none());
        assert_eq!(draw[1].transform.as_deref(), Some("translate(5 5)"));
        // The ninth group that fades is drawn whole.
        let faded = r#"{"g":[{"rect":[0,0,1,1]}],"opacity":0.5}"#;
        let many = [faded; 10].join(",");
        let (r, dropped) = rows(&format!(
            r#"{{"rows":[{{"canvas":{{"height":50,"draw":[{many}]}}}}]}}"#
        ));
        assert_eq!(
            dropped,
            ["canvas.draw.g (more than 8 groups that clip or fade)"]
        );
        let draw = &r[0].canvas.as_ref().unwrap().draw;
        let fades = draw.iter().filter(|s| s.opacity.is_some()).count();
        assert_eq!((draw.len(), fades), (20, 8));
        // A group that the limit of 1,000 steps cuts ends with the steps.
        let squares = vec![r#"{"rect":[0,0,1,1]}"#; 1200].join(",");
        let (r, _) = rows(&format!(
            r#"{{"rows":[{{"canvas":{{"height":50,"draw":[{{"g":[{squares}]}}]}}}}]}}"#
        ));
        let draw = &r[0].canvas.as_ref().unwrap().draw;
        assert_eq!((draw.len(), draw[0].span), (1000, Some(999)));
    }

    /// HTML's `date` and `time` (PecoFence 0.5.7): a date's value is a day of the calendar
    /// or empty, its `min` and `max` are days, a time's seconds are left out and named.
    #[test]
    fn a_date_and_a_time_are_read_as_html_writes_them() {
        let (r, dropped) = rows(
            r#"{"rows":[
              {"input":{"type":"date","id":"due","value":"2026-12-24","min":"2026-01-01","max":"2026-12-31"}},
              {"input":{"type":"time","id":"at","value":"09:30:15"}},
              {"input":{"type":"date","id":"bad","value":"2026-02-30"}},
              {"input":{"type":"date","id":"none","value":""}},
              {"children":[{"input":{"type":"time","id":"in","value":"7:05"}}]},
              {"input":{"type":"time","id":"late","value":"23:59"}}]}"#,
        );
        assert_eq!(
            dropped,
            [
                "input.value of a date",
                "input.value of a time",
                "input.value of a time (its seconds)"
            ]
        );
        let input = |i: usize| r[i].input.as_ref().expect("an input");
        assert!(input(0).is_field() && input(0).picked() && !input(0).is_control());
        assert_eq!(input(0).value, "2026-12-24");
        assert_eq!(
            (input(0).min, input(0).greatest),
            (Some(20260101.0), Some(20261231.0))
        );
        assert_eq!(input(0).min.and_then(day_of), Some([2026, 1, 1]));
        assert_eq!(
            (input(1).value.as_str(), input(2).value.as_str()),
            ("09:30", "")
        );
        assert_eq!(
            (input(3).value.as_str(), input(5).value.as_str()),
            ("", "23:59")
        );
        let inside = r[4].children.as_ref().unwrap()[0].input.as_ref().unwrap();
        assert_eq!(inside.value, "");
        // What a date and a time are.
        assert_eq!(date_of("2024-02-29"), Some([2024, 2, 29]));
        for no in [
            "2026-02-29",
            "2026-13-01",
            "2026-00-10",
            "26-01-01",
            "2026-1-1",
            "1600-01-01",
            "2026-12-24T10:00",
            "",
        ] {
            assert_eq!(date_of(no), None, "{no}");
        }
        assert_eq!(
            (time_of("00:00"), time_of("23:59:59")),
            (Some([0, 0]), Some([23, 59]))
        );
        for no in ["24:00", "12:60", "9:30", "12", "ab:cd", ""] {
            assert_eq!(time_of(no), None, "{no}");
        }
        // The field shows what the app wrote in the region's form, else the value.
        let mut shown = input(0).clone();
        assert_eq!(shown.shown(), "2026-12-24");
        shown.region = Some("12/24/2026".into());
        assert_eq!(shown.shown(), "12/24/2026");
    }

    /// HTML's `button` and `submit` are inputs of their own: no field to type in, no cell
    /// control with a state; the `value` is the text on the button.
    #[test]
    fn html_buttons_are_read_as_inputs() {
        let (r, dropped) = rows(
            r##"{"rows":[{"input":{"type":"button","id":"no","value":"Cancel"}},
              {"input":{"type":"submit","id":"go","value":"Save"},"tip":"Saves it"}]}"##,
        );
        assert!(dropped.is_empty(), "{dropped:?}");
        let input = |i: usize| r[i].input.as_ref().expect("an input");
        for i in 0..2 {
            assert!(input(i).is_button() && !input(i).is_field() && !input(i).is_control());
        }
        assert_eq!(
            (input(1).kind.as_str(), input(1).value.as_str()),
            ("submit", "Save")
        );
    }

    #[test]
    fn the_inputs_of_html_are_read_with_numbers_as_numbers_or_texts() {
        let (r, dropped) = rows(
            r##"{"rows":[{"input":{"type":"checkbox","id":"wifi","checked":true,"switch":true,"disabled":true},"text":"Wi-Fi"},
              {"input":{"type":"range","id":"vol","min":0,"max":"100","step":5,"value":40}},
              {"input":{"type":"radio","name":"unit","value":"c","checked":true},"text":"Celsius"},
              {"input":{"type":"number","id":"min","value":"25","min":5,"max":120,"step":5}},
              {"input":{"type":"color","id":"ink","value":"#0078d4"}},
              {"input":{"type":"text","id":"t","max":10,"value":"0123456789abc"}},
              {"input":{"type":"range","id":"bad","min":"low"},"text":"kept"},
              {"input":{"type":"range","id":"plain"}}]}"##,
        );
        // An input with a field that does not read is left out whole, its row shows.
        assert_eq!(dropped, ["input"]);
        assert!(r[6].input.is_none() && r[6].text == "kept");
        let input = |i: usize| r[i].input.as_ref().expect("an input");
        assert!(input(0).checked && input(0).is_control() && !input(0).is_field());
        assert!(input(0).switch && input(0).disabled && !input(1).switch && !input(1).disabled);
        assert!(!input(0).is_button() && !input(3).is_button());
        assert_eq!(
            (input(1).value.as_str(), input(1).span()),
            ("40", (0.0, 100.0, 5.0))
        );
        assert_eq!(input(2).name.as_deref(), Some("unit"));
        assert!(input(3).is_field() && !input(3).is_control());
        assert_eq!(input(3).number_of("25"), (Some(25.0), true));
        // Off a step, past the greatest value, no number: reported, not changed.
        assert_eq!(input(3).number_of("27"), (Some(27.0), false));
        assert_eq!(input(3).number_of("125"), (Some(125.0), false));
        assert_eq!(input(3).number_of("abc"), (None, false));
        assert_eq!(input(4).value, "#0078d4");
        // A box of several lines still takes `max` as its most characters.
        assert_eq!(
            (input(5).max, input(5).value.as_str()),
            (Some(10), "0123456789")
        );
        assert_eq!(input(7).span(), (0.0, 100.0, 1.0));
        assert_eq!(
            (number_text(40.0), number_text(0.5), number_text(-3.25)),
            ("40".into(), "0.5".into(), "-3.25".into())
        );
    }

    #[test]
    fn a_canvas_reads_the_shapes_of_svg() {
        let long = "M 0 0 L 9 9 ".repeat(3000);
        let (r, dropped) = rows(&format!(
            r##"{{"rows":[{{"canvas":{{"height":60,"draw":[
              {{"path":"M 23 3 A 20 20 0 1 1 22.9 3","fill":"none","stroke":"blue","strokeWidth":4,
                "strokeLinecap":"round","strokeLinejoin":"bevel","strokeDasharray":"82 44","strokeDashoffset":3}},
              {{"polygon":"0,40 20,0 40,40","fill":"#ff000080","fillRule":"evenodd"}},
              {{"polyline":[0,0,10,10,20,0],"strokeDasharray":[4,2]}},
              {{"ellipse":[30,30,20,10]}},
              {{"text":"82%","at":[23,23],"textAnchor":"middle","dominantBaseline":"central"}},
              {{"polygon":"0,0 x,1","stroke":"red"}},
              {{"path":"{long}"}},{{"path":"{long}"}},{{"path":"M 1 1"}}]}}}}]}}"##
        ));
        assert_eq!(dropped, ["canvas.draw.polygon"]);
        let d = &r[0].canvas.as_ref().expect("a canvas").draw;
        assert_eq!(d[0].path.as_deref(), Some("M 23 3 A 20 20 0 1 1 22.9 3"));
        assert_eq!(
            (d[0].stroke.as_deref(), d[0].stroke_width),
            (Some("blue"), Some(4.0))
        );
        assert_eq!(d[0].stroke_linecap.as_deref(), Some("round"));
        assert_eq!(d[0].stroke_linejoin.as_deref(), Some("bevel"));
        assert_eq!(d[0].stroke_dasharray, Some(vec![82.0, 44.0]));
        assert_eq!(d[0].stroke_dashoffset, Some(3.0));
        assert_eq!(d[1].polygon, Some(vec![0.0, 40.0, 20.0, 0.0, 40.0, 40.0]));
        assert_eq!(d[1].fill_rule.as_deref(), Some("evenodd"));
        assert_eq!(d[2].polyline.as_ref().map(Vec::len), Some(6));
        assert_eq!(d[2].stroke_dasharray, Some(vec![4.0, 2.0]));
        assert_eq!(d[3].ellipse, Some(vec![30.0, 30.0, 20.0, 10.0]));
        assert_eq!(d[4].text_anchor.as_deref(), Some("middle"));
        assert_eq!(d[4].dominant_baseline.as_deref(), Some("central"));
        // Points that are no numbers are left out, the step's stroke stays.
        assert!(d[5].polygon.is_none() && d[5].stroke.is_some());
        // 64 KB of path text in a canvas: the path that passes it is left out, a later short one
        // is drawn.
        assert!(d[6].path.is_some() && d[7].path.is_none() && d[8].path.is_some());
        // A step's transform is kept as text; a container's gradient is read when it is one.
        let (r, dropped) = rows(
            r##"{"rows":[{"canvas":{"height":9,"draw":[{"rect":[0,0,5,5],"transform":"rotate(-45 10 80)"}]}},
              {"style":{"backgroundImage":"linear-gradient(90deg, #22c55e, #ef4444)"},"children":[]},
              {"style":{"backgroundImage":"url(a.png)"},"children":[]}]}"##,
        );
        assert_eq!(dropped, ["style.backgroundImage"]);
        let step = &r[0].canvas.as_ref().expect("a canvas").draw[0];
        assert_eq!(step.transform.as_deref(), Some("rotate(-45 10 80)"));
        let blend = |i: usize| r[i].style.as_ref().and_then(|s| s.background_image.clone());
        assert!(blend(1).is_some_and(|g| g.starts_with("linear-gradient(")) && blend(2).is_none());
        // A step with an id takes the pointer by itself: at most 200 of a canvas.
        let dots = vec![r#"{"circle":[5,5,3],"id":"d","tip":"a dot"}"#; 201].join(",");
        let (r, _) = rows(&format!(
            r#"{{"rows":[{{"canvas":{{"height":9,"draw":[{dots}]}}}}]}}"#
        ));
        let d = &r[0].canvas.as_ref().expect("a canvas").draw;
        assert_eq!(
            (d[0].id.as_deref(), d[0].tip.as_deref()),
            (Some("d"), Some("a dot"))
        );
        assert!(d[199].id.is_some() && d[200].id.is_none() && d[200].circle.is_some());
    }

    #[test]
    fn a_piece_takes_a_click_and_a_style_and_makes_its_row_a_container() {
        let (r, dropped) = rows(
            r##"{"rows":[{"spans":[{"text":"Read "},{"text":"the manual","href":"https://example.com/"},
                {"text":" or ask","id":"ask","style":{"fontStyle":"italic","textDecoration":"underline line-through",
                 "fontWeight":"bold","fontSize":"1.2em","color":"#f00","letterSpacing":2}}]},
              {"spans":[{"text":"a","bold":true},{"text":"b","color":"red"}]},
              {"text":"done","style":{"textDecoration":"line-through","fontStyle":"normal"}},
              {"children":[{"text":"x","style":{"textDecoration":"blink"}}]}]}"##,
        );
        assert_eq!(
            dropped,
            ["spans.style.letterSpacing", "style.textDecoration"]
        );
        let piece = &r[0].children.as_ref().expect("a container of itself")[0].spans;
        assert!(!piece[0].rich() && piece[1].rich());
        assert_eq!(piece[1].href.as_deref(), Some("https://example.com/"));
        let s = piece[2].style.as_ref().expect("its style");
        assert_eq!(piece[2].id.as_deref(), Some("ask"));
        assert_eq!(
            (s.italic, s.decoration, s.bold),
            (Some(true), Some(3), Some(true))
        );
        assert_eq!(
            (s.font_size, s.color.as_deref()),
            (Len::Em(1.2), Some("#f00"))
        );
        // Pieces as they were stay a row of the top level.
        assert!(r[1].children.is_none() && r[1].key == 0);
        let done = &r[2].children.as_ref().expect("a container of itself")[0];
        let s = done.style.as_ref().expect("its style");
        assert_eq!((s.italic, s.decoration), (Some(false), Some(2)));
        // The key of the boxes follows a piece's style and whether it takes a click.
        let key = |piece: &str| {
            rows(&format!(
                r#"{{"rows":[{{"children":[{{"spans":[{piece}]}}]}}]}}"#
            ))
            .0[0]
                .key
        };
        let base = key(r#"{"text":"a"}"#);
        assert_eq!(base, key(r#"{"text":"a","color":"red"}"#));
        assert_ne!(base, key(r#"{"text":"a","id":"x"}"#));
        assert_ne!(base, key(r#"{"text":"a","style":{"fontStyle":"italic"}}"#));
        assert_ne!(
            key(r#"{"text":"a","style":{"fontSize":12}}"#),
            key(r#"{"text":"a","style":{"fontSize":14}}"#)
        );
    }

    #[test]
    fn a_view_without_containers_reads_as_before() {
        let long = "字".repeat(5000);
        let row = format!(r#"{{"text":"{long}","id":"r","bold":true}}"#);
        let (r, dropped) = rows(&format!(r#"{{"rows":[{}]}}"#, vec![row; 320].join(",")));
        assert_eq!((r.len(), dropped.len()), (MAX_ROWS, 0));
        assert!(
            r.iter()
                .all(|r| r.text.chars().count() == MAX_TEXT && r.bold)
        );
        let none = |r: &Row| {
            r.children.is_none() && r.style.is_none() && r.refused.is_none() && r.key == 0
        };
        assert!(r.iter().all(none));
    }

    #[test]
    fn a_containers_key_follows_what_places_its_boxes() {
        let key = |inner: &str| rows(&format!(r#"{{"rows":[{{"children":[{inner}]}}]}}"#)).0[0].key;
        let base = key(r#"{"text":"a","style":{"flex":1}}"#);
        assert_eq!(base, key(r#"{"text":"a","style":{"flex":1}}"#));
        // A colour, a tip and an id place nothing.
        assert_eq!(
            base,
            key(
                r##"{"text":"a","id":"x","tip":"t","color":"red","style":{"flex":1,"color":"#fff"}}"##
            )
        );
        for other in [
            r#"{"text":"b","style":{"flex":1}}"#,
            r#"{"text":"a","style":{"flex":2}}"#,
            r#"{"text":"a","bold":true,"style":{"flex":1}}"#,
            r#"{"text":"a","style":{"flex":1,"whiteSpace":"nowrap"}}"#,
            r#"{"text":"a","style":{"flex":1}},{"text":"a"}"#,
        ] {
            assert_ne!(base, key(other), "{other}");
        }
        // A row of cells: a cell's text, its width and a cell more move the others; its colour,
        // its id and where its slider stands do not.
        let cells = r#"{"cells":[{"text":"Vol"},{"slider":0.4,"id":"v"}]}"#;
        let base = key(cells);
        let same = r#"{"cells":[{"text":"Vol","color":"red","id":"t"},{"slider":0.9,"id":"w"}]}"#;
        assert_eq!(base, key(same));
        for other in [
            r#"{"cells":[{"text":"Volume"},{"slider":0.4,"id":"v"}]}"#,
            r#"{"cells":[{"text":"Vol","width":80},{"slider":0.4,"id":"v"}]}"#,
            r#"{"cells":[{"text":"Vol"},{"slider":0.4,"id":"v"},{"text":"40%"}]}"#,
            r#"{"cells":[{"text":"Vol"},{"text":"0.4","id":"v"}]}"#,
        ] {
            assert_ne!(base, key(other), "{other}");
        }
    }

    #[test]
    fn a_drop_down_is_read_with_its_choices_cut_to_the_limits() {
        let many: Vec<String> = (0..250).map(|i| format!(r#"{{"value":"v{i}"}}"#)).collect();
        let long = "x".repeat(100);
        let json = format!(
            r#"{{"rows":[{{"text":"To","input":{{"type":"select","id":"to","value":"ja","options":[
                {{"value":"en","label":"English"}},{{"value":"ja","label":"日本語"}},{{"value":"zz","label":"{long}","disabled":true}}]}}}},
                {{"input":{{"type":"select","id":"many","value":"none","options":[{}]}}}},
                {{"children":[{{"input":{{"type":"select","id":"in","value":"a","options":[{{"value":"a"}}]}}}}]}}]}}"#,
            many.join(",")
        );
        let (r, dropped) = rows(&json);
        assert!(dropped.is_empty(), "{dropped:?}");
        let to = r[0].input.as_ref().expect("the drop-down");
        assert!(to.is_field() && to.kind == "select" && to.options.len() == 3);
        assert_eq!((to.shown(), to.options[0].label()), ("日本語", "English"));
        assert!(to.options[2].disabled && to.options[2].label().chars().count() == MAX_OPTION_TEXT);
        // No choice has the value: the field shows nothing; a choice without a label shows its value.
        let many = r[1].input.as_ref().expect("the second");
        assert_eq!((many.options.len(), many.shown()), (MAX_OPTIONS, ""));
        assert_eq!(many.options[7].label(), "v7");
        // A box's autofocus is read; the mark of the user's action is never the plugin's to set.
        let (view, _) =
            read(r#"{"user":true,"rows":[{"input":{"type":"line","id":"new","autofocus":true}}]}"#)
                .unwrap();
        assert!(!view.user && view.rows[0].input.as_ref().is_some_and(|i| i.autofocus));
        // In a container too.
        let kids = r[2].children.as_ref().expect("its rows");
        assert!(r[2].refused.is_none() && kids[0].input.as_ref().is_some_and(|i| i.shown() == "a"));
    }

    #[test]
    fn a_blur_that_does_not_read_blurs() {
        let (view, dropped) = read(
            r#"{"rows":[{"text":"a","blur":1},{"text":"b","blur":"yes"},{"text":"c","blur":null},
                {"text":"d","blur":false},{"text":"e"},{"cells":[{"text":"f","blur":1},{"text":"g"}]}]}"#,
        )
        .unwrap();
        let rows: Vec<bool> = view.rows.iter().map(|r| r.blur).collect();
        assert_eq!(rows, [true, true, true, false, false, false]);
        let cells: Vec<bool> = view.rows[5].cells.iter().map(|c| c.blur).collect();
        assert_eq!((cells, dropped.len()), (vec![true, false], 0));
    }
}
