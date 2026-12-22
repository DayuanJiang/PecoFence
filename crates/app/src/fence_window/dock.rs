//! A fence docked at the left or right edge of the screen (停靠到屏幕两侧): rolled up, it
//! shows a small strip there, where the open fence has its upper corner, and opens from it
//! sideways and down. Everything else of a rolled fence (hover, drag dwell, search, saving) is the rolled fence's own.

use super::*;
use pecofence_render::fence_chrome::{DOCK_STRIP_H, DOCK_STRIP_W, DockLook};

impl FenceViewState {
    /// Only the strip of a docked fence shows: rolled up, no roll in flight.
    pub(super) fn strip_shows(&self) -> bool {
        self.dock.is_some() && self.rolled_up && self.roll_anim.is_none()
    }

    /// Rolled up, the fence is narrower than its title row could be: a left tab column or a strip.
    pub(super) fn rolls_sideways(&self) -> bool {
        self.tabs_on_rail() || self.dock.is_some()
    }

    /// A docked fence is on its way between the strip and the open fence.
    pub(super) fn dock_rolls(&self) -> bool {
        self.dock.is_some() && self.roll_anim.is_some()
    }

    /// Width and height of the strip (px).
    pub(super) fn strip_px(&self) -> (i32, i32) {
        let px = |dip: f32| (dip * self.scale()).round() as i32;
        (px(DOCK_STRIP_W), px(DOCK_STRIP_H))
    }

    /// Docked at the right edge: the right end stays while the width moves.
    pub(super) fn keeps_right(&self) -> bool {
        self.dock == Some(HorizontalAnchor::Right)
    }

    /// `r` made `w` px wide: its left edge stays, or the right one of a fence docked there.
    pub(super) fn at_width(&self, mut r: RECT, w: i32) -> RECT {
        r.left = roll::left_for_width(self.dock.unwrap_or_default(), &r, w);
        r.right = r.left + w;
        r
    }

    /// The width (px) the title row is laid out for: the window's, or the open fence's while a
    /// docked one opens or closes, so that its names and buttons do not move meanwhile.
    pub(super) fn row_w_px(&self) -> i32 {
        if self.dock_rolls() || self.strip_shows() {
            self.expanded_w_px
        } else {
            self.chrome_panel.size_px().0
        }
    }

    /// Where the open fence's left end lies in the window `w` px wide while a docked fence
    /// opens or closes: 0, or left of the window at the right edge of the screen.
    pub(super) fn row_x_px(&self, w: i32) -> i32 {
        if self.dock_rolls() && self.keeps_right() {
            w - self.expanded_w_px
        } else {
            0
        }
    }

    /// The window of a docked fence lies on its edge of the work area now (it is not being
    /// dragged away from it).
    pub(super) fn at_edge_side(&self) -> bool {
        let r = self.behavior.frame_rect(self.hwnd);
        let (x, y) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
        self.dock.is_some()
            && monitors::query(monitors::monitor_from_point(x, y)).is_some_and(|m| {
                if self.keeps_right() {
                    r.right >= m.work_area.right
                } else {
                    r.left <= m.work_area.left
                }
            })
    }

    /// One step of a roll at the right edge: the content stands where the open fence has it, so
    /// its icons keep their place on the screen while the window grows or shrinks over them.
    pub(super) fn place_docked_content(&mut self, w: i32) {
        if self.dock_rolls() && self.keeps_right() {
            self.content_x = self.rail_px() + self.row_x_px(w);
            let (x, y) = (self.content_x as f32, self.content_y as f32);
            self.content_panel.visual.set_offset(x, y, 0.0);
            self.layout_web();
        }
    }

    /// What the painter needs of a docked fence.
    pub(super) fn dock_look(&self, roll_t: f32, hover: f32) -> Option<DockLook> {
        self.dock?;
        let scale = self.scale();
        Some(DockLook {
            strip: roll_t.clamp(0.0, 1.0),
            hover,
            row_w: self.row_w_px() as f32 / scale,
            row_x: self.row_x_px(self.chrome_panel.size_px().0) as f32 / scale,
            right: self.keeps_right(),
            square: self.edge_side && !self.theme.liquid_glass,
        })
    }
}

impl FenceWindow {
    pub fn dock(&self) -> Option<HorizontalAnchor> {
        self.view.borrow().as_ref().and_then(|v| v.dock)
    }

    /// Docked or not from now on. The window keeps its place and size: the caller moves it
    /// (`App::set_fence_dock`), or a rolled-up one takes the strip's size with the next
    /// `settle_rolled_size`.
    pub fn set_dock(&self, side: Option<HorizontalAnchor>) {
        self.with_view(|v| {
            if v.dock != side {
                tracing::debug!(fence = %v.fence_id, from = ?v.dock, to = ?side, rolled = v.rolled_up, "fence docked at a side edge, or no longer");
                v.dock = side;
                if side.is_some() {
                    v.set_row_bottom(false, "docked at a side edge");
                }
                v.sync_edge_top();
            }
        });
    }

    /// `settle_rolled_size` of a docked fence: its strip, at the edge of the work area. (Not at
    /// that of the window: Windows makes it wider than asked while it still has the scale of
    /// another screen, and a drag of several fences takes a strip along.)
    pub(super) fn settle_strip(&self) -> Option<RECT> {
        let r = self.rect();
        let mut at = r;
        {
            let mut guard = self.view.borrow_mut();
            let v = guard.as_mut()?;
            if !v.rolled_up || v.peeking || v.roll_anim.is_some() || v.retired {
                return None;
            }
            (v.dock_collapsed, v.column_collapsed, v.compact_collapsed) = (true, false, false);
            let work = monitors::query(monitors::monitor_from_window(v.hwnd))?.work_area;
            (at.left, at.right) = (work.left, work.right);
            at = v.at_width(at, v.strip_px().0);
            at.bottom = at.top + v.rolled_h_px();
        }
        if at == r {
            return None;
        }
        let _ = (self.window).set_bounds(at.left, at.top, at.right - at.left, at.bottom - at.top);
        self.with_view(|v| v.update_shadow_now());
        Some(at)
    }
}
