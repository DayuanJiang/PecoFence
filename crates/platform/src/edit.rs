//! A themed EDIT control (one line, or several for a note) with key interception (Enter/Esc
//! via subclassing).

use crate::bindings::*;
use crate::wide::{from_wide, to_wide};
use windows_core::{Error, PCWSTR, PWSTR, Result};

pub const EN_KILLFOCUS: u32 = crate::bindings::EN_KILLFOCUS as u32;
pub const EN_CHANGE: u32 = crate::bindings::EN_CHANGE as u32;
pub const WM_CTLCOLOREDIT_MSG: u32 = WM_CTLCOLOREDIT as u32;

// Not in the generated bindings (winuser.h).
const ES_CENTER: i32 = 0x0001;
const ES_RIGHT: i32 = 0x0002;
const ES_MULTILINE: i32 = 0x0004;
const ES_AUTOVSCROLL: i32 = 0x0040;
const ES_WANTRETURN: i32 = 0x1000;
const EM_SETMARGINS: u32 = 0x00D3;
const EM_SETLIMITTEXT: u32 = 0x00C5;
const EM_GETLINECOUNT: u32 = 0x00BA;
const EM_LINESCROLL: u32 = 0x00B6;
const EM_SCROLLCARET: u32 = 0x00B7;
const EM_GETFIRSTVISIBLELINE: u32 = 0x00CE;
const EM_REPLACESEL: u32 = 0x00C2;
const EM_UNDO: u32 = 0x00C7;
const WM_IME_ENDCOMPOSITION: u32 = 0x010E;
const WM_IME_COMPOSITION: u32 = 0x010F;
const WM_IME_CHAR: u32 = 0x0286;
const WM_CUT: u32 = 0x0300;
const WM_PASTE: u32 = 0x0302;
const WM_CLEAR: u32 = 0x0303;
const WM_UNDO: u32 = 0x0304;
const EC_LEFTMARGIN: usize = 1;
const EC_RIGHTMARGIN: usize = 2;

type KeyHandler = fn(u32) -> bool;

/// Background colour (COLORREF) of an [`EditControl`] made with `dark`, for a parent that
/// paints its frame in a handler that does not hold the control.
pub fn back_color(dark: bool) -> u32 {
    if dark { 0x0032_3232 } else { 0x00FB_FBFB }
}

/// Its text colour (COLORREF).
pub fn text_color(dark: bool) -> u32 {
    if dark { 0x00FF_FFFF } else { 0x001B_1B1B }
}

/// The code a key handler gets for the menu key or Shift+F10 (a `WM_CONTEXTMENU` from the
/// keyboard). Outside the virtual-key range; returning true keeps the control's own text menu
/// away. A right-click always gives the text menu.
pub const KEY_CONTEXT_MENU: u32 = 0x1_0000;
/// The code a key handler gets when the control is asked to undo by a message (「撤销」 in its
/// text menu). Returning true keeps the control's own one-step undo away. Ctrl+Z arrives as
/// the key.
pub const KEY_UNDO: u32 = 0x1_0001;
/// Set in the code a key handler gets for a key pressed with Alt held (a `WM_SYSKEYDOWN`),
/// beside the virtual key: Alt+Up arrives as `KEY_ALT | 0x26`. Outside the virtual-key range,
/// so a handler that knows no such key takes none of them.
pub const KEY_ALT: u32 = 0x2_0000;

pub struct EditControl {
    hwnd: HWND,
    font: HFONT,
    brush: HBRUSH,
    text_color: u32,
    back_color: u32,
}

impl EditControl {
    /// Creates the control filling `parent`'s client area, its text `font_dip` DIPs high.
    #[allow(clippy::too_many_arguments)]
    pub fn create(
        parent: HWND,
        width: i32,
        height: i32,
        dpi: u32,
        font_dip: f32,
        text: &str,
        dark: bool,
        on_key: KeyHandler,
    ) -> Result<Self> {
        Self::create_styled(
            parent,
            width,
            height,
            dpi,
            font_dip,
            text,
            dark,
            on_key,
            ES_AUTOHSCROLL,
        )
    }

    /// Like [`Self::create`] with the text centred in the box: the rename box of an icon, whose
    /// name is centred under it (Explorer).
    #[allow(clippy::too_many_arguments)]
    pub fn create_centered(
        parent: HWND,
        width: i32,
        height: i32,
        dpi: u32,
        font_dip: f32,
        text: &str,
        dark: bool,
        on_key: KeyHandler,
    ) -> Result<Self> {
        Self::create_styled(
            parent,
            width,
            height,
            dpi,
            font_dip,
            text,
            dark,
            on_key,
            ES_AUTOHSCROLL | ES_CENTER,
        )
    }

    /// Like [`Self::create`] with the text at the right end of the box: the name box of a
    /// right-aligned fence title.
    #[allow(clippy::too_many_arguments)]
    pub fn create_right(
        parent: HWND,
        width: i32,
        height: i32,
        dpi: u32,
        font_dip: f32,
        text: &str,
        dark: bool,
        on_key: KeyHandler,
    ) -> Result<Self> {
        Self::create_styled(
            parent,
            width,
            height,
            dpi,
            font_dip,
            text,
            dark,
            on_key,
            ES_AUTOHSCROLL | ES_RIGHT,
        )
    }

    /// A box for one name that wraps like an icon's label: centred lines, no line breaks
    /// (Enter and Tab go to the key handler, Ctrl+Enter does nothing), no scroll bar, no
    /// margins. The owner sizes it to its lines ([`Self::line_count`], [`Self::line_height`]).
    #[allow(clippy::too_many_arguments)]
    pub fn create_wrapping(
        parent: HWND,
        width: i32,
        height: i32,
        dpi: u32,
        font_dip: f32,
        text: &str,
        dark: bool,
        on_key: KeyHandler,
    ) -> Result<Self> {
        let ctl = Self::create_styled(
            parent,
            width,
            height,
            dpi,
            font_dip,
            text,
            dark,
            on_key,
            ES_MULTILINE | ES_AUTOVSCROLL | ES_CENTER,
        )?;
        ctl.set_margins(0);
        Ok(ctl)
    }

    /// A control for several lines: Enter starts a new line and long lines wrap. It has no
    /// scroll bar: the note editor keeps it out of sight and draws the text itself.
    /// `margin_dip` keeps the text off the left and right edges.
    #[allow(clippy::too_many_arguments)]
    pub fn create_multiline(
        parent: HWND,
        width: i32,
        height: i32,
        dpi: u32,
        font_dip: f32,
        margin_dip: f32,
        text: &str,
        dark: bool,
        on_key: KeyHandler,
    ) -> Result<Self> {
        let ctl = Self::create_styled(
            parent,
            width,
            height,
            dpi,
            font_dip,
            text,
            dark,
            on_key,
            ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN,
        )?;
        let m = (margin_dip * dpi as f32 / 96.0).round() as usize & 0xFFFF;
        // SAFETY: a plain message to our control.
        unsafe {
            SendMessageW(
                ctl.hwnd,
                EM_SETMARGINS,
                WPARAM(EC_LEFTMARGIN | EC_RIGHTMARGIN),
                LPARAM((m | (m << 16)) as isize),
            );
        }
        Ok(ctl)
    }

    #[allow(clippy::too_many_arguments)]
    fn create_styled(
        parent: HWND,
        width: i32,
        height: i32,
        dpi: u32,
        font_dip: f32,
        text: &str,
        dark: bool,
        on_key: KeyHandler,
        edit_style: i32,
    ) -> Result<Self> {
        let class = to_wide("EDIT");
        let text_w = to_wide(text);
        let text_color = text_color(dark);
        let back_color = back_color(dark);
        // SAFETY: standard control creation; all buffers outlive the calls.
        unsafe {
            let hwnd = CreateWindowExW(
                0,
                PCWSTR(class.as_ptr()),
                PCWSTR(text_w.as_ptr()),
                (WS_CHILD | WS_VISIBLE | edit_style) as u32,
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
                return Err(Error::from_thread());
            }
            let font = make_font(crate::fonts::text_face(), font_dip, dpi, FW_NORMAL);
            SendMessageW(hwnd, WM_SETFONT as u32, WPARAM(font.0 as usize), LPARAM(1));
            let brush = CreateSolidBrush(COLORREF(back_color));
            let _ = SetWindowSubclass(hwnd, Some(subclass_proc), 1, on_key as usize);
            Ok(Self {
                hwnd,
                font,
                brush,
                text_color,
                back_color,
            })
        }
    }

    pub fn focus(&self) {
        // SAFETY: plain FFI call on our control.
        unsafe {
            let _ = SetFocus(Some(self.hwnd));
        }
    }

    /// Whether the control has the keyboard.
    /// The control's window (a picker over it takes its font).
    pub fn window(&self) -> HWND {
        self.hwnd
    }

    pub fn has_focus(&self) -> bool {
        // SAFETY: plain FFI call.
        unsafe { GetFocus() == self.hwnd }
    }

    pub fn focus_and_select_all(&self) {
        self.focus_and_select(0, -1);
    }

    /// Focuses the control with the caret after the text.
    pub fn focus_at_end(&self) {
        let end = self.text().encode_utf16().count() as i32;
        self.focus_and_select(end, end);
    }

    /// Focuses the control and selects `start..end` (UTF-16 units; `end` = -1 selects to the
    /// end). Explorer's rename box selects only the stem this way.
    pub fn focus_and_select(&self, start: i32, end: i32) {
        // SAFETY: plain FFI calls on our control.
        unsafe {
            let _ = SetFocus(Some(self.hwnd));
            SendMessageW(
                self.hwnd,
                EM_SETSEL as u32,
                WPARAM(start as usize),
                LPARAM(end as isize),
            );
        }
    }

    /// Gives the control the font `face` at `font_dip` DIPs in place of the body text face:
    /// a box over text that is drawn in another font (an item's name). The margins follow the
    /// new font again.
    pub fn set_font(&mut self, face: &str, font_dip: f32, dpi: u32) {
        self.set_font_weight(face, font_dip, dpi, FW_NORMAL);
    }

    /// [`Self::set_font`] with a weight (400 regular, 600 semibold): a box over a title.
    pub fn set_font_weight(&mut self, face: &str, font_dip: f32, dpi: u32, weight: i32) {
        // SAFETY: plain GDI and message calls; the old font goes once the control has the new.
        unsafe {
            let font = make_font(face, font_dip, dpi, weight);
            if font.0.is_null() {
                return;
            }
            SendMessageW(
                self.hwnd,
                WM_SETFONT as u32,
                WPARAM(font.0 as usize),
                LPARAM(1),
            );
            let _ = DeleteObject(HGDIOBJ(self.font.0));
            self.font = font;
        }
    }

    /// [`Self::set_font_weight`] with grey-scale smoothing: a box over text that the fence
    /// draws in grey-scale (a plugin's box), so that opening it does not turn the text's
    /// edges to ClearType's colours.
    pub fn set_font_grey(&mut self, face: &str, font_dip: f32, dpi: u32, weight: i32) {
        // (Measured 2026-12-17 on the same line at rest and open, as solid stroke pixels:
        // grey-scale keeps 52 % of a Latin line and 85 % of a Chinese one over a light field,
        // 106 % and 94 % over a dark one, without colour; ClearType, ClearType natural and
        // proof quality are one and the same there: 99 % and 98 % light, 83 % and 78 % dark,
        // with red and blue up to 153 levels apart at the strokes' edges.)
        const ANTIALIASED_QUALITY: u32 = 4;
        // SAFETY: plain GDI and message calls; the old font goes once the control has the new.
        unsafe {
            let font = make_font_smoothed(face, font_dip, dpi, weight, ANTIALIASED_QUALITY);
            if font.0.is_null() {
                return;
            }
            SendMessageW(
                self.hwnd,
                WM_SETFONT as u32,
                WPARAM(font.0 as usize),
                LPARAM(1),
            );
            let _ = DeleteObject(HGDIOBJ(self.font.0));
            self.font = font;
        }
    }

    /// Where the control lays its text out: its formatting rectangle (px, in the control) and
    /// its left and right margins. For the log.
    pub fn format_rect(&self) -> (RECT, (u32, u32)) {
        const EM_GETRECT: u32 = 0x00B2;
        const EM_GETMARGINS: u32 = 0x00D4;
        let mut r = RECT::default();
        // SAFETY: plain messages to our control; `r` outlives the call.
        unsafe {
            SendMessageW(
                self.hwnd,
                EM_GETRECT,
                WPARAM(0),
                LPARAM(&mut r as *mut RECT as isize),
            );
            let m = SendMessageW(self.hwnd, EM_GETMARGINS, WPARAM(0), LPARAM(0)).0 as u32;
            (r, (m & 0xFFFF, m >> 16))
        }
    }

    /// Left and right text margins in pixels (the default follows the font).
    pub fn set_margins(&self, px: i32) {
        let m = px.clamp(0, 0xFFFF) as usize;
        // SAFETY: a plain message to our control.
        unsafe {
            SendMessageW(
                self.hwnd,
                EM_SETMARGINS,
                WPARAM(EC_LEFTMARGIN | EC_RIGHTMARGIN),
                LPARAM((m | (m << 16)) as isize),
            );
        }
    }

    /// Lines the text takes at the control's width (1 for an empty or one-line control).
    pub fn line_count(&self) -> i32 {
        // SAFETY: a plain message to our control.
        let n = unsafe { SendMessageW(self.hwnd, EM_GETLINECOUNT, WPARAM(0), LPARAM(0)) };
        (n.0 as i32).max(1)
    }

    /// Width of the control's text on one line in pixels, in its font.
    pub fn text_width(&self) -> i32 {
        let text: Vec<u16> = self.text().encode_utf16().collect();
        if text.is_empty() {
            return 0;
        }
        let mut size = SIZE::default();
        // SAFETY: the DC is released before returning; the font stays ours and is selected
        // out again; the buffer and `size` outlive the call.
        unsafe {
            let hdc = GetDC(Some(self.hwnd));
            let old = SelectObject(hdc, HGDIOBJ(self.font.0));
            let _ = GetTextExtentPoint32W(hdc, &text, &mut size);
            SelectObject(hdc, old);
            ReleaseDC(Some(self.hwnd), hdc);
        }
        size.cx.max(0)
    }

    /// Height of one text line in pixels (the font's cell height, which is the control's
    /// line pitch).
    pub fn line_height(&self) -> i32 {
        let probe: Vec<u16> = "Ag".encode_utf16().collect();
        let mut size = SIZE::default();
        // SAFETY: the DC is released before returning; the font stays ours and is selected
        // out again; the buffer and `size` outlive the call.
        unsafe {
            let hdc = GetDC(Some(self.hwnd));
            let old = SelectObject(hdc, HGDIOBJ(self.font.0));
            let _ = GetTextExtentPoint32W(hdc, &probe, &mut size);
            SelectObject(hdc, old);
            ReleaseDC(Some(self.hwnd), hdc);
        }
        size.cy.max(1)
    }

    /// Shows the text from its first line (a box that fits every line).
    pub fn scroll_to_top(&self) {
        // SAFETY: plain messages to our control.
        unsafe {
            let first = SendMessageW(self.hwnd, EM_GETFIRSTVISIBLELINE, WPARAM(0), LPARAM(0)).0;
            if first > 0 {
                SendMessageW(self.hwnd, EM_LINESCROLL, WPARAM(0), LPARAM(-first));
            }
        }
    }

    /// The most characters (UTF-16 units) typing or pasting may leave in the control.
    pub fn set_limit(&self, units: usize) {
        // SAFETY: a plain message to our control.
        unsafe {
            SendMessageW(self.hwnd, EM_SETLIMITTEXT, WPARAM(units), LPARAM(0));
        }
    }

    /// Scrolls the caret into view (a text with more lines than the box shows).
    pub fn scroll_caret(&self) {
        // SAFETY: a plain message to our control.
        unsafe {
            SendMessageW(self.hwnd, EM_SCROLLCARET, WPARAM(0), LPARAM(0));
        }
    }

    /// Moves the control within its parent (client pixels).
    pub fn set_bounds(&self, x: i32, y: i32, width: i32, height: i32) {
        // SAFETY: plain FFI call on our control.
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                None,
                x,
                y,
                width,
                height,
                (SWP_NOZORDER | SWP_NOACTIVATE) as u32,
            );
        }
    }

    /// Replaces the text (the parent gets `EN_CHANGE`) and puts the caret after it.
    pub fn set_text(&self, text: &str) {
        let wide = to_wide(text);
        let end = text.encode_utf16().count();
        // SAFETY: the buffer outlives the call; plain messages to our control.
        unsafe {
            let _ = SetWindowTextW(self.hwnd, PCWSTR(wide.as_ptr()));
            SendMessageW(
                self.hwnd,
                EM_SETSEL as u32,
                WPARAM(end),
                LPARAM(end as isize),
            );
        }
    }

    /// True when the caret sits after the last character with nothing selected (Right then
    /// has nothing left to move over).
    pub fn caret_at_end(&self) -> bool {
        let mut start = 0u32;
        let mut end = 0u32;
        // SAFETY: EM_GETSEL writes the selection into the two locals.
        unsafe {
            SendMessageW(
                self.hwnd,
                EM_GETSEL as u32,
                WPARAM(&mut start as *mut u32 as usize),
                LPARAM(&mut end as *mut u32 as isize),
            );
        }
        let len = self.text().encode_utf16().count() as u32;
        start == end && end >= len
    }

    /// Grey hint text shown while the box is empty (EM_SETCUEBANNER), also while it has the
    /// focus.
    pub fn set_cue(&self, text: &str) {
        const EM_SETCUEBANNER: u32 = 0x1501;
        let wide = to_wide(text);
        // SAFETY: the buffer outlives the call; a plain message to our control.
        unsafe {
            SendMessageW(
                self.hwnd,
                EM_SETCUEBANNER,
                WPARAM(1),
                LPARAM(wide.as_ptr() as isize),
            );
        }
    }

    /// Hint text shown while the box is empty, like [`Self::set_cue`], but drawn here in
    /// `color` (COLORREF): Windows draws its own in one grey, too dark to read on a dark box.
    pub fn set_hint(&self, text: &str, color: u32) {
        let hint = Hint {
            text: text.encode_utf16().collect(),
            color,
            shown: std::cell::Cell::new(false),
            composing: std::cell::Cell::new(false),
        };
        let _ = HINTS.try_with(|h| {
            if let Ok(mut h) = h.try_borrow_mut() {
                h.insert(self.hwnd.0 as isize, hint);
            }
        });
        // SAFETY: plain FFI call on our control.
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, true);
        }
    }

    /// Background colour (COLORREF), for a parent that paints around the control.
    pub fn back_color(&self) -> u32 {
        self.back_color
    }

    /// Gives the box another ground (COLORREF) than `dark` chose: a plugin's box takes its
    /// field's. Call it before the control is shown.
    pub fn set_back_color(&mut self, color: u32) {
        // SAFETY: the old brush is ours and no DC holds it before the control is shown.
        unsafe {
            let _ = DeleteObject(HGDIOBJ(self.brush.0));
            self.brush = CreateSolidBrush(COLORREF(color));
        }
        self.back_color = color;
    }

    /// Gives the text another colour (COLORREF) than `dark` chose: a box over text that is
    /// drawn in a colour of its own (an item's name). Call it before the control is shown.
    pub fn set_text_color(&mut self, color: u32) {
        self.text_color = color;
    }

    /// Whether the input method is composing in the box now, or a word it has committed is
    /// still arriving (its text is not final).
    pub fn composing(&self) -> bool {
        composing(self.hwnd)
    }

    pub fn text(&self) -> String {
        window_text(self.hwnd)
    }

    /// The control's window, for calls made while nothing borrows the control itself (see
    /// [`EditHandle`]).
    pub fn handle(&self) -> EditHandle {
        EditHandle(self.hwnd)
    }

    /// Posts `message` to the parent after every message that can change the text, the
    /// selection or the caret (keys, characters, the input method, the clipboard, undo, a
    /// selection set by a message): the parent then reads the new state.
    pub fn notify_changes(&self, message: u32) {
        // SAFETY: plain FFI call on our control; the subclass goes with it in `drop`.
        unsafe {
            let _ = SetWindowSubclass(self.hwnd, Some(notify_proc), 2, message as usize);
        }
    }

    /// The control and the window around it stay on the screen, and the mouse goes through both:
    /// the window at the point is the one under them. (Switched off with `EnableWindow` they
    /// would still be found there, and a click would be lost.)
    pub fn let_through(&self) {
        // SAFETY: plain FFI calls on our control and its parent; the subclass goes with them.
        unsafe {
            for hwnd in [self.hwnd, GetParent(self.hwnd)] {
                let _ = SetWindowSubclass(hwnd, Some(through_proc), 0, 0);
            }
        }
    }

    /// Handles `WM_CTLCOLOREDIT` for the parent: sets colours and returns the brush.
    pub fn ctl_color(&self, hdc_wparam: usize) -> isize {
        // SAFETY: wParam is the control's HDC for this message.
        unsafe {
            let hdc = HDC(hdc_wparam as *mut core::ffi::c_void);
            let _ = SetTextColor(hdc, COLORREF(self.text_color));
            let _ = SetBkColor(hdc, COLORREF(self.back_color));
        }
        self.brush.0 as isize
    }
}

fn window_text(hwnd: HWND) -> String {
    // SAFETY: buffer sized from the control's own length.
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        let mut buf = vec![0u16; (len.max(0) as usize) + 1];
        let n = GetWindowTextW(hwnd, PWSTR(buf.as_mut_ptr()), buf.len() as i32);
        from_wide(&buf[..n.max(0) as usize])
    }
}

/// The window of an [`EditControl`]. A message to the control can come back into its owner
/// (a notification, a menu's message loop), so the owner makes these calls with nothing of
/// its own borrowed, on a copy of this handle.
#[derive(Clone, Copy)]
pub struct EditHandle(HWND);

impl EditHandle {
    pub fn text(&self) -> String {
        window_text(self.0)
    }

    /// The selection as (first, one past the last), in UTF-16 units; equal for a bare caret.
    pub fn selection(&self) -> (usize, usize) {
        let mut start = 0u32;
        let mut end = 0u32;
        // SAFETY: EM_GETSEL writes the selection into the two locals.
        unsafe {
            SendMessageW(
                self.0,
                EM_GETSEL as u32,
                WPARAM(&mut start as *mut u32 as usize),
                LPARAM(&mut end as *mut u32 as isize),
            );
        }
        (start as usize, end as usize)
    }

    /// Selects from `anchor` to `active` (UTF-16 units); the caret stands at `active`.
    pub fn select(&self, anchor: usize, active: usize) {
        // SAFETY: plain messages to our control.
        unsafe {
            SendMessageW(
                self.0,
                EM_SETSEL as u32,
                WPARAM(anchor),
                LPARAM(active as isize),
            );
            SendMessageW(self.0, EM_SCROLLCARET, WPARAM(0), LPARAM(0));
        }
    }

    /// Puts `text` in place of the selection, as typing would (Ctrl+Z takes it back).
    pub fn replace_selection(&self, text: &str) {
        let wide = to_wide(text);
        // SAFETY: the buffer outlives the call; a plain message to our control.
        unsafe {
            SendMessageW(
                self.0,
                EM_REPLACESEL,
                WPARAM(1),
                LPARAM(wide.as_ptr() as isize),
            );
        }
    }

    /// Where the control's own caret stands in its client area (pixels), while the control
    /// has the keyboard. The input method puts its window there.
    pub fn caret_pos(&self) -> Option<(i32, i32)> {
        windows_core::link!("user32.dll" "system" fn GetCaretPos(point: *mut POINT) -> windows_core::BOOL);
        let mut pt = POINT::default();
        // SAFETY: plain FFI calls; `pt` outlives the call.
        unsafe {
            if GetFocus() != self.0 || !GetCaretPos(&mut pt).as_bool() {
                return None;
            }
        }
        Some((pt.x, pt.y))
    }

    /// Moves the control within its parent (client pixels), keeping its size.
    pub fn move_to(&self, x: i32, y: i32) {
        // SAFETY: plain FFI call on our control.
        unsafe {
            let _ = SetWindowPos(
                self.0,
                None,
                x,
                y,
                0,
                0,
                (SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) as u32,
            );
        }
    }

    /// Opens the control's own text menu (cut, copy, paste, select all) at screen point
    /// (`x`, `y`). Returns when the menu has closed. The control runs the menu's loop inside
    /// this message, so the time the menu stands open is the user's and counts as a wait
    /// that handles messages (`window::pumping`): a command that opens it is not slow by it.
    pub fn context_menu(&self, x: i32, y: i32) {
        let at = ((y as u32 & 0xFFFF) << 16 | (x as u32 & 0xFFFF)) as i32 as isize;
        // SAFETY: a plain message to our control.
        crate::window::pumping(|| unsafe {
            SendMessageW(
                self.0,
                WM_CONTEXTMENU as u32,
                WPARAM(self.0.0 as usize),
                LPARAM(at),
            );
        });
    }
}

/// How long the system's text caret shows and hides (ms); None when it does not blink.
pub fn caret_blink_ms() -> Option<u32> {
    windows_core::link!("user32.dll" "system" fn GetCaretBlinkTime() -> u32);
    // SAFETY: plain FFI call.
    let ms = unsafe { GetCaretBlinkTime() };
    (ms != 0 && ms != u32::MAX).then_some(ms)
}

/// `face` at an em height of `font_dip` DIPs for `dpi`, as the controls use it.
///
/// # Safety
/// A plain GDI call; the caller owns the font and deletes it.
unsafe fn make_font(face: &str, font_dip: f32, dpi: u32, weight: i32) -> HFONT {
    // SAFETY: as for the call below.
    unsafe { make_font_smoothed(face, font_dip, dpi, weight, CLEARTYPE_QUALITY as u32) }
}

/// [`make_font`] with the smoothing given (ClearType, or grey-scale as Direct2D draws a
/// fence's text).
///
/// # Safety
/// A plain GDI call; the caller owns the font and deletes it.
unsafe fn make_font_smoothed(
    face: &str,
    font_dip: f32,
    dpi: u32,
    weight: i32,
    quality: u32,
) -> HFONT {
    let face = to_wide(face);
    // SAFETY: the face buffer outlives the call.
    unsafe {
        CreateFontW(
            -(font_dip * dpi as f32 / 96.0).round() as i32,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            quality,
            (DEFAULT_PITCH | FF_DONTCARE) as u32,
            PCWSTR(face.as_ptr()),
        )
    }
}

impl Drop for EditControl {
    fn drop(&mut self) {
        // `try_with`: a box still open when the program ends is dropped while the thread's
        // values go, and the hints may be gone before it.
        let _ = HINTS.try_with(|h| {
            if let Ok(mut h) = h.try_borrow_mut() {
                h.remove(&(self.hwnd.0 as isize));
            }
        });
        // SAFETY: we own these GDI objects; the control dies with its parent window.
        unsafe {
            let _ = RemoveWindowSubclass(self.hwnd, Some(notify_proc), 2);
            let _ = RemoveWindowSubclass(self.hwnd, Some(subclass_proc), 1);
            let _ = DestroyWindow(self.hwnd);
            let _ = DeleteObject(HGDIOBJ(self.font.0));
            let _ = DeleteObject(HGDIOBJ(self.brush.0));
        }
    }
}

/// [`EditControl::composing`] for the control `hwnd`.
fn composing(hwnd: HWND) -> bool {
    crate::ime::composing(hwnd) || WORD_ARRIVING.get().0 == hwnd.0 as isize
}

/// Counts the characters of a committed word on their way into the control (`WORD_ARRIVING`),
/// before the control handles `msg`.
fn count_word_arriving(hwnd: HWND, msg: u32, wparam: WPARAM) {
    let (control, left) = WORD_ARRIVING.get();
    let own = control == hwnd.0 as isize;
    if msg == WM_IME_CHAR {
        WORD_ARRIVING.set((hwnd.0 as isize, if own { left + 1 } else { 1 }));
    } else if msg == WM_CHAR as u32 && own {
        WORD_ARRIVING.set(if left > 1 {
            (control, left - 1)
        } else {
            (0, 0)
        });
    } else if msg == WM_KEYDOWN as u32 && own && wparam.0 as u32 != crate::ime::VK_PROCESSKEY {
        // A key is read after the characters that were posted before it: none is on its way.
        // Not so the key that chose the word: the input method can be done with it before the
        // control hears of it, and then it comes between the word and its characters.
        WORD_ARRIVING.set((0, 0));
    }
}

/// [`EditControl::let_through`].
unsafe extern "system" fn through_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _refdata: usize,
) -> LRESULT {
    if msg == crate::msg::WM_NCHITTEST {
        return LRESULT(crate::msg::HTTRANSPARENT);
    }
    // SAFETY: the next handler in the subclass chain gets the message unchanged.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

/// [`EditControl::notify_changes`]: after a message that can change what the control holds
/// or selects, the parent gets the message in `refdata`, posted.
unsafe extern "system" fn notify_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    refdata: usize,
) -> LRESULT {
    // SAFETY: the next handler in the subclass chain gets the message unchanged.
    let result = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
    let changes = msg == WM_KEYDOWN as u32
        || msg == WM_CHAR as u32
        || msg == WM_SETTEXT as u32
        || msg == EM_SETSEL as u32
        || matches!(
            msg,
            WM_IME_COMPOSITION
                | WM_IME_ENDCOMPOSITION
                | WM_IME_CHAR
                | WM_CUT
                | WM_PASTE
                | WM_CLEAR
                | WM_UNDO
                | EM_UNDO
                | EM_REPLACESEL
        );
    if changes {
        // SAFETY: plain FFI calls; a control without a parent posts nothing.
        unsafe {
            let parent = GetParent(hwnd);
            if !parent.0.is_null() {
                let _ = PostMessageW(Some(parent), refdata as u32, WPARAM(0), LPARAM(0));
            }
        }
    }
    result
}

/// A control's own hint (`set_hint`).
struct Hint {
    text: Vec<u16>,
    color: u32,
    /// Whether it is on screen now.
    shown: std::cell::Cell<bool>,
    /// An input method is composing in the control: its letters stand where the hint would,
    /// while the control's own text is still empty.
    composing: std::cell::Cell<bool>,
}

thread_local! {
    /// The hints of the controls that have one, by window.
    static HINTS: std::cell::RefCell<std::collections::HashMap<isize, Hint>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    /// Set while `hint_after` works: the text length it asks for is a message to the control.
    static IN_HINT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The control whose key handler just acted on Enter, Ctrl+Z or Ctrl+Y, and the key's
    /// character, which comes next: it must not break the line as well (a note's control
    /// takes line breaks) or undo a second time (the control undoes on Ctrl+Z's character).
    static KEY_HANDLED: std::cell::Cell<(isize, usize)> = const { std::cell::Cell::new((0, 0)) };
    /// A word an input method has committed is on its way into a control: the control and
    /// how many of its characters are still to come. Windows hands the control a committed
    /// word as one `WM_IME_CHAR` a character, all at once, and turns each into a posted
    /// `WM_CHAR`; the control puts in one character a `WM_CHAR` and tells its parent
    /// `EN_CHANGE` after each. Until the last one is in, the text is half a word that the
    /// user never chose (你 of 你好): [`EditControl::composing`] says so.
    static WORD_ARRIVING: std::cell::Cell<(isize, u32)> = const { std::cell::Cell::new((0, 0)) };
}

const WM_IME_STARTCOMPOSITION: u32 = 0x010D;

/// An input method is about to show its letters where the hint stands: the hint goes first,
/// in a paint of its own before the input method draws (a repaint after that would wipe the
/// letters it shows).
///
/// # Safety
/// `hwnd` is the EDIT control this subclass belongs to.
unsafe fn hint_before_composition(hwnd: HWND) {
    windows_core::link!("user32.dll" "system" fn UpdateWindow(hwnd: HWND) -> windows_core::BOOL);
    let _ = HINTS.try_with(|h| {
        let Ok(h) = h.try_borrow() else { return };
        let Some(hint) = h.get(&(hwnd.0 as isize)) else {
            return;
        };
        hint.composing.set(true);
        if hint.shown.get() {
            // SAFETY: plain FFI calls on our control; the paint runs before they return.
            unsafe {
                let _ = InvalidateRect(Some(hwnd), None, true);
                let _ = UpdateWindow(hwnd);
            }
        }
    });
}

/// Keeps a control's own hint right after the control handled `msg`. After `WM_PAINT` the
/// hint is drawn over the empty control, unless an input method is composing there. The control
/// also draws typing and deleting without `WM_PAINT`, so after any other message a hint that
/// should show and does not (the text went), or still shows beside text, makes the control
/// paint again.
///
/// # Safety
/// `hwnd` is the EDIT control this subclass belongs to.
unsafe fn hint_after(hwnd: HWND, msg: u32) {
    windows_core::link!("user32.dll" "system" fn HideCaret(hwnd: HWND) -> windows_core::BOOL);
    windows_core::link!("user32.dll" "system" fn ShowCaret(hwnd: HWND) -> windows_core::BOOL);
    const WM_GETFONT: u32 = 0x0031;
    const EM_GETMARGINS: u32 = 0x00D4;
    if IN_HINT.get() {
        return;
    }
    // `try_with`: a control destroyed while the program ends gets its last messages after the
    // thread's values went.
    let _ = HINTS.try_with(|h| {
        let Ok(h) = h.try_borrow() else { return };
        let Some(hint) = h.get(&(hwnd.0 as isize)) else {
            return;
        };
        IN_HINT.set(true);
        if msg == WM_IME_ENDCOMPOSITION {
            hint.composing.set(false);
        }
        // SAFETY: plain GDI and message calls on our control; the DC is released, the font
        // selected out again, and the text buffer outlives the call.
        unsafe {
            let wanted = GetWindowTextLengthW(hwnd) == 0 && !hint.composing.get();
            if msg != WM_PAINT as u32 {
                if wanted != hint.shown.get() {
                    let _ = InvalidateRect(Some(hwnd), None, true);
                }
            } else {
                hint.shown.set(wanted);
                if wanted {
                    let mut rc = RECT::default();
                    let _ = GetClientRect(hwnd, &mut rc);
                    let margins =
                        SendMessageW(hwnd, EM_GETMARGINS, WPARAM(0), LPARAM(0)).0 as usize;
                    rc.left += (margins & 0xFFFF) as i32;
                    rc.right -= ((margins >> 16) & 0xFFFF) as i32;
                    let font = SendMessageW(hwnd, WM_GETFONT, WPARAM(0), LPARAM(0));
                    let hdc = GetDC(Some(hwnd));
                    let old = SelectObject(hdc, HGDIOBJ(font.0 as *mut core::ffi::c_void));
                    SetBkMode(hdc, TRANSPARENT);
                    let _ = SetTextColor(hdc, COLORREF(hint.color));
                    // The caret blinks by inverting pixels: out of the way while text is drawn.
                    let _ = HideCaret(hwnd);
                    DrawTextW(
                        hdc,
                        PCWSTR(hint.text.as_ptr()),
                        hint.text.len() as i32,
                        &mut rc,
                        (DT_LEFT | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS) as u32,
                    );
                    let _ = ShowCaret(hwnd);
                    SelectObject(hdc, old);
                    ReleaseDC(Some(hwnd), hdc);
                }
            }
        }
        IN_HINT.set(false);
    });
}

/// A key or IME message the box handled slower than this is logged (its name and ms only).
const SLOW_MESSAGE_MS: u128 = 30;

/// [`SLOW_MESSAGE_MS`]; debug builds take `PECOFENCE_TEST_SLOW_MS` (0 logs every message, for
/// the kit's per-stage numbers).
pub fn slow_ms() -> u128 {
    #[cfg(debug_assertions)]
    {
        static MS: std::sync::OnceLock<u128> = std::sync::OnceLock::new();
        *MS.get_or_init(|| {
            std::env::var("PECOFENCE_TEST_SLOW_MS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(SLOW_MESSAGE_MS)
        })
    }
    #[cfg(not(debug_assertions))]
    SLOW_MESSAGE_MS
}

unsafe extern "system" fn subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    refdata: usize,
) -> LRESULT {
    let started = std::time::Instant::now();
    if msg == WM_IME_STARTCOMPOSITION {
        // SAFETY: plain calls on the control's own window.
        unsafe { hint_before_composition(hwnd) };
    }
    count_word_arriving(hwnd, msg, wparam);
    // SAFETY: as `handle`'s.
    let result = unsafe { handle(hwnd, msg, wparam, lparam, refdata) };
    // SAFETY: plain calls on the control's own window.
    unsafe { hint_after(hwnd, msg) };
    let stage = match msg {
        0x0100 => "edit_keydown",
        0x0102 => "edit_char",
        0x010F => "edit_ime_composition",
        0x0286 => "edit_ime_char",
        _ => return result,
    };
    let elapsed = started.elapsed();
    if elapsed.as_millis() > slow_ms() || slow_ms() == 0 {
        tracing::info!(
            stage,
            ms = elapsed.as_millis() as u64,
            us = elapsed.as_micros() as u64,
            "edit: a message was slow"
        );
    }
    result
}

/// Where the word before `caret` starts in `text` (UTF-16 units): the blanks before the
/// caret are passed, then the run of one kind before them (letters and digits, or signs).
pub fn word_start_before(text: &[u16], caret: usize) -> usize {
    // 0 blank, 1 letter or digit (half of a surrogate pair too), 2 a sign.
    let kind = |u: u16| match char::from_u32(u32::from(u)) {
        Some(c) if c.is_whitespace() => 0,
        Some(c) if c.is_alphanumeric() || c == '_' => 1,
        None => 1,
        Some(_) => 2,
    };
    let mut i = caret.min(text.len());
    while i > 0 && kind(text[i - 1]) == 0 {
        i -= 1;
    }
    if i == 0 {
        return 0;
    }
    let k = kind(text[i - 1]);
    while i > 0 && kind(text[i - 1]) == k {
        i -= 1;
    }
    i
}

/// Ctrl+Backspace: the selection goes, or with a bare caret the word before it (Ctrl+Z
/// brings it back).
fn delete_word_back(edit: EditHandle) {
    let (first, last) = edit.selection();
    if first == last {
        let units: Vec<u16> = edit.text().encode_utf16().collect();
        let from = word_start_before(&units, first);
        tracing::debug!(
            caret = first,
            from,
            "edit: Ctrl+Backspace deletes back to the word's start"
        );
        if from == first {
            return;
        }
        edit.select(from, first);
    }
    edit.replace_selection("");
}

/// The subclass's own handling of one message (the key handler, Enter / Esc / Tab, the rest to
/// the EDIT control, which sends EN_CHANGE to the owner from inside WM_CHAR).
unsafe fn handle(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, refdata: usize) -> LRESULT {
    // SAFETY: refdata is the `KeyHandler` fn pointer registered in `create`.
    unsafe {
        // Ctrl+Backspace while an input method composes a word: the key is the input method's.
        // One that hands it on gets no word deleted from the text behind its letters, in a
        // note or in a name box; the character the control makes of the key is refused below.
        if msg == WM_KEYDOWN as u32
            && wparam.0 == VK_BACK as usize
            && GetKeyState(VK_CONTROL) < 0
            && crate::ime::composing(hwnd)
        {
            tracing::debug!(
                "edit: Ctrl+Backspace while an input method composes: nothing is deleted"
            );
            return DefSubclassProc(hwnd, msg, wparam, lparam);
        }
        if msg == WM_KEYDOWN as u32 && refdata != 0 {
            let handler: KeyHandler = core::mem::transmute::<usize, KeyHandler>(refdata);
            let handled = handler(wparam.0 as u32);
            // The character the key sends next: Enter's, Ctrl+Z's, Ctrl+Y's.
            let follows = match wparam.0 {
                13 => 13,
                0x5A => 0x1A,
                0x59 => 0x19,
                _ => 0,
            };
            KEY_HANDLED.with(|e| {
                e.set(if handled && follows != 0 {
                    (hwnd.0 as isize, follows)
                } else {
                    (0, 0)
                })
            });
            if handled {
                return LRESULT(0);
            }
        }
        if msg == WM_CHAR as u32
            && matches!(wparam.0, 13 | 0x19 | 0x1A)
            && KEY_HANDLED.with(|e| e.replace((0, 0))) == (hwnd.0 as isize, wparam.0)
        {
            return LRESULT(0);
        }
        // A key pressed with Alt held: the handler gets it marked with `KEY_ALT`.
        if msg == WM_SYSKEYDOWN as u32 && refdata != 0 {
            let handler: KeyHandler = core::mem::transmute::<usize, KeyHandler>(refdata);
            if handler(KEY_ALT | wparam.0 as u32) {
                return LRESULT(0);
            }
        }
        // 「撤销」 in the control's text menu: the handler's own undo history, if it has one.
        if (msg == WM_UNDO || msg == EM_UNDO) && refdata != 0 {
            let handler: KeyHandler = core::mem::transmute::<usize, KeyHandler>(refdata);
            if handler(KEY_UNDO) {
                return LRESULT(1);
            }
        }
        // The menu key and Shift+F10: DefWindowProc sends WM_CONTEXTMENU with lParam -1.
        if msg == WM_CONTEXTMENU as u32 && lparam.0 as u32 == u32::MAX && refdata != 0 {
            let handler: KeyHandler = core::mem::transmute::<usize, KeyHandler>(refdata);
            if handler(KEY_CONTEXT_MENU) {
                return LRESULT(0);
            }
        }
        // A control that takes line breaks: several lines with ES_WANTRETURN (a note). A
        // wrapping one-name box (`create_wrapping`) is multi-line without it.
        let style = GetWindowLongW(hwnd, GWL_STYLE);
        let multiline = style & ES_MULTILINE != 0;
        let breaks = multiline && style & ES_WANTRETURN != 0;
        // Ctrl+Backspace: the EDIT control takes it for the character 0x7F and puts that
        // into the text (a file got a name with a control character at its end). A name
        // box deletes back to the start of the word, as Explorer's does; a note, whose
        // lines begin with markers that do not show, only drops the character.
        if msg == WM_KEYDOWN as u32
            && wparam.0 == VK_BACK as usize
            && GetKeyState(VK_CONTROL) < 0
            && GetKeyState(VK_MENU) >= 0
        {
            if !breaks {
                delete_word_back(EditHandle(hwnd));
            }
            return LRESULT(0);
        }
        if msg == WM_CHAR as u32 && wparam.0 == 0x7F {
            return LRESULT(0);
        }
        // Enter, Esc and (one name) Tab: their keys act through the handler; the character
        // would beep or, for Tab, sit hidden in the text and eat the next Backspace. Ctrl+Enter
        // arrives as a line feed, which a multi-line control would insert.
        if msg == WM_CHAR as u32
            && (((wparam.0 == 13 || wparam.0 == 9) && !breaks)
                || (wparam.0 == 10 && multiline && !breaks)
                || wparam.0 == 27)
        {
            return LRESULT(0);
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }
}

#[cfg(test)]
mod tests {
    use super::word_start_before;
    use super::*;
    use crate::window::{ClassOptions, WindowBuilder, WindowClass, style};
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A word of two characters committed by an input method, as Windows hands it to the
    /// control (one `WM_IME_CHAR` a character, then their posted `WM_CHAR`s): the parent hears
    /// `EN_CHANGE` twice, and the control says that the text is not final at the first (你 of
    /// 你好) and that it is at the second. A light plugin's `input` event goes by that.
    #[test]
    fn a_committed_word_is_final_only_when_its_last_character_is_in() -> Result<()> {
        let class = WindowClass::register("PecoFence.Test.EditWord", ClassOptions::default())?;
        let heard: Rc<RefCell<Vec<(String, bool)>>> = Rc::default();
        let seen = heard.clone();
        let parent = WindowBuilder::new(&class)
            .style(style::POPUP)
            .ex_style(style::EX_TOOLWINDOW)
            .bounds(100, 100, 300, 40)
            .create(Box::new(move |_, message, wparam, lparam| {
                if message == WM_COMMAND as u32 && crate::msg::hi_u16(wparam) == EN_CHANGE {
                    let control = HWND(lparam as *mut core::ffi::c_void);
                    seen.borrow_mut()
                        .push((window_text(control), composing(control)));
                }
                None
            }))?;
        fn no_key(_: u32) -> bool {
            false
        }
        let control = EditControl::create(parent.hwnd(), 300, 40, 96, 14.0, "", false, no_key)?;
        // SAFETY: plain message calls on the control of this thread; `msg` is a local.
        unsafe {
            for unit in "你好".encode_utf16() {
                SendMessageW(control.hwnd, WM_IME_CHAR, WPARAM(unit as usize), LPARAM(1));
            }
            // The Space that chose the word can reach the control only now.
            let space = WPARAM(crate::ime::VK_PROCESSKEY as usize);
            SendMessageW(control.hwnd, WM_KEYDOWN as u32, space, LPARAM(1));
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE as u32).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        assert_eq!(
            *heard.borrow(),
            [("你".to_string(), true), ("你好".to_string(), false)]
        );
        // A character typed after it is final at once.
        // SAFETY: as above.
        unsafe {
            SendMessageW(
                control.hwnd,
                WM_CHAR as u32,
                WPARAM('a' as usize),
                LPARAM(1),
            )
        };
        assert_eq!(heard.borrow().last(), Some(&("你好a".to_string(), false)));
        Ok(())
    }

    fn start(text: &str, caret: usize) -> usize {
        let units: Vec<u16> = text.encode_utf16().collect();
        word_start_before(&units, caret)
    }

    /// Ctrl+Backspace in a name box, as in Explorer's: 「abc def」 keeps 「abc 」; blanks before
    /// the caret go with the word; signs are a run of their own; nothing before the start.
    #[test]
    fn ctrl_backspace_goes_back_to_the_start_of_the_word() {
        assert_eq!(start("abc def", 7), 4);
        assert_eq!(start("abc def  ", 9), 4);
        assert_eq!(start("abc", 3), 0);
        assert_eq!(start("报告 v2", 5), 3);
        assert_eq!(start("a1 报告", 5), 3);
        assert_eq!(start("name (2)", 8), 7);
        assert_eq!(start("name (2", 7), 6);
        assert_eq!(start("", 0), 0);
        assert_eq!(start("   ", 3), 0);
        // A caret past the end is taken as the end.
        assert_eq!(start("ab", 9), 0);
    }
}
