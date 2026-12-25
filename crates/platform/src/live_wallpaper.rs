//! Live wallpapers (Wallpaper Engine, Lively, ...): another program's player window inside the
//! desktop's wallpaper layer, which hides the Windows wallpaper, and that window's pixels.

use crate::bindings::*;
use crate::desktop::{class_name, is_cloaked, is_visible, shell_window, window_pid};
use crate::window::window_rect;
use std::sync::atomic::{AtomicBool, Ordering};
use windows_core::PCWSTR;

/// The child of `parent` after `after` (the first one for `None`), of `class` if given; a null
/// handle when there is none. A `None` parent walks the top-level windows.
fn next_child(parent: Option<HWND>, after: Option<HWND>, class: Option<&str>) -> HWND {
    let wide = class.map(crate::wide::to_wide);
    let class = wide.as_ref().map_or(PCWSTR::null(), |w| PCWSTR(w.as_ptr()));
    // SAFETY: the class string outlives the call.
    unsafe { FindWindowExW(parent, after, class, PCWSTR::null()) }
}

/// Window classes in the wallpaper layer that do not draw the wallpaper: Bing Wallpaper's
/// widget (`BingWallpaper_Widget_Visual`, and the `BingWallpaper_Widget_Position` beside it)
/// is a full-screen, click-through overlay above Explorer's wallpaper, drawn through
/// DirectComposition and without a redirection bitmap. Taken for a live wallpaper, it left
/// Liquid Glass fences a neutral colour (issue #247); the Windows wallpaper under it is the
/// picture they should show.
const WALLPAPER_OVERLAY_PREFIX: &str = "BingWallpaper_";

/// Whether a window of `class` in the wallpaper layer draws the wallpaper itself, rather than
/// an overlay above it (see [`WALLPAPER_OVERLAY_PREFIX`]).
fn draws_wallpaper(class: &str) -> bool {
    !class.starts_with(WALLPAPER_OVERLAY_PREFIX)
}

/// Whether an overlay was logged in this run: the scan runs every few seconds.
static OVERLAY_TOLD: AtomicBool = AtomicBool::new(false);

/// Whether `hwnd` in the wallpaper layer is such an overlay; the first one of a run is logged,
/// so a report shows why it is not counted as a live wallpaper.
fn is_overlay(hwnd: HWND) -> bool {
    let class = class_name(hwnd);
    if draws_wallpaper(&class) {
        return false;
    }
    if !OVERLAY_TOLD.swap(true, Ordering::Relaxed) {
        tracing::info!(
            class = %class,
            rect = ?window_rect(hwnd),
            "wallpaper layer: a window above the wallpaper that draws none of it; not a live wallpaper"
        );
    }
    true
}

/// Visible windows of programs other than Explorer that are direct children of Progman, of a
/// WorkerW under Progman, or of one of Explorer's top-level WorkerW windows, with their screen
/// rectangles. Windows 10 puts Lively's player into the top-level WorkerW behind the icons;
/// Windows 11 24H2+ into Progman, between the icons and Explorer's own wallpaper WorkerW.
/// About 20 to 40 us.
pub fn windows() -> Vec<(HWND, RECT)> {
    let progman = shell_window();
    if progman.0.is_null() || class_name(progman) != "Progman" {
        return Vec::new();
    }
    let explorer = window_pid(progman);
    let mut parents = vec![progman];
    for parent in [Some(progman), None] {
        let mut worker = next_child(parent, None, Some("WorkerW"));
        while !worker.0.is_null() {
            if window_pid(worker) == explorer {
                parents.push(worker);
            }
            worker = next_child(parent, Some(worker), Some("WorkerW"));
        }
    }
    let mut out = Vec::new();
    for parent in parents {
        let mut child = next_child(Some(parent), None, None);
        while !child.0.is_null() {
            if window_pid(child) != explorer
                && is_visible(child)
                && !is_cloaked(child)
                && !is_overlay(child)
            {
                out.push((child, window_rect(child)));
            }
            child = next_child(Some(parent), Some(child), None);
        }
    }
    out
}

/// The window of `live` covering at least 90 % of `monitor`.
pub fn covering(live: &[(HWND, RECT)], monitor: RECT) -> Option<(HWND, RECT)> {
    let area = (monitor.right - monitor.left) as i64 * (monitor.bottom - monitor.top) as i64;
    live.iter().copied().find(|(_, r)| {
        let w = (r.right.min(monitor.right) - r.left.max(monitor.left)).max(0) as i64;
        let h = (r.bottom.min(monitor.bottom) - r.top.max(monitor.top)).max(0) as i64;
        area > 0 && w * h * 10 >= area * 9
    })
}

/// Why [`capture`] skips a window drawn without a redirection bitmap.
pub const NOT_REDIRECTED: &str = "the window has no redirection bitmap";

/// The window's rectangle and what `read` makes of its current pixels (`width` x `height`
/// BGRA rows, alpha undefined), read where PrintWindow drew them: a copy of a 4K window would
/// be 33 MB. PrintWindow with PW_RENDERFULLCONTENT is the one way that gets video and web
/// players on Windows 10 and 11 without side effects; it blocks while DWM draws the window
/// (50 to 130 ms for a 4K window), so call it off the UI thread. All black when the window
/// drew nothing. An error says why there are no pixels, for example when the window's thread
/// does not answer within 3 s (a player that hangs, or one suspended while it pauses):
/// PrintWindow waits for that thread, without limit. A window with WS_EX_NOREDIRECTIONBITMAP
/// is not read at all ([`NOT_REDIRECTED`]): for Wallpaper Engine's scene player PrintWindow
/// reports success with an all-black picture, or with an earlier wallpaper's (feedback #62,
/// main #134).
pub fn capture<T>(
    hwnd: HWND,
    read: impl FnOnce(&[u8], u32, u32) -> T,
) -> Result<(RECT, T), &'static str> {
    if crate::desktop::ex_style(hwnd) & WS_EX_NOREDIRECTIONBITMAP as u32 != 0 {
        return Err(NOT_REDIRECTED);
    }
    print_window(hwnd, read)
}

/// [`capture`] without its refusal of a window that has no redirection bitmap: for Explorer's
/// own desktop window ([`explorer_wallpaper_brightness`]), which PrintWindow does read.
fn print_window<T>(
    hwnd: HWND,
    read: impl FnOnce(&[u8], u32, u32) -> T,
) -> Result<(RECT, T), &'static str> {
    windows_core::link!("user32.dll" "system" fn PrintWindow(hwnd: HWND, hdc: HDC, flags: u32) -> windows_core::BOOL);
    const PW_RENDERFULLCONTENT: u32 = 2;
    let rect = window_rect(hwnd);
    let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
    if w <= 0 || h <= 0 {
        return Err("the window has no size");
    }
    // SAFETY: a message with a timeout; WM_NULL does nothing.
    let answered = unsafe {
        SendMessageTimeoutW(
            hwnd,
            WM_NULL as u32,
            WPARAM(0),
            LPARAM(0),
            SMTO_BLOCK as u32,
            3000,
            None,
        )
    };
    if answered.0 == 0 {
        return Err("the window did not answer within 3 s");
    }
    // SAFETY: GDI objects created and released here; the DIB's bits are read while selected.
    unsafe {
        let dc = CreateCompatibleDC(None);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB as u32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = core::ptr::null_mut();
        let dib = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS as u32, &mut bits, None, 0);
        if dib.0.is_null() || bits.is_null() {
            let _ = DeleteDC(dc);
            return Err("no bitmap for the capture");
        }
        let old = SelectObject(dc, HGDIOBJ(dib.0));
        let drawn = PrintWindow(hwnd, dc, PW_RENDERFULLCONTENT).as_bool();
        let pixels = drawn.then(|| {
            let len = w as usize * h as usize * 4;
            read(
                std::slice::from_raw_parts(bits.cast::<u8>(), len),
                w as u32,
                h as u32,
            )
        });
        SelectObject(dc, old);
        let _ = DeleteObject(HGDIOBJ(dib.0));
        let _ = DeleteDC(dc);
        Ok((rect, pixels.ok_or("PrintWindow failed")?))
    }
}

/// Mean brightness (0 to 255) of BGRA pixels, from about 4096 of them.
pub fn mean_brightness(bgra: &[u8]) -> u32 {
    let every = (bgra.len() / 4 / 4096).max(1);
    let (mut sum, mut count) = (0u64, 0u64);
    for px in bgra.as_chunks::<4>().0.iter().step_by(every) {
        sum += (px[0] as u64 * 29 + px[1] as u64 * 150 + px[2] as u64 * 77) >> 8;
        count += 1;
    }
    (sum / count.max(1)) as u32
}

/// Whether any of about 4096 of the BGRA pixels has a byte that is not zero: PrintWindow
/// leaves a picture it did not draw as it was made, all zero, and writes the alpha of one it
/// drew (a black wallpaper comes back with alpha 255).
fn drew_something(bgra: &[u8]) -> bool {
    let every = (bgra.len() / 4 / 4096).max(1);
    (bgra.as_chunks::<4>().0.iter().step_by(every)).any(|px| px != &[0; 4])
}

/// [`mean_brightness`] of what Explorer's own desktop window shows, as PrintWindow reads it,
/// and which window that was. The fences' backdrop is built from the wallpaper's file, so the
/// two tell whether the fences got the picture the desktop shows (feedback #313: white fences,
/// and the log could not say whether the desktop was white). The window: Explorer's wallpaper
/// layer once the icon view has left Progman (Windows 10 and Windows 11 up to 23H2), else the
/// `WorkerW` inside Progman (Windows 11 24H2 after a program asked for the wallpaper layer),
/// else Progman with the icons on it. Progman of Windows 11 24H2 has no redirection bitmap, and
/// on a desktop nobody split it is the only window with the wallpaper: PrintWindow reads it
/// all the same (13 ms at 1600x900), so it is read without [`capture`]'s refusal, which is
/// for the windows of wallpaper players. Measured on builds 17763 and 26100, the latter with
/// the wallpaper layer split off and not. An error says why there are no pixels. Waits like
/// `capture`: call it off the UI thread.
pub fn explorer_wallpaper_brightness() -> Result<(u32, &'static str), &'static str> {
    let progman = shell_window();
    let inside = next_child(Some(progman), None, Some("WorkerW"));
    let (hwnd, what) = match crate::desktop::wallpaper_layer() {
        Some(layer) => (layer, "wallpaper layer"),
        None if !inside.0.is_null() => (inside, "WorkerW in Progman"),
        None => (progman, "Progman"),
    };
    if hwnd.0.is_null() {
        return Err("no desktop window");
    }
    let (_, (brightness, drawn)) = print_window(hwnd, |bgra, _, _| {
        (mean_brightness(bgra), drew_something(bgra))
    })?;
    if !drawn {
        return Err("PrintWindow drew nothing");
    }
    Ok((brightness, what))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bing_wallpaper_s_widget_overlay_is_not_a_live_wallpaper() {
        // Both cover the monitor and cannot be read (issue #247): the Windows wallpaper
        // under them is still the picture the fences should show.
        assert!(!draws_wallpaper("BingWallpaper_Widget_Visual"));
        assert!(!draws_wallpaper("BingWallpaper_Widget_Position"));
        // Players are still read as before.
        assert!(draws_wallpaper("WPEDesktopDX11Window"));
        assert!(draws_wallpaper("WPECloneView"));
        assert!(draws_wallpaper("mpv"));
        assert!(draws_wallpaper(""));
    }
}
