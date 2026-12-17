//! The text of a box that PecoFence types in itself (a light plugin's text box): the text
//! as UTF-16 units, the selection's two ends, and the input method's composition, which is
//! kept apart from the text until its result is accepted. No window and no layout here: the
//! fence's window feeds it keys and the input method's messages and draws what it holds.
//!
//! After Microsoft's samples in microsoft/Windows-classic-samples (MIT): PadWrite
//! (Samples/Win7Samples/multimedia/DirectWrite/PadWrite/TextEditor.cpp: OnKeyPress,
//! OnKeyCharacter, SetSelection) and ImmPad level 3
//! (Samples/Win7Samples/winui/input/tsf/tsfapps/immpad-level3-step3/TextEditor.cpp:
//! UpdateComposition, InsertResultAtComposition, ClearAttrAndClauseInfo). The steps Ctrl+Z
//! goes back through are the note editor's (`note::EditHistory`), and so is its word rule.

use crate::note::{EditHistory, EditState};

/// What a box takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// One line: a text that is put in ends at its first line break.
    Line,
    /// Several lines; a line break is a line feed.
    Lines,
    /// One line of digits, signs, a point and an exponent.
    Number,
}

/// A word the input method is composing: its string as it stands, the caret's place in it,
/// an attribute a unit (1: the clause being converted), and the part of the text it stands
/// for (the selection when it began), which its result replaces and a cancel leaves.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Composition {
    pub text: Vec<u16>,
    pub cursor: usize,
    pub attrs: Vec<u8>,
    pub range: (usize, usize),
}

/// What the fence draws: the text with the composition in the place of the part it stands
/// for, the caret's place in that, the selection (empty while a word is composed) and the
/// composition's part of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub units: Vec<u16>,
    pub caret: usize,
    pub selection: (usize, usize),
    pub composition: Option<(usize, usize)>,
}

#[derive(Debug)]
pub struct TextEdit {
    units: Vec<u16>,
    anchor: usize,
    caret: usize,
    kind: Kind,
    /// The most units the box holds.
    max: usize,
    comp: Option<Composition>,
    /// Where a result string goes that comes after its composition ended (the Korean input
    /// method's last syllable): the ended composition's part of the text, until the text or
    /// the caret changes otherwise.
    late: Option<(usize, usize)>,
    history: EditHistory,
}

/// A character's kind for the word rule, as `note::word_at` sorts them: a line break, a
/// blank, a letter or digit (half of a surrogate pair too), anything else.
fn class(u: u16) -> u8 {
    match char::from_u32(u32::from(u)) {
        Some('\n') => 0,
        Some(c) if c.is_whitespace() => 1,
        Some(c) if c.is_alphanumeric() => 2,
        None => 2,
        Some(_) => 3,
    }
}

/// A mark that stands on the letter before it: Backspace takes it off alone.
pub fn combining(u: u16) -> bool {
    matches!(u, 0x0300..=0x036F | 0x0483..=0x0489 | 0x0591..=0x05BD | 0x064B..=0x065F
        | 0x0E31 | 0x0E34..=0x0E3A | 0x0E47..=0x0E4E | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF
        | 0x20D0..=0x20F0 | 0x3099..=0x309A | 0xFE20..=0xFE2F)
}

fn high(u: u16) -> bool {
    (0xD800..0xDC00).contains(&u)
}

fn low(u: u16) -> bool {
    (0xDC00..0xE000).contains(&u)
}

impl TextEdit {
    /// A box holding `text`, the caret after it.
    pub fn new(text: &str, kind: Kind, max: usize) -> Self {
        let mut edit = Self {
            units: Vec::new(),
            anchor: 0,
            caret: 0,
            kind,
            max,
            comp: None,
            late: None,
            history: EditHistory::default(),
        };
        edit.units = edit.cleaned(&text.encode_utf16().collect::<Vec<_>>(), max);
        edit.caret = edit.units.len();
        edit.anchor = edit.caret;
        edit
    }

    pub fn text(&self) -> String {
        String::from_utf16_lossy(&self.units)
    }

    pub fn len(&self) -> usize {
        self.units.len()
    }

    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
    }

    /// The selection as (first unit, one past the last); equal for a bare caret.
    pub fn selection(&self) -> (usize, usize) {
        (self.anchor.min(self.caret), self.anchor.max(self.caret))
    }

    pub fn caret(&self) -> usize {
        self.caret
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn units(&self) -> &[u16] {
        &self.units
    }

    /// The selected text, for the clipboard.
    pub fn selected(&self) -> String {
        let (from, to) = self.selection();
        String::from_utf16_lossy(&self.units[from..to])
    }

    fn state(&self) -> EditState {
        (self.text(), self.anchor, self.caret)
    }

    /// [`Self::replace`] as a step Ctrl+Z goes back over (a run of typing is one step).
    fn edit(&mut self, range: (usize, usize), text: &[u16]) -> bool {
        let before = self.state();
        let changed = self.replace(range, text);
        if changed {
            self.history.record(&before, &self.text());
        }
        changed
    }

    /// Ctrl+Z (`back`) or Ctrl+Y: the text and the selection of the step before or after.
    /// True when there was one.
    pub fn undo(&mut self, back: bool) -> bool {
        let now = self.state();
        let to = match back {
            true => self.history.undo(now),
            false => self.history.redo(now),
        };
        let Some((text, anchor, caret)) = to else {
            return false;
        };
        self.units = text.encode_utf16().collect();
        (self.anchor, self.caret) = (anchor.min(self.units.len()), caret.min(self.units.len()));
        self.late = None;
        true
    }

    /// How many steps Ctrl+Z and Ctrl+Y can go.
    pub fn steps(&self) -> (usize, usize) {
        self.history.depth()
    }

    pub fn composition(&self) -> Option<&Composition> {
        self.comp.as_ref()
    }

    pub fn shown(&self) -> Shown {
        match &self.comp {
            Some(c) => {
                let (from, to) = c.range;
                let mut units = self.units[..from].to_vec();
                units.extend(&c.text);
                units.extend(&self.units[to..]);
                let caret = from + c.cursor.min(c.text.len());
                Shown {
                    units,
                    caret,
                    selection: (caret, caret),
                    composition: Some((from, from + c.text.len())),
                }
            }
            None => Shown {
                units: self.units.clone(),
                caret: self.caret,
                selection: self.selection(),
                composition: None,
            },
        }
    }

    /// What of `text` the box takes when at most `room` units fit: a one-line box up to the
    /// first line break, a number box its own characters, a box of several lines with
    /// line feeds for line breaks; nothing under 0x20 but a tab and, there, the line feed;
    /// cut at a character's end. One rule for typed characters, a paste and a result string.
    fn cleaned(&self, text: &[u16], room: usize) -> Vec<u16> {
        let mut out: Vec<u16> = Vec::new();
        let mut units = text.iter().copied().peekable();
        while let Some(u) = units.next() {
            let unit = match (u, self.kind) {
                (0x0D | 0x0A, Kind::Line | Kind::Number) => break,
                (0x0D, Kind::Lines) => {
                    if units.peek() == Some(&0x0A) {
                        units.next();
                    }
                    0x0A
                }
                (0x0A | 0x09, _) => u,
                (u, _) if u < 0x20 || u == 0x7F => continue,
                (u, Kind::Number) => match char::from_u32(u32::from(u)) {
                    Some(c) if c.is_ascii_digit() || "+-.eE".contains(c) => u,
                    _ => continue,
                },
                (u, _) => u,
            };
            out.push(unit);
        }
        if out.len() > room {
            let mut end = room;
            if end > 0 && high(out[end - 1]) {
                end -= 1;
            }
            out.truncate(end);
        }
        out
    }

    /// `text` takes the place of units `from..to`, as far as the box takes it; the caret
    /// stands after it. True when the text changed.
    fn replace(&mut self, (from, to): (usize, usize), text: &[u16]) -> bool {
        let (from, to) = (from.min(self.units.len()), to.min(self.units.len()));
        let room = self.max.saturating_sub(self.units.len() - (to - from));
        let put = self.cleaned(text, room);
        let changed = to > from || !put.is_empty();
        self.caret = from + put.len();
        self.anchor = self.caret;
        self.units.splice(from..to, put);
        self.late = None;
        changed
    }

    /// Typed or pasted text takes the place of the selection. True when the text changed.
    pub fn insert(&mut self, text: &[u16]) -> bool {
        self.edit(self.selection(), text)
    }

    /// Units `from..to` go (a cluster the layout named, a word). True when the text changed.
    pub fn remove(&mut self, from: usize, to: usize) -> bool {
        from < to && self.edit((from, to), &[])
    }

    /// The whole text becomes `text` (a number box's arrows), the caret after it.
    pub fn set_all(&mut self, text: &str) -> bool {
        let units: Vec<u16> = text.encode_utf16().collect();
        units != self.units && self.edit((0, self.units.len()), &units)
    }

    /// Backspace (`back`) or Delete: the selection goes, or the character before or after
    /// the caret (a surrogate pair as one). True when the text changed.
    pub fn delete(&mut self, back: bool) -> bool {
        let (from, to) = self.selection();
        if from != to {
            return self.edit((from, to), &[]);
        }
        let range = if back {
            let pair = from >= 2 && low(self.units[from - 1]) && high(self.units[from - 2]);
            (from.saturating_sub(if pair { 2 } else { 1 }), from)
        } else {
            let pair = from + 1 < self.units.len() && high(self.units[from]);
            (
                from,
                (from + if pair { 2 } else { 1 }).min(self.units.len()),
            )
        };
        range.0 != range.1 && self.edit(range, &[])
    }

    /// The caret goes to `at` (never between the halves of a pair); `extend` keeps the
    /// selection's other end.
    pub fn move_to(&mut self, at: usize, extend: bool) {
        let mut at = at.min(self.units.len());
        if at > 0 && at < self.units.len() && low(self.units[at]) && high(self.units[at - 1]) {
            at -= 1;
        }
        self.caret = at;
        if !extend {
            self.anchor = at;
        }
        self.late = None;
        self.history.break_run();
    }

    /// Units `from..to` are selected, the caret at `to`.
    pub fn select(&mut self, from: usize, to: usize) {
        self.move_to(from, false);
        self.move_to(to, true);
    }

    /// Where Ctrl+Right (`forward`) or Ctrl+Left puts the caret: the start of the next word,
    /// or of the word before the caret (the note editor's kinds of characters).
    pub fn word_stop(&self, forward: bool) -> usize {
        let (u, mut i) = (&self.units, self.caret);
        if forward {
            match u.get(i).map(|c| class(*c)) {
                Some(0) => i += 1,
                Some(kind) => {
                    while i < u.len() && class(u[i]) == kind && kind != 1 {
                        i += 1;
                    }
                }
                None => {}
            }
            while i < u.len() && class(u[i]) == 1 {
                i += 1;
            }
        } else {
            while i > 0 && class(u[i - 1]) == 1 {
                i -= 1;
            }
            match i.checked_sub(1).map(|b| class(u[b])) {
                Some(0) if i == self.caret => i -= 1,
                Some(kind) if kind > 1 => {
                    while i > 0 && class(u[i - 1]) == kind {
                        i -= 1;
                    }
                }
                _ => {}
            }
        }
        i
    }

    /// The word a double click at `at` takes (`note::word_at`: without the blank after it),
    /// or with `whole` the line a triple click takes: all of a one-line box, a paragraph of a
    /// box of several lines.
    pub fn span_at(&self, at: usize, whole: bool) -> (usize, usize) {
        if !whole {
            return crate::note::word_at(&self.text(), at);
        }
        let at = at.min(self.units.len());
        let from = (self.units[..at].iter().rposition(|u| *u == 0x0A)).map_or(0, |i| i + 1);
        let to =
            (self.units[at..].iter().position(|u| *u == 0x0A)).map_or(self.units.len(), |i| at + i);
        (from, to)
    }

    /// Left (`forward` false) or Right by one character. Without `extend` a selection
    /// collapses to its end on that side.
    pub fn step(&mut self, forward: bool, extend: bool) {
        let (from, to) = self.selection();
        if !extend && from != to {
            return self.move_to(if forward { to } else { from }, false);
        }
        let at = self.caret;
        let next = if forward {
            let pair = at + 1 < self.units.len() && high(self.units[at]);
            (at + if pair { 2 } else { 1 }).min(self.units.len())
        } else {
            let pair = at >= 2 && low(self.units[at - 1]) && high(self.units[at - 2]);
            at.saturating_sub(if pair { 2 } else { 1 })
        };
        self.move_to(next, extend);
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.units.len();
        self.late = None;
    }

    /// The input method starts a word: it stands for the selection from now.
    pub fn compose_start(&mut self) {
        self.comp = Some(Composition {
            range: self.selection(),
            ..Composition::default()
        });
        self.late = None;
    }

    /// The word as it stands now. A composition whose start was not told starts here.
    pub fn compose(&mut self, text: &[u16], cursor: usize, attrs: &[u8]) {
        if self.comp.is_none() {
            let range = self.late.take().unwrap_or(self.selection());
            self.comp = Some(Composition {
                range,
                ..Composition::default()
            });
        }
        if let Some(c) = self.comp.as_mut() {
            c.text = text.to_vec();
            c.cursor = cursor;
            c.attrs = attrs.to_vec();
        }
    }

    /// The input method's result string: it takes the place of the part the composition
    /// stands for (or stood for, when it has ended; else of the selection), and a word that
    /// goes on being composed stands after it. True when the text changed.
    pub fn compose_result(&mut self, text: &[u16]) -> bool {
        let range = match (&self.comp, self.late) {
            (Some(c), _) => c.range,
            (None, Some(late)) => late,
            (None, None) => self.selection(),
        };
        let changed = self.edit(range, text);
        if let Some(c) = self.comp.as_mut() {
            c.range = (self.caret, self.caret);
        }
        changed
    }

    /// The composition is over: with no result the text is as it was before it (the
    /// selection too). A result that still comes goes where the word stood.
    pub fn compose_end(&mut self) {
        if let Some(c) = self.comp.take() {
            self.late = Some(c.range);
        }
    }

    pub fn composing(&self) -> bool {
        self.comp.as_ref().is_some_and(|c| !c.text.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn line(text: &str) -> TextEdit {
        TextEdit::new(text, Kind::Line, 4096)
    }

    #[test]
    fn typing_replaces_the_selection_and_the_caret_follows() {
        let mut e = line("abcd");
        assert_eq!((e.caret(), e.selection()), (4, (4, 4)));
        e.move_to(1, false);
        e.move_to(3, true);
        assert!(e.insert(&u("X")));
        assert_eq!((e.text().as_str(), e.caret()), ("aXd", 2));
        assert!(!e.insert(&[]));
    }

    #[test]
    fn backspace_and_delete_take_a_surrogate_pair_as_one() {
        let mut e = line("a😀b");
        e.move_to(3, false);
        assert!(e.delete(true));
        assert_eq!(e.text(), "ab");
        let mut e = line("a😀b");
        e.move_to(1, false);
        assert!(e.delete(false));
        assert_eq!(e.text(), "ab");
        e.move_to(0, false);
        assert!(!e.delete(true));
        e.move_to(2, false);
        assert!(!e.delete(false));
    }

    #[test]
    fn the_caret_never_stands_inside_a_pair() {
        let mut e = line("a😀b");
        e.move_to(2, false);
        assert_eq!(e.caret(), 1);
        e.step(true, false);
        assert_eq!(e.caret(), 3);
        e.step(false, true);
        assert_eq!(e.selection(), (1, 3));
        // Without Shift a selection collapses to the side of the key.
        e.step(false, false);
        assert_eq!(e.selection(), (1, 1));
    }

    #[test]
    fn a_one_line_box_takes_a_paste_up_to_its_first_line_break() {
        let mut e = line("");
        e.insert(&u("ab\tcd\r\nef"));
        assert_eq!(e.text(), "ab\tcd");
        let mut e = TextEdit::new("", Kind::Lines, 4096);
        e.insert(&u("ab\r\ncd\ref\u{1}"));
        assert_eq!(e.text(), "ab\ncd\nef");
    }

    #[test]
    fn a_number_box_takes_its_own_characters_only() {
        let mut e = TextEdit::new("", Kind::Number, 4096);
        e.insert(&u("1２a.5e-3 x"));
        assert_eq!(e.text(), "1.5e-3");
    }

    #[test]
    fn the_limit_counts_units_and_cuts_at_a_character() {
        let mut e = TextEdit::new("abc", Kind::Line, 5);
        // Two units of room: the emoji's pair does not fit after "d".
        e.insert(&u("d😀"));
        assert_eq!(e.text(), "abcd");
        // A selection's units count as room.
        e.select_all();
        e.insert(&u("123456"));
        assert_eq!(e.text(), "12345");
    }

    #[test]
    fn a_composition_is_shown_in_the_text_and_is_no_part_of_it() {
        let mut e = line("abcd");
        e.move_to(2, false);
        e.compose_start();
        e.compose(&u("ni'hao"), 6, &[0; 6]);
        assert_eq!(e.text(), "abcd");
        let s = e.shown();
        assert_eq!(String::from_utf16_lossy(&s.units), "abni'haocd");
        assert_eq!((s.caret, s.composition), (8, Some((2, 8))));
        assert!(e.composing());
        assert!(e.compose_result(&u("你好")));
        e.compose(&[], 0, &[]);
        e.compose_end();
        assert_eq!((e.text().as_str(), e.caret()), ("ab你好cd", 4));
        assert!(!e.composing());
    }

    #[test]
    fn a_cancelled_composition_leaves_the_selection_it_stood_for() {
        let mut e = line("日本 x");
        e.move_to(0, false);
        e.move_to(2, true);
        // A reconversion: the selected word becomes the composition.
        e.compose_start();
        e.compose(&u("にほん"), 3, &[1, 1, 1]);
        assert_eq!(String::from_utf16_lossy(&e.shown().units), "にほん x");
        e.compose(&[], 0, &[]);
        e.compose_end();
        assert_eq!((e.text().as_str(), e.selection()), ("日本 x", (0, 2)));
    }

    #[test]
    fn a_result_starts_the_next_word_after_it_and_one_after_the_end_goes_where_the_word_stood() {
        // Korean: the next key commits the syllable and starts the next in one message.
        let mut e = line("");
        e.compose_start();
        e.compose(&u("한"), 0, &[0]);
        e.compose_result(&u("한"));
        e.compose(&u("ㄱ"), 0, &[0]);
        assert_eq!(String::from_utf16_lossy(&e.shown().units), "한ㄱ");
        e.compose(&u("글"), 0, &[0]);
        // At Space the end comes before the last result.
        e.compose_end();
        assert_eq!(e.text(), "한");
        assert!(e.compose_result(&u("글")));
        assert_eq!((e.text().as_str(), e.caret()), ("한글", 2));
        // A result with no composition at all goes to the caret.
        e.insert(&u(" "));
        assert!(e.compose_result(&u("!")));
        assert_eq!(e.text(), "한글 !");
    }

    #[test]
    fn a_result_goes_through_the_box_s_rule_and_limit() {
        let mut e = TextEdit::new("12", Kind::Number, 4);
        e.compose_start();
        e.compose(&u("san"), 3, &[0; 3]);
        assert!(!e.compose_result(&u("三")));
        e.compose_end();
        assert_eq!(e.text(), "12");
        e.compose_start();
        assert!(e.compose_result(&u("3456")));
        assert_eq!(e.text(), "1234");
    }
    #[test]
    fn undo_goes_back_step_by_step_and_redo_forward() {
        let mut e = TextEdit::new("", Kind::Line, 100);
        for c in "ab".encode_utf16() {
            e.insert(&[c]);
        }
        e.insert(&u("pasted"));
        assert_eq!(e.text(), "abpasted");
        assert!(e.undo(true));
        assert_eq!(e.text(), "ab", "the paste is a step of its own");
        assert!(e.undo(true));
        assert_eq!(e.text(), "", "the run of typing is one step");
        assert!(!e.undo(true));
        assert!(e.undo(false));
        assert!(e.undo(false));
        assert_eq!(e.text(), "abpasted");
        e.undo(true);
        e.insert(&u("x"));
        assert!(!e.undo(false), "a new change drops what was undone");
    }

    #[test]
    fn a_composition_is_no_step_and_its_result_is_one() {
        let mut e = TextEdit::new("ab", Kind::Line, 100);
        e.compose_start();
        e.compose(&u("ni"), 2, &[0, 0]);
        e.compose(&u("nih"), 3, &[0, 0, 0]);
        e.compose_result(&u("\u{4f60}\u{597d}"));
        e.compose_end();
        assert_eq!(e.steps().0, 1);
        assert!(e.undo(true));
        assert_eq!(e.text(), "ab");
    }

    #[test]
    fn word_stops_as_the_edit_control_has_them() {
        let mut e = TextEdit::new("aa bb cc", Kind::Line, 100);
        e.move_to(0, false);
        assert_eq!(e.word_stop(true), 3);
        e.move_to(3, false);
        assert_eq!(e.word_stop(true), 6);
        assert_eq!(e.word_stop(false), 0);
        e.move_to(8, false);
        assert_eq!(e.word_stop(false), 6);
        assert_eq!(e.word_stop(true), 8);
        let mut e = TextEdit::new("ab\ncd", Kind::Lines, 100);
        e.move_to(2, false);
        assert_eq!(e.word_stop(true), 3);
        e.move_to(3, false);
        assert_eq!(e.word_stop(false), 2);
    }

    #[test]
    fn a_double_click_takes_the_word_and_a_triple_click_the_line() {
        let e = TextEdit::new("abcdef gh\nxy", Kind::Lines, 100);
        assert_eq!(e.span_at(2, false), (0, 6));
        assert_eq!(e.span_at(2, true), (0, 9));
        assert_eq!(e.span_at(11, true), (10, 12));
    }

    #[test]
    fn a_number_box_takes_a_stepped_value_as_one_step() {
        let mut e = TextEdit::new("5", Kind::Number, 100);
        assert!(e.set_all("6"));
        assert!(!e.set_all("6"));
        assert_eq!((e.text().as_str(), e.caret()), ("6", 1));
        e.undo(true);
        assert_eq!(e.text(), "5");
    }

    #[test]
    fn remove_and_select() {
        let mut e = TextEdit::new("abcdef", Kind::Line, 100);
        assert!(e.remove(1, 3));
        assert_eq!((e.text().as_str(), e.caret()), ("adef", 1));
        e.select(1, 3);
        assert_eq!(e.selected(), "de");
        assert!(combining(0x0301) && !combining(0x61));
    }
}
