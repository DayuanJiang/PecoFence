//! PecoFence's own menus, the fence menu with its submenus and the tray menu, in the look of
//! Windows 11's own menus: rows 32 DIPs tall, a 16 DIP icon column, 14 px text, a rounded
//! rectangle under the highlighted row, thin separators, a check mark or a dot in the icon
//! column, a thin arrow for a submenu. The rows are owner-drawn (`MFT_OWNERDRAW`): Windows
//! still runs the menu (keys, submenus, where it opens, scrolling), and asks the owner window
//! to measure and draw each row, which the window procedure of every PecoFence window passes
//! on to [`owner_draw`].
//!
//! A menu with owner-drawn rows is one Windows draws without its theme: the frame is the
//! classic one, a square with a 1 px grey line (#a0a0a0) and 2 px of the menu's ground, where
//! a themed menu on Windows 11 has rounded corners and a themed outline (seen on a PC with a
//! GPU, and in the frame's pixels on a test box, with and without a ground brush of our own).
//! So the ground brush stays (without it the classic frame's 2 px are light in a dark menu),
//! and each popup window of the menu is given Windows 11's shape by DWM before it shows: rounded
//! corners and a border in the themed outline's colour ([`shape_windows`]).
//!
//! The item menu keeps Windows' drawing: most of its rows are Windows' and other programs'.
//! So do all menus with 菜单样式 set to 紧凑 ([`set_classic`]), on Windows 10, under a
//! high-contrast theme and with the environment variable `PECOFENCE_CLASSIC_MENUS` set
//! ([`classic_reason`]).

use core::ffi::c_void;
use std::cell::{Cell, RefCell};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

type H = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}
#[repr(C)]
#[derive(Default)]
struct Size {
    cx: i32,
    cy: i32,
}
#[repr(C)]
struct MeasureItem {
    ctl_type: u32,
    ctl_id: u32,
    item_id: u32,
    item_width: u32,
    item_height: u32,
    item_data: usize,
}
#[repr(C)]
struct DrawItem {
    ctl_type: u32,
    ctl_id: u32,
    item_id: u32,
    item_action: u32,
    item_state: u32,
    hwnd_item: H,
    hdc: H,
    rc: Rect,
    item_data: usize,
}
#[repr(C)]
struct MenuItemInfo {
    cb_size: u32,
    f_mask: u32,
    f_type: u32,
    f_state: u32,
    w_id: u32,
    h_sub_menu: H,
    hbmp_checked: H,
    hbmp_unchecked: H,
    dw_item_data: usize,
    dw_type_data: *mut u16,
    cch: u32,
    hbmp_item: H,
}
#[repr(C)]
struct MenuInfo {
    cb_size: u32,
    f_mask: u32,
    dw_style: u32,
    cy_max: u32,
    hbr_back: H,
    dw_context_help_id: u32,
    dw_menu_data: usize,
}
#[repr(C)]
struct Bitmap {
    kind: i32,
    width: i32,
    height: i32,
    width_bytes: i32,
    planes: u16,
    bits_pixel: u16,
    bits: H,
}
#[repr(C)]
struct HighContrast {
    cb_size: u32,
    flags: u32,
    default_scheme: *mut u16,
}
/// `LOGFONTW`.
#[repr(C)]
#[derive(Clone, Copy)]
struct LogFont {
    height: i32,
    width: i32,
    escapement: i32,
    orientation: i32,
    weight: i32,
    italic: u8,
    underline: u8,
    strike_out: u8,
    char_set: u8,
    out_precision: u8,
    clip_precision: u8,
    quality: u8,
    pitch_and_family: u8,
    face_name: [u16; 32],
}
/// `NONCLIENTMETRICSW`.
#[repr(C)]
struct NonClientMetrics {
    cb_size: u32,
    sizes: [i32; 5],
    caption_font: LogFont,
    small_caption_sizes: [i32; 2],
    small_caption_font: LogFont,
    menu_sizes: [i32; 2],
    menu_font: LogFont,
    status_font: LogFont,
    message_font: LogFont,
    padded_border_width: i32,
}
/// `BLENDFUNCTION`: `AC_SRC_OVER`, no flags, the constant alpha, `AC_SRC_ALPHA`.
#[repr(C)]
struct Blend {
    op: u8,
    flags: u8,
    alpha: u8,
    format: u8,
}

windows_core::link!("user32.dll" "system" fn GetMenuItemCount(hmenu: H) -> i32);
windows_core::link!("user32.dll" "system" fn GetMenuItemInfoW(hmenu: H, item: u32, by_position: i32, info: *mut MenuItemInfo) -> i32);
windows_core::link!("user32.dll" "system" fn SetMenuItemInfoW(hmenu: H, item: u32, by_position: i32, info: *const MenuItemInfo) -> i32);
windows_core::link!("user32.dll" "system" fn GetMenuStringW(hmenu: H, item: u32, text: *mut u16, max: i32, flags: u32) -> i32);
windows_core::link!("user32.dll" "system" fn SetMenuInfo(hmenu: H, info: *const MenuInfo) -> i32);
windows_core::link!("user32.dll" "system" fn GetDC(hwnd: H) -> H);
windows_core::link!("user32.dll" "system" fn ReleaseDC(hwnd: H, hdc: H) -> i32);
windows_core::link!("user32.dll" "system" fn FillRect(hdc: H, rect: *const Rect, brush: H) -> i32);
windows_core::link!("user32.dll" "system" fn DrawTextW(hdc: H, text: *const u16, len: i32, rect: *mut Rect, format: u32) -> i32);
windows_core::link!("user32.dll" "system" fn SystemParametersInfoW(action: u32, param: u32, data: *mut c_void, win_ini: u32) -> i32);
windows_core::link!("gdi32.dll" "system" fn CreateFontIndirectW(font: *const LogFont) -> H);
windows_core::link!("gdi32.dll" "system" fn SelectObject(hdc: H, object: H) -> H);
windows_core::link!("gdi32.dll" "system" fn DeleteObject(object: H) -> i32);
windows_core::link!("gdi32.dll" "system" fn GetObjectW(object: H, size: i32, out: *mut c_void) -> i32);
windows_core::link!("gdi32.dll" "system" fn GetTextExtentPoint32W(hdc: H, text: *const u16, len: i32, size: *mut Size) -> i32);
windows_core::link!("gdi32.dll" "system" fn CreateSolidBrush(color: u32) -> H);
windows_core::link!("gdi32.dll" "system" fn SetTextColor(hdc: H, color: u32) -> u32);
windows_core::link!("gdi32.dll" "system" fn SetBkMode(hdc: H, mode: i32) -> i32);
windows_core::link!("gdi32.dll" "system" fn RoundRect(hdc: H, left: i32, top: i32, right: i32, bottom: i32, width: i32, height: i32) -> i32);
windows_core::link!("gdi32.dll" "system" fn GetStockObject(object: i32) -> H);
windows_core::link!("gdi32.dll" "system" fn ExcludeClipRect(hdc: H, left: i32, top: i32, right: i32, bottom: i32) -> i32);
windows_core::link!("user32.dll" "system" fn FindWindowExW(parent: H, after: H, class: *const u16, title: *const u16) -> H);
windows_core::link!("user32.dll" "system" fn GetWindowThreadProcessId(hwnd: H, process: *mut u32) -> u32);
windows_core::link!("user32.dll" "system" fn IsWindowVisible(hwnd: H) -> i32);
windows_core::link!("kernel32.dll" "system" fn GetCurrentThreadId() -> u32);
windows_core::link!("user32.dll" "system" fn SetWindowsHookExW(id: i32, hook: unsafe extern "system" fn(i32, usize, isize) -> isize, module: H, thread: u32) -> H);
windows_core::link!("user32.dll" "system" fn UnhookWindowsHookEx(hook: H) -> i32);
windows_core::link!("user32.dll" "system" fn CallNextHookEx(hook: H, code: i32, wparam: usize, lparam: isize) -> isize);
windows_core::link!("gdi32.dll" "system" fn CreateCompatibleDC(hdc: H) -> H);
windows_core::link!("gdi32.dll" "system" fn DeleteDC(hdc: H) -> i32);
windows_core::link!("gdi32.dll" "system" fn GdiAlphaBlend(dest: H, x: i32, y: i32, w: i32, h: i32, src: H, sx: i32, sy: i32, sw: i32, sh: i32, blend: Blend) -> i32);

const WM_DRAWITEM: u32 = 0x002B;
const WM_MEASUREITEM: u32 = 0x002C;
const WM_CREATE: u32 = 0x0001;
const WH_CALLWNDPROC: i32 = 4;
const ODT_MENU: u32 = 1;
const ODS_SELECTED: u32 = 0x0001;
const ODS_GRAYED: u32 = 0x0002;
const ODS_CHECKED: u32 = 0x0008;
const MIIM_SUBMENU: u32 = 0x4;
const MIIM_DATA: u32 = 0x20;
const MIIM_BITMAP: u32 = 0x80;
const MIIM_FTYPE: u32 = 0x100;
const MFT_OWNERDRAW: u32 = 0x100;
const MFT_RADIOCHECK: u32 = 0x200;
const MFT_SEPARATOR: u32 = 0x800;
const MF_BYPOSITION: u32 = 0x400;
const MIM_BACKGROUND: u32 = 0x2;
const MIM_STYLE: u32 = 0x10;
const MIM_APPLYTOSUBMENUS: u32 = 0x8000_0000;
const MNS_NOCHECK: u32 = 0x8000_0000;
const DT_RIGHT: u32 = 0x2;
const DT_VCENTER: u32 = 0x4;
const DT_SINGLELINE: u32 = 0x20;
const DT_NOCLIP: u32 = 0x100;
const DT_NOPREFIX: u32 = 0x800;
const TRANSPARENT: i32 = 1;
const NULL_PEN: i32 = 8;
const SPI_GETNONCLIENTMETRICS: u32 = 0x29;
const SPI_GETHIGHCONTRAST: u32 = 0x42;
const HCF_HIGHCONTRASTON: u32 = 1;
/// Windows 11's first build.
const WINDOWS_11_BUILD: u32 = 22000;
/// The rows' item data: this plus the row's index in [`ROWS`].
const ROW_DATA: usize = 0x5746_0000;

/// Metrics in DIPs, as measured on Windows 11's desktop menu (rows 32 apart, icons 16).
const ROW_H: f32 = 32.0;
/// The height of a row in a menu too tall for its screen: that of Windows' classic menus.
const ROW_H_LEAST: f32 = 22.0;
const SEPARATOR_H: f32 = 9.0;
/// Counted from the row's edge, which is 3 pixels inside the menu's own edge.
const ICON_X: f32 = 12.0;
const ICON: f32 = 16.0;
const TEXT_X_WITH_ICONS: f32 = 39.0;
const TEXT_X: f32 = 16.0;
const RIGHT_PAD: f32 = 13.0;
const SHORTCUT_GAP: f32 = 32.0;
/// The size of the check mark and of the submenu arrow.
pub(crate) const SMALL_GLYPH: f32 = 12.0;
const ARROW_COL: f32 = 28.0;
const TEXT_PX: f32 = 14.0;
/// A drop-down's list: its rows' height, where its texts start (its field's text inset) and
/// the room at a row's right end (the chosen row's check mark of 12 with 12 at each side).
const LIST_ROW_H: f32 = 28.0;
const LIST_TEXT_X: f32 = 8.0;
const LIST_CHECK_ROOM: f32 = 36.0;
const ANTIALIASED_QUALITY: u8 = 4;
const HOT_INSET_X: f32 = 4.0;
const HOT_INSET_Y: f32 = 2.0;
const HOT_RADIUS: f32 = 4.0;
/// The menu window's own frame above and below the rows, and a little air to the screen edge.
const FRAME_H: f32 = 12.0;
/// A mark on a greyed row: this much of it (the icons come greyed already).
const GREYED_ALPHA: u8 = 102;

struct Row {
    text: Vec<u16>,
    shortcut: Vec<u16>,
    /// The icon `PopupMenu::icon` gave the row (null: none), in the row's text colour.
    icon: H,
    separator: bool,
    radio: bool,
    submenu: bool,
    /// Of the row's menu: it has an icon column, the widest text and shortcut, a submenu.
    icons: bool,
    text_w: i32,
    shortcut_w: i32,
    arrows: bool,
}

/// What a menu is drawn with; the caller owns the bitmaps.
pub(crate) struct Look<'a> {
    pub dpi: u32,
    pub dark: bool,
    /// The face of the rows' text where it is not that of Windows' menu font ([`text_font`]).
    pub han_face: Option<&'a str>,
    /// The check mark, the dot of one choice of several and the submenu arrow: premultiplied
    /// 32-bit bitmaps (null: not drawn).
    pub check: H,
    pub dot: H,
    pub arrow: H,
    /// The height of the work area the menu opens on, in pixels.
    pub max_height: i32,
    /// A drop-down's list: the least width of the menu and the size of its field's text, in
    /// pixels. Its rows are as tall as the field and have the field's text; there is no
    /// column of marks; the chosen row stands on a tint of the accent with a check mark at
    /// its right end; the window's corners are a flyout's (8 DIPs).
    pub list: Option<(i32, i32)>,
}

#[derive(Clone, Copy)]
struct Style {
    scale: f32,
    dark: bool,
    font: H,
    back: H,
    row_h: i32,
    check: H,
    dot: H,
    arrow: H,
    list: Option<i32>,
    /// The accent colour of the chosen row's line in a drop-down's list (a COLORREF).
    accent: u32,
}

thread_local! {
    static ROWS: RefCell<Vec<Row>> = const { RefCell::new(Vec::new()) };
    static STYLE: Cell<Option<Style>> = const { Cell::new(None) };
    /// The popup windows of the menu being shown that have their shape already.
    static SHAPED: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    /// The hook that sees the menu's popup windows being created ([`creation_hook`]); 0: none.
    static HOOK: Cell<usize> = const { Cell::new(0) };
}

/// 菜单样式 is 紧凑 ([`set_classic`]).
static CLASSIC_SETTING: AtomicBool = AtomicBool::new(false);

/// 菜单样式: the fence menu and the tray menu are Windows' classic menus (true) or in Windows
/// 11's look, from the next menu that opens.
pub fn set_classic(classic: bool) {
    CLASSIC_SETTING.store(classic, Ordering::Relaxed);
}

/// Why this PC's menus all stay in Windows' classic drawing, in the log's words; None where the
/// fence menu and the tray menu take Windows 11's look.
pub(crate) fn classic_reason() -> Option<&'static str> {
    match forced_classic() {
        Some("env") => Some("PECOFENCE_CLASSIC_MENUS is set"),
        Some("windows10") => Some("Windows 10: its own menus are the classic ones"),
        Some(_) => Some("a high-contrast theme: its colours are Windows' to draw"),
        None => CLASSIC_SETTING
            .load(Ordering::Relaxed)
            .then_some("the setting menuStyle is compact"),
    }
}

/// What keeps the menus classic whatever 菜单样式 says, by a name the settings page knows:
/// `env` (PECOFENCE_CLASSIC_MENUS), `windows10` or `highContrast`. None: the setting decides.
pub fn forced_classic() -> Option<&'static str> {
    static SWITCH: OnceLock<bool> = OnceLock::new();
    if *SWITCH.get_or_init(|| std::env::var_os("PECOFENCE_CLASSIC_MENUS").is_some()) {
        return Some("env");
    }
    if crate::desktop::os_build() < WINDOWS_11_BUILD {
        return Some("windows10");
    }
    let mut info = HighContrast {
        cb_size: size_of::<HighContrast>() as u32,
        flags: 0,
        default_scheme: core::ptr::null_mut(),
    };
    // SAFETY: out-pointer to a properly sized local.
    let on = unsafe {
        SystemParametersInfoW(SPI_GETHIGHCONTRAST, info.cb_size, (&raw mut info).cast(), 0) != 0
            && info.flags & HCF_HIGHCONTRASTON != 0
    };
    on.then_some("highContrast")
}

/// Colours as COLORREFs (greys: the same in every byte order).
pub(crate) struct Colors {
    pub back: u32,
    pub hot: u32,
    pub text: u32,
    pub second: u32,
    pub off: u32,
    pub line: u32,
}

pub(crate) fn colors(dark: bool) -> Colors {
    let grey = |v: u32| v | (v << 8) | (v << 16);
    if dark {
        Colors {
            back: grey(0x2C),
            hot: grey(0x3D),
            text: grey(0xFF),
            second: grey(0xC8),
            off: grey(0x78),
            line: grey(0x45),
        }
    } else {
        Colors {
            back: grey(0xF9),
            hot: grey(0xEC),
            text: grey(0x1B),
            second: grey(0x5C),
            off: grey(0xA0),
            line: grey(0xDD),
        }
    }
}

/// The height of a row in pixels: Windows 11's 32 DIPs, less where the tallest of `menus` (its
/// rows and separators) would not fit a work area `max_height` pixels tall, down to the height
/// of a classic menu's row. A menu too tall even then scrolls, as Windows' menus do.
fn row_height(menus: &[(i32, i32)], scale: f32, max_height: i32) -> i32 {
    let px = |v: f32| (v * scale).round() as i32;
    menus
        .iter()
        .filter(|(rows, _)| *rows > 0)
        .map(|(rows, separators)| (max_height - px(FRAME_H) - separators * px(SEPARATOR_H)) / rows)
        .min()
        .unwrap_or(i32::MAX)
        .clamp(px(ROW_H_LEAST), px(ROW_H))
}

/// Turns the rows of `hmenu` and of its submenus into owner-drawn rows in Windows 11's look.
/// Returns the GDI objects made for it, to delete when the menu has closed.
pub(crate) fn begin(hmenu: H, look: &Look) -> Vec<H> {
    let scale = look.dpi as f32 / 96.0;
    // A drop-down's list has its field's text size, with grey-scale smoothing as the fence
    // draws its text (the face stays the menus': Segoe UI Variable is thin in GDI's greys).
    let (font, family, weight, smoothing) = match look.list {
        Some((_, text_px)) => text_font(text_px, look.han_face, true),
        None => text_font((TEXT_PX * scale).round() as i32, look.han_face, false),
    };
    // SAFETY: plain FFI call.
    let back = unsafe { CreateSolidBrush(colors(look.dark).back) };
    ROWS.with(|r| r.borrow_mut().clear());
    SHAPED.with(|w| w.borrow_mut().clear());
    let mut menus = Vec::new();
    convert(hmenu, font, &mut menus);
    let row_h = row_height(&menus, scale, look.max_height);
    // A list's rows are as tall as its field.
    let row_h = match look.list {
        Some(_) => row_h.min((LIST_ROW_H * scale).round() as i32),
        None => row_h,
    };
    // AccentFillColorDefault: the light shade in a dark menu, the dark one in a light menu.
    let accent = crate::theme::accent_palette().map_or(0x00D4_7800, |p| {
        let [r, g, b] = if look.dark { p.light2 } else { p.dark1 };
        u32::from_le_bytes([r, g, b, 0])
    });
    STYLE.with(|s| {
        s.set(Some(Style {
            scale,
            dark: look.dark,
            font,
            back,
            row_h,
            check: look.check,
            dot: look.dot,
            arrow: look.arrow,
            list: look.list.map(|l| l.0),
            accent,
        }))
    });
    // SAFETY: a hook of this thread, removed in end().
    let hook = unsafe {
        SetWindowsHookExW(
            WH_CALLWNDPROC,
            creation_hook,
            core::ptr::null_mut(),
            GetCurrentThreadId(),
        )
    };
    HOOK.with(|h| h.set(hook as usize));
    let info = MenuInfo {
        cb_size: size_of::<MenuInfo>() as u32,
        f_mask: MIM_BACKGROUND | MIM_STYLE | MIM_APPLYTOSUBMENUS,
        dw_style: MNS_NOCHECK,
        cy_max: 0,
        hbr_back: back,
        dw_context_help_id: 0,
        dw_menu_data: 0,
    };
    // SAFETY: plain FFI call on the caller's menu.
    unsafe {
        let _ = SetMenuInfo(hmenu, &info);
    }
    tracing::info!(
        look = "windows 11",
        rows = ROWS.with(|r| r.borrow().len()),
        menus = menus.len(),
        dpi = look.dpi,
        dark = look.dark,
        row_px = row_h,
        full_row_px = (ROW_H * scale).round() as i32,
        work_area_px = look.max_height,
        text_px = (TEXT_PX * scale).round() as i32,
        family = family.as_str(),
        han_face = look.han_face.is_some(),
        weight,
        smoothing,
        "popup menu look"
    );
    vec![font, back]
}

/// What Windows puts around the widest text of a menu it draws, in pixels on a screen of
/// `dpi`: the column of the check marks, the room of a submenu's arrow, its edges
/// ([`pad_to_width`]). Windows does not tell it (a menu has no rectangle before it shows).
/// Measured on Windows 11 (Server 2025): 98 px at 100 % (a text of 388 px, a menu of 486) and
/// 120 px at 150 % (584 and 704); other scales take the line through the two. 4 px less than
/// that, so that a menu comes out a few pixels wider than asked for and not narrower.
fn around_text(dpi: u32) -> i32 {
    98 + (dpi as i32 - 96) * 22 / 48 - 4
}

/// The count of no-break spaces to put after a text `text` pixels wide so that it is at
/// least `want` pixels wide, a space being `space` pixels.
fn spaces_to_width(text: i32, want: i32, space: i32) -> usize {
    ((want - text).max(0) as f32 / space.max(1) as f32).ceil() as usize
}

/// Makes `hmenu`, a menu that Windows draws itself, at least `px` pixels wide on a screen of
/// `dpi`: a drop-down's list under its field. Windows gives a menu no width to set, and one
/// row drawn by its owner makes it draw the whole menu in its oldest look (light also in dark
/// mode). A menu is as wide as its widest text and what Windows puts around it, so the widest
/// row's text gets no-break spaces after it, measured in Windows' menu font.
pub(crate) fn pad_to_width(hmenu: H, px: i32, dpi: u32) {
    windows_core::link!("user32.dll" "system" fn SystemParametersInfoForDpi(action: u32, param: u32, data: *mut c_void, win_ini: u32, dpi: u32) -> i32);
    const MIIM_STRING: u32 = 0x40;
    let want = px - around_text(dpi);
    // SAFETY: an all-zero NONCLIENTMETRICSW is a valid value; plain FFI calls on the screen's
    // DC and a font made and let go here; the texts outlive the calls that read them.
    unsafe {
        let mut metrics: NonClientMetrics = core::mem::zeroed();
        metrics.cb_size = size_of::<NonClientMetrics>() as u32;
        let size = metrics.cb_size;
        let data = (&raw mut metrics).cast();
        if SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS, size, data, 0, dpi) == 0 {
            return;
        }
        let font = CreateFontIndirectW(&metrics.menu_font);
        let dc = GetDC(core::ptr::null_mut());
        let old = SelectObject(dc, font);
        let width = |t: &[u16]| {
            let mut size = Size::default();
            let _ = GetTextExtentPoint32W(dc, t.as_ptr(), t.len() as i32, &mut size);
            size.cx
        };
        let text = |pos: i32| {
            let mut buf = [0u16; 256];
            let n = GetMenuStringW(hmenu, pos as u32, buf.as_mut_ptr(), 256, MF_BYPOSITION);
            buf[..n.clamp(0, 255) as usize].to_vec()
        };
        let rows = (0..GetMenuItemCount(hmenu)).map(|pos| (pos, text(pos)));
        let widest = rows.map(|(pos, t)| (width(&t), pos, t)).max_by_key(|r| r.0);
        if let Some((w, pos, mut t)) = widest {
            let spaces = spaces_to_width(w, want, width(&[0xA0]));
            tracing::debug!(
                px,
                dpi,
                text = w,
                spaces,
                "popup menu: its widest row is padded to the least width"
            );
            if spaces > 0 {
                t.extend(std::iter::repeat_n(0xA0, spaces));
                t.push(0);
                let mut info: MenuItemInfo = core::mem::zeroed();
                info.cb_size = size_of::<MenuItemInfo>() as u32;
                info.f_mask = MIIM_STRING;
                info.dw_type_data = t.as_mut_ptr();
                SetMenuItemInfoW(hmenu, pos as u32, 1, &info);
            }
        }
        let _ = SelectObject(dc, old);
        let _ = ReleaseDC(core::ptr::null_mut(), dc);
        DeleteObject(font);
    }
}

/// The font of the rows' text, `px` pixels tall: Windows' own menu font (`lfMenuFont`), so its
/// face, weight and font smoothing are the ones the user has for every menu Windows draws, as
/// PecoFence's menus had them up to 0.5.1; in the face `han` where one is given. Returns the font,
/// its family's name, its weight and its `lfQuality` (0: the font smoothing Windows is set to).
///
/// Up to 0.5.2 the text was always in the Han face with ClearType asked for: an English menu was
/// set in Microsoft YaHei UI, whatever font smoothing the user had chosen (feedback #258).
/// Measures one short string in Windows' status font, the font of its tooltips, on a DC of its
/// own; nothing is drawn. The first text of a process that goes through GDI's Uniscribe part
/// opens the file of its font fallback data (`C:\Windows\Fonts\staticcache.dat`) and fills
/// GDI's caches for the font: `tooltip::prepare_text` has a thread of its own pay for that
/// before the UI thread's first tooltip. False when Windows gave no DC or measured nothing.
pub(crate) fn measure_first_text() -> bool {
    const DT_WORDBREAK: u32 = 0x10;
    const DT_CALCRECT: u32 = 0x400;
    // SAFETY: an all-zero NONCLIENTMETRICSW is a valid value; plain FFI calls on a DC and a
    // font made and let go here; the text and the rectangle outlive the call that reads them.
    unsafe {
        let mut metrics: NonClientMetrics = core::mem::zeroed();
        metrics.cb_size = size_of::<NonClientMetrics>() as u32;
        let read = SystemParametersInfoW(
            SPI_GETNONCLIENTMETRICS,
            metrics.cb_size,
            (&raw mut metrics).cast(),
            0,
        ) != 0;
        let dc = CreateCompatibleDC(core::ptr::null_mut());
        if dc.is_null() {
            return false;
        }
        let font = if read {
            CreateFontIndirectW(&metrics.status_font)
        } else {
            core::ptr::null_mut()
        };
        let before = if font.is_null() {
            core::ptr::null_mut()
        } else {
            SelectObject(dc, font)
        };
        // A Latin letter and two Han ones: the font linking for Chinese is part of the cost.
        let text: Vec<u16> = "A 文件".encode_utf16().collect();
        let mut rect = Rect {
            left: 0,
            top: 0,
            right: 360,
            bottom: 0,
        };
        let height = DrawTextW(
            dc,
            text.as_ptr(),
            text.len() as i32,
            &mut rect,
            DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
        );
        if !font.is_null() {
            SelectObject(dc, before);
            DeleteObject(font);
        }
        DeleteDC(dc);
        height > 0
    }
}

/// The font of the rows' text, `px` tall: Windows' menu font, in the face `han` when one is
/// given; `grey`: with grey-scale smoothing whatever Windows' setting is.
fn text_font(px: i32, han: Option<&str>, grey: bool) -> (H, String, i32, u8) {
    // SAFETY: an all-zero NONCLIENTMETRICSW is a valid value; the out-pointer is a sized local.
    let mut metrics: NonClientMetrics = unsafe { core::mem::zeroed() };
    metrics.cb_size = size_of::<NonClientMetrics>() as u32;
    // SAFETY: plain FFI call filling the sized local.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETNONCLIENTMETRICS,
            metrics.cb_size,
            (&raw mut metrics).cast(),
            0,
        ) != 0
    };
    let mut font = metrics.menu_font;
    let face = match han {
        Some(han) => Some(han),
        // Windows gave no menu font: its usual one.
        None if !read || font.face_name[0] == 0 => Some("Segoe UI"),
        None => None,
    };
    if let Some(face) = face {
        font.face_name = [0; 32];
        for (to, from) in font.face_name[..31].iter_mut().zip(face.encode_utf16()) {
            *to = from;
        }
    }
    if font.weight <= 0 {
        font.weight = 400;
    }
    font.height = -px;
    font.width = 0;
    if grey {
        font.quality = ANTIALIASED_QUALITY;
    }
    let len = font.face_name.iter().position(|c| *c == 0).unwrap_or(32);
    let family = String::from_utf16_lossy(&font.face_name[..len]);
    // SAFETY: plain FFI call with a filled LOGFONTW.
    let handle = unsafe { CreateFontIndirectW(&font) };
    (handle, family, font.weight, font.quality)
}

/// Makes the rows of one menu owner-drawn, then those of its submenus; `menus` gets each
/// menu's count of rows and of separators.
fn convert(hmenu: H, font: H, menus: &mut Vec<(i32, i32)>) {
    struct Found {
        f_type: u32,
        sub: H,
        icon: H,
        text: Vec<u16>,
        shortcut: Vec<u16>,
    }
    let mut found = Vec::new();
    // SAFETY: plain FFI calls on a menu the caller owns; the buffers are locals.
    unsafe {
        let count = GetMenuItemCount(hmenu).max(0) as u32;
        for pos in 0..count {
            let mut info: MenuItemInfo = core::mem::zeroed();
            info.cb_size = size_of::<MenuItemInfo>() as u32;
            info.f_mask = MIIM_FTYPE | MIIM_SUBMENU | MIIM_BITMAP;
            let _ = GetMenuItemInfoW(hmenu, pos, 1, &mut info);
            let mut buf = [0u16; 256];
            let n = GetMenuStringW(
                hmenu,
                pos,
                buf.as_mut_ptr(),
                buf.len() as i32,
                MF_BYPOSITION,
            );
            let label: Vec<u16> = buf[..n.max(0) as usize].to_vec();
            let (text, shortcut) = match label.iter().position(|&c| c == 9) {
                Some(tab) => (label[..tab].to_vec(), label[tab + 1..].to_vec()),
                None => (label, Vec::new()),
            };
            found.push(Found {
                f_type: info.f_type,
                sub: info.h_sub_menu,
                icon: info.hbmp_item,
                text,
                shortcut,
            });
        }
        let separators = found
            .iter()
            .filter(|f| f.f_type & MFT_SEPARATOR != 0)
            .count();
        menus.push(((found.len() - separators) as i32, separators as i32));
        // A menu of choices keeps the column for their marks, checked or not.
        let icons = found
            .iter()
            .any(|f| !f.icon.is_null() || f.f_type & MFT_RADIOCHECK != 0)
            || has_checked(hmenu, count);
        let arrows = found.iter().any(|f| !f.sub.is_null());
        let dc = GetDC(core::ptr::null_mut());
        let old = SelectObject(dc, font);
        let width = |t: &[u16]| {
            let mut size = Size::default();
            let _ = GetTextExtentPoint32W(dc, t.as_ptr(), t.len() as i32, &mut size);
            size.cx
        };
        let text_w = found.iter().map(|f| width(&f.text)).max().unwrap_or(0);
        let shortcut_w = found.iter().map(|f| width(&f.shortcut)).max().unwrap_or(0);
        let _ = SelectObject(dc, old);
        let _ = ReleaseDC(core::ptr::null_mut(), dc);
        for (pos, f) in found.iter().enumerate() {
            let index = ROWS.with(|r| {
                let mut rows = r.borrow_mut();
                rows.push(Row {
                    text: f.text.clone(),
                    shortcut: f.shortcut.clone(),
                    icon: f.icon,
                    separator: f.f_type & MFT_SEPARATOR != 0,
                    radio: f.f_type & MFT_RADIOCHECK != 0,
                    submenu: !f.sub.is_null(),
                    icons,
                    text_w,
                    shortcut_w,
                    arrows,
                });
                rows.len() - 1
            });
            // The text stays in the item (the access keys and screen readers read it); the
            // bitmap goes, its owner keeps it for the drawing here.
            let mut info: MenuItemInfo = core::mem::zeroed();
            info.cb_size = size_of::<MenuItemInfo>() as u32;
            info.f_mask = MIIM_FTYPE | MIIM_DATA | MIIM_BITMAP;
            info.f_type = f.f_type | MFT_OWNERDRAW;
            info.dw_item_data = ROW_DATA + index;
            let _ = SetMenuItemInfoW(hmenu, pos as u32, 1, &info);
        }
        for f in &found {
            if !f.sub.is_null() {
                convert(f.sub, font, menus);
            }
        }
    }
}

/// True when a row of the menu is checked.
///
/// # Safety
/// `hmenu` is a menu with `count` rows.
unsafe fn has_checked(hmenu: H, count: u32) -> bool {
    const MIIM_STATE: u32 = 0x1;
    const MFS_CHECKED: u32 = 0x8;
    (0..count).any(|pos| {
        // SAFETY: plain FFI call with a zeroed, sized structure.
        unsafe {
            let mut info: MenuItemInfo = core::mem::zeroed();
            info.cb_size = size_of::<MenuItemInfo>() as u32;
            info.f_mask = MIIM_STATE;
            GetMenuItemInfoW(hmenu, pos, 1, &mut info) != 0 && info.f_state & MFS_CHECKED != 0
        }
    })
}

/// `CWPSTRUCT`.
#[repr(C)]
struct CallWndProc {
    lparam: isize,
    wparam: usize,
    message: u32,
    hwnd: H,
}

/// `WH_CALLWNDPROC` on this thread while a menu in Windows 11's look is open: a window is being
/// created (`WM_CREATE`), maybe a popup window of the menu, which then gets its shape before
/// Windows shows it ([`shape_windows`]). No message reaches the menu's owner between the making
/// and the showing of the window of a submenu that opens for the second time.
unsafe extern "system" fn creation_hook(code: i32, wparam: usize, lparam: isize) -> isize {
    if code >= 0 {
        // SAFETY: for WH_CALLWNDPROC, lParam points to a CWPSTRUCT for the call.
        let cwp = unsafe { &*(lparam as *const CallWndProc) };
        if cwp.message == WM_CREATE
            && let Some(style) = STYLE.with(|s| s.get())
        {
            shape_windows(style.dark, style.list.is_some(), cwp.message);
        }
    }
    // SAFETY: passes the call on, as a hook must.
    unsafe { CallNextHookEx(core::ptr::null_mut(), code, wparam, lparam) }
}

/// The menu has closed: its rows are forgotten (the caller deletes the GDI objects).
pub(crate) fn end() {
    let hook = HOOK.with(|h| h.replace(0));
    if hook != 0 {
        // SAFETY: the hook set in begin().
        unsafe {
            let _ = UnhookWindowsHookEx(hook as H);
        }
    }
    ROWS.with(|r| r.borrow_mut().clear());
    STYLE.with(|s| s.set(None));
}

/// `WM_MEASUREITEM` / `WM_DRAWITEM` for one of the rows [`begin`] made; None for any other
/// message and for another owner-drawn item (an entry of Windows' part of the item menu).
pub fn owner_draw(msg: u32, lparam: isize) -> Option<isize> {
    if msg != WM_MEASUREITEM && msg != WM_DRAWITEM {
        return None;
    }
    let style = STYLE.with(|s| s.get())?;
    shape_windows(style.dark, style.list.is_some(), msg);
    let px = |v: f32| (v * style.scale).round() as i32;
    // SAFETY: Windows passes a valid structure of the message's kind in lParam.
    unsafe {
        if msg == WM_MEASUREITEM {
            let m = &mut *(lparam as *mut MeasureItem);
            if m.ctl_type != ODT_MENU {
                return None;
            }
            let (w, h) = ROWS.with(|r| {
                let rows = r.borrow();
                let row = rows.get(m.item_data.checked_sub(ROW_DATA)?)?;
                if row.separator {
                    return Some((0, px(SEPARATOR_H)));
                }
                let icons = row.icons && style.list.is_none();
                let mut w = px(if icons { TEXT_X_WITH_ICONS } else { TEXT_X }) + row.text_w;
                if style.list.is_some() {
                    w += px(LIST_TEXT_X) - 3 - px(TEXT_X);
                    // The room of the chosen row's check mark at the right.
                    w += px(LIST_CHECK_ROOM - RIGHT_PAD);
                }
                if row.shortcut_w > 0 {
                    w += px(SHORTCUT_GAP) + row.shortcut_w;
                }
                if row.arrows {
                    w += px(ARROW_COL);
                }
                // A drop-down's list is as wide as its field: Windows makes the menu's window
                // 20 px wider than its rows at 100 % (the classic frame's 3 px at each side
                // and the room of a check mark, measured on Windows 11).
                let around = 6 + px(14.0);
                let w = (w + px(RIGHT_PAD)).max(style.list.map_or(0, |least| least - around));
                Some((w, style.row_h))
            })?;
            m.item_width = w as u32;
            m.item_height = h as u32;
            return Some(1);
        }
        let d = &*(lparam as *const DrawItem);
        if d.ctl_type != ODT_MENU {
            return None;
        }
        ROWS.with(|r| {
            let rows = r.borrow();
            let row = rows.get(d.item_data.checked_sub(ROW_DATA)?)?;
            draw(d, row, &style);
            Some(1)
        })
    }
}

/// Draws a premultiplied 32-bit bitmap with its centre at `(cx, cy)`.
///
/// # Safety
/// `hdc` is a DC to draw on, `bitmap` a bitmap handle or null.
unsafe fn blend(hdc: H, bitmap: H, cx: i32, cy: i32, alpha: u8) {
    if bitmap.is_null() {
        return;
    }
    // SAFETY: plain GDI calls; the memory DC made here is deleted, the bitmap deselected.
    unsafe {
        let mut b: Bitmap = core::mem::zeroed();
        if GetObjectW(bitmap, size_of::<Bitmap>() as i32, (&raw mut b).cast()) == 0 {
            return;
        }
        let mem = CreateCompatibleDC(hdc);
        let old = SelectObject(mem, bitmap);
        let _ = GdiAlphaBlend(
            hdc,
            cx - b.width / 2,
            cy - b.height / 2,
            b.width,
            b.height,
            mem,
            0,
            0,
            b.width,
            b.height,
            Blend {
                op: 0,
                flags: 0,
                alpha,
                format: 1,
            },
        );
        let _ = SelectObject(mem, old);
        let _ = DeleteDC(mem);
    }
}

/// The outline of a themed menu on Windows 11, measured on a PC with a GPU.
const OUTLINE_LIGHT: u32 = 0x00E5_E5E5;
const OUTLINE_DARK: u32 = 0x003E_3E3E;

/// Gives the popup windows of the menu being shown the outer shape of Windows 11's menus, each
/// once: DWM rounds the corners with the small radius of Windows' own menus and draws the
/// border in the themed outline's colour, over the classic frame's grey line.
///
/// Called when a window of this thread is being created while the menu is open
/// ([`creation_hook`]): a window that has its shape before Windows shows it fades in rounded and
/// gets no classic drop shadow window beside it (seen on a PC with a GPU). Called at every
/// `WM_MEASUREITEM` and `WM_DRAWITEM` of a row too, should the hook have missed a window. The
/// windows are found by their class among this thread's: with Windows' menu animation on (the
/// default) the rows are drawn into an off-screen picture first, and the DC of that
/// `WM_DRAWITEM` is not the window's. The log says at which message a window got its shape and
/// whether it was visible by then.
fn shape_windows(dark: bool, flyout: bool, window_message: u32) {
    let outline = if dark { OUTLINE_DARK } else { OUTLINE_LIGHT };
    // A drop-down's list has a flyout's corners (8 DIPs), a menu the small ones.
    let radius = match flyout {
        true => crate::dwm::CornerPreference::Round,
        false => crate::dwm::CornerPreference::RoundSmall,
    };
    // SAFETY: plain FFI calls; the class name is a static string.
    unsafe {
        let thread = GetCurrentThreadId();
        let mut hwnd: H = core::ptr::null_mut();
        loop {
            hwnd = FindWindowExW(
                core::ptr::null_mut(),
                hwnd,
                windows_core::w!("#32768").as_ptr(),
                core::ptr::null(),
            );
            if hwnd.is_null() {
                break;
            }
            if GetWindowThreadProcessId(hwnd, core::ptr::null_mut()) != thread
                || SHAPED.with(|w| w.borrow().contains(&(hwnd as usize)))
            {
                continue;
            }
            let visible = IsWindowVisible(hwnd) != 0;
            let window = crate::HWND(hwnd);
            let corners = crate::dwm::set_corner_preference(window, radius);
            let border = crate::dwm::set_border_color(window, outline);
            // A window Windows would not shape yet is asked again at the next message, until it shows.
            if corners.is_ok() || visible {
                SHAPED.with(|w| w.borrow_mut().push(hwnd as usize));
            }
            tracing::info!(
                visible,
                window_message,
                corners = corners.is_ok(),
                border = border.is_ok(),
                dark,
                "popup menu window: rounded corners and a themed border asked of Windows"
            );
        }
    }
}

/// # Safety
/// `d` is the structure of a `WM_DRAWITEM` in progress.
unsafe fn draw(d: &DrawItem, row: &Row, style: &Style) {
    let px = |v: f32| (v * style.scale).round() as i32;
    let c = colors(style.dark);
    let rc = d.rc;
    // SAFETY: plain GDI calls on the DC Windows handed out; every object made is deleted.
    unsafe {
        let _ = FillRect(d.hdc, &rc, style.back);
        if row.separator {
            let y = (rc.top + rc.bottom) / 2;
            let line = Rect {
                left: rc.left,
                top: y,
                right: rc.right,
                bottom: y + px(1.0).max(1),
            };
            let brush = CreateSolidBrush(c.line);
            let _ = FillRect(d.hdc, &line, brush);
            let _ = DeleteObject(brush);
            return;
        }
        let off = d.item_state & ODS_GRAYED != 0;
        // The plate under a row: the highlight's under the pointer; in a drop-down's list a
        // faint one under the pointer and a tint of the accent under the chosen row (a little
        // stronger with the pointer on it), never the same two.
        let chosen = style.list.is_some() && d.item_state & ODS_CHECKED != 0;
        let hovered = d.item_state & ODS_SELECTED != 0 && !off;
        let mix = |from: u32, to: u32, part: f32| {
            let (f, t) = (from.to_le_bytes(), to.to_le_bytes());
            let m = |i: usize| (f32::from(f[i]) + (f32::from(t[i]) - f32::from(f[i])) * part) as u8;
            u32::from_le_bytes([m(0), m(1), m(2), 0])
        };
        let plate = match (style.list.is_some(), chosen, hovered, style.dark) {
            (true, true, over, true) => {
                Some(mix(c.back, style.accent, if over { 0.22 } else { 0.16 }))
            }
            (true, true, over, false) => {
                Some(mix(c.back, style.accent, if over { 0.18 } else { 0.12 }))
            }
            (true, false, true, true) => Some(mix(c.back, 0x00FF_FFFF, 0.06)),
            (true, false, true, false) => Some(mix(c.back, 0, 0.04)),
            (false, _, true, _) => Some(c.hot),
            _ => None,
        };
        if let Some(plate) = plate {
            let brush = CreateSolidBrush(plate);
            let old_brush = SelectObject(d.hdc, brush);
            let old_pen = SelectObject(d.hdc, GetStockObject(NULL_PEN));
            let _ = RoundRect(
                d.hdc,
                rc.left + px(HOT_INSET_X),
                rc.top + px(HOT_INSET_Y),
                rc.right - px(HOT_INSET_X) + 1,
                rc.bottom - px(HOT_INSET_Y) + 1,
                px(HOT_RADIUS) * 2,
                px(HOT_RADIUS) * 2,
            );
            let _ = SelectObject(d.hdc, old_pen);
            let _ = SelectObject(d.hdc, old_brush);
            let _ = DeleteObject(brush);
        }
        let middle = (rc.top + rc.bottom) / 2;
        let mark_alpha = if off { GREYED_ALPHA } else { 255 };
        // The icon column: the row's mark when it is checked, its icon otherwise.
        let icon_x = rc.left + px(ICON_X) + px(ICON) / 2;
        if style.list.is_some() {
            // No column of marks in a drop-down's list: the chosen row has a check mark of 12
            // DIPs at its right end, 12 DIPs in.
            if chosen {
                let x = rc.right - px(12.0) - px(SMALL_GLYPH) / 2;
                blend(d.hdc, style.check, x, middle, mark_alpha);
            }
        } else if d.item_state & ODS_CHECKED != 0 {
            let mark = if row.radio { style.dot } else { style.check };
            blend(d.hdc, mark, icon_x, middle, mark_alpha);
        } else {
            blend(d.hdc, row.icon, icon_x, middle, 255);
        }
        let _ = SetBkMode(d.hdc, TRANSPARENT);
        let one = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_NOCLIP;
        let old = SelectObject(d.hdc, style.font);
        let _ = SetTextColor(d.hdc, if off { c.off } else { c.text });
        let icons = row.icons && style.list.is_none();
        // A list's texts start where its field's text starts: 8 DIPs in from the field's left
        // edge, which is the window's, whose classic frame is 3 px.
        let text_x = match style.list {
            Some(_) => (px(LIST_TEXT_X) - 3).max(0),
            None => px(if icons { TEXT_X_WITH_ICONS } else { TEXT_X }),
        };
        let mut text = Rect {
            left: rc.left + text_x,
            top: rc.top,
            right: rc.right,
            bottom: rc.bottom,
        };
        let _ = DrawTextW(
            d.hdc,
            row.text.as_ptr(),
            row.text.len() as i32,
            &mut text,
            one,
        );
        if !row.shortcut.is_empty() {
            let _ = SetTextColor(d.hdc, if off { c.off } else { c.second });
            let mut right = Rect {
                left: rc.left,
                top: rc.top,
                right: rc.right - px(RIGHT_PAD),
                bottom: rc.bottom,
            };
            let _ = DrawTextW(
                d.hdc,
                row.shortcut.as_ptr(),
                row.shortcut.len() as i32,
                &mut right,
                one | DT_RIGHT,
            );
        }
        let _ = SelectObject(d.hdc, old);
        if row.submenu {
            let x = rc.right - px(RIGHT_PAD) - px(SMALL_GLYPH) / 2;
            blend(d.hdc, style.arrow, x, middle, mark_alpha);
        }
        // Windows draws its own submenu arrow after this: not into this row.
        let _ = ExcludeClipRect(d.hdc, rc.left, rc.top, rc.right, rc.bottom);
    }
}

#[cfg(test)]
mod tests {
    use super::{around_text, row_height, spaces_to_width};

    /// A drop-down's list is at least as wide as its field: the widest text is padded with
    /// spaces up to the width, by whole spaces, and a text that is wide enough gets none.
    #[test]
    fn the_widest_text_is_padded_to_the_least_width_by_whole_spaces() {
        assert_eq!(spaces_to_width(52, 300, 3), 83);
        assert_eq!(spaces_to_width(52, 53, 3), 1);
        assert_eq!(spaces_to_width(300, 300, 3), 0);
        assert_eq!(spaces_to_width(320, 300, 3), 0);
        // What Windows puts around the text, as measured at 100 % and at 150 %, less 4.
        assert_eq!((around_text(96), around_text(144)), (94, 116));
    }

    #[test]
    fn rows_are_32_dips_until_the_menu_is_taller_than_the_work_area() {
        // The tray menu: 14 rows and 4 separators.
        let tray = [(14, 4), (3, 0)];
        // 1600 x 900 at 100 %: Windows 11's row.
        assert_eq!(row_height(&tray, 1.0, 852), 32);
        // 1024 x 768 at 150 %, a taskbar of 72 px: 726 px of rows do not fit 696.
        let fitted = row_height(&tray, 1.5, 696);
        assert!((33..48).contains(&fitted), "{fitted}");
        assert!(14 * fitted + 4 * 14 + 18 <= 696, "{fitted}");
        // A screen far too small: the classic row, and Windows scrolls the menu.
        assert_eq!(row_height(&tray, 1.5, 300), 33);
        // The tallest menu of the tree decides for all of them.
        assert_eq!(row_height(&[(3, 0), (40, 0)], 1.0, 852), 22);
        assert_eq!(row_height(&[], 1.0, 852), 32);
    }
}
