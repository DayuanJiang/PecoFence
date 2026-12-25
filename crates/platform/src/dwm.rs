//! Desktop Window Manager attributes.

use crate::bindings::*;
use std::time::{Duration, Instant};
use windows_core::Result;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CornerPreference {
    Default,
    DoNotRound,
    Round,
    RoundSmall,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemBackdrop {
    Auto,
    None,
    MainWindow,
    TransientWindow,
    TabbedWindow,
}

windows_core::link!("kernel32.dll" "system" fn QueryPerformanceCounter(count: *mut i64) -> i32);
windows_core::link!("kernel32.dll" "system" fn QueryPerformanceFrequency(frequency: *mut i64) -> i32);

/// How long until Windows puts the windows on screen next, and how long one refresh takes
/// (ms), from the compositor's own clock. For log lines that say which refresh a draw makes:
/// what is drawn now is on screen at the next one. `None` when Windows reports no timing.
pub fn next_refresh_ms() -> Option<(f32, f32)> {
    let mut info = DWM_TIMING_INFO {
        cbSize: size_of::<DWM_TIMING_INFO>() as u32,
        ..Default::default()
    };
    let (mut now, mut freq) = (0i64, 0i64);
    // SAFETY: `info` is a live DWM_TIMING_INFO with its size set (a null window asks for the
    // desktop's timing); the two counters are written through live pointers.
    unsafe {
        if DwmGetCompositionTimingInfo(HWND::default(), &mut info).is_err() {
            return None;
        }
        QueryPerformanceCounter(&mut now);
        QueryPerformanceFrequency(&mut freq);
    }
    let period = info.qpcRefreshPeriod.0 as i64;
    if freq <= 0 || period <= 0 {
        return None;
    }
    let since = (now - info.qpcVBlank.0 as i64).rem_euclid(period);
    let ms = |ticks: i64| ticks as f32 * 1000.0 / freq as f32;
    Some((ms(period - since), ms(period)))
}

/// Waits, when a refresh is so near that Windows would take over a change of `windows` windows
/// half done, until it has passed.
///
/// At every refresh Windows takes over what has changed about the windows by then. Of a change
/// that is not done one part is on screen a picture before the rest: a window at its new place
/// with its old size, one window of a batch without the other. Measured with the pictures that
/// were really shown, two plain windows whose change takes 0.5 ms:
/// - a PC with an RTX 4070, 160 Hz: torn when begun 0.25 to 0.65 ms before the refresh (49 of
///   360 tries, 8 of 11 at the worst moment), at no other moment;
/// - Windows Server 2025 without a graphics card, 32 Hz: 0.15 to 0.9 ms before it;
/// - Windows Server 2022, the same: around the refresh, until 0.5 ms after it.
pub fn clear_of_refresh(windows: usize) {
    let Some((next, period)) = next_refresh_ms() else {
        return;
    };
    let wait = refresh_wait_ms(next, period, windows);
    if wait > 0.0 {
        // Not a sleep, which may take 15 ms.
        let until = Instant::now() + Duration::from_secs_f32(wait / 1000.0);
        while Instant::now() < until {
            std::thread::yield_now();
        }
    }
}

static STEPS_WAIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Whether the steps of an animation keep clear of the refresh as well (`clear_of_refresh`): not
/// without a graphics card. Windows is a refresh late with a window's place there now and then,
/// and a step that waited was on screen with its new picture at the old place: 13 of 600 roll-ups
/// of a fence with its title row at the bottom in a virtual machine, 2 of 480 without the wait.
pub fn steps_wait() -> bool {
    STEPS_WAIT.load(std::sync::atomic::Ordering::Relaxed)
}

/// The fences are drawn by a graphics card (or no longer): see `steps_wait`.
pub fn set_steps_wait(on: bool) {
    STEPS_WAIT.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// How long to wait (ms) before changing `windows` windows when the next refresh is due in
/// `next` ms and one comes every `period` ms: never longer than half a refresh and a little.
fn refresh_wait_ms(next: f32, period: f32, windows: usize) -> f32 {
    /// Windows is done with the windows so long after a refresh.
    const TAKEN: f32 = 0.8;
    let change = (0.7 + 0.3 * windows as f32).min(period / 2.0);
    let since = period - next;
    if next < change {
        next + TAKEN
    } else if since < TAKEN {
        TAKEN - since
    } else {
        0.0
    }
}

/// For the desktop tests (`one-picture.ps1`): with PECOFENCE_LATE_CHANGES=<ms> in the
/// environment a change of windows that must not be torn begins no earlier than so long before a
/// refresh, the moment at which it was torn, unless `clear_of_refresh` lets the refresh pass.
pub fn late_change() {
    static LATE: std::sync::OnceLock<Option<f32>> = std::sync::OnceLock::new();
    let late = *LATE.get_or_init(|| {
        let late = pecofence_core::brand::var_os("PECOFENCE_LATE_CHANGES")
            .and_then(|v| v.to_str()?.parse().ok());
        if let Some(ms) = late {
            tracing::info!(
                ms,
                "PECOFENCE_LATE_CHANGES: windows are changed right before a refresh"
            );
        }
        late
    });
    let Some(late) = late else {
        return;
    };
    let mut last = f32::MAX;
    while let Some((next, _)) = next_refresh_ms() {
        if next <= late || next > last {
            return;
        }
        last = next;
        std::thread::yield_now();
    }
}

fn set_attribute<T>(hwnd: HWND, attribute: i32, value: &T) -> Result<()> {
    // SAFETY: `value` outlives the call and its size is passed explicitly.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            attribute as u32,
            (value as *const T).cast(),
            size_of::<T>() as u32,
        )
        .ok()
    }
}

pub fn set_corner_preference(hwnd: HWND, preference: CornerPreference) -> Result<()> {
    let value: i32 = match preference {
        CornerPreference::Default => DWMWCP_DEFAULT,
        CornerPreference::DoNotRound => DWMWCP_DONOTROUND,
        CornerPreference::Round => DWMWCP_ROUND,
        CornerPreference::RoundSmall => DWMWCP_ROUNDSMALL,
    };
    set_attribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &value)
}

pub fn set_system_backdrop(hwnd: HWND, backdrop: SystemBackdrop) -> Result<()> {
    let value: i32 = match backdrop {
        SystemBackdrop::Auto => DWMSBT_AUTO,
        SystemBackdrop::None => DWMSBT_NONE,
        SystemBackdrop::MainWindow => DWMSBT_MAINWINDOW,
        SystemBackdrop::TransientWindow => DWMSBT_TRANSIENTWINDOW,
        SystemBackdrop::TabbedWindow => DWMSBT_TABBEDWINDOW,
    };
    set_attribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, &value)
}

/// The colour (a COLORREF) of the 1 px border DWM draws around a top-level window.
pub fn set_border_color(hwnd: HWND, colorref: u32) -> Result<()> {
    set_attribute(hwnd, DWMWA_BORDER_COLOR, &colorref)
}

/// Removes the 1px accent/gray border DWM draws around top-level windows.
pub fn set_border_color_none(hwnd: HWND) -> Result<()> {
    let value: u32 = DWMWA_COLOR_NONE;
    set_attribute(hwnd, DWMWA_BORDER_COLOR, &value)
}

/// Custom composition windows draw their own frame and shadow. Leaving the DWM frame
/// enabled exposes its smaller corner arcs outside a larger composition clip.
pub fn set_nonclient_rendering(hwnd: HWND, enabled: bool) -> Result<()> {
    let value = if enabled {
        DWMNCRP_ENABLED
    } else {
        DWMNCRP_DISABLED
    };
    set_attribute(hwnd, DWMWA_NCRENDERING_POLICY, &value)
}

/// Paints the caption in a solid colour (COLORREF, 0x00BBGGRR) so it matches an opaque page.
pub fn set_caption_color(hwnd: HWND, colorref: u32) -> Result<()> {
    set_attribute(hwnd, DWMWA_CAPTION_COLOR, &colorref)
}

/// The first build that knows the dark title bar attribute under its number of today (20):
/// Windows 10 2004's.
const DARK_TITLE_BAR_BUILD: u32 = 18985;

/// A dark title bar and frame. The builds before Windows 10 2004 (1809 to 1909) know the
/// attribute as 19, and the settings window kept a white title bar over its dark page there
/// (#219).
pub fn set_immersive_dark_mode(hwnd: HWND, dark: bool) -> Result<()> {
    const DWMWA_USE_IMMERSIVE_DARK_MODE_OLD: i32 = 19;
    let value: i32 = dark as i32;
    let attribute = if crate::desktop::os_build() < DARK_TITLE_BAR_BUILD {
        DWMWA_USE_IMMERSIVE_DARK_MODE_OLD
    } else {
        DWMWA_USE_IMMERSIVE_DARK_MODE
    };
    set_attribute(hwnd, attribute, &value)
}

/// For a window on screen whose mode just changed ([`set_immersive_dark_mode`]): Windows 10
/// paints the title bar in its new colour only when the window is activated or deactivated
/// next (measured on the builds 17763, 19045 and 20348; on 17763 a frame change or a frame
/// redraw does not do it). The frame is told both, ending with its real state.
pub fn repaint_title_bar(hwnd: HWND) {
    if crate::desktop::os_build() >= crate::desktop::WINDOWS_11_BUILD {
        return;
    }
    let active = crate::desktop::foreground_window() == hwnd;
    crate::window::send_message(hwnd, WM_NCACTIVATE as u32, usize::from(!active), 0);
    crate::window::send_message(hwnd, WM_NCACTIVATE as u32, usize::from(active), 0);
}

/// Waits until Windows has put the windows on screen once more (`DwmFlush`: one frame at
/// most), so that a window shown and painted just now is there before what follows is drawn.
pub fn wait_for_frame() {
    // SAFETY: plain FFI call.
    unsafe {
        let _ = DwmFlush();
    }
}

/// The window stays on screen while Windows' desktop peek hides the others.
pub fn set_excluded_from_peek(hwnd: HWND, excluded: bool) -> Result<()> {
    let value: i32 = excluded as i32;
    set_attribute(hwnd, DWMWA_EXCLUDED_FROM_PEEK, &value)
}

/// Disables DWM's minimize/restore transition animations for this window.
pub fn set_transitions_disabled(hwnd: HWND, disabled: bool) -> Result<()> {
    let value: i32 = disabled as i32;
    set_attribute(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, &value)
}

#[cfg(test)]
mod tests {
    use super::refresh_wait_ms;

    /// 160 Hz, two windows: a change of up to 1.3 ms.
    #[test]
    fn a_change_near_a_refresh_begins_after_it() {
        for next in [0.0, 0.3, 0.65, 1.25] {
            assert_eq!(refresh_wait_ms(next, 6.25, 2), next + 0.8);
        }
        // Begun right after one: until Windows is done with the windows.
        assert!((refresh_wait_ms(6.0, 6.25, 2) - 0.55).abs() < 0.01);
        for next in [1.3, 3.0, 5.4] {
            assert_eq!(refresh_wait_ms(next, 6.25, 2), 0.0);
        }
    }

    #[test]
    fn many_windows_wait_earlier_but_not_from_more_than_half_a_refresh_before() {
        assert_eq!(refresh_wait_ms(1.1, 6.25, 1), 0.0);
        assert!(refresh_wait_ms(1.1, 6.25, 4) > 1.1);
        assert_eq!(refresh_wait_ms(3.2, 6.25, 40), 0.0);
        assert!(refresh_wait_ms(3.1, 6.25, 40) > 3.1);
    }
}
