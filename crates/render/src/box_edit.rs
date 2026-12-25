//! A box that is typed in (a light plugin's text box that the fence itself types in): the
//! selection under its text, the composition's underline and the caret, and where the text
//! was drawn, which the window's hit tests and the input method's place go by.
//!
//! After Microsoft's PadWrite sample (microsoft/Windows-classic-samples, MIT:
//! Samples/Win7Samples/multimedia/DirectWrite/PadWrite/TextEditor.cpp, DrawPage and
//! GetCaretRect): the selection's rectangles from the layout behind the text, the caret a
//! filled rectangle.

use super::*;

/// The width a one-line text of a box that is typed in is laid out in: it never wraps.
pub(super) const ONE_LINE: f32 = 100_000.0;

/// What a box that is typed in shows over its text. Places are UTF-16 units of the row's
/// text as it is drawn (the composition included).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EditDraw {
    pub selection: (u32, u32),
    /// The word the input method is composing: underlined.
    pub composition: Option<(u32, u32)>,
    /// The clause of it that is being converted: a thicker line (ImmPad's attributes).
    pub clause: Option<(u32, u32)>,
    /// None while the caret is blinked off.
    pub caret: Option<u32>,
    /// The caret stands at the end of the line before its place: End on a wrapped line.
    pub caret_after: bool,
    /// The caret's width in pixels: Windows' own (Settings, Accessibility, Text cursor).
    pub caret_px: u32,
    /// How far the text is moved to the left and up (DIPs).
    pub scroll: (f32, f32),
}

/// The caret's rectangle (no width) at place `at` of `layout`; with `after` at the trailing
/// edge of the character before it (PadWrite GetCaretRect).
pub fn caret_rect(layout: &TextLayout, at: u32, after: bool) -> Rect {
    match (after, at.checked_sub(1)) {
        (true, Some(before)) => layout.caret_bounds(before, true),
        _ => layout.caret_bounds(at, false),
    }
}

/// Where the text of the box that is typed in was drawn: the row, the text's layout, the
/// layout's origin and the room the text shows in (surface DIPs, as the painted records).
#[derive(Clone)]
pub struct EditPlaced {
    pub row: usize,
    pub layout: TextLayout,
    pub origin: (f32, f32),
    pub room: Rect,
    /// The whole box: a press in it is a press in the box.
    pub field: Rect,
}

impl FenceChrome {
    /// What the [`Self::draw_script`] that just ran drew of the box that is typed in: where its
    /// text was drawn (None when nothing of its row showed) and where its row stood (surface
    /// DIPs), shown or not: scrolled out of its region or of the fence. The fence that drew
    /// takes both right after its drawing: every fence draws with this one object, and the
    /// next drawing, of whichever fence, starts from nothing.
    pub fn take_edit(&self) -> (Option<EditPlaced>, Option<(usize, Rect)>) {
        let placed = (self.edit_placed.try_borrow_mut().ok()).and_then(|mut p| p.take());
        (placed, self.edit_row.take())
    }

    /// Draws the text of a box that is typed in: `layout` (its whole text on one line, or
    /// wrapped at the room's width) from `at`, cut at `room`, in `color`.
    pub(super) fn paint_edit(
        &self,
        session: &DrawingSession<'_>,
        (theme, px): (&Theme, Px),
        (row, edit): (usize, &EditDraw),
        layout: &TextLayout,
        at: Vector2,
        (room, field): (Rect, Rect),
        color: ColorF,
    ) -> Result<()> {
        let origin = Vector2::new(at.x - edit.scroll.0, at.y - edit.scroll.1);
        if let Ok(mut placed) = self.edit_placed.try_borrow_mut() {
            *placed = Some(EditPlaced {
                row,
                layout: layout.clone(),
                origin: (origin.x, origin.y),
                room,
                field,
            });
        }
        let _clip = pecofence_platform::d2d::push_axis_aligned_clip(
            session.raw(),
            room.left,
            room.top,
            room.right,
            room.bottom,
        )?;
        let brush = session.create_solid_brush(with_alpha(theme.accent, 0.4))?;
        let moved =
            |r: Rect| Rect::from_xywh(origin.x + r.left, origin.y + r.top, r.width(), r.height());
        let (from, to) = edit.selection;
        if to > from {
            for r in layout.range_rects(from, to - from) {
                session.fill_rect(&moved(r), &brush);
            }
        }
        brush.set_color(color);
        session.draw_text_layout_color(origin, layout, &brush);
        // A thin line under the word being composed, a thicker one under the clause that is
        // being converted: a text's underline, one DIP under the baseline (at the line's
        // bottom it met the caret in a corner, and the word looked framed).
        let under = layout.baseline() + 1.0;
        for ((from, to), thick) in [(edit.composition, 1.0), (edit.clause, 2.0)]
            .into_iter()
            .filter_map(|(range, thick)| Some((range.filter(|c| c.1 > c.0)?, thick)))
        {
            // (Whole pixels: a line between two pixels is a grey smear.)
            let thick = (thick * px.scale).round().max(1.0) / px.scale;
            for r in layout.range_rects(from, to - from) {
                let r = moved(r);
                session.fill_rect(
                    &Rect::from_xywh(r.left, px.snap(r.top + under), r.width(), thick),
                    &brush,
                );
            }
        }
        if let Some(caret) = edit.caret {
            let r = moved(caret_rect(layout, caret, edit.caret_after));
            let (top, wide) = (px.snap(r.top), edit.caret_px.max(1) as f32 / px.scale);
            session.fill_rect(
                &Rect::from_xywh(px.snap(r.left), top, wide, px.snap(r.bottom) - top),
                &brush,
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_one_line_box_shows_one_line_that_stays_in_its_frame() {
        let _ole = pecofence_platform::com::OleGuard::init().unwrap();
        let chrome = FenceChrome::new().unwrap();
        let body = &chrome.tool_text(1).body;
        let texts = [
            "2027-01-15",
            "a rather long text that does not fit its box",
            "季度报告 2026-12-31",
        ];
        for text in texts {
            for scale in [1.0, 1.25, 1.5] {
                for width in 40..200 {
                    let width = width as f32;
                    let shown = chrome.fit_box_line(text, body, width, scale).unwrap();
                    let layout = chrome.layout_typed(&shown, body, ONE_LINE, scale).unwrap();
                    let m = layout.metrics();
                    // (Up to 2 DIPs and what the second cut is off by: a box's padding is 11.)
                    assert!(
                        m.line_count == 1 && m.width <= width + 6.0,
                        "{shown} at {width}, {scale}: {} wide, {} lines",
                        m.width,
                        m.line_count
                    );
                }
            }
        }
    }
}
