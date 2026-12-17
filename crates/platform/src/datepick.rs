//! Windows' date and time picker (the common control SysDateTimePick32) as a child of the
//! popup that stands over a light plugin's date or time field, and a date and a time of day as
//! Windows' region writes them.

use crate::bindings::*;
use windows_core::{PCWSTR, PWSTR};

pub const WM_NOTIFY_MSG: u32 = WM_NOTIFY as u32;

/// A key pressed in the picker: true when the caller took it.
type KeyHandler = fn(u32) -> bool;

/// A day and a time of day: year, month, day, hour, minute.
pub type Moment = [u16; 5];

/// What the picker told its parent in a `WM_NOTIFY`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Note {
    KillFocus,
    Changed,
    DropDown,
    CloseUp,
}

pub struct DatePicker(HWND);

fn system_time([year, month, day, hour, minute]: Moment) -> SYSTEMTIME {
    SYSTEMTIME {
        wYear: year,
        wMonth: month,
        wDay: day,
        wHour: hour,
        wMinute: minute,
        ..Default::default()
    }
}

impl DatePicker {
    /// The picker as a child at the top left of `parent`, `width` × `height` pixels: a date
    /// with a calendar that drops and a box that says whether there is a date, or (`time`) a
    /// time of day with a spinner, in the region's form without seconds. It takes the font of
    /// `font_of`. Enter, Esc and Tab go to `on_key` first while the calendar is not dropped.
    pub fn create(
        parent: HWND,
        (width, height): (i32, i32),
        time: bool,
        font_of: HWND,
        on_key: KeyHandler,
    ) -> Option<Self> {
        let init = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_DATE_CLASSES as u32,
        };
        let kind = match time {
            true => DTS_TIMEFORMAT,
            false => DTS_SHORTDATECENTURYFORMAT | DTS_SHOWNONE,
        };
        // SAFETY: standard control creation; the buffers outlive the calls that read them (the
        // control copies its format).
        unsafe {
            let _ = InitCommonControlsEx(&init);
            let hwnd = CreateWindowExW(
                0,
                DATETIMEPICK_CLASSW,
                PCWSTR::null(),
                (WS_CHILD | WS_VISIBLE | kind) as u32,
                0,
                0,
                width,
                height,
                Some(parent),
                None,
                None,
                None,
            );
            if hwnd.0.is_null() {
                return None;
            }
            let font = SendMessageW(font_of, WM_GETFONT as u32, WPARAM(0), LPARAM(0));
            SendMessageW(hwnd, WM_SETFONT as u32, WPARAM(font.0 as usize), LPARAM(1));
            let mut form = [0u16; 80];
            let short_time = LCTYPE(LOCALE_SSHORTTIME as u32);
            let text = Some(PWSTR(form.as_mut_ptr()));
            if time && GetLocaleInfoEx(PCWSTR::null(), short_time, text, form.len() as i32) > 1 {
                let form = LPARAM(form.as_ptr() as isize);
                SendMessageW(hwnd, DTM_SETFORMATW as u32, WPARAM(0), form);
            }
            let _ = SetWindowSubclass(hwnd, Some(key_proc), 1, on_key as usize);
            Some(Self(hwnd))
        }
    }

    /// Shows `at`; None unticks a date picker's box: no date.
    pub fn set(&self, at: Option<Moment>) {
        let (flag, st) = match at {
            Some(at) => (GDT_VALID, system_time(at)),
            None => (GDT_NONE, SYSTEMTIME::default()),
        };
        let st = LPARAM(&st as *const SYSTEMTIME as isize);
        // SAFETY: the control reads the SYSTEMTIME during the call.
        unsafe { SendMessageW(self.0, DTM_SETSYSTEMTIME as u32, WPARAM(flag as usize), st) };
    }

    /// What the picker holds; None when its box says there is no date.
    pub fn get(&self) -> Option<Moment> {
        let mut st = SYSTEMTIME::default();
        let to = LPARAM(&mut st as *mut SYSTEMTIME as isize);
        // SAFETY: the control writes the SYSTEMTIME during the call.
        let flag = unsafe { SendMessageW(self.0, DTM_GETSYSTEMTIME as u32, WPARAM(0), to) };
        (flag.0 == GDT_VALID as isize)
            .then_some([st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute])
    }

    /// The first and the last moment that can be chosen.
    pub fn set_range(&self, min: Option<Moment>, max: Option<Moment>) {
        let least = if min.is_some() { GDTR_MIN } else { 0 };
        let most = if max.is_some() { GDTR_MAX } else { 0 };
        let ends = [min, max].map(|m| system_time(m.unwrap_or_default()));
        let ends = LPARAM(ends.as_ptr() as isize);
        // SAFETY: the control reads the two SYSTEMTIMEs during the call.
        unsafe {
            SendMessageW(
                self.0,
                DTM_SETRANGE as u32,
                WPARAM((least | most) as usize),
                ends,
            )
        };
    }

    /// Gives the picker the keyboard. A date picker starts on the box that says whether there
    /// is a date; `first_part` goes on to the first part of the date, as HTML's does.
    pub fn focus(&self, first_part: bool) {
        // SAFETY: plain FFI calls on our control.
        unsafe {
            let _ = SetFocus(Some(self.0));
            if first_part {
                // (The Right arrow.)
                SendMessageW(self.0, WM_KEYDOWN as u32, WPARAM(0x27), LPARAM(0));
            }
        }
    }

    pub fn has_focus(&self) -> bool {
        // SAFETY: plain FFI call.
        unsafe { GetFocus() == self.0 }
    }

    /// Whether the calendar is dropped.
    pub fn dropped(&self) -> bool {
        dropped(self.0)
    }
}

fn dropped(picker: HWND) -> bool {
    // SAFETY: plain FFI call on our control.
    unsafe { SendMessageW(picker, DTM_GETMONTHCAL as u32, WPARAM(0), LPARAM(0)).0 != 0 }
}

/// What a `WM_NOTIFY` with `lparam` says when a picker sent it.
pub fn note(lparam: isize) -> Option<Note> {
    // SAFETY: Windows passes a valid NMHDR with WM_NOTIFY.
    match unsafe { (*(lparam as *const NMHDR)).code } {
        NM_KILLFOCUS => Some(Note::KillFocus),
        DTN_DATETIMECHANGE => Some(Note::Changed),
        DTN_DROPDOWN => Some(Note::DropDown),
        DTN_CLOSEUP => Some(Note::CloseUp),
        _ => None,
    }
}

/// A text of the user's region (`GetLocaleInfoEx`), empty when Windows has none.
fn locale_text(what: u32) -> String {
    let mut text = [0u16; 80];
    let to = Some(PWSTR(text.as_mut_ptr()));
    // SAFETY: the buffer is live and its length is passed.
    let n = unsafe { GetLocaleInfoEx(PCWSTR::null(), LCTYPE(what), to, text.len() as i32) };
    String::from_utf16_lossy(&text[..(n - 1).max(0) as usize])
}

/// The region's short time pattern (`h:mm tt`, `H:mm`): the one source of a time field's
/// text and of the time flyout's clock.
pub fn short_time() -> String {
    locale_text(LOCALE_SSHORTTIME as u32)
}

/// `at` as Windows' region writes a short date, or (`time`) a time of day by its short time
/// pattern.
pub fn region_text(at: Moment, time: bool) -> String {
    let st = system_time(at);
    let mut text = [0u16; 80];
    let (to, room, none) = (
        Some(PWSTR(text.as_mut_ptr())),
        text.len() as i32,
        PCWSTR::null(),
    );
    let form: Vec<u16> = short_time().encode_utf16().chain([0]).collect();
    // SAFETY: the buffers are live and the length is passed; `st` is a valid SYSTEMTIME.
    let n = unsafe {
        match time {
            true => GetTimeFormatEx(none, 0, Some(&st), PCWSTR(form.as_ptr()), to, room),
            false => GetDateFormatEx(none, DATE_SHORTDATE as u32, Some(&st), none, to, room, none),
        }
    };
    String::from_utf16_lossy(&text[..(n - 1).max(0) as usize])
}

/// What a flyout shows of the user's region: the week's first day (0 is Monday), the seven
/// shortest day names from Monday on, the twelve short month names, and AM and PM.
pub struct Region {
    pub first_day: u16,
    pub day_names: [String; 7],
    pub months: [String; 12],
    pub am: String,
    pub pm: String,
}

pub fn region() -> Region {
    const LOCALE_IFIRSTDAYOFWEEK: u32 = 0x100C;
    const LOCALE_SSHORTESTDAYNAME1: u32 = 0x60;
    const LOCALE_SABBREVMONTHNAME1: u32 = 0x44;
    const LOCALE_SAM: u32 = 0x28;
    Region {
        // (Windows' default where the text is no number: Sunday.)
        first_day: locale_text(LOCALE_IFIRSTDAYOFWEEK).parse().unwrap_or(6),
        day_names: core::array::from_fn(|i| locale_text(LOCALE_SSHORTESTDAYNAME1 + i as u32)),
        months: core::array::from_fn(|i| locale_text(LOCALE_SABBREVMONTHNAME1 + i as u32)),
        am: locale_text(LOCALE_SAM),
        pm: locale_text(LOCALE_SAM + 1),
    }
}

/// A month of a year as the region writes it ("December 2026", "2026年12月").
pub fn year_month_text(year: u16, month: u16) -> String {
    const DATE_YEARMONTH: u32 = 0x8;
    let st = system_time([year, month, 1, 0, 0]);
    let mut text = [0u16; 80];
    let (to, none) = (Some(PWSTR(text.as_mut_ptr())), PCWSTR::null());
    // SAFETY: the buffer is live and its length is passed; `st` is a valid SYSTEMTIME.
    let n = unsafe {
        GetDateFormatEx(
            none,
            DATE_YEARMONTH,
            Some(&st),
            none,
            to,
            text.len() as i32,
            none,
        )
    };
    String::from_utf16_lossy(&text[..(n - 1).max(0) as usize])
}

/// The local date and time of now.
pub fn local_now() -> Moment {
    windows_core::link!("kernel32.dll" "system" fn GetLocalTime(time: *mut SYSTEMTIME));
    let mut st = SYSTEMTIME::default();
    // SAFETY: `st` is a live out-struct.
    unsafe { GetLocalTime(&mut st) };
    [st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute]
}

/// Whether a date and a time open Windows' own picker and not PecoFence's flyout: a screen
/// reader runs (it reads the picker's parts) or a high-contrast theme is on (the colours are
/// Windows' to choose), as a drop-down shows Windows' menu then.
pub fn windows_picker_wanted() -> bool {
    const SPI_GETSCREENREADER: u32 = 0x0046;
    let mut reader = windows_core::BOOL(0);
    // SAFETY: out-pointer to a BOOL-sized local, as the parameter expects.
    let read = unsafe {
        let to = &mut reader as *mut windows_core::BOOL as *mut core::ffi::c_void;
        SystemParametersInfoW(SPI_GETSCREENREADER, 0, to, 0).as_bool()
    };
    (read && reader.as_bool()) || crate::menu_w11::forced_classic() == Some("highContrast")
}

/// Enter, Esc and Tab go to the picker's handler first; while the calendar is dropped they are
/// the calendar's.
unsafe extern "system" fn key_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    refdata: usize,
) -> LRESULT {
    let ours = [VK_RETURN, VK_ESCAPE, VK_TAB].contains(&(wparam.0 as i32)) && !dropped(hwnd);
    if ours && msg == WM_KEYDOWN as u32 {
        // SAFETY: `refdata` is the `KeyHandler` given to SetWindowSubclass in `create`.
        let handler = unsafe { core::mem::transmute::<usize, KeyHandler>(refdata) };
        if handler(wparam.0 as u32) {
            return LRESULT(0);
        }
    }
    // The key's character would only ring the bell.
    if ours && msg == WM_CHAR as u32 {
        return LRESULT(0);
    }
    // SAFETY: the rest goes on to the control.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}
