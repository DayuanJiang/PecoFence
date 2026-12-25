//! User-tunable system parameters (`SystemParametersInfoW`) that govern timing and motion.
//!
//! Explorer reads the same values, so honouring them is what makes the fences feel native:
//! a user who turned animations off in Settings › Accessibility gets snaps instead of
//! transitions, and one who set the wheel to 5 lines gets 5 lines here too.

use crate::bindings::*;
use windows_core::BOOL;

/// Where Windows sends the wheel, in fixed words for the log (设置 › 蓝牙和其他设备 › 鼠标 ›
/// 当我悬停在非活动窗口上方时对其进行滚动). Sent to the window with the keyboard, a fence
/// scrolls only after a click on it, as every other program's window on that PC does
/// (feedback #347).
pub fn wheel_goes_to() -> &'static str {
    const SPI_GETMOUSEWHEELROUTING: i32 = 0x201C;
    match read_u32(SPI_GETMOUSEWHEELROUTING, u32::MAX) {
        0 => "the window with the keyboard",
        // Windows' "hybrid": by the pointer for Store apps only.
        1 => "the window with the keyboard (desktop programs)",
        2 => "the window under the pointer",
        _ => "unknown",
    }
}

/// A Remote Desktop session: the monitors and their scale are the other computer's window.
pub fn remote_session() -> bool {
    const SM_REMOTESESSION: i32 = 0x1000;
    // SAFETY: plain FFI call.
    unsafe { GetSystemMetrics(SM_REMOTESESSION) != 0 }
}

/// Asks Windows to send `hwnd` WM_WTSSESSION_CHANGE (lock, unlock, console and Remote
/// Desktop connects and disconnects) for this session.
pub fn watch_session_changes(hwnd: HWND) -> bool {
    windows_core::link!("wtsapi32.dll" "system" fn WTSRegisterSessionNotification(hwnd: HWND, flags: u32) -> BOOL);
    const NOTIFY_FOR_THIS_SESSION: u32 = 0;
    // SAFETY: plain FFI call on a window of this thread.
    unsafe { WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION).as_bool() }
}

/// Asks for a WM_POWERBROADCAST (PBT_POWERSETTINGCHANGE) to `hwnd` whenever the display goes
/// on or off; [`display_on`] reads it. Windows sends the first one at once.
pub fn watch_display(hwnd: HWND) -> bool {
    windows_core::link!("user32.dll" "system" fn RegisterPowerSettingNotification(recipient: HWND, setting: *const windows_core::GUID, flags: u32) -> *mut core::ffi::c_void);
    // GUID_CONSOLE_DISPLAY_STATE; flags 0: the recipient is a window.
    let display = windows_core::GUID::from_u128(0x6fe69556_704a_47a0_8f24_c28d936fda47);
    // SAFETY: a valid window handle and a GUID that lives through the call.
    !unsafe { RegisterPowerSettingNotification(hwnd, &display, 0) }.is_null()
}

/// The display state in the lParam of a WM_POWERBROADCAST with wParam PBT_POWERSETTINGCHANGE
/// (see [`watch_display`]): false when the display is off, true when it is on or dimmed.
pub fn display_on(lparam: isize) -> Option<bool> {
    let setting = lparam as *const u32;
    if setting.is_null() {
        return None;
    }
    // SAFETY: Windows passes a POWERBROADCAST_SETTING: a GUID (16 bytes), the data length and
    // the data, here one u32 (0 off, 1 on, 2 dimmed). `watch_display` asked for this one only.
    let (length, state) = unsafe { (*setting.add(4), *setting.add(5)) };
    (length == 4).then_some(state != 0)
}

/// The name of a WM_WTSSESSION_CHANGE event (its wParam).
pub fn session_event_name(code: usize) -> &'static str {
    match code {
        1 => "console connect",
        2 => "console disconnect",
        3 => "remote connect",
        4 => "remote disconnect",
        5 => "logon",
        6 => "logoff",
        7 => "lock",
        8 => "unlock",
        9 => "remote control",
        _ => "other",
    }
}

fn read_u32(spi: i32, default: u32) -> u32 {
    let mut value: u32 = default;
    // SAFETY: out-pointer to a local of the size the SPI expects (a UINT for every SPI used
    // in this module).
    let ok = unsafe {
        SystemParametersInfoW(
            spi as u32,
            0,
            &mut value as *mut u32 as *mut core::ffi::c_void,
            0,
        )
    };
    if ok.as_bool() { value } else { default }
}

fn read_bool(spi: i32, default: bool) -> bool {
    let mut value: BOOL = BOOL(default as i32);
    // SAFETY: out-pointer to a BOOL-sized local, as the SPI expects.
    let ok = unsafe {
        SystemParametersInfoW(
            spi as u32,
            0,
            &mut value as *mut BOOL as *mut core::ffi::c_void,
            0,
        )
    };
    if ok.as_bool() {
        value.as_bool()
    } else {
        default
    }
}

/// `SPI_GETCLIENTAREAANIMATION`: false when the user disabled animations
/// (Settings › Accessibility › Visual effects › Animation effects). Re-read on
/// `WM_SETTINGCHANGE`.
pub fn client_area_animation() -> bool {
    read_bool(SPI_GETCLIENTAREAANIMATION, true)
}

/// `SPI_GETMENUANIMATION`: false when Windows shows menus at once (the animation effects or the
/// UI effects are off, or this one alone).
pub fn menu_animation() -> bool {
    const SPI_GETMENUANIMATION: i32 = 0x1002;
    read_bool(SPI_GETMENUANIMATION, true)
}

/// `SPI_GETCARETTIMEOUT`: after this long without a change a caret stops blinking, in ms
/// (default 5000).
pub fn caret_timeout_ms() -> u32 {
    const SPI_GETCARETTIMEOUT: i32 = 0x2022;
    read_u32(SPI_GETCARETTIMEOUT, 5000)
}

/// `SPI_GETCARETWIDTH`: how wide a caret is in pixels (Settings, Accessibility, Text cursor,
/// its thickness; 1 by default).
pub fn caret_width_px() -> u32 {
    const SPI_GETCARETWIDTH: i32 = 0x2006;
    read_u32(SPI_GETCARETWIDTH, 1).max(1)
}

/// A screen reader runs: one that says so (`SPI_GETSCREENREADER`; NVDA and JAWS set it), or
/// Narrator, which does not say so and is found by the mutex it holds while it runs
/// (`NarratorRunning`, measured on Windows Server 2025; not in Microsoft's documentation).
pub fn screen_reader() -> bool {
    windows_core::link!("kernel32.dll" "system" fn OpenMutexW(access: u32, inherit: BOOL, name: windows_core::PCWSTR) -> HANDLE);
    const SPI_GETSCREENREADER: u32 = 0x0046;
    const SYNCHRONIZE: u32 = 0x0010_0000;
    let name = crate::wide::to_wide("NarratorRunning");
    // SAFETY: plain FFI calls; the handle is closed again.
    let narrator = unsafe {
        let mutex = OpenMutexW(SYNCHRONIZE, BOOL(0), windows_core::PCWSTR(name.as_ptr()));
        !mutex.0.is_null() && CloseHandle(mutex).as_bool()
    };
    narrator || read_bool(SPI_GETSCREENREADER as _, false)
}

/// Windows' text cursor indicator is on (Settings, Accessibility, Text cursor): the coloured
/// marks at the caret of the control that has the keyboard. They show at an edit control's
/// caret and not at a caret PecoFence draws itself (measured), so a box of a plugin opens
/// as the edit control while they are on.
pub fn text_cursor_indicator() -> bool {
    let key =
        crate::wide::to_wide("Software\\Microsoft\\Windows NT\\CurrentVersion\\Accessibility");
    let value = crate::wide::to_wide("Configuration");
    const RRF_RT_REG_SZ: u32 = 0x2;
    let mut data = [0u16; 256];
    let mut size = (data.len() * 2) as u32;
    // SAFETY: out-pointers reference locals; `size` bounds the buffer and RRF_RT_REG_SZ
    // constrains the type (the text comes back with its terminating zero).
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            windows_core::PCWSTR(key.as_ptr()),
            windows_core::PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(data.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    let text = String::from_utf16_lossy(&data[..(size as usize / 2).min(data.len())]);
    status.0 == 0 && text.to_ascii_lowercase().contains("cursorindicator")
}

/// `SPI_GETWHEELSCROLLLINES`: rows per wheel notch (default 3; `WHEEL_PAGESCROLL` = a page).
pub fn wheel_scroll_lines() -> u32 {
    read_u32(SPI_GETWHEELSCROLLLINES, 3)
}

/// `SPI_GETMOUSEHOVERTIME`: hover delay before an infotip, in ms (default 400).
pub fn mouse_hover_time_ms() -> u32 {
    read_u32(SPI_GETMOUSEHOVERTIME, 400).clamp(100, 2000)
}

/// `SPI_GETMESSAGEDURATION`: how long a tooltip / notification stays, in seconds (default 5).
pub fn message_duration_secs() -> u32 {
    read_u32(SPI_GETMESSAGEDURATION, 5).clamp(1, 60)
}

/// `SPI_GETMOUSEHOVERWIDTH` / `SPI_GETMOUSEHOVERHEIGHT`: the rectangle (physical px, centred
/// on the pointer) the pointer must stay inside for `SPI_GETMOUSEHOVERTIME` before
/// `TrackMouseEvent(TME_HOVER)` fires — the infotip rest box (default 4 × 4).
pub fn mouse_hover_rect() -> (i32, i32) {
    (
        read_u32(SPI_GETMOUSEHOVERWIDTH, 4).clamp(4, 256) as i32,
        read_u32(SPI_GETMOUSEHOVERHEIGHT, 4).clamp(4, 256) as i32,
    )
}

/// When the user last pressed a key or moved or clicked the mouse in this session
/// (`GetTickCount` milliseconds); None when Windows does not say.
pub fn last_input_tick() -> Option<u32> {
    #[repr(C)]
    struct LastInputInfo {
        size: u32,
        time: u32,
    }
    windows_core::link!("user32.dll" "system" fn GetLastInputInfo(info: *mut LastInputInfo) -> windows_core::BOOL);
    let mut info = LastInputInfo {
        size: size_of::<LastInputInfo>() as u32,
        time: 0,
    };
    // SAFETY: a live struct of the declared size.
    unsafe { GetLastInputInfo(&mut info) }
        .as_bool()
        .then_some(info.time)
}

/// Settings › Accessibility › Text size, in percent (100–225; 100 when unset). The slider
/// stores `HKCU\Software\Microsoft\Accessibility\TextScaleFactor` (WinRT
/// `UISettings.TextScaleFactor`); its 「应用」 also rewrites the system fonts, the icon-title
/// `LOGFONT` included (-12 becomes -15 at 125 %).
pub fn text_scale_percent() -> u32 {
    let key = r"Software\Microsoft\Accessibility";
    match crate::shell::reg_dword(HKEY_CURRENT_USER, key, "TextScaleFactor") {
        Some(data) if data != 0 => data.clamp(100, 225),
        _ => 100,
    }
}

/// The font the desktop draws icon labels with: `SPI_GETICONTITLELOGFONT` read at 96 DPI so
/// `size_dip` is in DIPs. Windows' text size is already in it.
#[derive(Clone, Debug, PartialEq)]
pub struct IconTitleFont {
    pub family: String,
    /// Em size in DIPs (default Segoe UI 9 pt = 12).
    pub size_dip: f32,
    /// `LOGFONT` weight (400 regular, 700 bold).
    pub weight: i32,
}

/// `SPI_GETICONTITLELOGFONT` via `SystemParametersInfoForDpi(96)`; None when the call fails
/// (callers keep their built-in 12 px default).
pub fn icon_title_font() -> Option<IconTitleFont> {
    let mut lf = LOGFONTW::default();
    // SAFETY: out-pointer to a LOGFONTW-sized local, which is what this SPI fills in.
    let ok = unsafe {
        SystemParametersInfoForDpi(
            SPI_GETICONTITLELOGFONT as u32,
            size_of::<LOGFONTW>() as u32,
            &mut lf as *mut LOGFONTW as *mut core::ffi::c_void,
            0,
            96,
        )
    };
    if !ok.as_bool() {
        return None;
    }
    let len = lf.lfFaceName.iter().position(|c| *c == 0).unwrap_or(32);
    let family = String::from_utf16_lossy(&lf.lfFaceName[..len]);
    if family.is_empty() {
        return None;
    }
    Some(IconTitleFont {
        family,
        size_dip: icon_title_size_dip(lf.lfHeight),
        weight: if lf.lfWeight <= 0 { 400 } else { lf.lfWeight },
    })
}

/// `lfHeight` is negative for em sizes (the usual case), positive for cell heights, 0 for the
/// default; all become a DIP em size, clamped to something drawable.
fn icon_title_size_dip(lf_height: i32) -> f32 {
    let size = match lf_height {
        0 => 12.0,
        h => h.unsigned_abs() as f32,
    };
    size.clamp(8.0, 40.0)
}

/// `GetDoubleClickTime` in ms.
pub fn double_click_time_ms() -> u32 {
    // SAFETY: no arguments, no failure mode.
    unsafe { GetDoubleClickTime() }
}

#[cfg(test)]
mod tests {
    use super::icon_title_size_dip;

    #[test]
    fn icon_title_height_maps_to_dip_em_size() {
        assert_eq!(icon_title_size_dip(-12), 12.0);
        // Text size 125 % (Windows rewrites the LOGFONT itself).
        assert_eq!(icon_title_size_dip(-15), 15.0);
        assert_eq!(icon_title_size_dip(16), 16.0);
        assert_eq!(icon_title_size_dip(0), 12.0);
        assert_eq!(icon_title_size_dip(-2), 8.0);
        assert_eq!(icon_title_size_dip(-99), 40.0);
    }
}
