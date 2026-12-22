//! 脚本栅栏: what a script prints, line by line, in SwiftBar's format. A line is
//! `text | key=value key="value with spaces"`; the parameters make the row clickable (open a
//! URL, a file, run a program, copy text, hand an action back to the script, run it again)
//! and set its colour, icon and tooltip. `---` is a separator. A row whose text starts with
//! `[ ]` or `[x]` is drawn as a to-do. A line without parameters is plain text, so scripts
//! written before this format show as they did.
//!
//! A line that starts with `::` is a row of cells side by side, `:: cell :: cell :: cell`, each
//! cell written like a row (`text | key=value`): a cell with an action is a button (a glyph
//! alone makes an icon button, `tooltip=` names it), a cell with `slider=0.4` is a horizontal
//! slider that takes the rest of the width, any other cell is text. A click or drag on a slider
//! hands the script its action with the position, `action=seek` giving `seek:0.37`.

use crate::note::{NoteLine, parse_line};

/// One line of the output.
// A few dozen lines at most are held at a time: no need to box the row.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq)]
pub enum ScriptLine {
    Separator,
    Row(ScriptRow),
    /// `:: cell :: cell`: rows side by side (buttons, sliders, text).
    Cells(Vec<ScriptRow>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScriptRow {
    pub text: String,
    /// `[ ]` (false) or `[x]` (true) before the text.
    pub todo: Option<bool>,
    /// `color=`: a name (red, green, ...) or `#rrggbb`, as written.
    pub color: Option<String>,
    /// `icon=`: text drawn before the row (an emoji).
    pub icon: Option<String>,
    pub tooltip: Option<String>,
    pub action: Option<RowAction>,
    /// `input=` with `action=`: the row (or cell) is a one-line text box that holds this, its text
    /// the hint of an empty box. What the user types goes to the script as `action:"text"`.
    pub input: Option<String>,
    /// `refresh=true`: run the script again after the click (and after the action).
    pub refresh: bool,
    /// `slider=0.4` (0 to 1): the cell is a slider at this position. A click or drag on it runs
    /// its `action=` with `:position` added.
    pub slider: Option<f32>,
    /// `width=44`: a cell of a row of cells is this many DIPs wide (at the normal text size),
    /// so cells of different rows line up.
    pub width: Option<f32>,
    /// `align=right` (1.0) or `align=center` (0.5): where the text sits in a cell wider than it.
    pub align: f32,
    /// `checked=true`: a button of a row of cells that is on (shuffle on, playing): drawn
    /// pressed in.
    pub checked: bool,
    /// `fill=true`: a cell of a row of cells that takes the width the other cells leave (as a slider
    /// does), so that the cells after it stay against the right edge of the fence.
    pub fill: bool,
    /// `under=true`: a cell of a row of cells that goes under the cell before it, in the same column
    /// (two small buttons one above the other).
    pub under: bool,
    /// `bold=true`: a cell of a row of cells in bold.
    pub bold: bool,
    /// `checkbox=true` or `checkbox=false`: a cell of a row of cells that starts with a check box,
    /// ticked or not, as a to-do has (a click on the cell is a click on the box).
    pub checkbox: Option<bool>,
    /// `gap=4`: the space after a cell of a row of cells, in DIPs at the normal text size, in
    /// place of the usual one between buttons (`gap=0` sets words side by side).
    pub gap: Option<f32>,
    /// `dblaction=name`: a double-click on the row (or cell) hands the script this action, as
    /// `action=` does for a click. The first click of the double-click already sent `action=`.
    pub dbl_action: Option<String>,
    /// `image=C:\\cover.jpg`: a row that shows this picture, centred, at most `height=` DIPs tall
    /// (96 by default) and as wide as the fence.
    pub image: Option<String>,
    /// `height=96`: how tall an `image=` is at most, in DIPs.
    pub height: Option<f32>,
    /// `hidden=true`: the row is not drawn and takes no room; its parameters still count (`pane=` and
    /// `follow=` below).
    pub hidden: bool,
    /// `pane=<key>` (on a `hidden=true` row): the rows above it stay in place and the rows below
    /// it scroll under them. While the key stays the same the scroll position is kept; a new key
    /// (another page of a list, another tab) brings the rows back to their top.
    pub pane: Option<String>,
    /// `follow=<key>` (on a `hidden=true` row): the row right after it is kept in the middle of
    /// the scrolling rows, each time the key changes (the line of a song being sung), unless the
    /// user scrolled by hand a few seconds ago.
    pub follow: Option<String>,
}

/// What a click on a row does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowAction {
    /// `href=`: the default browser (or whatever handles the URL).
    Href(String),
    /// `open=`: a file or folder, as a double-click on it does.
    Open(String),
    /// `run=` (or SwiftBar's `bash=`) with `param1=`, `param2=`, ...: a program, no window.
    Run { program: String, args: Vec<String> },
    /// `copy=`: text to the clipboard.
    Copy(String),
    /// `action=`: the script runs again with `PECOFENCE_ACTION` set to this (a streaming
    /// script gets it as a line on its standard input).
    Script(String),
}

impl ScriptRow {
    /// A click does something.
    pub fn clickable(&self) -> bool {
        self.action.is_some() || self.refresh
    }

    /// What the click does, for the tooltip when the script gave none.
    pub fn target(&self) -> Option<&str> {
        match self.action.as_ref()? {
            RowAction::Href(s) | RowAction::Open(s) | RowAction::Copy(s) => Some(s),
            RowAction::Run { program, .. } => Some(program),
            RowAction::Script(_) => None,
        }
    }
}

/// The lines of `output` (a script's standard output, already cleaned up).
pub fn parse(output: &str) -> Vec<ScriptLine> {
    output.lines().map(parse_one).collect()
}

fn parse_one(line: &str) -> ScriptLine {
    if line.trim() == "---" {
        return ScriptLine::Separator;
    }
    if is_cells_line(line) {
        let cells: Vec<ScriptRow> = split_cells(&line.trim_start()[2..])
            .into_iter()
            .filter(|c| !c.trim().is_empty())
            .map(|c| parse_row(c.trim()))
            .collect();
        return ScriptLine::Cells(cells);
    }
    ScriptLine::Row(parse_row(line))
}

/// A line of cells: `::` alone or followed by a space or tab, so that text such as the IPv6
/// address `::1` stays text.
pub fn is_cells_line(line: &str) -> bool {
    line.trim_start()
        .strip_prefix("::")
        .is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\t']))
}

/// The cells of a `::` line: split at each `::` that is not inside a quoted value. A quote
/// opens right after `=` in a cell's parameters (after its `|`), so an apostrophe in a text is
/// only a letter, and so is the `"` of a copied `href="...` that a text holds.
fn split_cells(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut quote: Option<char> = None;
    let mut prev = ' ';
    let mut in_params = false;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '|' => in_params = true,
            None if in_params && (c == '"' || c == '\'') && prev == '=' => quote = Some(c),
            None if c == ':' && matches!(chars.peek(), Some((_, ':'))) => {
                out.push(&text[start..at]);
                chars.next();
                start = at + 2;
                prev = ' ';
                in_params = false;
                continue;
            }
            None => {}
        }
        prev = c;
    }
    out.push(&text[start..]);
    out
}

fn parse_row(line: &str) -> ScriptRow {
    // The parameters start at the first `|` whose rest is all key=value pairs, so the text
    // may hold a `|` itself; `a | b` without any key=value stays text.
    let (text, params) = line
        .match_indices('|')
        .find_map(|(at, _)| params(&line[at + 1..]).map(|p| (line[..at].trim_end(), p)))
        .unwrap_or((line, Vec::new()));
    let get = |key: &str| {
        params
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.clone())
    };
    let (todo, text) = match parse_line(text) {
        NoteLine::Todo { done, text } => (Some(done), text.to_string()),
        NoteLine::Text(t) => (None, t.to_string()),
    };
    let program = get("run").or_else(|| get("bash"));
    let action = if let Some(url) = get("href") {
        Some(RowAction::Href(url))
    } else if let Some(path) = get("open") {
        Some(RowAction::Open(path))
    } else if let Some(program) = program {
        let mut args = Vec::new();
        for n in 1.. {
            match get(&format!("param{n}")) {
                Some(a) => args.push(a),
                None => break,
            }
        }
        Some(RowAction::Run { program, args })
    } else if let Some(text) = get("copy") {
        Some(RowAction::Copy(text))
    } else {
        get("action").map(RowAction::Script)
    };
    let truthy = |v: Option<String>| v.is_some_and(|v| v.eq_ignore_ascii_case("true"));
    ScriptRow {
        text,
        todo,
        color: get("color").filter(|c| !c.is_empty()),
        icon: get("icon").filter(|c| !c.is_empty()),
        // `\n` (a backslash and an n) breaks the line: a script prints one line per row.
        tooltip: get("tooltip")
            .filter(|c| !c.is_empty())
            .map(|t| t.replace("\\n", "\n")),
        // Without an action of the script's own there is nobody to hand the text to.
        input: get("input")
            .filter(|_| matches!(action, Some(RowAction::Script(_))))
            .map(|v| decode_input(&v)),
        action,
        refresh: truthy(get("refresh")),
        slider: get("slider")
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(0.0, 1.0)),
        width: get("width")
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(|v| v.min(1000.0)),
        checked: truthy(get("checked")),
        fill: truthy(get("fill")),
        under: truthy(get("under")),
        bold: truthy(get("bold")),
        checkbox: get("checkbox").map(|v| v.eq_ignore_ascii_case("true")),
        dbl_action: get("dblaction").filter(|a| !a.is_empty()),
        image: get("image").filter(|p| !p.is_empty()),
        hidden: truthy(get("hidden")),
        pane: get("pane").filter(|k| !k.is_empty()),
        follow: get("follow").filter(|k| !k.is_empty()),
        height: get("height")
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(|v| v.min(1000.0)),
        gap: get("gap")
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|v| v.is_finite() && *v >= 0.0)
            .map(|v| v.min(1000.0)),
        align: match get("align").map(|a| a.to_ascii_lowercase()).as_deref() {
            Some("right") => 1.0,
            Some("center") => 0.5,
            _ => 0.0,
        },
    }
}

/// The value of `input=`: percent-encoded UTF-8, on one line. A `%` that starts no escape is a
/// percent sign, so a value a script did not encode (`input="50% off"`) shows as written.
fn decode_input(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let digit = |i: usize| (*bytes.get(i)? as char).to_digit(16);
        let escaped = match bytes[at] {
            b'%' => digit(at + 1).zip(digit(at + 2)),
            _ => None,
        };
        decoded.push(escaped.map_or(bytes[at], |(high, low)| (high * 16 + low) as u8));
        at += if escaped.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&decoded).replace(['\r', '\n'], " ")
}

/// What a clicked text box hands the script: its action and the text as a JSON string, which
/// keeps quotes, backslashes and characters of any language apart from the action.
pub fn typed_action(action: &str, text: &str) -> String {
    format!("{action}:{}", serde_json::Value::from(text))
}

/// `key=value` pairs separated by spaces; a value may be quoted with `"` or `'`. None when
/// the text holds no pair at all (then the `|` was part of the text).
fn params(text: &str) -> Option<Vec<(String, String)>> {
    let mut out = Vec::new();
    let mut chars = text.trim().chars().peekable();
    loop {
        while chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
        let mut key = String::new();
        while let Some(&c) = chars.peek() {
            if c == '=' || c.is_whitespace() {
                break;
            }
            key.push(c);
            chars.next();
        }
        if key.is_empty() {
            break;
        }
        if chars.peek() != Some(&'=') {
            // A word without `=`: not a parameter list.
            return None;
        }
        chars.next();
        let mut value = String::new();
        match chars.peek().copied() {
            Some(q @ ('"' | '\'')) => {
                chars.next();
                for c in chars.by_ref() {
                    if c == q {
                        break;
                    }
                    value.push(c);
                }
            }
            _ => {
                while let Some(&c) = chars.peek() {
                    if c.is_whitespace() {
                        break;
                    }
                    value.push(c);
                    chars.next();
                }
            }
        }
        out.push((key, value));
    }
    (!out.is_empty()).then_some(out)
}

/// `#rrggbb` or a colour name as RGB, with a darker shade for light backgrounds and a lighter
/// one for dark ones (`dark` = the fence is dark). None for what it does not know.
pub fn color_rgb(color: &str, dark: bool) -> Option<[u8; 3]> {
    let c = color.trim();
    if let Some(hex) = c.strip_prefix('#') {
        if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
            let v = u32::from_str_radix(hex, 16).ok()?;
            return Some([(v >> 16) as u8, (v >> 8) as u8, v as u8]);
        }
        return None;
    }
    // Windows' own status colours (Fluent "critical", "success", "caution", ...).
    let (light, on_dark) = match c.to_ascii_lowercase().as_str() {
        "red" => ([0xC4, 0x2B, 0x1C], [0xFF, 0x99, 0xA4]),
        "green" => ([0x0F, 0x7B, 0x0F], [0x6C, 0xCB, 0x5F]),
        "orange" | "amber" => ([0x9D, 0x5D, 0x00], [0xFC, 0xE1, 0x00]),
        "yellow" => ([0x8A, 0x6D, 0x00], [0xFF, 0xE4, 0x6B]),
        "blue" => ([0x00, 0x5F, 0xB8], [0x60, 0xCD, 0xFF]),
        "purple" => ([0x88, 0x17, 0x98], [0xD6, 0x9C, 0xF0]),
        // On light text Windows' own secondary text colour: #A0A0A0 read at about 2.2:1 on a
        // blue glass plate.
        "gray" | "grey" => ([0x5F, 0x5F, 0x5F], [0xC5, 0xC5, 0xC5]),
        _ => return None,
    };
    Some(if dark { on_dark } else { light })
}

/// A colour of a light plugin's row, cell, piece of text, chart or drawing step, as red,
/// green, blue and alpha: a name or `#rrggbb` as [`color_rgb`] reads them, or a form of
/// [`css_rgba`] that says how opaque it is (`#rgba`, `#rrggbbaa`, `rgb()` or `rgba()` with four
/// parts). The opaque short forms (`#rgb`, `rgb()` with three parts) and `transparent` are
/// not read here, as before there were colours with alpha: a drawing step whose `fill` was
/// not read keeps its outline.
pub fn plugin_rgba(color: &str, dark: bool) -> Option<[u8; 4]> {
    if let Some([r, g, b]) = color_rgb(color, dark) {
        return Some([r, g, b, 255]);
    }
    let c = color.trim().to_ascii_lowercase();
    let with_alpha = match c.strip_prefix('#') {
        Some(hex) => matches!(hex.len(), 4 | 8),
        // The function's name and its four parts.
        None => {
            c.starts_with("rgb")
                && c.split(['(', ')', ',', ' ', '/'])
                    .filter(|p| !p.is_empty())
                    .count()
                    == 5
        }
    };
    with_alpha.then(|| css_rgba(&c, dark)).flatten()
}

/// The system colours a plugin row's `style` may name (in small letters): they are the theme's,
/// so the drawing resolves them.
pub const SYSTEM_COLORS: [&str; 8] = [
    "buttonface",
    "buttonborder",
    "canvastext",
    "graytext",
    "accentcolor",
    "selecteditem",
    "selecteditemtext",
    "scrollbar",
];

/// A CSS gradient: its colour stops in order (the place from 0 to 1 and the colour) and its
/// shape.
#[derive(Clone, Debug, PartialEq)]
pub struct CssGradient {
    pub stops: Vec<(f32, [u8; 4])>,
    pub shape: GradientShape,
}

/// A linear gradient's direction in degrees as CSS counts them (0 runs up, 90 to the right),
/// or a radial one: a circle or an ellipse round a point of the box (fractions of its width
/// and height), reaching the box's farthest corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GradientShape {
    Linear(f32),
    Radial { circle: bool, at: (f32, f32) },
}

/// CSS's `linear-gradient()` or `radial-gradient()`: an angle (`deg`, `turn`) or `to` a side
/// or a corner (a corner as 45 degrees between its sides), `circle` or `ellipse`, `at` a
/// place (`center`, a side, or two percentages), and two to eight colour stops with or
/// without a place in percent. None for anything else (other sizes of a radial gradient,
/// lengths, colour hints). A stop that is fully transparent takes its neighbour's colour, so
/// a fade to `transparent` does not turn grey on the way, as CSS's mixing has it.
pub fn css_gradient(text: &str, dark: bool) -> Option<CssGradient> {
    let t = text.trim().to_ascii_lowercase();
    let (radial, inner) = match (
        t.strip_prefix("linear-gradient("),
        t.strip_prefix("radial-gradient("),
    ) {
        (Some(inner), _) => (false, inner),
        (_, Some(inner)) => (true, inner),
        _ => return None,
    };
    // The parts between the commas that stand in no parentheses.
    let inner = inner.strip_suffix(')')?;
    let (mut parts, mut depth, mut from) = (Vec::new(), 0i32, 0);
    for (i, c) in inner.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(inner[from..i].trim());
                from = i + 1;
            }
            _ => {}
        }
    }
    parts.push(inner[from..].trim());
    // A stop: a colour, then perhaps its place.
    let stop = |part: &str| -> Option<(Option<f32>, [u8; 4])> {
        let place = part
            .rsplit_once(char::is_whitespace)
            .and_then(|(c, p)| Some((c, p.strip_suffix('%')?.parse::<f32>().ok()? / 100.0)));
        match place {
            Some((color, at)) => Some((Some(at.clamp(0.0, 1.0)), css_rgba(color, dark)?)),
            None => Some((None, css_rgba(part, dark)?)),
        }
    };
    // The first part says the shape, unless it is the first stop.
    let side = |word: &str| match word {
        "left" => Some((0.0, 0.5)),
        "right" => Some((1.0, 0.5)),
        "top" => Some((0.5, 0.0)),
        "bottom" => Some((0.5, 1.0)),
        "center" => Some((0.5, 0.5)),
        _ => None,
    };
    let place = |words: &[&str]| -> Option<(f32, f32)> {
        let percent = |w: &str| Some(w.strip_suffix('%')?.parse::<f32>().ok()? / 100.0);
        match words {
            [one] => side(one),
            [x, y] => match (percent(x), percent(y)) {
                (Some(x), Some(y)) => Some((x, y)),
                // Two sides: each says one of the two.
                _ => {
                    let (a, b) = (side(x)?, side(y)?);
                    let pick = |a: f32, b: f32| if a == 0.5 { b } else { a };
                    Some((pick(a.0, b.0), pick(a.1, b.1)))
                }
            },
            _ => None,
        }
    };
    let words: Vec<&str> = parts[0].split_whitespace().collect();
    let shape = match (radial, &words[..]) {
        _ if stop(parts[0]).is_some() => None,
        (false, ["to", rest @ ..]) => {
            let (x, y) = place(rest)?;
            Some(GradientShape::Linear((x - 0.5).atan2(0.5 - y).to_degrees()))
        }
        (false, [angle]) => {
            let turns = angle
                .strip_suffix("turn")
                .and_then(|n| n.parse::<f32>().ok());
            let degrees = angle
                .strip_suffix("deg")
                .and_then(|n| n.parse::<f32>().ok());
            Some(GradientShape::Linear(degrees.or(turns.map(|t| t * 360.0))?))
        }
        (true, _) => {
            let (kind, rest) = match &words[..] {
                [kind @ ("circle" | "ellipse"), rest @ ..] => (*kind, rest),
                rest => ("ellipse", rest),
            };
            let at = match rest {
                [] => (0.5, 0.5),
                ["at", at @ ..] => place(at)?,
                _ => return None,
            };
            Some(GradientShape::Radial {
                circle: kind == "circle",
                at,
            })
        }
        _ => return None,
    };
    let stops = &parts[usize::from(shape.is_some())..];
    if !(2..=8).contains(&stops.len()) {
        return None;
    }
    let mut read = stops.iter().map(|s| stop(s)).collect::<Option<Vec<_>>>()?;
    // The first stop stands at the start and the last at the end unless they say; the ones
    // between two places share the way between them; no stop stands before the one before it.
    let last = read.len() - 1;
    read[0].0.get_or_insert(0.0);
    read[last].0.get_or_insert(1.0);
    let mut placed = Vec::with_capacity(read.len());
    for i in 0..read.len() {
        let before = placed.last().map_or(0.0, |s: &(f32, [u8; 4])| s.0);
        let at = read[i].0.unwrap_or_else(|| {
            let next = (i + 1..read.len())
                .find(|j| read[*j].0.is_some())
                .unwrap_or(last);
            before + (read[next].0.unwrap_or(1.0) - before) / (next + 1 - i) as f32
        });
        placed.push((at.max(before), read[i].1));
    }
    for i in 0..placed.len() {
        if placed[i].1[3] == 0 {
            let near = if i > 0 { placed[i - 1].1 } else { placed[1].1 };
            placed[i].1 = [near[0], near[1], near[2], 0];
        }
    }
    let shape = shape.unwrap_or(match radial {
        true => GradientShape::Radial {
            circle: false,
            at: (0.5, 0.5),
        },
        // CSS's default: from the top to the bottom.
        false => GradientShape::Linear(180.0),
    });
    Some(CssGradient {
        stops: placed,
        shape,
    })
}

/// A CSS colour of a plugin row's `style` as red, green, blue and alpha: `#rgb`, `#rgba`,
/// `#rrggbb`, `#rrggbbaa`, `rgb()` and `rgba()` with commas or with spaces and `/`,
/// `transparent`, or one of the names of [`color_rgb`] in the shade for the plate. Keywords in
/// any case. None for what it does not know ([`SYSTEM_COLORS`] among it).
pub fn css_rgba(color: &str, dark: bool) -> Option<[u8; 4]> {
    let c = color.trim().to_ascii_lowercase();
    if c == "transparent" {
        return Some([0, 0, 0, 0]);
    }
    if let Some(hex) = c.strip_prefix('#') {
        let d: Vec<u8> = (hex.chars())
            .map(|c| c.to_digit(16).map(|d| d as u8))
            .collect::<Option<_>>()?;
        return match d[..] {
            [r, g, b] => Some([r * 17, g * 17, b * 17, 255]),
            [r, g, b, a] => Some([r * 17, g * 17, b * 17, a * 17]),
            [r, r2, g, g2, b, b2] => Some([r * 16 + r2, g * 16 + g2, b * 16 + b2, 255]),
            [r, r2, g, g2, b, b2, a, a2] => {
                Some([r * 16 + r2, g * 16 + g2, b * 16 + b2, a * 16 + a2])
            }
            _ => None,
        };
    }
    if let Some(inside) =
        (c.strip_prefix("rgba(").or(c.strip_prefix("rgb("))).and_then(|rest| rest.strip_suffix(')'))
    {
        // A number, or a percentage of `whole`.
        let part = |p: &str, whole: f32| match p.strip_suffix('%') {
            Some(pc) => pc.trim().parse::<f32>().ok().map(|v| v / 100.0 * whole),
            None => p.parse::<f32>().ok(),
        };
        let parts: Vec<&str> = (inside.split([',', ' ', '/']))
            .filter(|p| !p.is_empty())
            .collect();
        if !(3..=4).contains(&parts.len()) {
            return None;
        }
        let rgb: Vec<u8> = (parts[..3].iter())
            .map(|p| part(p, 255.0).map(|v| v.clamp(0.0, 255.0).round() as u8))
            .collect::<Option<_>>()?;
        let alpha = match parts.get(3) {
            Some(a) => part(a, 1.0)?.clamp(0.0, 1.0),
            None => 1.0,
        };
        return Some([rgb[0], rgb[1], rgb[2], (alpha * 255.0).round() as u8]);
    }
    color_rgb(&c, dark).map(|[r, g, b]| [r, g, b, 255])
}

/// The line of a failed script's error text that says what went wrong: the first line with
/// text (PowerShell, cmd and most programs start with the message; the lines after it say
/// where), or the last one of a Python traceback, whose first line only announces it.
pub fn error_line(stderr: &str) -> &str {
    let mut lines = stderr.lines().map(str::trim).filter(|l| !l.is_empty());
    let first = lines.next().unwrap_or_default();
    if first.starts_with("Traceback (most recent call last)") {
        lines.next_back().unwrap_or(first)
    } else {
        first
    }
}

/// A streaming script names itself so in a comment (SwiftBar's metadata tag, or ours).
pub fn is_streamable(source: &str) -> bool {
    source.contains("<swiftbar.type>streamable</swiftbar.type>")
        || source.contains("<pecofence.type>streamable</pecofence.type>")
}

/// What a script asks for in its header beside its kind, each a comment as the title's below.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wants {
    /// `<pecofence.theme>notify</pecofence.theme>`: a streaming script hears when its fence
    /// draws light text from now on, or dark.
    pub theme: bool,
    /// `<pecofence.size>notify</pecofence.size>`: a streaming script hears its content's new
    /// size.
    pub size: bool,
    /// `<pecofence.footer>hidden</pecofence.footer>`: no footer while all is well.
    pub no_footer: bool,
}

pub fn wants(source: &str) -> Wants {
    Wants {
        theme: source.contains("<pecofence.theme>notify</pecofence.theme>"),
        size: source.contains("<pecofence.size>notify</pecofence.size>"),
        no_footer: source.contains("<pecofence.footer>hidden</pecofence.footer>"),
    }
}

/// The title a script asks for its fence in a comment of its header
/// (`<pecofence.title>Clipboard History</pecofence.title>`): what a fence made from it is called
/// instead of the file name. None for no tag, an empty one or one of more than one line.
pub fn script_title(source: &str) -> Option<String> {
    const OPEN: &str = "<pecofence.title>";
    const CLOSE: &str = "</pecofence.title>";
    let start = source.find(OPEN)? + OPEN.len();
    let len = source[start..].find(CLOSE)?;
    let title = source[start..start + len].trim();
    (!title.is_empty() && !title.contains(['\n', '\r']) && title.chars().count() <= 80)
        .then(|| title.to_string())
}

/// A script whose rows may start programs says so in a comment of its header, as a streaming
/// script names itself. What a script prints can be text from the network (an issue title, a
/// weather report), and such text can read as parameters, so a row alone is not trusted with
/// starting a program.
pub fn allows_run(source: &str) -> bool {
    source.contains("<pecofence.allow>run</pecofence.allow>")
}

/// What a row's `href=` or `open=` points at, as far as [`click_allowed`] cares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetKind {
    /// An `http://` or `https://` address.
    Web,
    /// A folder on this computer.
    Folder,
    /// A file on this computer of a type Windows does not class as dangerous (a text, a
    /// picture, a document).
    Document,
    /// Everything else: a program, a script, a shortcut, another kind of address (`file:`,
    /// `ms-settings:`), a network path, something that is not there.
    Other,
}

/// `target` is an `http://` or `https://` address. One with a space, a double quote or a
/// control character is none: Windows hands the address to the browser on its command line,
/// where these could read as further arguments.
pub fn is_web_address(target: &str) -> bool {
    let starts = |scheme: &str| {
        target
            .get(..scheme.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(scheme))
    };
    (starts("http://") || starts("https://"))
        && !target
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '"')
}

/// Whether a click may carry out `action`. A script that allows it in its header
/// ([`allows_run`]) may do everything. Any other script's rows start no program: `run=` does
/// nothing, `href=` opens web addresses only, and `open=` opens web addresses, folders and
/// documents (`target` says which of these the value is). Copying and handing an action back
/// to the script start nothing.
pub fn click_allowed(action: &RowAction, target: TargetKind, script_allows_run: bool) -> bool {
    if script_allows_run {
        return true;
    }
    match action {
        RowAction::Run { .. } => false,
        RowAction::Href(_) => target == TargetKind::Web,
        RowAction::Open(_) => target != TargetKind::Other,
        RowAction::Copy(_) | RowAction::Script(_) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn css_gradients_are_read_with_their_angles_sides_and_stops() {
        let g = |text: &str| css_gradient(text, false);
        let (green, red) = ([0x22, 0xc5, 0x5e, 255], [0xef, 0x44, 0x44, 255]);
        let two = g("linear-gradient(90deg, #22c55e, #ef4444)").expect("a gradient");
        assert_eq!(two.shape, GradientShape::Linear(90.0));
        assert_eq!(two.stops, [(0.0, green), (1.0, red)]);
        // Without a direction it runs down; a side, a corner and a turn are angles too.
        let angle = |text: &str| match g(text).map(|g| g.shape) {
            Some(GradientShape::Linear(a)) => a.round(),
            other => panic!("{text}: {other:?}"),
        };
        assert_eq!(angle("linear-gradient(#000, #fff)"), 180.0);
        assert_eq!(angle("linear-gradient(to right, #000, #fff)"), 90.0);
        assert_eq!(angle("linear-gradient(to top, #000, #fff)"), 0.0);
        assert_eq!(angle("linear-gradient(to bottom right, #000, #fff)"), 135.0);
        assert_eq!(angle("linear-gradient(0.25turn, #000, #fff)"), 90.0);
        assert_eq!(angle("LINEAR-GRADIENT(TO LEFT, #000, #fff)"), -90.0);
        // Stops with and without a place: the ones between two places share the way; a
        // colour with commas of its own is one part.
        let stops = g("linear-gradient(red, rgba(0, 0, 255, 0.5) 20%, #000, #111, #fff 80%, blue)")
            .map(|g| {
                g.stops
                    .iter()
                    .map(|s| (s.0 * 100.0).round())
                    .collect::<Vec<_>>()
            });
        assert_eq!(stops, Some(vec![0.0, 20.0, 40.0, 60.0, 80.0, 100.0]));
        // A fade to transparent keeps the colour it fades from.
        let fade = g("linear-gradient(to right, #ff0000, transparent)").unwrap();
        assert_eq!(fade.stops[1], (1.0, [255, 0, 0, 0]));
        // Radial: the default is an ellipse round the middle.
        let radial = |text: &str| g(text).map(|g| g.shape);
        let middle = (0.5, 0.5);
        assert_eq!(
            radial("radial-gradient(#fff, #000)"),
            Some(GradientShape::Radial {
                circle: false,
                at: middle
            })
        );
        assert_eq!(
            radial("radial-gradient(circle at 25% 75%, #fff, #000)"),
            Some(GradientShape::Radial {
                circle: true,
                at: (0.25, 0.75)
            })
        );
        assert_eq!(
            radial("radial-gradient(at top left, #fff, #000)"),
            Some(GradientShape::Radial {
                circle: false,
                at: (0.0, 0.0)
            })
        );
        // Not read: one stop, nine stops, a size, a length, a colour that is none, no gradient.
        let nine = ["#000"; 9].join(", ");
        for no in [
            "linear-gradient(red)",
            &format!("linear-gradient({nine})"),
            "radial-gradient(closest-side, #fff, #000)",
            "linear-gradient(red 10px, blue)",
            "linear-gradient(red, nocolour)",
            "#ff0000",
            "linear-gradient(90deg, red, blue",
        ] {
            assert_eq!(g(no), None, "{no}");
        }
    }

    #[test]
    fn css_colours_are_read_in_every_form() {
        assert_eq!(css_rgba("#1e90ff", false), Some([0x1e, 0x90, 0xff, 255]));
        assert_eq!(css_rgba("#1E90FF80", false), Some([0x1e, 0x90, 0xff, 0x80]));
        assert_eq!(css_rgba("#fa0", false), Some([0xff, 0xaa, 0x00, 255]));
        assert_eq!(css_rgba("#fa08", false), Some([0xff, 0xaa, 0x00, 0x88]));
        assert_eq!(css_rgba("rgb(10, 20, 30)", false), Some([10, 20, 30, 255]));
        assert_eq!(
            css_rgba("rgba(10, 20, 30, 0.5)", false),
            Some([10, 20, 30, 128])
        );
        assert_eq!(
            css_rgba("RGB(10 20 30 / 50%)", false),
            Some([10, 20, 30, 128])
        );
        assert_eq!(
            css_rgba("rgb(100% 0% 50%)", false),
            Some([255, 0, 128, 255])
        );
        assert_eq!(css_rgba(" Transparent ", false), Some([0, 0, 0, 0]));
        // The seven names are the theme's own shades, as a row's `color`.
        assert_eq!(
            css_rgba("Red", false),
            color_rgb("red", false).map(|[r, g, b]| [r, g, b, 255])
        );
        assert_ne!(css_rgba("red", true), css_rgba("red", false));
        // What it does not know: other names, hsl(), a broken form, a system colour (the theme's).
        for no in [
            "teal",
            "hsl(10 20% 30%)",
            "#12345",
            "rgb(1, 2)",
            "rgb(1, 2, 3",
            "rgb(a, 2, 3)",
            "ButtonFace",
            "",
        ] {
            assert_eq!(css_rgba(no, false), None, "{no}");
        }
    }

    #[test]
    fn script_input_decodes_utf8_without_interpreting_it_as_parameters() {
        let parsed = parse(":: Name | action=name input=%E9%A1%B9%E7%9B%AE%20%7C%20%3A%3A");
        let ScriptLine::Cells(cells) = &parsed[0] else {
            panic!("expected cells")
        };
        assert_eq!(cells[0].input.as_deref(), Some("项目 | ::"));
        assert_eq!(cells[0].action, Some(RowAction::Script("name".into())));
        // A `%` that starts no escape is a percent sign; a line break cannot be typed.
        let input = |line: &str| row(line).input;
        assert_eq!(
            input("Name | action=name input=\"50% off\"").as_deref(),
            Some("50% off")
        );
        assert_eq!(
            input("Name | action=name input=%GG%4").as_deref(),
            Some("%GG%4")
        );
        assert_eq!(
            input("Name | action=name input=a%0Ab").as_deref(),
            Some("a b")
        );
        assert_eq!(input("Name | action=name input=").as_deref(), Some(""));
        // A text box needs an action of the script's own.
        assert_eq!(input("Name | input=abc"), None);
        assert_eq!(input("Name | href=https://a.b input=abc"), None);
        assert_eq!(
            typed_action("name3", "a \"b\" \\ 项目"),
            r#"name3:"a \"b\" \\ 项目""#
        );
    }

    #[test]
    fn a_header_asks_for_theme_and_size_notices_and_for_no_footer() {
        let all = "# <pecofence.theme>notify</pecofence.theme>\n# <pecofence.size>notify</pecofence.size>\n# <pecofence.footer>hidden</pecofence.footer>";
        assert_eq!(
            wants(all),
            Wants {
                theme: true,
                size: true,
                no_footer: true
            }
        );
        assert_eq!(
            wants("# <pecofence.type>streamable</pecofence.type>"),
            Wants::default()
        );
    }

    fn row(line: &str) -> ScriptRow {
        match parse_one(line) {
            ScriptLine::Row(r) => r,
            _ => panic!("not a row"),
        }
    }

    #[test]
    fn error_line_says_what_went_wrong() {
        // PowerShell: the message first, then where it happened.
        let ps =
            "连接服务器失败：超时\nAt C:\\x.ps1:2 char:1\n+ throw \"x\"\n    + CategoryInfo : y\n";
        assert_eq!(error_line(ps), "连接服务器失败：超时");
        // Python: the traceback ends with the error.
        let py = "Traceback (most recent call last):\n  File \"x.py\", line 2, in <module>\n    int('a')\nValueError: invalid literal\n\n";
        assert_eq!(error_line(py), "ValueError: invalid literal");
        assert_eq!(
            error_line("Traceback (most recent call last):"),
            "Traceback (most recent call last):"
        );
        assert_eq!(
            error_line("\n  'foo' is not recognized  \n"),
            "'foo' is not recognized"
        );
        assert_eq!(error_line(" \n"), "");
    }

    #[test]
    fn plain_lines_stay_text() {
        let r = row("Tokyo  20°C  Light rain");
        assert_eq!(r.text, "Tokyo  20°C  Light rain");
        assert!(!r.clickable());
        // A bar without key=value is part of the text.
        assert_eq!(row("a | b").text, "a | b");
        let r = row("#12  Crash | Win10 | href=https://x/12 tooltip='a | b'");
        assert_eq!(r.text, "#12  Crash | Win10");
        assert_eq!(r.action, Some(RowAction::Href("https://x/12".into())));
        assert_eq!(r.tooltip.as_deref(), Some("a | b"));
        assert_eq!(parse_one(" --- "), ScriptLine::Separator);
    }

    #[test]
    fn actions_and_looks() {
        let r =
            row("PR #186 | href=https://github.com/x/y/pull/186 tooltip=\"open it\" color=green");
        assert_eq!(r.text, "PR #186");
        assert_eq!(
            r.action,
            Some(RowAction::Href("https://github.com/x/y/pull/186".into()))
        );
        assert_eq!(r.tooltip.as_deref(), Some("open it"));
        assert_eq!(r.color.as_deref(), Some("green"));
        let r =
            row("Backup | bash='C:\\scripts\\backup now.cmd' param1=--full param2=D: refresh=true");
        assert_eq!(
            r.action,
            Some(RowAction::Run {
                program: "C:\\scripts\\backup now.cmd".into(),
                args: vec!["--full".into(), "D:".into()],
            })
        );
        assert!(r.refresh);
        assert_eq!(row("Refresh | refresh=true").action, None);
        assert!(row("Refresh | refresh=true").clickable());
        assert_eq!(
            row("IP | copy=10.0.0.2 icon=📋").action,
            Some(RowAction::Copy("10.0.0.2".into()))
        );
        assert_eq!(
            row("IP | copy=10.0.0.2 icon=📋").icon.as_deref(),
            Some("📋")
        );
    }

    #[test]
    fn todos_hand_actions_back() {
        let r = row("[x] Pay rent | action=toggle:3");
        assert_eq!(r.todo, Some(true));
        assert_eq!(r.text, "Pay rent");
        assert_eq!(r.action, Some(RowAction::Script("toggle:3".into())));
        assert_eq!(row("[ ] Call Anna").todo, Some(false));
    }

    #[test]
    fn cells_side_by_side() {
        let ScriptLine::Cells(cells) = parse_one(
            ":: ⏮ | action=prev tooltip=\"Previous track\" :: ▶ | action=play :: 0:42 | color=gray",
        ) else {
            panic!("cells");
        };
        assert_eq!(cells.len(), 3);
        assert_eq!(cells[0].text, "⏮");
        assert_eq!(cells[0].tooltip.as_deref(), Some("Previous track"));
        assert_eq!(cells[1].action, Some(RowAction::Script("play".into())));
        assert!(!cells[2].clickable());
        // A `::` inside a quoted value, an apostrophe in a text and empty cells.
        let ScriptLine::Cells(cells) =
            parse_one(":: Don't :: B | tooltip='a :: b' action=x ::  :: ")
        else {
            panic!("cells");
        };
        assert_eq!(cells.len(), 2);
        assert_eq!(cells[0].text, "Don't");
        assert_eq!(cells[1].tooltip.as_deref(), Some("a :: b"));
        // The line of a text that only holds a colon is no row of cells.
        assert!(matches!(parse_one("a :: b"), ScriptLine::Row(_)));
    }

    #[test]
    fn a_quote_in_the_text_of_a_cell_is_only_a_letter() {
        // Copied HTML cut in the middle of an attribute, shown with buttons beside it: the
        // `="` of the text opens no quoted value, so the cells after it stay cells.
        let ScriptLine::Cells(cells) = parse_one(
            ":: <a href=\"https://exam | fill=true action=copy:1 tooltip=\"<a href='https://exam\" :: T | action=del:1 :: P | under=true action=pin:1",
        ) else {
            panic!("cells");
        };
        assert_eq!(cells.len(), 3, "{cells:?}");
        assert_eq!(cells[0].text, "<a href=\"https://exam");
        assert_eq!(cells[0].action, Some(RowAction::Script("copy:1".into())));
        assert_eq!(cells[0].tooltip.as_deref(), Some("<a href='https://exam"));
        assert_eq!(cells[1].action, Some(RowAction::Script("del:1".into())));
        assert_eq!(cells[2].action, Some(RowAction::Script("pin:1".into())));
        // The same for an apostrophe after `=`.
        let ScriptLine::Cells(cells) = parse_one(":: x='y | action=a :: B | action=b") else {
            panic!("cells");
        };
        assert_eq!(cells.len(), 2, "{cells:?}");
        assert_eq!(cells[0].text, "x='y");
    }

    #[test]
    fn sliders() {
        let ScriptLine::Cells(cells) =
            parse_one(":: 🔊 | action=mute :: | slider=0.25 action=volume")
        else {
            panic!("cells");
        };
        assert_eq!(cells[0].slider, None);
        assert_eq!(cells[1].slider, Some(0.25));
        assert_eq!(cells[1].action, Some(RowAction::Script("volume".into())));
        assert_eq!(row("x | slider=3").slider, Some(1.0));
        assert_eq!(row("x | slider=-1").slider, Some(0.0));
        assert_eq!(row("x | slider=abc").slider, None);
    }

    #[test]
    fn cell_width_and_alignment() {
        let r = row("27% | width=44 align=right");
        assert_eq!((r.width, r.align), (Some(44.0), 1.0));
        let r = row("x | width=-3 align=center");
        assert_eq!((r.width, r.align), (None, 0.5));
        let r = row("x | align=up");
        assert_eq!((r.width, r.align), (None, 0.0));
        assert!(row("x | checked=true").checked);
        assert!(!row("x | checked=false").checked);
        let r = row("word | bold=true gap=4");
        assert!(r.bold);
        assert_eq!(r.gap, Some(4.0));
        assert_eq!(row("x | gap=-1").gap, None);
        assert!(!row("x").bold);
        assert_eq!(row("Online | checkbox=true").checkbox, Some(true));
        assert_eq!(row("Online | checkbox=false").checkbox, Some(false));
        assert_eq!(row("Online").checkbox, None);
        let r = row("Song | action=sel:3 dblaction=playitem:3");
        assert_eq!(r.action, Some(RowAction::Script("sel:3".into())));
        assert_eq!(r.dbl_action.as_deref(), Some("playitem:3"));
        assert_eq!(row("x | dblaction=").dbl_action, None);
    }

    #[test]
    fn tooltips_break_lines_at_backslash_n() {
        let r = row("x | action=a tooltip=\"Next track\\nSong - Title.mp3\"");
        assert_eq!(r.tooltip.as_deref(), Some("Next track\nSong - Title.mp3"));
        assert_eq!(row("x | tooltip=plain").tooltip.as_deref(), Some("plain"));
    }

    #[test]
    fn rows_that_split_the_pinned_part_from_the_scrolling_one() {
        let r = row(" | pane=playlist:50 hidden=true");
        assert_eq!(r.pane.as_deref(), Some("playlist:50"));
        assert!(r.hidden && r.follow.is_none());
        let r = row(" | follow=12 hidden=true");
        assert_eq!(r.follow.as_deref(), Some("12"));
        assert_eq!(row("x | pane=").pane, None, "an empty key is no key");
        assert_eq!(row("Plain row").pane, None);
    }

    #[test]
    fn images_and_the_prefix_of_cells() {
        let r = row(" | image=\"C:\\My Music\\cover.jpg\" height=120");
        assert_eq!(r.text, "");
        assert_eq!(r.image.as_deref(), Some("C:\\My Music\\cover.jpg"));
        assert_eq!(r.height, Some(120.0));
        assert_eq!(row("x | height=0").height, None);
        assert_eq!(row("x").image, None);
        // Only `::` followed by a space (or alone) makes a row of cells.
        assert!(is_cells_line(":: a | action=x"));
        assert!(is_cells_line("  ::\ta"));
        assert!(!is_cells_line("::1"));
        assert!(!is_cells_line("::ffff:192.168.0.1 | copy=x"));
        assert!(matches!(parse_one("::1  localhost"), ScriptLine::Row(_)));
    }

    #[test]
    fn a_cell_may_hold_a_picture() {
        let ScriptLine::Cells(cells) = parse_one(
            ":: | image=\"C:\\a b\\p.png\" height=80 width=280 action=copy:3 :: X | action=del:3",
        ) else {
            panic!("a row of cells");
        };
        assert_eq!(cells.len(), 2);
        assert_eq!(cells[0].image.as_deref(), Some("C:\\a b\\p.png"));
        assert_eq!(cells[0].height, Some(80.0));
        assert_eq!(cells[0].width, Some(280.0));
        assert_eq!(cells[0].action, Some(RowAction::Script("copy:3".into())));
        assert_eq!(cells[1].image, None);
    }

    #[test]
    fn cells_that_fill_and_cells_that_go_under() {
        let ScriptLine::Cells(cells) = parse_one(
            ":: Long text | fill=true action=copy:1 :: T | action=del:1 :: P | under=true action=pin:1",
        ) else {
            panic!("a row of cells");
        };
        assert!(cells[0].fill && !cells[0].under);
        assert!(!cells[1].fill && !cells[1].under);
        assert!(cells[2].under && !cells[2].fill);
        assert!(!row("x").fill && !row("x").under);
    }

    #[test]
    fn colours() {
        assert_eq!(color_rgb("#102030", false), Some([0x10, 0x20, 0x30]));
        assert_eq!(color_rgb("RED", false), Some([0xC4, 0x2B, 0x1C]));
        assert_ne!(color_rgb("red", true), color_rgb("red", false));
        assert_eq!(color_rgb("gray", true), Some([0xC5, 0xC5, 0xC5]));
        assert_eq!(color_rgb("#12", false), None);
        assert_eq!(color_rgb("chartreuse", false), None);
    }

    #[test]
    fn a_forged_title_reads_as_a_run_row() {
        // What the GitHub example of 0.3.0 to 0.3.3 printed for the issue title
        // `x | run=calc.exe r=' k=v`: the title's quote swallows the script's own parameters.
        let r = row(
            "#12  x | run=calc.exe r=' k=v | href=https://github.com/a/b/issues/12 icon=🟢 \
             tooltip=\"mallory: x | run=calc.exe r=' k=v\"",
        );
        assert_eq!(r.text, "#12  x");
        let action = r.action.unwrap();
        assert_eq!(
            action,
            RowAction::Run {
                program: "calc.exe".into(),
                args: Vec::new(),
            }
        );
        // The parser cannot tell, so the click is refused unless the script's header allows it.
        assert!(!click_allowed(&action, TargetKind::Other, false));
        assert!(click_allowed(&action, TargetKind::Other, true));
    }

    #[test]
    fn rows_start_programs_only_when_the_script_allows_it() {
        use TargetKind::*;
        let run = RowAction::Run {
            program: "notepad.exe".into(),
            args: Vec::new(),
        };
        let href = RowAction::Href(String::new());
        let open = RowAction::Open(String::new());
        let copy = RowAction::Copy("text".into());
        let script = RowAction::Script("toggle".into());
        // (action, target, without the header line); with it everything is allowed.
        let cases = [
            (&run, Other, false),
            (&run, Web, false),
            (&href, Web, true),
            (&href, Folder, false),
            (&href, Document, false),
            (&href, Other, false),
            (&open, Web, true),
            (&open, Folder, true),
            (&open, Document, true),
            (&open, Other, false),
            (&copy, Other, true),
            (&script, Other, true),
        ];
        for (action, target, without) in cases {
            assert_eq!(
                click_allowed(action, target, false),
                without,
                "{action:?} {target:?}"
            );
            assert!(click_allowed(action, target, true), "{action:?} {target:?}");
        }
    }

    #[test]
    fn web_addresses() {
        assert!(is_web_address("https://github.com/a/b/issues/12"));
        assert!(is_web_address("HTTP://example.com"));
        for other in [
            "file:///C:/Windows/System32/calc.exe",
            "ms-settings:display",
            "javascript:alert(1)",
            "https:/example.com",
            " https://example.com",
            "https://example.com/\" --some-switch \"",
            "https://example.com/a b",
            "https://example.com/\u{7}",
            "calc.exe",
            "C:\\Users",
            "ht",
            "",
        ] {
            assert!(!is_web_address(other), "{other}");
        }
    }

    #[test]
    fn a_script_names_its_fence() {
        assert_eq!(
            script_title("# <pecofence.title>Clipboard History</pecofence.title>\n# more")
                .as_deref(),
            Some("Clipboard History")
        );
        assert_eq!(
            script_title("// <pecofence.title>  Spaces  </pecofence.title>").as_deref(),
            Some("Spaces")
        );
        assert_eq!(script_title("# no tag"), None);
        assert_eq!(script_title("# <pecofence.title></pecofence.title>"), None);
        assert_eq!(script_title("# <pecofence.title>never closed"), None);
        assert_eq!(
            script_title("<pecofence.title>two\nlines</pecofence.title>"),
            None
        );
    }

    #[test]
    fn allow_tag() {
        assert!(allows_run(
            "# <pecofence.allow>run</pecofence.allow>\n\"Notepad | run=notepad.exe\""
        ));
        assert!(allows_run(
            ":: <pecofence.type>streamable</pecofence.type>\n:: <pecofence.allow>run</pecofence.allow>"
        ));
        assert!(!allows_run("# a plain script"));
        assert!(!allows_run("# <pecofence.allow>open</pecofence.allow>"));
    }

    #[test]
    fn streamable_tag() {
        assert!(is_streamable(
            "# <swiftbar.type>streamable</swiftbar.type>\nwhile ..."
        ));
        assert!(is_streamable(
            "# <pecofence.type>streamable</pecofence.type>"
        ));
        assert!(!is_streamable("# a plain script"));
    }

    #[test]
    fn a_plugins_colour_reads_as_before_and_with_alpha() {
        // Every form read before colours had alpha, each as before, in both shades.
        let names = [
            "red", "green", "orange", "amber", "yellow", "blue", "purple", "gray", "grey",
        ];
        for dark in [false, true] {
            for name in
                names
                    .iter()
                    .copied()
                    .chain(["RED", " Blue ", "#0078D4", "#0078d4", " #ffffff "])
            {
                let [r, g, b] = color_rgb(name, dark).unwrap_or_else(|| panic!("{name}"));
                assert_eq!(plugin_rgba(name, dark), Some([r, g, b, 255]), "{name}");
            }
        }
        assert_eq!(plugin_rgba("red", false), Some([0xC4, 0x2B, 0x1C, 255]));
        assert_eq!(plugin_rgba("red", true), Some([0xFF, 0x99, 0xA4, 255]));
        assert_eq!(plugin_rgba("#0078D4", true), Some([0x00, 0x78, 0xD4, 255]));
        // What was not read before and says nothing of alpha is not read now: a drawing step
        // with such a fill keeps its outline.
        for not_read in [
            "#fff",
            "#FFF",
            "rgb(255, 255, 255)",
            "rgb(255 255 255)",
            "transparent",
            "white",
            "",
            "#12345",
            "rgba(1,2)",
        ] {
            assert_eq!(plugin_rgba(not_read, false), None, "{not_read}");
        }
        // With alpha.
        assert_eq!(
            plugin_rgba("#0078d480", false),
            Some([0x00, 0x78, 0xD4, 0x80])
        );
        assert_eq!(plugin_rgba("#f008", true), Some([255, 0, 0, 0x88]));
        assert_eq!(
            plugin_rgba("rgba(0, 120, 212, 0.5)", false),
            Some([0, 120, 212, 128])
        );
        assert_eq!(
            plugin_rgba("rgb(0 120 212 / 50%)", false),
            Some([0, 120, 212, 128])
        );
        assert_eq!(
            plugin_rgba("RGBA(0,120,212,1)", false),
            Some([0, 120, 212, 255])
        );
        assert_eq!(plugin_rgba("#00000000", false), Some([0, 0, 0, 0]));
    }
}
