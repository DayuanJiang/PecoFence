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
        if let Some(why) = place_gone(window, fence, !title) {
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
        // On its way: asked again when it has landed (`FenceBoundsChanged`, `GlideEnded`).
        let Some(now) = window
            .filter(|w| !w.rolling() && !w.move_pending())
            .map(|w| w.rect())
        else {
            return;
        };
        let was = self.box_over.replace((fence, now));
        if let Some((dx, dy)) = was
            .filter(|(f, _)| *f == fence)
            .and_then(|(_, was)| moved_whole(&was, &now))
        {
            tracing::debug!(%fence, dx, dy, "the box typed in goes with its fence");
            if name_box.is_some() {
                rename::move_by(dx, dy);
            } else {
                note_edit::move_by(dx, dy);
            }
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

/// How far a fence went from `was` to `now`; None when it stayed or has another size.
fn moved_whole(was: &RECT, now: &RECT) -> Option<(i32, i32)> {
    let size = |r: &RECT| (r.right - r.left, r.bottom - r.top);
    let by = (now.left - was.left, now.top - was.top);
    (size(was) == size(now) && by != (0, 0)).then_some(by)
}

#[cfg(test)]
mod tests {
    use super::{RECT, moved_whole};

    #[test]
    fn a_box_goes_along_only_with_a_fence_that_moved_whole() {
        let r = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let was = r(160, 120, 560, 380);
        assert_eq!(moved_whole(&was, &r(400, 300, 800, 560)), Some((240, 180)));
        assert_eq!(moved_whole(&was, &was), None);
        // Taller by its own top edge (自动高度 of a fence that opens upward): the box stays.
        assert_eq!(moved_whole(&was, &r(160, 20, 560, 380)), None);
    }
}
