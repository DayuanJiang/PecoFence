//! PecoFence's menus, the icon menu, the fence menu and the tray menu with their submenus, in
//! the look of Windows 11's own menus: rows 32 DIPs tall, a 16 DIP icon column, 14 px text, a
//! rounded rectangle under the highlighted row, thin separators, a check mark or a dot in the
//! icon column, a thin arrow for a submenu. The rows are owner-drawn (`MFT_OWNERDRAW`): Windows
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
//! Windows' and other programs' rows of the icon menu come as data from the shell helper, so
//! they are drawn like ours, with the picture they have; its rows that arrive while it is open
//! too ([`late_row`]). At its top or bottom it has a row of buttons ([`band_hook`]).
//!
//! All menus keep Windows' drawing with 菜单样式 set to 紧凑 ([`set_classic`]), on Windows 10,
//! under a high-contrast theme and with the environment variable `PECOFENCE_CLASSIC_MENUS` set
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
windows_core::link!("user32.dll" "system" fn GetMenuItemID(hmenu: H, pos: i32) -> u32);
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
const WH_MSGFILTER: i32 = -1;
const ODT_MENU: u32 = 1;
const ODS_SELECTED: u32 = 0x0001;
const ODS_GRAYED: u32 = 0x0002;
const ODS_CHECKED: u32 = 0x0008;
const ODS_NOACCEL: u32 = 0x0100;
const MIIM_SUBMENU: u32 = 0x4;
const MIIM_DATA: u32 = 0x20;
const MIIM_BITMAP: u32 = 0x80;
const MIIM_FTYPE: u32 = 0x100;
const MFT_OWNERDRAW: u32 = 0x100;
const MFT_RADIOCHECK: u32 = 0x200;
const MFT_SEPARATOR: u32 = 0x800;
const MF_BYPOSITION: u32 = 0x400;
const MF_GRAYED: u32 = 0x3;
const VK_LEFT: usize = 0x25;
const MIM_BACKGROUND: u32 = 0x2;
const MIM_STYLE: u32 = 0x10;
const MIM_APPLYTOSUBMENUS: u32 = 0x8000_0000;
const MNS_NOCHECK: u32 = 0x8000_0000;
const DT_CENTER: u32 = 0x1;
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
/// The size of the shortcuts and of the command row's labels, as in File Explorer's menu.
const LABEL_PX: f32 = 12.0;
/// The command row: its height, a button's least width, the room at each side of a label, and
/// where the icons and the labels have their middle.
const BAND_H: f32 = 54.0;
const BUTTON_W: f32 = 56.0;
const LABEL_PAD: f32 = 8.0;
const BUTTON_ICON_Y: f32 = 17.0;
const LABEL_Y: f32 = 40.0;

struct Row {
    /// The text without its access letter, as it stands after a click.
    text: Vec<u16>,
    /// The text with the `&` before its access letter, for a menu the keyboard opened.
    keyed: Vec<u16>,
    shortcut: Vec<u16>,
    /// The row's icon (null: none): a glyph in the row's text colour, or another program's
    /// picture at its own size.
    icon: H,
    separator: bool,
    radio: bool,
    submenu: bool,
    /// The row's menu in [`LEVELS`].
    level: usize,
}

/// One menu of the tree: what its rows share.
#[derive(Clone, Copy)]
struct Level {
    hmenu: usize,
    row_h: i32,
    /// It has an icon column, the widest text and shortcut of its rows, a submenu.
    icons: bool,
    text_w: i32,
    shortcut_w: i32,
    arrows: bool,
    /// The rows that stand side by side as the command row: the position of the first and
    /// their count, and the width of the widest of their labels.
    band: (i32, i32),
    button_w: i32,
}

impl Level {
    /// The number of the button that `row` is, `index` being its place in [`ROWS`]: the main
    /// menu's rows come first there, in their order.
    fn button(&self, row: &Row, index: usize) -> Option<i32> {
        let i = index as i32 - self.band.0;
        (row.level == 0 && (0..self.band.1).contains(&i)).then_some(i)
    }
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
    /// The rows of the menu that stand side by side as its command row ([`band_hook`]): the
    /// position of the first and their count.
    pub band: (i32, i32),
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
    /// The font of the shortcuts and of the command row's labels.
    label_font: H,
    back: H,
    row_h: i32,
    max_height: i32,
    check: H,
    dot: H,
    arrow: H,
    list: Option<i32>,
    /// The accent colour of the chosen row's line in a drop-down's list (a COLORREF).
    accent: u32,
}

thread_local! {
    static ROWS: RefCell<Vec<Row>> = const { RefCell::new(Vec::new()) };
    static LEVELS: RefCell<Vec<Level>> = const { RefCell::new(Vec::new()) };
    static STYLE: Cell<Option<Style>> = const { Cell::new(None) };
    /// The popup windows of the menu being shown that have their shape already.
    static SHAPED: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    /// The hook that sees the menu's popup windows being created ([`creation_hook`]); 0: none.
    static HOOK: Cell<usize> = const { Cell::new(0) };
    /// The hook of the command row ([`band_hook`]); 0: the menu has none.
    static BAND_HOOK: Cell<usize> = const { Cell::new(0) };
    /// The button of the command row that the left mouse button went down on, and when.
    static PRESSED: Cell<Option<(i32, u32)>> = const { Cell::new(None) };
    /// The command of the button of the command row that was chosen with the mouse.
    static CHOSEN: Cell<u32> = const { Cell::new(0) };
    /// Where the pointer was at the last message of the mouse ([`band_mouse`]).
    static POINTER: Cell<(i32, i32)> = const { Cell::new((0, 0)) };
    /// Where the pointer was when the menu with the command row opened, and when.
    static OPENED: Cell<(i32, i32, u32)> = const { Cell::new((0, 0, 0)) };
}

/// 菜单样式 is 紧凑 ([`set_classic`]).
static CLASSIC_SETTING: AtomicBool = AtomicBool::new(false);

/// 菜单样式: the menus are Windows' classic menus (true) or in Windows 11's look, from the next
/// menu that opens.
pub fn set_classic(classic: bool) {
    CLASSIC_SETTING.store(classic, Ordering::Relaxed);
    crate::windows_icons::prepare();
}

/// Why this PC's menus all stay in Windows' classic drawing, in the log's words; None where they
/// take Windows 11's look.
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

/// The height in pixels that `hmenu` has in this look once it also has a command row, on a screen
/// of `scale` with a work area `max_height` pixels tall, and the least height, with rows as low
/// as those of a classic menu.
pub(crate) fn heights_with_band(hmenu: H, scale: f32, max_height: i32) -> (i32, i32) {
    let scale = scale * text_factor();
    let px = |v: f32| (v * scale).round() as i32;
    let mut menus = Vec::new();
    menus_of(hmenu, &mut menus);
    let (rows, separators) = menus[0];
    let rest = (separators + 1) * px(SEPARATOR_H) + px(BAND_H) + px(FRAME_H);
    let row_h = row_height(&menus, scale, max_height - px(BAND_H));
    (rows * row_h + rest, rows * px(ROW_H_LEAST) + rest)
}

/// The rows and separators of `hmenu`, then of each of its submenus.
fn menus_of(hmenu: H, menus: &mut Vec<(i32, i32)>) {
    windows_core::link!("user32.dll" "system" fn GetSubMenu(hmenu: H, pos: i32) -> H);
    menus.push(rows_of(hmenu));
    // SAFETY: plain FFI calls on a menu the caller owns.
    unsafe {
        for pos in 0..GetMenuItemCount(hmenu) {
            let sub = GetSubMenu(hmenu, pos);
            if !sub.is_null() {
                menus_of(sub, menus);
            }
        }
    }
}

/// Windows' measures of its own windows on a screen of `dpi`.
fn metrics_for(dpi: u32) -> Option<NonClientMetrics> {
    windows_core::link!("user32.dll" "system" fn SystemParametersInfoForDpi(action: u32, param: u32, data: *mut c_void, win_ini: u32, dpi: u32) -> i32);
    // SAFETY: an all-zero NONCLIENTMETRICSW is a valid value; the out-pointer is a sized local.
    unsafe {
        let mut metrics: NonClientMetrics = core::mem::zeroed();
        metrics.cb_size = size_of::<NonClientMetrics>() as u32;
        let size = metrics.cb_size;
        let data = (&raw mut metrics).cast();
        (SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS, size, data, 0, dpi) != 0)
            .then_some(metrics)
    }
}

/// How much larger than its usual 12 px Windows' menu font is (设置 › 辅助功能 › 文本大小): the
/// rows and their text grow with it, as the menus Windows draws do.
fn text_factor() -> f32 {
    let height = metrics_for(96).map_or(0, |m| m.menu_font.height.abs());
    (height as f32 / 12.0).clamp(1.0, 2.25)
}

/// Turns the rows of `hmenu` and of its submenus into owner-drawn rows in Windows 11's look.
/// Returns the GDI objects made for it, to delete when the menu has closed.
pub(crate) fn begin(hmenu: H, look: &Look) -> Vec<H> {
    let factor = if look.list.is_none() {
        text_factor()
    } else {
        1.0
    };
    let scale = look.dpi as f32 / 96.0 * factor;
    // A drop-down's list has its field's text size, with grey-scale smoothing as the fence
    // draws its text (the face stays the menus': Segoe UI Variable is thin in GDI's greys).
    let (font, family, weight, smoothing) = match look.list {
        Some((_, text_px)) => text_font(text_px, look.han_face, true),
        None => text_font((TEXT_PX * scale).round() as i32, look.han_face, false),
    };
    let px = |v: f32| (v * scale).round() as i32;
    let label_font = text_font(px(LABEL_PX), look.han_face, false).0;
    // SAFETY: plain FFI call.
    let back = unsafe { CreateSolidBrush(colors(look.dark).back) };
    ROWS.with(|r| r.borrow_mut().clear());
    LEVELS.with(|l| l.borrow_mut().clear());
    SHAPED.with(|w| w.borrow_mut().clear());
    let mut menus = Vec::new();
    let fonts = (font, label_font);
    PRESSED.with(|p| p.set(None));
    CHOSEN.with(|c| c.set(0));
    let pointer = crate::window::cursor_pos();
    POINTER.with(|p| p.set((pointer.x, pointer.y)));
    windows_core::link!("kernel32.dll" "system" fn GetTickCount() -> u32);
    // SAFETY: plain FFI call.
    let now = unsafe { GetTickCount() };
    OPENED.with(|o| o.set((pointer.x, pointer.y, now)));
    let hook = match look.band.1 {
        0 => core::ptr::null_mut(),
        // SAFETY: a hook of this thread, removed in end().
        _ => unsafe {
            SetWindowsHookExW(
                WH_MSGFILTER,
                band_hook,
                core::ptr::null_mut(),
                GetCurrentThreadId(),
            )
        },
    };
    BAND_HOOK.with(|h| h.set(hook as usize));
    // Without the hook that takes the pointer to the buttons they are rows like all others.
    let band = if hook.is_null() { (0, 0) } else { look.band };
    convert(hmenu, fonts, band, &mut menus);
    let room = look.max_height - if band.1 > 0 { px(BAND_H) } else { 0 };
    let row_h = row_height(&menus, scale, room);
    // A list's rows are as tall as its field.
    let row_h = match look.list {
        Some(_) => row_h.min((LIST_ROW_H * scale).round() as i32),
        None => row_h,
    };
    LEVELS.with(|l| {
        l.borrow_mut()
            .iter_mut()
            .for_each(|level| level.row_h = row_h)
    });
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
            label_font,
            back,
            row_h,
            max_height: look.max_height,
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
    set_ground(hmenu, back, MIM_APPLYTOSUBMENUS);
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
        buttons = band.1,
        text_factor = factor,
        "popup menu look"
    );
    vec![font, label_font, back]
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
    const MIIM_STRING: u32 = 0x40;
    let want = px - around_text(dpi);
    let Some(metrics) = metrics_for(dpi) else {
        return;
    };
    // SAFETY: plain FFI calls on the screen's DC and a font made and let go here; the texts
    // outlive the calls that read them.
    unsafe {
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

/// Whether the item at `pos` is a separator. (`GetMenuState` does not tell: for a row with a
/// submenu its answer has the count of the submenu's rows where a separator has its bit.)
fn is_separator(hmenu: H, pos: i32) -> bool {
    // SAFETY: a zeroed, sized structure and a plain FFI call.
    unsafe {
        let mut info: MenuItemInfo = core::mem::zeroed();
        info.cb_size = size_of::<MenuItemInfo>() as u32;
        info.f_mask = MIIM_FTYPE;
        GetMenuItemInfoW(hmenu, pos as u32, 1, &mut info) != 0 && info.f_type & MFT_SEPARATOR != 0
    }
}

/// The count of a menu's rows and of its separators.
fn rows_of(hmenu: H) -> (i32, i32) {
    // SAFETY: plain FFI call.
    let count = unsafe { GetMenuItemCount(hmenu) }.max(0);
    let separators = (0..count).filter(|pos| is_separator(hmenu, *pos)).count() as i32;
    (count - separators, separators)
}

/// A row's text as it is drawn after a click and as it is drawn in a menu the keyboard opened,
/// and its shortcut, from the text the menu has: `打开方式(&H)...` with its access letter in
/// brackets, as Windows writes it in Chinese, Japanese and Korean, loses the brackets after a
/// click, `&Open` its `&`, and `&&` is one `&`.
fn label_parts(label: &[u16]) -> (Vec<u16>, Vec<u16>, Vec<u16>) {
    const AND: u16 = b'&' as u16;
    let tab = label.iter().position(|&c| c == 9);
    let (keyed, shortcut) = label.split_at(tab.unwrap_or(label.len()));
    let mut text = Vec::with_capacity(keyed.len());
    let mut at = 0;
    while at < keyed.len() {
        match keyed[at..] {
            [open, AND, letter, close, ..]
                if open == b'(' as u16 && close == b')' as u16 && letter != AND =>
            {
                while text.last() == Some(&(b' ' as u16)) {
                    text.pop();
                }
                at += 4;
            }
            [AND, AND, ..] => {
                text.push(AND);
                at += 2;
            }
            [AND, ..] => at += 1,
            [c, ..] => {
                text.push(c);
                at += 1;
            }
            [] => break,
        }
    }
    let shortcut = shortcut.iter().skip(1).copied().collect();
    (text, keyed.to_vec(), shortcut)
}

/// A row's text without its access letter, and its shortcut.
pub(crate) fn plain_label(label: &str) -> (String, String) {
    let label: Vec<u16> = label.encode_utf16().collect();
    let (text, _, shortcut) = label_parts(&label);
    (
        String::from_utf16_lossy(&text),
        String::from_utf16_lossy(&shortcut),
    )
}

/// Runs `f` with the widths texts have in `font`.
fn with_widths<T>(font: H, f: impl FnOnce(&dyn Fn(&[u16]) -> i32) -> T) -> T {
    // SAFETY: plain FFI calls on the screen's DC, which gets its font back and is let go here.
    unsafe {
        let dc = GetDC(core::ptr::null_mut());
        let old = SelectObject(dc, font);
        let out = f(&|t: &[u16]| {
            let mut size = Size::default();
            let _ = GetTextExtentPoint32W(dc, t.as_ptr(), t.len() as i32, &mut size);
            size.cx
        });
        let _ = SelectObject(dc, old);
        let _ = ReleaseDC(core::ptr::null_mut(), dc);
        out
    }
}

/// The width a row's text needs: also with its access letter, where that is longer.
fn text_width(row: &Row, width: &dyn Fn(&[u16]) -> i32) -> i32 {
    let keyed = row.keyed.len() > row.text.len() + 1;
    let keyed = if keyed { width(&row.keyed) } else { 0 };
    width(&row.text).max(keyed)
}

/// The ground of a menu (Windows draws a light edge of its own otherwise) and no column for
/// check marks. `subs`: `MIM_APPLYTOSUBMENUS`, or 0 for this menu alone.
fn set_ground(hmenu: H, back: H, subs: u32) {
    let info = MenuInfo {
        cb_size: size_of::<MenuInfo>() as u32,
        f_mask: MIM_BACKGROUND | MIM_STYLE | subs,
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
}

/// Makes the rows of one menu owner-drawn, then those of its submenus; `menus` gets each
/// menu's count of rows and of separators. `band`: the position of the first row of the command
/// row and their count.
fn convert(hmenu: H, fonts: (H, H), band: (i32, i32), menus: &mut Vec<(i32, i32)>) {
    const MIIM_STATE: u32 = 0x1;
    const MIIM_CHECKMARKS: u32 = 0x8;
    const MFS_CHECKED: u32 = 0x8;
    let level = LEVELS.with(|l| l.borrow().len());
    let mut icons = false;
    let mut rows = Vec::new();
    let mut subs = Vec::new();
    let mut types = Vec::new();
    // SAFETY: plain FFI calls on a menu the caller owns; the buffers are locals.
    unsafe {
        let count = GetMenuItemCount(hmenu).max(0) as u32;
        for pos in 0..count {
            let mut info: MenuItemInfo = core::mem::zeroed();
            info.cb_size = size_of::<MenuItemInfo>() as u32;
            info.f_mask = MIIM_FTYPE | MIIM_SUBMENU | MIIM_BITMAP | MIIM_STATE | MIIM_CHECKMARKS;
            let _ = GetMenuItemInfoW(hmenu, pos, 1, &mut info);
            let mut buf = [0u16; 512];
            let n = GetMenuStringW(
                hmenu,
                pos,
                buf.as_mut_ptr(),
                buf.len() as i32,
                MF_BYPOSITION,
            );
            let (text, keyed, shortcut) = label_parts(&buf[..n.max(0) as usize]);
            // A picture in the check mark's place is the row's icon too.
            let icon = match info.hbmp_item.is_null() {
                true => info.hbmp_unchecked,
                false => info.hbmp_item,
            };
            let radio = info.f_type & MFT_RADIOCHECK != 0;
            // A menu of choices keeps the column for their marks, checked or not.
            icons |= !icon.is_null() || radio || info.f_state & MFS_CHECKED != 0;
            types.push(info.f_type);
            if !info.h_sub_menu.is_null() {
                subs.push(info.h_sub_menu);
            }
            rows.push(Row {
                text,
                keyed,
                shortcut,
                icon,
                separator: info.f_type & MFT_SEPARATOR != 0,
                radio,
                submenu: !info.h_sub_menu.is_null(),
                level,
            });
        }
    }
    let buttons = &rows[band.0 as usize..(band.0 + band.1) as usize];
    let list = || {
        rows[..band.0 as usize]
            .iter()
            .chain(&rows[(band.0 + band.1) as usize..])
    };
    let separators = list().filter(|r| r.separator).count();
    menus.push(((list().count() - separators) as i32, separators as i32));
    let (button_w, shortcut_w) = with_widths(fonts.1, |width| {
        let button_w = buttons.iter().map(|r| width(&r.text)).max();
        let shortcut_w = list().map(|r| width(&r.shortcut)).max();
        (button_w.unwrap_or(0), shortcut_w.unwrap_or(0))
    });
    let text_w = with_widths(fonts.0, |width| {
        list().map(|r| text_width(r, width)).max().unwrap_or(0)
    });
    LEVELS.with(|l| {
        l.borrow_mut().push(Level {
            hmenu: hmenu as usize,
            row_h: 0,
            icons,
            text_w,
            shortcut_w,
            arrows: !subs.is_empty(),
            band,
            button_w,
        })
    });
    for (pos, (row, f_type)) in rows.into_iter().zip(types).enumerate() {
        // The text stays in the item (the access keys and screen readers read it); the
        // bitmap goes, its owner keeps it for the drawing here.
        // SAFETY: a zeroed, sized structure and a plain FFI call.
        unsafe {
            let mut info: MenuItemInfo = core::mem::zeroed();
            info.cb_size = size_of::<MenuItemInfo>() as u32;
            info.f_mask = MIIM_FTYPE | MIIM_DATA | MIIM_BITMAP | MIIM_CHECKMARKS;
            info.f_type = f_type | MFT_OWNERDRAW;
            info.dw_item_data = keep(row);
            let _ = SetMenuItemInfoW(hmenu, pos as u32, 1, &info);
        }
    }
    for sub in subs {
        convert(sub, fonts, (0, 0), menus);
    }
}

/// Keeps a row for the drawing and returns its item data.
fn keep(row: Row) -> usize {
    ROWS.with(|r| {
        let mut rows = r.borrow_mut();
        rows.push(row);
        ROW_DATA + rows.len() - 1
    })
}

/// The menu `hmenu` of the open tree is about to get `rows` rows and `separators` (发送到,
/// filled as it opens): how tall they are, and a place for what they share.
pub(crate) fn expect_rows(hmenu: H, rows: i32, separators: i32, icons: bool) {
    let Some(style) = STYLE.with(|s| s.get()) else {
        return;
    };
    let row_h = row_height(&[(rows, separators)], style.scale, style.max_height).min(style.row_h);
    LEVELS.with(|l| {
        let mut levels = l.borrow_mut();
        match levels.iter_mut().find(|l| l.hmenu == hmenu as usize) {
            // The rows that stay were measured with the main menu's height.
            Some(level) if level.band.1 > 0 => level.icons |= icons,
            Some(level) => {
                level.icons |= icons;
                level.row_h = row_h;
            }
            None => {
                // A submenu made since the menu opened.
                set_ground(hmenu, style.back, 0);
                levels.push(Level {
                    hmenu: hmenu as usize,
                    row_h,
                    icons,
                    text_w: 0,
                    shortcut_w: 0,
                    arrows: false,
                    band: (0, 0),
                    button_w: 0,
                });
            }
        }
    });
}

/// The item data for a row that goes into `hmenu`, a menu of the open tree: the item is to be
/// owner-drawn from the start, one row Windows draws would turn the whole menu to its oldest
/// look. None: no menu in Windows 11's look is open.
pub(crate) fn late_row(
    hmenu: H,
    label: &str,
    icon: H,
    (separator, radio, submenu): (bool, bool, bool),
) -> Option<usize> {
    let style = STYLE.with(|s| s.get())?;
    let label: Vec<u16> = label.encode_utf16().collect();
    let (text, keyed, shortcut) = label_parts(&label);
    let level =
        LEVELS.with(|l| (l.borrow().iter()).position(|level| level.hmenu == hmenu as usize))?;
    let row = Row {
        text,
        keyed,
        shortcut,
        icon,
        separator,
        radio,
        submenu,
        level,
    };
    let widths = (
        with_widths(style.font, |w| text_width(&row, w)),
        with_widths(style.label_font, |w| w(&row.shortcut)),
    );
    LEVELS.with(|l| {
        let level = &mut l.borrow_mut()[level];
        level.text_w = level.text_w.max(widths.0);
        level.shortcut_w = level.shortcut_w.max(widths.1);
        level.arrows |= submenu;
    });
    Some(keep(row))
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
            shape_windows(style.dark, cwp.message);
        }
    }
    // SAFETY: passes the call on, as a hook must.
    unsafe { CallNextHookEx(core::ptr::null_mut(), code, wparam, lparam) }
}

/// The menu has closed: its rows are forgotten (the caller deletes the GDI objects).
pub(crate) fn end() {
    for hook in [
        HOOK.with(|h| h.replace(0)),
        BAND_HOOK.with(|h| h.replace(0)),
    ] {
        if hook != 0 {
            // SAFETY: a hook set in begin().
            unsafe {
                let _ = UnhookWindowsHookEx(hook as H);
            }
        }
    }
    ROWS.with(|r| r.borrow_mut().clear());
    LEVELS.with(|l| l.borrow_mut().clear());
    STYLE.with(|s| s.set(None));
}

/// `WM_MEASUREITEM` / `WM_DRAWITEM` for one of the rows [`begin`] made; None for any other
/// message and for an owner-drawn item that is not ours.
pub fn owner_draw(msg: u32, lparam: isize) -> Option<isize> {
    if msg != WM_MEASUREITEM && msg != WM_DRAWITEM {
        return None;
    }
    let style = STYLE.with(|s| s.get())?;
    shape_windows(style.dark, msg);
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
                let index = m.item_data.checked_sub(ROW_DATA)?;
                let row = rows.get(index)?;
                let level = LEVELS.with(|l| l.borrow().get(row.level).copied())?;
                if let Some(i) = level.button(row, index) {
                    let one = (level.button_w + 2 * px(LABEL_PAD)).max(px(BUTTON_W));
                    let (_, h) = slice(px(BAND_H), level.band.1, i);
                    return Some((one * level.band.1 - around(&style), h));
                }
                if row.separator {
                    return Some((0, px(SEPARATOR_H)));
                }
                let icons = level.icons && style.list.is_none();
                let mut w = px(if icons { TEXT_X_WITH_ICONS } else { TEXT_X }) + level.text_w;
                if style.list.is_some() {
                    w += px(LIST_TEXT_X) - 3 - px(TEXT_X);
                    // The room of the chosen row's check mark at the right.
                    w += px(LIST_CHECK_ROOM - RIGHT_PAD);
                }
                if level.shortcut_w > 0 {
                    w += px(SHORTCUT_GAP) + level.shortcut_w;
                }
                if level.arrows {
                    w += px(ARROW_COL);
                }
                // A drop-down's list is as wide as its field.
                let least = style.list.map_or(0, |least| least - around(&style));
                Some(((w + px(RIGHT_PAD)).max(least), level.row_h))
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
            let index = d.item_data.checked_sub(ROW_DATA)?;
            let row = rows.get(index)?;
            let level = LEVELS.with(|l| l.borrow().get(row.level).copied())?;
            match level.button(row, index) {
                Some(i) => draw_button(d, row, i, level.band.1, &style),
                None => draw(d, row, &level, &style),
            }
            Some(1)
        })
    }
}

/// What Windows makes the window of a menu wider than its rows: 20 px at 100 % (the classic
/// frame's 3 px at each side and the room of a check mark, measured on Windows 11).
fn around(style: &Style) -> i32 {
    6 + (14.0 * style.scale).round() as i32
}

/// Part `i` of `total` pixels shared among `n`: where it starts and how large it is.
fn slice(total: i32, n: i32, i: i32) -> (i32, i32) {
    let at = |i: i32| total * i / n;
    (at(i), at(i + 1) - at(i))
}

/// `MSG`.
#[repr(C)]
struct Msg {
    hwnd: H,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    x: i32,
    y: i32,
}

/// `WH_MSGFILTER` on this thread while a menu with a command row is open.
///
/// Windows' menus have one command per line. The buttons of the command row are items like all
/// others, one under the other, each with a part of the row's height, and each draws its button
/// over the whole height of the row: so every one keeps its own id, letter, state and
/// highlight, and is an entry of the menu for UI Automation. The pointer and the arrow keys go
/// by the buttons as they are drawn, which is done here: such a message is taken out of the
/// menu's loop (the answer 1).
unsafe extern "system" fn band_hook(code: i32, wparam: usize, lparam: isize) -> isize {
    const MSGF_MENU: i32 = 2;
    const WM_KEYDOWN: u32 = 0x100;
    if code == MSGF_MENU {
        // SAFETY: for WH_MSGFILTER, lParam points to the MSG the menu's loop took.
        let m = unsafe { &*(lparam as *const Msg) };
        let taken = match m.message {
            0x204..=0x206 if second_right_click(m) => true,
            // The mouse's moves and presses; not its wheel.
            0x200..=0x209 => band_mouse(m),
            WM_KEYDOWN => band_key(m.hwnd, m.wparam),
            _ => false,
        };
        if taken {
            return 1;
        }
    }
    // SAFETY: passes the call on, as a hook must.
    unsafe { CallNextHookEx(core::ptr::null_mut(), code, wparam, lparam) }
}

/// The right button within the double-click time after the menu opened and hardly beside the
/// place: the second click of two for the same icon. It runs nothing, whichever row lies there.
fn second_right_click(m: &Msg) -> bool {
    windows_core::link!("user32.dll" "system" fn GetDoubleClickTime() -> u32);
    let (x, y, since) = OPENED.with(|o| o.get());
    let near = (8.0 * STYLE.with(|s| s.get()).map_or(1.0, |s| s.scale)) as i32;
    // SAFETY: plain FFI call.
    let soon = m.time.wrapping_sub(since) <= unsafe { GetDoubleClickTime() };
    soon && (m.x - x).abs() <= near && (m.y - y).abs() <= near
}

/// The menu that a popup window of this thread shows; null for another window. Another program's
/// window is not asked: it may not answer.
fn menu_of(window: H) -> H {
    windows_core::link!("user32.dll" "system" fn SendMessageW(hwnd: H, msg: u32, w: usize, l: isize) -> isize);
    windows_core::link!("user32.dll" "system" fn GetWindowThreadProcessId(hwnd: H, process: *mut u32) -> u32);
    const MN_GETHMENU: u32 = 0x1E1;
    // SAFETY: plain FFI calls.
    if unsafe { GetWindowThreadProcessId(window, core::ptr::null_mut()) != GetCurrentThreadId() } {
        return core::ptr::null_mut();
    }
    // SAFETY: plain FFI call; a window that is no menu's answers 0.
    unsafe { SendMessageW(window, MN_GETHMENU, 0, 0) as H }
}

/// The command row of the open menu.
struct Band {
    hmenu: H,
    /// The position of its first button and the count of them.
    at: i32,
    n: i32,
    /// Its place on the screen.
    rc: Rect,
}

impl Band {
    fn open() -> Option<Self> {
        windows_core::link!("user32.dll" "system" fn GetMenuItemRect(hwnd: H, hmenu: H, item: u32, rect: *mut Rect) -> i32);
        let level = LEVELS.with(|l| l.borrow().first().copied())?;
        let (at, n) = level.band;
        let hmenu = level.hmenu as H;
        // At the bottom of the menu the row stays its last one: rows of Windows' part that
        // come or go while the menu is open move it.
        // SAFETY: plain FFI call on the open menu.
        let last = unsafe { GetMenuItemCount(hmenu) } - n;
        let at = if at == 0 { 0 } else { last };
        let place = |pos: i32| {
            let mut rc = Rect::default();
            // SAFETY: plain FFI call with an out-pointer to a local, on the open menu.
            let found =
                unsafe { GetMenuItemRect(core::ptr::null_mut(), hmenu, pos as u32, &mut rc) != 0 };
            found.then_some(rc)
        };
        if n == 0 {
            return None;
        }
        let bottom = place(at + n - 1)?.bottom;
        let rc = Rect {
            bottom,
            ..place(at)?
        };
        Some(Self { hmenu, at, n, rc })
    }

    /// The button under the pointer, by its position in the menu.
    fn button(&self, x: i32, y: i32) -> Option<i32> {
        #[repr(C)]
        struct Point(i32, i32);
        windows_core::link!("user32.dll" "system" fn WindowFromPoint(point: Point) -> H);
        let r = &self.rc;
        let over = x >= r.left && x < r.right && y >= r.top && y < r.bottom;
        // A submenu may lie over the row.
        // SAFETY: plain FFI call.
        if !over || menu_of(unsafe { WindowFromPoint(Point(x, y)) }) != self.hmenu {
            return None;
        }
        // By the columns the buttons are drawn in.
        let drawn = (0..self.n)
            .rfind(|i| x - r.left >= slice(r.right - r.left, self.n, *i).0)
            .unwrap_or(0);
        Some(self.at + drawn)
    }

    /// The button whose item has its middle at this point, half a pixel rounded either way. The
    /// middles of all lie in the middle of the row, on one button.
    fn item_in_the_middle(&self, x: i32, y: i32) -> Option<i32> {
        let middle = |from: i32, to: i32, at: i32| (2 * at - from - to).abs() <= 1;
        let r = &self.rc;
        (0..self.n).find(|i| {
            let (top, height) = slice(r.bottom - r.top, self.n, *i);
            middle(r.left, r.right, x) && middle(r.top + top, r.top + top + height, y)
        })
    }
}

/// The device of the input message this thread is handling and where it comes from
/// (`INPUT_MESSAGE_SOURCE`).
fn input_source() -> (u32, u32) {
    #[repr(C)]
    struct Source(u32, u32);
    windows_core::link!("user32.dll" "system" fn GetCurrentInputMessageSource(source: *mut Source) -> i32);
    let mut source = Source(0, 0);
    // SAFETY: plain FFI call with an out-pointer to a local.
    let _ = unsafe { GetCurrentInputMessageSource(&mut source) };
    (source.0, source.1)
}
/// `IMDT_MOUSE` and `IMO_INJECTED`: a program sent the mouse message with `SendInput`.
const MOUSE: u32 = 2;
const INJECTED: u32 = 2;

/// The place on the screen of the button at `pos` of `hmenu`, for its tooltip: its left edge,
/// the row's top and bottom, and whether the row is the menu's first.
pub(crate) fn button_place(hmenu: H, pos: i32) -> Option<(i32, i32, i32, bool)> {
    let band = Band::open().filter(|b| b.hmenu == hmenu && (b.at..b.at + b.n).contains(&pos))?;
    let (x, _) = slice(band.rc.right - band.rc.left, band.n, pos - band.at);
    Some((band.rc.left + x, band.rc.top, band.rc.bottom, band.at == 0))
}

/// A message of the mouse over the command row: the button under the pointer is highlighted,
/// and a press of the left button let go on the same one chooses it. The right button, which
/// chooses in the rest of the menu, does nothing here, as in File Explorer's row: where the menu
/// has no room at its right the pointer is on 删除 as it opens, and the second click of two
/// right clicks deleted the file. False: the pointer is elsewhere.
fn band_mouse(m: &Msg) -> bool {
    windows_core::link!("user32.dll" "system" fn EndMenu() -> i32);
    let (down, up) = (m.message == 0x201, m.message == 0x202);
    let pressed = match down || up {
        true => PRESSED.with(|p| p.take()),
        false => None,
    };
    let Some(band) = Band::open() else {
        return false;
    };
    let was = POINTER.with(|p| p.replace((m.x, m.y)));
    let Some(pos) = band.button(m.x, m.y) else {
        return false;
    };
    // Windows sends such a message also when a window comes or goes under a pointer that rests
    // (a submenu opens, a tip leaves). It says nothing new, and the keyboard has the highlight.
    if m.message == 0x200 && was == (m.x, m.y) {
        return true;
    }
    let button = pos - band.at;
    if down {
        PRESSED.with(|p| p.set(Some((button, m.time))));
    }
    if let Some((_, since)) = pressed.filter(|(on, _)| up && *on == button) {
        // Windows' UI Automation (a screen reader, voice control) invokes an item with a click in
        // the middle of the item's place, which it sends in one go: there, down, up and back to
        // where the pointer was. That click means the item. A hand on the mouse, a finger, a pen
        // and what a remote control sends for them mean the button they see.
        let (device, origin) = input_source();
        let held_ms = m.time.wrapping_sub(since);
        let pointer = crate::window::cursor_pos();
        let gone_back = (pointer.x, pointer.y) != (m.x, m.y);
        let invoked = (device, origin) == (MOUSE, INJECTED) && held_ms <= 16 && gone_back;
        let item = band.item_in_the_middle(m.x, m.y).filter(|_| invoked);
        let chosen = item.unwrap_or(button);
        tracing::debug!(
            chosen,
            button,
            device,
            origin,
            held_ms,
            gone_back,
            x = m.x - band.rc.left,
            y = m.y - band.rc.top,
            "popup menu: a button of its row was chosen with the pointer"
        );
        let pos = band.at + chosen;
        if item_state(band.hmenu, pos) & MF_GRAYED == 0 {
            // SAFETY: plain FFI calls: the button's command, and the end of this thread's menu.
            unsafe {
                CHOSEN.with(|c| c.set(GetMenuItemID(band.hmenu, pos)));
                EndMenu();
            }
        }
    } else if highlighted(band.hmenu, pos..pos + 1).is_none() {
        // A submenu that is open takes the keys: it closes first.
        for _ in 0..submenus_open(band.hmenu) {
            post(m.hwnd, 0x100, VK_LEFT);
        }
        go_to(m.hwnd, &band, pos);
    }
    true
}

/// The command of the button that closed the menu, once; 0: none did.
pub(crate) fn chosen() -> u32 {
    CHOSEN.with(|c| c.replace(0))
}

fn item_state(hmenu: H, pos: i32) -> u32 {
    windows_core::link!("user32.dll" "system" fn GetMenuState(hmenu: H, item: u32, flags: u32) -> u32);
    // SAFETY: plain FFI call on the open menu.
    unsafe { GetMenuState(hmenu, pos as u32, MF_BYPOSITION) }
}

/// The highlighted one of these items.
fn highlighted(hmenu: H, mut items: core::ops::Range<i32>) -> Option<i32> {
    const MF_HILITE: u32 = 0x80;
    items.find(|pos| item_state(hmenu, *pos) & MF_HILITE != 0)
}

/// How many submenus of `hmenu` are open: this thread's other popup windows on screen.
fn submenus_open(hmenu: H) -> usize {
    let mut open = 0;
    menu_windows(|window| {
        // SAFETY: plain FFI call to a window of this thread.
        let visible = unsafe { IsWindowVisible(window) } != 0;
        open += usize::from(visible && menu_of(window) != hmenu);
    });
    open
}

/// The characters [`go_to`] sends: this one and those after it name the item to highlight
/// (private use, no key of a keyboard types them).
const GO_TO_ITEM: u32 = 0xE000;

/// Added to such a character: its number counts from the menu's end.
const FROM_THE_END: u32 = 0x800;

/// Highlights the item at `pos` of the open menu. Windows has one way for it: the menu's owner
/// names the item in its answer to a character (`WM_MENUCHAR`, `tray::menu_char`). With the
/// command row at the bottom the place counts from the end: a row of Windows' part that comes or
/// goes before the answer moves what is below it.
fn go_to(owner: H, band: &Band, pos: i32) {
    const WM_CHAR: u32 = 0x102;
    let name = match band.at {
        0 => pos as u32,
        at => FROM_THE_END + (at + band.n - pos) as u32,
    };
    post(owner, WM_CHAR, (GO_TO_ITEM + name) as usize);
}

/// The place in `hmenu` of the item that the character `ch` of [`go_to`] names; None: another
/// character.
pub(crate) fn item_named(ch: u32, hmenu: H) -> Option<i32> {
    match ch.checked_sub(GO_TO_ITEM)? as i32 {
        pos @ 0..0x100 => Some(pos),
        // SAFETY: plain FFI call on the open menu.
        name @ 0x800..0x900 => {
            Some(unsafe { GetMenuItemCount(hmenu) } - (name - FROM_THE_END as i32))
        }
        _ => None,
    }
}

fn post(hwnd: H, message: u32, wparam: usize) {
    windows_core::link!("user32.dll" "system" fn PostMessageW(hwnd: H, msg: u32, w: usize, l: isize) -> i32);
    // SAFETY: plain FFI call to the window the menu's messages come to.
    let _ = unsafe { PostMessageW(hwnd, message, wparam, 0) };
}

/// An arrow key in a menu with a command row. Left and Right go from button to button; Up and
/// Down take the buttons one after another and then the rows, as in File Explorer's menu, which
/// is what Windows does by itself. Only the first Down in a menu where nothing is highlighted yet
/// goes to the first row, 打开, as it does without the buttons, and the first Up in a menu with
/// the buttons at its bottom to the last row over them, 属性: it would be 删除. False: the key is
/// the menu's.
fn band_key(owner: H, key: usize) -> bool {
    const VK_UP: usize = 0x26;
    const VK_RIGHT: usize = 0x27;
    const VK_DOWN: usize = 0x28;
    let Some(band) = Band::open() else {
        return false;
    };
    let Band { hmenu, at, n, .. } = band;
    // SAFETY: plain FFI call on the open menu.
    let count = unsafe { GetMenuItemCount(hmenu) };
    let to = match (key, highlighted(hmenu, 0..count)) {
        (VK_LEFT, Some(pos)) if (at..at + n).contains(&pos) => (pos - 1).max(at),
        (VK_RIGHT, Some(pos)) if (at..at + n).contains(&pos) => (pos + 1).min(at + n - 1),
        (VK_DOWN, None) if at == 0 => (n..count)
            .find(|pos| !is_separator(hmenu, *pos))
            .unwrap_or(0),
        (VK_UP, None) if at > 0 => (0..at).rfind(|pos| !is_separator(hmenu, *pos)).unwrap_or(0),
        _ => return false,
    };
    go_to(owner, &band, to);
    true
}

/// Draws a premultiplied 32-bit bitmap with its centre at `(cx, cy)` at its own size, a larger
/// one than `most` pixels smaller: a picture taller than its row covered the rows beside it.
///
/// # Safety
/// `hdc` is a DC to draw on, `bitmap` a bitmap handle or null.
unsafe fn blend(hdc: H, bitmap: H, cx: i32, cy: i32, most: i32, alpha: u8) {
    if bitmap.is_null() {
        return;
    }
    // SAFETY: plain GDI calls; the memory DC made here is deleted, the bitmap deselected.
    unsafe {
        let mut b: Bitmap = core::mem::zeroed();
        if GetObjectW(bitmap, size_of::<Bitmap>() as i32, (&raw mut b).cast()) == 0 {
            return;
        }
        let part = most as f32 / b.width.max(b.height).max(most) as f32;
        let (w, h) = (
            (b.width as f32 * part) as i32,
            (b.height as f32 * part) as i32,
        );
        let mem = CreateCompatibleDC(hdc);
        let old = SelectObject(mem, bitmap);
        let _ = GdiAlphaBlend(
            hdc,
            cx - w / 2,
            cy - h / 2,
            w,
            h,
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
/// once: DWM rounds the corners and draws the border in the themed outline's colour, over the
/// classic frame's grey line.
///
/// Called when a window of this thread is being created while the menu is open
/// ([`creation_hook`]): a window that has its shape before Windows shows it fades in rounded and
/// gets no classic drop shadow window beside it (seen on a PC with a GPU). Called at every
/// `WM_MEASUREITEM` and `WM_DRAWITEM` of a row too, should the hook have missed a window. The
/// windows are found by their class among this thread's: with Windows' menu animation on (the
/// default) the rows are drawn into an off-screen picture first, and the DC of that
/// `WM_DRAWITEM` is not the window's. The log says at which message a window got its shape and
/// whether it was visible by then.
fn shape_windows(dark: bool, window_message: u32) {
    let outline = if dark { OUTLINE_DARK } else { OUTLINE_LIGHT };
    // 8 DIPs, as Windows 11's own icon menu and WinUI's flyouts have them.
    let radius = crate::dwm::CornerPreference::Round;
    menu_windows(|hwnd| {
        if SHAPED.with(|w| w.borrow().contains(&(hwnd as usize))) {
            return;
        }
        // SAFETY: plain FFI call.
        let visible = unsafe { IsWindowVisible(hwnd) } != 0;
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
    });
}

/// A popup window of the menu is on screen and idle: the grey line of its classic frame gets the
/// themed outline's colour, each time: Windows draws the line again after its menu animation and
/// when the menu gets another height. DWM draws its border over that line on a PC with a graphics
/// card; in a remote desktop or a virtual machine it draws none, and the line was bright around a
/// dark menu.
pub(crate) fn paint_outline(window: H) {
    windows_core::link!("user32.dll" "system" fn GetWindowDC(hwnd: H) -> H);
    windows_core::link!("user32.dll" "system" fn GetWindowRect(hwnd: H, rect: *mut Rect) -> i32);
    windows_core::link!("user32.dll" "system" fn FrameRect(hdc: H, rect: *const Rect, brush: H) -> i32);
    let Some(style) = STYLE.with(|s| s.get()) else {
        return;
    };
    let color = if style.dark {
        OUTLINE_DARK
    } else {
        OUTLINE_LIGHT
    };
    // SAFETY: plain FFI calls on a popup window of this thread; the DC and the brush are let go.
    unsafe {
        let mut r = Rect::default();
        if GetWindowRect(window, &mut r) == 0 {
            return;
        }
        let frame = Rect {
            left: 0,
            top: 0,
            right: r.right - r.left,
            bottom: r.bottom - r.top,
        };
        let dc = GetWindowDC(window);
        let brush = CreateSolidBrush(color);
        let _ = FrameRect(dc, &frame, brush);
        let _ = DeleteObject(brush);
        let _ = ReleaseDC(window, dc);
    }
}

/// Calls `f` with every popup window of a menu this thread has.
fn menu_windows(mut f: impl FnMut(H)) {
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
                return;
            }
            if GetWindowThreadProcessId(hwnd, core::ptr::null_mut()) == thread {
                f(hwnd);
            }
        }
    }
}

/// Fills the rounded rectangle under the highlighted row `rc`.
///
/// # Safety
/// `hdc` is a DC to draw on.
unsafe fn plate(hdc: H, rc: &Rect, color: u32, scale: f32) {
    let px = |v: f32| (v * scale).round() as i32;
    // SAFETY: plain GDI calls; the brush is deselected and deleted.
    unsafe {
        let brush = CreateSolidBrush(color);
        let old_brush = SelectObject(hdc, brush);
        let old_pen = SelectObject(hdc, GetStockObject(NULL_PEN));
        let _ = RoundRect(
            hdc,
            rc.left + px(HOT_INSET_X),
            rc.top + px(HOT_INSET_Y),
            rc.right - px(HOT_INSET_X) + 1,
            rc.bottom - px(HOT_INSET_Y) + 1,
            px(HOT_RADIUS) * 2,
            px(HOT_RADIUS) * 2,
        );
        let _ = SelectObject(hdc, old_pen);
        let _ = SelectObject(hdc, old_brush);
        let _ = DeleteObject(brush);
    }
}

/// # Safety
/// `d` is the structure of a `WM_DRAWITEM` in progress.
unsafe fn draw(d: &DrawItem, row: &Row, level: &Level, style: &Style) {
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
        let color = match (style.list.is_some(), chosen, hovered, style.dark) {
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
        if let Some(color) = color {
            plate(d.hdc, &rc, color, style.scale);
        }
        let middle = (rc.top + rc.bottom) / 2;
        let mark_alpha = if off { GREYED_ALPHA } else { 255 };
        let most = rc.bottom - rc.top - px(4.0);
        // The icon column: the row's mark when it is checked, its icon otherwise.
        let icon_x = rc.left + px(ICON_X) + px(ICON) / 2;
        if style.list.is_some() {
            // No column of marks in a drop-down's list: the chosen row has a check mark of 12
            // DIPs at its right end, 12 DIPs in.
            if chosen {
                let x = rc.right - px(12.0) - px(SMALL_GLYPH) / 2;
                blend(d.hdc, style.check, x, middle, most, mark_alpha);
            }
        } else if d.item_state & ODS_CHECKED != 0 {
            let mark = if row.radio { style.dot } else { style.check };
            blend(d.hdc, mark, icon_x, middle, most, mark_alpha);
        } else {
            blend(d.hdc, row.icon, icon_x, middle, most, 255);
        }
        let _ = SetBkMode(d.hdc, TRANSPARENT);
        let one = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_NOCLIP;
        let old = SelectObject(d.hdc, style.font);
        let _ = SetTextColor(d.hdc, if off { c.off } else { c.text });
        let icons = level.icons && style.list.is_none();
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
        // The access letters show when Windows' own menus show them: in a menu opened with the
        // keyboard, and with "Underline access keys" switched on.
        let (shown, format) = match d.item_state & ODS_NOACCEL == 0 {
            true => (&row.keyed, one & !DT_NOPREFIX),
            false => (&row.text, one),
        };
        let _ = DrawTextW(d.hdc, shown.as_ptr(), shown.len() as i32, &mut text, format);
        if !row.shortcut.is_empty() {
            let _ = SetTextColor(d.hdc, if off { c.off } else { c.second });
            let _ = SelectObject(d.hdc, style.label_font);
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
            blend(d.hdc, style.arrow, x, middle, most, mark_alpha);
        }
        // Windows draws its own submenu arrow after this: not into this row.
        let _ = ExcludeClipRect(d.hdc, rc.left, rc.top, rc.right, rc.bottom);
    }
}

/// Draws button `i` of the `n` of the command row: its column over the whole height of the
/// row, of which the item has one part ([`band_hook`]).
///
/// # Safety
/// `d` is the structure of a `WM_DRAWITEM` in progress.
unsafe fn draw_button(d: &DrawItem, row: &Row, i: i32, n: i32, style: &Style) {
    let px = |v: f32| (v * style.scale).round() as i32;
    let c = colors(style.dark);
    let height = px(BAND_H);
    let top = d.rc.top - slice(height, n, i).0;
    let (x, width) = slice(d.rc.right - d.rc.left, n, i);
    let left = d.rc.left + x;
    let rc = Rect {
        left,
        top,
        right: left + width,
        bottom: top + height,
    };
    let off = d.item_state & ODS_GRAYED != 0;
    // SAFETY: plain GDI calls on the DC Windows handed out; every object made is deleted.
    unsafe {
        let _ = FillRect(d.hdc, &rc, style.back);
        if d.item_state & ODS_SELECTED != 0 && !off {
            plate(d.hdc, &rc, c.hot, style.scale);
        }
        if i + 1 < n {
            let line = Rect {
                left: rc.right - px(1.0).max(1),
                top: rc.top + px(8.0),
                right: rc.right,
                bottom: rc.bottom - px(8.0),
            };
            let brush = CreateSolidBrush(c.line);
            let _ = FillRect(d.hdc, &line, brush);
            let _ = DeleteObject(brush);
        }
        let middle = (rc.left + rc.right) / 2;
        blend(
            d.hdc,
            row.icon,
            middle,
            rc.top + px(BUTTON_ICON_Y),
            px(24.0),
            255,
        );
        let _ = SetBkMode(d.hdc, TRANSPARENT);
        let _ = SetTextColor(d.hdc, if off { c.off } else { c.text });
        let old = SelectObject(d.hdc, style.label_font);
        let mut text = Rect {
            top: rc.top + px(LABEL_Y) - px(LABEL_PX),
            bottom: rc.top + px(LABEL_Y) + px(LABEL_PX),
            ..rc
        };
        let _ = DrawTextW(
            d.hdc,
            row.text.as_ptr(),
            row.text.len() as i32,
            &mut text,
            DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_NOPREFIX | DT_NOCLIP,
        );
        let _ = SelectObject(d.hdc, old);
    }
}

#[cfg(test)]
mod tests {
    use super::{around_text, label_parts, row_height, slice, spaces_to_width};

    fn parts(label: &str) -> [String; 3] {
        let label: Vec<u16> = label.encode_utf16().collect();
        let (text, keyed, shortcut) = label_parts(&label);
        [text, keyed, shortcut].map(|t| String::from_utf16_lossy(&t))
    }

    /// A row stands without its access letter after a click, in every way Windows writes it.
    #[test]
    fn a_row_loses_its_access_letter_and_keeps_its_text() {
        assert_eq!(parts("打开方式(&H)...")[0], "打开方式...");
        assert_eq!(parts("Open wit&h...")[0], "Open with...");
        assert_eq!(parts("Properties (&R)")[0], "Properties");
        assert_eq!(parts("A && B (1)")[0], "A & B (1)");
        assert_eq!(parts("报告 (&&)")[0], "报告 (&)");
        assert_eq!(parts("末尾&")[0], "末尾");
        let [text, keyed, shortcut] = parts("属性(&R)\tAlt+Enter");
        assert_eq!((&*text, &*keyed), ("属性", "属性(&R)"));
        assert_eq!(shortcut, "Alt+Enter");
        assert_eq!(parts(""), ["", "", ""].map(String::from));
    }

    /// The buttons share the command row without a gap.
    #[test]
    fn the_buttons_of_the_command_row_cover_it() {
        for (total, n) in [(54, 5), (81, 5), (54, 4), (323, 3), (54, 1)] {
            let parts: Vec<_> = (0..n).map(|i| slice(total, n, i)).collect();
            assert_eq!(parts[0].0, 0);
            assert!(parts.windows(2).all(|w| w[0].0 + w[0].1 == w[1].0));
            let last = parts[parts.len() - 1];
            assert_eq!(last.0 + last.1, total);
        }
    }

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
