//! 「新建栅栏」 in the menu of Windows' bare desktop (feedback #359, `platform::desktop_verb`):
//! the entry is there while PecoFence runs with 「在桌面右键菜单里显示“新建栅栏”」 on.

use super::*;
use pecofence_platform::desktop_verb;

impl App {
    /// The entry follows the setting and the interface language. At the start a copy that was
    /// ended without its exit may have left one. A named instance (developer testing) has none:
    /// Explorer would start the copy without its name.
    pub(super) fn sync_desktop_menu_entry(&mut self, start: bool) {
        if pecofence_platform::process::is_packaged() || self.instance.is_some() {
            return;
        }
        let began = Instant::now();
        let on = self.state.config.settings.desktop_menu_new_fence;
        let wanted = on.then(|| pecofence_core::i18n::text("新建栅栏"));
        if !start && wanted == self.desktop_menu_entry {
            return;
        }
        match wanted {
            Some(text) => {
                let written = desktop_verb::write(text, self.portable);
                let error = written.err().map(|e| e.to_string());
                if error.is_some() {
                    desktop_verb::remove();
                }
                let ms = began.elapsed().as_secs_f32() * 1000.0;
                tracing::info!(
                    start,
                    ms,
                    ?error,
                    "「新建栅栏」 written into Windows' desktop menu"
                );
            }
            None => desktop_verb::remove(),
        }
        self.desktop_menu_entry = wanted;
    }

    /// PecoFence ends: nothing in Windows' menu that no longer works, and nothing left in the
    /// registry by a copy whose folder is deleted or moved next.
    pub(super) fn drop_desktop_menu_entry(&mut self) {
        if self.desktop_menu_entry.take().is_some() {
            desktop_verb::remove();
        }
    }

    /// The entry was chosen: a new fence with its corner where the desktop was right-clicked
    /// (as Windows puts a new file there), or the nearest free place, with its name box open.
    pub(super) fn new_fence_from_desktop_menu(&mut self) {
        let clicked = (self.desktop_menu_at.take()).filter(|(until, _)| Instant::now() < *until);
        self.name_after_menu = None;
        let at = clicked.map_or_else(window::cursor_pos, |(_, at)| at);
        let mut rect = self.place_new_fence(3, 200.0, at.x, at.y, None);
        if let Some(work) = self.work_area_at(at.x, at.y) {
            let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
            let left = at.x.min(work.right - w).max(work.left);
            let top = at.y.min(work.bottom - h).max(work.top);
            let there = RECT {
                left,
                top,
                right: left + w,
                bottom: top + h,
            };
            if self.rect_free(&there, &work) {
                rect = there;
            }
        }
        tracing::info!(
            clicked = clicked.is_some(),
            ?rect,
            "new fence from Windows' desktop menu"
        );
        self.create_fence_with_rename(rect);
    }
}
