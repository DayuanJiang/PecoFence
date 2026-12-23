//! 预览桌面 (Win+逗号) 时保持栅栏可见 (setting `keepInDesktopPeek`, GitHub #275): a desktop peek
//! hides every window but the marked ones. Off by default: DWM also leaves a marked window out
//! of the slide between two virtual desktops, so the fences are gone for that moment (PR #6;
//! 0.45 s on build 26100). The mark has to be there before the peek begins: set at the event of
//! its start (EVENT_SYSTEM_PEEKSTART) it comes too late.

use pecofence_platform::{HWND, desktop, dwm, window};
use std::cell::Cell;

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
}

/// What stands on the desktop: the fences with their shadows, the strips of docked ones, and
/// the boxes typed in on them.
const CLASSES: [&str; 5] = [
    crate::anchor::FENCE_CLASS,
    crate::shadow::SHADOW_CLASS,
    crate::fence_window::DOCK_STRIP_CLASS,
    crate::filter_box::FILTER_CLASS,
    crate::rename::RENAME_CLASS,
];

/// A window of one of [`CLASSES`] was made.
pub fn window_made(hwnd: HWND) {
    if ON.get() {
        mark(hwnd, true);
    }
}

/// The setting: the windows that are there change at once, later ones as they are made.
pub fn set_kept(on: bool) {
    if ON.replace(on) == on {
        return;
    }
    let windows: Vec<HWND> = (window::thread_windows().into_iter())
        .filter(|&h| CLASSES.contains(&desktop::class_name(h).as_str()))
        .collect();
    tracing::info!(on, windows = windows.len(), "fences in the desktop peek");
    for hwnd in windows {
        mark(hwnd, on);
    }
}

fn mark(hwnd: HWND, on: bool) {
    if let Err(e) = dwm::set_excluded_from_peek(hwnd, on) {
        tracing::warn!(error = %e, "window not marked for the desktop peek");
    }
}
