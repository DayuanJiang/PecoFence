//! Thin, safe-ish wrappers over the Win32 / DWM / OLE / shell APIs PecoFence needs.
//!
//! All `unsafe` in the project lives in this crate and in `pecofence-render`. Every
//! unsafe block carries a `// SAFETY:` note. The generated `bindings` module is private;
//! other crates use the wrappers exported here.

#![allow(clippy::missing_safety_doc)]

#[allow(
    non_snake_case,
    non_upper_case_globals,
    non_camel_case_types,
    clippy::upper_case_acronyms,
    clippy::missing_transmute_annotations,
    clippy::useless_transmute,
    clippy::crosspointer_transmute,
    clippy::too_many_arguments,
    dead_code,
    unused_imports
)]
mod bindings;
// Windows.Services.Store, kept apart from `bindings` (tools/bindgen/store.txt).
#[allow(
    non_snake_case,
    non_upper_case_globals,
    non_camel_case_types,
    clippy::upper_case_acronyms,
    clippy::missing_transmute_annotations,
    clippy::useless_transmute,
    dead_code,
    unused_imports
)]
mod store_bindings;
// Windows.Graphics.Capture and the D3D11 it needs, kept apart from `bindings`
// (tools/bindgen/capture.txt).
#[allow(
    non_snake_case,
    non_upper_case_globals,
    non_camel_case_types,
    clippy::upper_case_acronyms,
    clippy::missing_transmute_annotations,
    clippy::useless_transmute,
    clippy::useless_conversion,
    dead_code,
    unused_imports
)]
mod capture_bindings;
// Windows.Media.Control, kept apart from `bindings` (tools/bindgen/media.txt).
#[allow(
    non_snake_case,
    non_upper_case_globals,
    non_camel_case_types,
    clippy::upper_case_acronyms,
    clippy::missing_transmute_annotations,
    clippy::useless_transmute,
    dead_code,
    unused_imports
)]
mod media_bindings;

pub mod autostart;
pub mod busy;
pub mod clipboard;
pub mod colordialog;
pub mod com;
pub mod crashlog;
pub mod d2d;
pub mod datepick;
pub mod desktop;
pub mod desktop_verb;
pub mod dialogs;
pub mod dispatcher;
pub mod dopus;
pub mod dpapi;
pub mod dragdrop;
pub mod dwm;
pub mod edit;
pub mod event;
pub mod everything;
pub mod file_manager;
pub mod filedialog;
pub mod fileinfo;
pub mod flyout;
pub mod focus;
pub mod fonts;
pub mod fpu;
pub mod frameclock;
pub mod hangwatch;
pub mod hotkey;
pub mod http;
pub mod ime;
pub mod job;
pub mod layered;
pub mod listpopup;
pub mod live_capture;
pub mod live_wallpaper;
pub mod locale;
pub mod media;
pub mod memstats;
pub mod menu_programs;
pub mod menu_w11;
pub mod monitors;
pub mod msg;
pub mod paint;
pub mod pipe;
pub mod process;
pub mod progress_front;
pub mod quicklook;
pub mod rawinput;
pub mod seer;
pub mod shell;
pub mod shell_helper;
pub mod shell_icons;
pub mod shell_menu;
pub mod shell_new;
pub mod shell_notify;
pub mod signin_task;
pub mod store;
pub mod sysinfo;
pub mod sysparams;
pub mod theme;
pub mod tooltip;
pub mod tray;
pub mod wallpaper;
pub mod watcher;
pub mod wide;
pub mod window;
pub mod windows_icons;
pub mod winevent;

pub use bindings::{HWND, POINT, RECT};
pub use windows_core::{Error, Result};

/// Raw pointer form of an `HWND`, for interop with the windows-* crates.
pub fn hwnd_ptr(hwnd: HWND) -> *mut core::ffi::c_void {
    hwnd.0
}
