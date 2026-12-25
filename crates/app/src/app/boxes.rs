//! The boxes that are typed in (the filter box, the name box of a fence or an icon, a plugin's
//! line, a note's editor) are windows of their own over a fence. What a click does to the fence
//! closes them first: they lose the keyboard. The command line, a script or Windows can delete
//! the fence, roll it up, hide it, move it or show another tab while one is typed in, and it
//! stayed where it had been then, over other icons or alone on the desktop.

use super::*;
use crate::rename::RenameTarget;
use crate::{filter_box, note_edit, rename};

impl App {
    /// After every batch of commands: an open box goes with its fence, and ends with its text,
    /// as after a click elsewhere, when its place is gone.
    pub(super) fn settle_typed_boxes(&mut self) {
        self.settle_filter_box();
        let name_box = rename::active_fence();
        let Some(fence) = name_box.or_else(note_edit::open_for) else {
            self.box_over = None;
            return;
        };
        // A fence's own name is in sight also while it is rolled up, and on every tab.
        let title = matches!(rename::active_target(), Some(RenameTarget::Fence(_)));
        let window = self.window_for(fence);
        let popup = name_box.map_or_else(note_edit::popup, |_| rename::popup());
        // None on its way: asked again when it has landed (`FenceBoundsChanged`, `GlideEnded`).
        let now = window
            .filter(|w| !w.rolling() && !w.move_pending())
            .map(|w| Seat::of(w, fence, title));
        let went = match (&self.box_over, &now, popup) {
            (Some(was), Some(now), Some(popup)) if was.fence == fence => {
                was.went_to(now, title, &window::window_rect(popup))
            }
            _ => Some((0, 0)),
        };
        let gone = place_gone(window, fence, !title).or_else(|| {
            went.is_none()
                .then_some("the fence has another window or size")
        });
        if let Some(why) = gone {
            tracing::info!(%fence, why, name_box = name_box.is_some(), "the box typed in: its place is gone, it ends");
            if name_box.is_some() {
                rename::end_active(true);
                // (Nothing to wait for: the title it covers is gone too.)
                rename::close_leaving();
            } else {
                note_edit::end_active(true);
            }
            self.box_over = None;
            return;
        }
        if now.is_some() {
            self.box_over = now;
        }
        if let (Some((dx, dy)), Some(popup)) = (went.filter(|by| *by != (0, 0)), popup) {
            tracing::debug!(%fence, dx, dy, "the box typed in goes with its fence");
            let r = window::window_rect(popup);
            let _ = window::move_window_to(popup, r.left + dx, r.top + dy);
        }
    }

    /// The same for the filter box, which knows the row it stands in. The filter stays.
    fn settle_filter_box(&self) {
        let Some(fence) = filter_box::active_fence() else {
            return;
        };
        let window = self.window_for(fence);
        // (The title row of a rolled-up fence is a place for it, a collapsed tab column is none.)
        let column = window.is_some_and(|w| w.tab_rail_dip() > 0.0);
        let gone = place_gone(window, fence, column).or_else(|| {
            let w = window.filter(|w| !w.rolling() && !w.move_pending())?;
            (!filter_box::follow(w.title_row_rect())).then_some("its row changed")
        });
        if let Some(why) = gone {
            tracing::info!(%fence, why, "filter box: its place is gone, it closes");
            filter_box::close();
        }
    }
}

/// Why a box over `fence` has no place any more; `inside`: it stands over what only the open
/// fence shows, with that tab in front.
fn place_gone(window: Option<&FenceWindow>, fence: FenceId, inside: bool) -> Option<&'static str> {
    let Some(w) = window else {
        return Some("the fence is deleted");
    };
    if !desktop::is_visible(w.hwnd()) {
        Some("the fence is hidden")
    } else if inside && w.active_fence() != fence {
        Some("another tab is shown")
    } else if inside && w.rests_rolled() {
        Some("the fence is rolled up")
    } else {
        None
    }
}

/// What the box typed in stands on: the window of its fence, and the point in it that the box
/// goes with.
#[derive(Clone, Copy)]
pub(super) struct Seat {
    fence: FenceId,
    hwnd: HWND,
    rect: RECT,
    /// The top left corner of the content, or where the text of the title starts.
    at: (i32, i32),
}

impl Seat {
    fn of(w: &FenceWindow, fence: FenceId, title: bool) -> Self {
        let rect = w.rect();
        let row = w.rail_row_screen_rect(fence).unwrap_or(rect);
        let text = title.then(|| w.title_text_place(fence)).flatten();
        Self {
            fence,
            hwnd: w.hwnd(),
            rect,
            at: text.map_or((rect.left, rect.top), |t| {
                (row.left + t.x, row.top + t.row_top)
            }),
        }
    }

    /// How far the box at `at` goes; None: its place is gone. In another
    /// window or another width the icons and the lines of a note stand elsewhere (a title does
    /// not), and a smaller fence may end above the box or left of its right edge.
    fn went_to(&self, now: &Self, title: bool, at: &RECT) -> Option<(i32, i32)> {
        let size = |r: &RECT| (r.right - r.left, r.bottom - r.top);
        let ((was_w, was_h), (w, h)) = (size(&self.rect), size(&now.rect));
        let by = (now.at.0 - self.at.0, now.at.1 - self.at.1);
        (self.hwnd == now.hwnd
            && (w == was_w || title && (w > was_w || at.right + by.0 <= now.rect.right))
            && (h >= was_h || at.top + by.1 < now.rect.bottom))
            .then_some(by)
    }
}

#[cfg(test)]
mod tests {
    use super::{FenceId, HWND, RECT, Seat};

    #[test]
    fn a_box_goes_along_until_its_place_is_gone() {
        let fence = FenceId::new_v4();
        let seat = |window: usize, (left, top, right, bottom)| Seat {
            fence,
            hwnd: HWND(window as *mut _),
            rect: RECT {
                left,
                top,
                right,
                bottom,
            },
            at: (left, top),
        };
        let was = seat(1, (160, 120, 560, 380));
        let at = seat(1, (172, 222, 516, 243)).rect;
        let went = |now, title| was.went_to(&now, title, &at);
        assert_eq!(went(was, false), Some((0, 0)));
        assert_eq!(went(seat(1, (400, 300, 800, 560)), false), Some((240, 180)));
        // Taller by its top edge (自动高度 of a fence that opens upward): the icons go up with it.
        assert_eq!(went(seat(1, (160, 20, 560, 380)), false), Some((0, -100)));
        // Lower: until the box would stand under it.
        assert_eq!(went(seat(1, (160, 120, 560, 230)), false), Some((0, 0)));
        assert_eq!(went(seat(1, (160, 120, 560, 200)), false), None);
        // Another width: the icons stand elsewhere, the title does not. Its box needs its room.
        assert_eq!(went(seat(1, (700, 400, 1200, 620)), false), None);
        assert_eq!(went(seat(1, (700, 400, 1200, 620)), true), Some((540, 280)));
        assert_eq!(went(seat(1, (700, 400, 1000, 620)), true), None);
        // A tab of another fence now, or a fence of its own.
        assert_eq!(went(seat(2, (160, 120, 560, 380)), true), None);
    }
}
