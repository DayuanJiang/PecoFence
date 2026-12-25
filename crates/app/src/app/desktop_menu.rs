//! 「新建栅栏」 in the menu of Windows' bare desktop (feedback #359): the entry is there while
//! PecoFence runs with 「在桌面右键菜单里显示“新建栅栏”」 on. It is in the registry
//! (`platform::desktop_verb`); in the Store edition Windows asks the package's own command
//! (`crates/deskmenu`), which is there while this module's window is.

use super::*;
use pecofence_platform::desktop_verb;

/// The window the package's command looks for: its title is the row's text, and WM_APP sent to
/// it says that the row was chosen. (`crates/deskmenu` has the same name.)
const MENU_CLASS: &str = "PecoFence.DesktopMenu";

/// Windows shows a package's command in the desktop's menu from Windows 11 22H2 on
/// (`desktop10:ItemType`). The registry's entry is in the menu of every Windows.
const PACKAGE_COMMAND_BUILD: u32 = 22621;

/// Whether this copy can have the entry.
pub(super) fn possible() -> bool {
    !pecofence_platform::process::is_packaged() || desktop::os_build() >= PACKAGE_COMMAND_BUILD
}

/// What stands for the entry now.
pub(super) struct DesktopMenuEntry {
    text: &'static str,
    /// The Store edition's.
    _window: Option<(Window, WindowClass)>,
}

impl App {
    /// The entry follows the setting and the interface language. At the start a copy that was
    /// ended without its exit may have left one. A named instance (developer testing) has none:
    /// Explorer would start the copy without its name.
    pub(super) fn sync_desktop_menu_entry(&mut self, start: bool) {
        if self.instance.is_some() || !possible() {
            return;
        }
        let packaged = pecofence_platform::process::is_packaged();
        let began = Instant::now();
        let on = self.state.config.settings.desktop_menu_new_fence;
        let wanted = on.then(|| pecofence_core::i18n::text("新建栅栏"));
        if !start && wanted == self.desktop_menu_entry.as_ref().map(|e| e.text) {
            return;
        }
        // (The old window goes first: the command takes the first one it finds.)
        self.desktop_menu_entry = None;
        let mut window = None;
        match wanted {
            Some(text) if packaged => match self.desktop_menu_window(text) {
                Ok(made) => {
                    tracing::info!(start, "「新建栅栏」 offered to Windows' desktop menu");
                    window = Some(made);
                }
                Err(e) => {
                    tracing::warn!(error = %e, "「新建栅栏」 not offered to the desktop menu")
                }
            },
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
            None if packaged => {}
            None => desktop_verb::remove(),
        }
        self.desktop_menu_entry = wanted.map(|text| DesktopMenuEntry {
            text,
            _window: window,
        });
    }

    fn desktop_menu_window(&self, text: &str) -> Result<(Window, WindowClass)> {
        let class = WindowClass::register(MENU_CLASS, ClassOptions::default())?;
        let queue = self.queue.clone();
        let window =
            WindowBuilder::new(&class)
                .title(text)
                .create(Box::new(move |_, message, _, _| {
                    (message == msg::WM_APP).then(|| {
                        queue.push(Command::NewFenceFromDesktopMenu);
                        0
                    })
                }))?;
        // PecoFence may run as administrator; Windows' helper process never does.
        window::allow_message(window.hwnd(), msg::WM_APP);
        Ok((window, class))
    }

    /// PecoFence ends: nothing in Windows' menu that no longer works, and nothing left in the
    /// registry by a copy whose folder is deleted or moved next.
    pub(super) fn drop_desktop_menu_entry(&mut self) {
        if self.desktop_menu_entry.take().is_some() && !pecofence_platform::process::is_packaged() {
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
