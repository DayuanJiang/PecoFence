//! Small GDI painting for the native popups (the Peek search box, the filter box): solid and
//! rounded fills and one line of text between `BeginPaint` / `EndPaint`.

use crate::bindings::*;
use crate::wide::to_wide;
use windows_core::PCWSTR;

/// A GDI font, deleted on drop.
pub struct Font(HFONT);

impl Font {
    /// `face` at an em height of `size_dip` DIPs for `dpi`.
    pub fn new(face: &str, size_dip: f32, dpi: u32) -> Self {
        let face = to_wide(face);
        // SAFETY: the face buffer outlives the call.
        let font = unsafe {
            CreateFontW(
                -(size_dip * dpi as f32 / 96.0).round() as i32,
                0,
                0,
                0,
                FW_NORMAL,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                (DEFAULT_PITCH | FF_DONTCARE) as u32,
                PCWSTR(face.as_ptr()),
            )
        };
        Self(font)
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        // SAFETY: we own the font; it is not selected into any DC once painting ended.
        unsafe {
            let _ = DeleteObject(HGDIOBJ(self.0.0));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// One `WM_PAINT`: begun on creation, ended on drop.
pub struct Paint {
    hwnd: HWND,
    ps: PAINTSTRUCT,
    hdc: HDC,
    /// `begin_buffered`: the window's DC, the memory bitmap `hdc` draws to and its size.
    buffer: Option<(HDC, HGDIOBJ, i32, i32)>,
}

windows_core::link!("gdi32.dll" "system" fn CreateCompatibleBitmap(hdc: HDC, w: i32, h: i32) -> *mut core::ffi::c_void);
windows_core::link!("gdi32.dll" "system" fn BitBlt(dst: HDC, x: i32, y: i32, w: i32, h: i32, src: HDC, sx: i32, sy: i32, rop: u32) -> windows_core::BOOL);
const SRCCOPY: u32 = 0x00CC_0020;

impl Paint {
    pub fn begin(hwnd: HWND) -> Self {
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: `ps` lives in the returned value until `EndPaint` in drop.
        let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
        Self {
            hwnd,
            ps,
            hdc,
            buffer: None,
        }
    }

    /// Like [`Self::begin`], but everything is drawn to a memory bitmap of the client area that
    /// reaches the window in one step on drop: no half-drawn frame is ever on screen (a list
    /// whose rows take long to draw, a fill that changes every frame). Without the memory for
    /// the bitmap it draws straight to the window.
    pub fn begin_buffered(hwnd: HWND) -> Self {
        let mut p = Self::begin(hwnd);
        let mut rc = RECT::default();
        // SAFETY: plain GDI calls; the bitmap is selected out and deleted in drop, the memory
        // DC is deleted there too.
        unsafe {
            let _ = GetClientRect(hwnd, &mut rc);
            let mem = CreateCompatibleDC(Some(p.hdc));
            let bitmap = HGDIOBJ(CreateCompatibleBitmap(
                p.hdc,
                rc.right.max(1),
                rc.bottom.max(1),
            ));
            if mem.0.is_null() || bitmap.0.is_null() {
                let _ = DeleteObject(bitmap);
                let _ = DeleteDC(mem);
                return p;
            }
            SelectObject(mem, bitmap);
            p.buffer = Some((p.hdc, bitmap, rc.right, rc.bottom));
            p.hdc = mem;
        }
        p
    }

    /// A buffered paint that drew nothing (its owner was busy): the window keeps what it shows.
    pub fn keep_window(&mut self) {
        if let Some((window, bitmap, _, _)) = self.buffer.take() {
            // SAFETY: the memory DC and its bitmap are ours; deleting the DC frees the bitmap.
            unsafe {
                let _ = DeleteDC(self.hdc);
                let _ = DeleteObject(bitmap);
            }
            self.hdc = window;
        }
    }

    /// Fills `r` with `color` (COLORREF 0x00BBGGRR).
    pub fn fill(&self, r: RECT, color: u32) {
        // SAFETY: plain GDI calls on the paint DC; the brush is deleted right after use.
        unsafe {
            let brush = CreateSolidBrush(COLORREF(color));
            FillRect(self.hdc, &r, brush);
            let _ = DeleteObject(HGDIOBJ(brush.0));
        }
    }

    /// One line of `text` in `r`, vertically centred, cut with an ellipsis when too long.
    pub fn text(&self, r: RECT, text: &str, font: &Font, color: u32, align: Align) {
        // DrawTextW reads the buffer even for a zero length: never hand it an empty one.
        if text.is_empty() {
            return;
        }
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut r = r;
        let align = match align {
            Align::Left => DT_LEFT,
            Align::Center => DT_CENTER,
            Align::Right => DT_RIGHT,
        };
        // SAFETY: plain GDI calls on the paint DC; the old font is selected back before
        // returning, and the text buffer outlives the call.
        unsafe {
            let old = SelectObject(self.hdc, HGDIOBJ(font.0.0));
            SetBkMode(self.hdc, TRANSPARENT);
            let _ = SetTextColor(self.hdc, COLORREF(color));
            DrawTextW(
                self.hdc,
                PCWSTR(wide.as_ptr()),
                wide.len() as i32,
                &mut r,
                (align | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS) as u32,
            );
            SelectObject(self.hdc, old);
        }
    }
}

impl Paint {
    /// A rounded rectangle `r` (corner radius `radius` px) filled with `fill` and outlined 1 px
    /// in `border` (COLORREF 0x00BBGGRR).
    pub fn round_rect(&self, r: RECT, radius: i32, fill: u32, border: u32) {
        windows_core::link!("gdi32.dll" "system" fn CreatePen(style: i32, width: i32, color: u32) -> isize);
        windows_core::link!("gdi32.dll" "system" fn RoundRect(hdc: HDC, l: i32, t: i32, r: i32, b: i32, w: i32, h: i32) -> windows_core::BOOL);
        // SAFETY: plain GDI calls on the paint DC; the pen and brush are selected out and
        // deleted before returning.
        unsafe {
            let pen = HGDIOBJ(CreatePen(0, 1, border) as *mut core::ffi::c_void);
            let brush = CreateSolidBrush(COLORREF(fill));
            let old_pen = SelectObject(self.hdc, pen);
            let old_brush = SelectObject(self.hdc, HGDIOBJ(brush.0));
            let _ = RoundRect(
                self.hdc,
                r.left,
                r.top,
                r.right,
                r.bottom,
                radius * 2,
                radius * 2,
            );
            SelectObject(self.hdc, old_pen);
            SelectObject(self.hdc, old_brush);
            let _ = DeleteObject(pen);
            let _ = DeleteObject(HGDIOBJ(brush.0));
        }
    }

    /// Width in pixels of `text` in `font` (one line, no clipping).
    pub fn text_width(&self, text: &str, font: &Font) -> i32 {
        if text.is_empty() {
            return 0;
        }
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE::default();
        // SAFETY: plain GDI calls on the paint DC; the old font is selected back.
        unsafe {
            let old = SelectObject(self.hdc, HGDIOBJ(font.0.0));
            let _ = GetTextExtentPoint32W(self.hdc, &wide, &mut size);
            SelectObject(self.hdc, old);
        }
        size.cx
    }

    /// Draws `icon` with its top-left corner at (`x`, `y`), `size` pixels square.
    pub fn icon(&self, x: i32, y: i32, size: i32, icon: &crate::fileinfo::FileIcon) {
        // SAFETY: the icon handle is owned by `icon` and alive for the call.
        unsafe {
            let _ = DrawIconEx(
                self.hdc,
                x,
                y,
                icon.handle(),
                size,
                size,
                0,
                None,
                DI_NORMAL as u32,
            );
        }
    }
}

windows_core::link!("user32.dll" "system" fn GetDC(hwnd: *mut core::ffi::c_void) -> HDC);
windows_core::link!("user32.dll" "system" fn ReleaseDC(hwnd: *mut core::ffi::c_void, hdc: HDC) -> i32);
windows_core::link!("gdi32.dll" "system" fn GetPixel(hdc: HDC, x: i32, y: i32) -> u32);
windows_core::link!("gdi32.dll" "system" fn StretchBlt(to: HDC, x: i32, y: i32, w: i32, h: i32, from: HDC, from_x: i32, from_y: i32, from_w: i32, from_h: i32, rop: u32) -> windows_core::BOOL);

/// A copy of a part of the screen as it shows now: the field of a plugin's text box, which
/// its editor opens over and takes its ground from.
pub struct ScreenCopy {
    dc: HDC,
    bitmap: HGDIOBJ,
    w: i32,
    h: i32,
}

impl ScreenCopy {
    /// Copies `r` (screen px). None for an empty rectangle or without the memory for it.
    pub fn take(r: RECT) -> Option<Self> {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if w <= 0 || h <= 0 {
            return None;
        }
        // SAFETY: plain GDI calls; the memory DC and its bitmap are deleted in drop, the
        // screen's DC is released here.
        unsafe {
            let screen = GetDC(core::ptr::null_mut());
            let dc = CreateCompatibleDC(Some(screen));
            let bitmap = HGDIOBJ(CreateCompatibleBitmap(screen, w, h));
            let made = !dc.0.is_null() && !bitmap.0.is_null();
            if made {
                SelectObject(dc, bitmap);
                let _ = BitBlt(dc, 0, 0, w, h, screen, r.left, r.top, SRCCOPY);
            } else {
                let _ = DeleteObject(bitmap);
                let _ = DeleteDC(dc);
            }
            ReleaseDC(core::ptr::null_mut(), screen);
            made.then_some(Self { dc, bitmap, w, h })
        }
    }

    /// `take` for a place whose icons are about to move away: what shows `gap` px beside `r`
    /// now stands for it, the left side's pixels in its left half, the right side's in the other.
    pub fn take_beside(r: RECT, gap: i32) -> Option<Self> {
        let copy = Self::take(r)?;
        let half = copy.w / 2;
        // SAFETY: plain GDI calls on our memory DC and the screen's, which is released here.
        unsafe {
            let screen = GetDC(core::ptr::null_mut());
            for (to, w, from) in [
                (0, half, r.left - gap),
                (half, copy.w - half, r.right + gap - 1),
            ] {
                let _ = StretchBlt(
                    copy.dc, to, 0, w, copy.h, screen, from, r.top, 1, copy.h, SRCCOPY,
                );
            }
            ReleaseDC(core::ptr::null_mut(), screen);
        }
        Some(copy)
    }

    /// The mean colour (COLORREF) of the pixels `inset` px inside the left and the right
    /// edge: a field's ground between its frame and its text. None for a copy too small.
    pub fn ground(&self, inset: i32) -> Option<u32> {
        self.mean(&[inset, self.w - 1 - inset], inset)
    }

    /// The mean colour (COLORREF) of the columns `xs`, less `inset` px at the top and the
    /// bottom.
    pub fn mean(&self, xs: &[i32], inset: i32) -> Option<u32> {
        let (mut sum, mut n) = ([0u32; 3], 0u32);
        for &x in xs {
            for y in (inset..self.h - inset).step_by(2) {
                // SAFETY: a read of our memory DC.
                let c = unsafe { GetPixel(self.dc, x, y) };
                if c <= 0x00FF_FFFF {
                    let [r, g, b, _] = c.to_le_bytes();
                    sum = [
                        sum[0] + u32::from(r),
                        sum[1] + u32::from(g),
                        sum[2] + u32::from(b),
                    ];
                    n += 1;
                }
            }
        }
        let mean = |s: u32| (s / n.max(1)) as u8;
        (n > 0).then(|| u32::from_le_bytes([mean(sum[0]), mean(sum[1]), mean(sum[2]), 0]))
    }
}

/// `over` laid over `under` with the share `a` (0 ..= 1; COLORREF 0x00BBGGRR).
pub fn mix(under: u32, over: u32, a: f32) -> u32 {
    let (u, o) = (under.to_le_bytes(), over.to_le_bytes());
    let c = |i: usize| (f32::from(u[i]) + (f32::from(o[i]) - f32::from(u[i])) * a).round() as u8;
    u32::from_le_bytes([c(0), c(1), c(2), 0])
}

/// Whether `color` is a dark ground (COLORREF).
pub fn is_dark(color: u32) -> bool {
    let [r, g, b, _] = color.to_le_bytes().map(f32::from);
    0.2126 * r + 0.7152 * g + 0.0722 * b < 128.0
}

windows_core::link!("gdi32.dll" "system" fn SetPixelV(hdc: HDC, x: i32, y: i32, color: u32) -> windows_core::BOOL);

impl ScreenCopy {
    /// Draws a box over the whole copy: `fill`, a border of one pixel in `border` and corners
    /// with the radius `radius` (px), their edges smooth: outside them the screen shows. `line`:
    /// that many rows at the bottom in another colour. Returns the rows of the box, for its
    /// window's region (`window::set_window_region`).
    pub fn draw_box(
        &self,
        radius: i32,
        fill: u32,
        border: u32,
        line: Option<(i32, u32)>,
    ) -> Vec<RECT> {
        let (w, h) = (self.w, self.h);
        let r = radius.clamp(0, w.min(h) / 2);
        let part = |left: i32, top: i32, right: i32, bottom: i32| RECT {
            left,
            top,
            right,
            bottom,
        };
        let paint = |r: RECT, color: u32| {
            if r.right > r.left && r.bottom > r.top {
                // SAFETY: plain GDI calls on our memory DC; the brush is deleted after use.
                unsafe {
                    let brush = CreateSolidBrush(COLORREF(color));
                    FillRect(self.dc, &r, brush);
                    let _ = DeleteObject(HGDIOBJ(brush.0));
                }
            }
        };
        let line_top = h - line.map_or(0, |l| l.0);
        let line_color = line.map_or(fill, |l| l.1);
        paint(part(r, 0, w - r, h), border);
        paint(part(0, r, w, h - r), border);
        let inner = r.max(1);
        paint(part(inner, 1, w - inner, h - 1), fill);
        paint(part(1, inner, w - 1, h - inner), fill);
        paint(part(r, line_top, w - r, h), line_color);
        let mut rows = vec![part(0, r, w, h - r)];
        for y in 0..r {
            let mut first = r;
            for x in 0..r {
                // How far the pixel's middle is inside the round corner's edge.
                let (dx, dy) = (r as f32 - x as f32 - 0.5, r as f32 - y as f32 - 0.5);
                let inside = r as f32 - dx.hypot(dy) + 0.5;
                if inside <= 0.0 {
                    continue;
                }
                first = first.min(x);
                for (px, py) in [
                    (x, y),
                    (w - 1 - x, y),
                    (x, h - 1 - y),
                    (w - 1 - x, h - 1 - y),
                ] {
                    let (edge, ground) = match py >= line_top {
                        true => (line_color, line_color),
                        false => (border, fill),
                    };
                    // SAFETY: plain reads and writes of pixels of our memory DC.
                    unsafe {
                        let under = GetPixel(self.dc, px, py);
                        let color = mix(under, edge, inside.clamp(0.0, 1.0));
                        let color = mix(color, ground, (inside - 1.0).clamp(0.0, 1.0));
                        let _ = SetPixelV(self.dc, px, py, color);
                    }
                }
            }
            rows.push(part(first, y, w - first, y + 1));
            rows.push(part(first, h - 1 - y, w - first, h - y));
        }
        rows
    }
}

impl Drop for ScreenCopy {
    fn drop(&mut self) {
        // SAFETY: the memory DC and its bitmap are ours; deleting the DC frees the bitmap.
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap);
        }
    }
}

impl Paint {
    /// Paints `copy` at the window's top left corner.
    pub fn copy(&self, copy: &ScreenCopy) {
        // SAFETY: plain GDI call between two DCs that live.
        unsafe {
            let _ = BitBlt(self.hdc, 0, 0, copy.w, copy.h, copy.dc, 0, 0, SRCCOPY);
        }
    }
}

impl Drop for Paint {
    fn drop(&mut self) {
        // SAFETY: ends the paint begun in `begin` with the same structure; a buffered paint
        // copies its bitmap to the window first (deleting the memory DC frees the bitmap for
        // deletion).
        unsafe {
            if let Some((window, bitmap, w, h)) = self.buffer.take() {
                let _ = BitBlt(window, 0, 0, w, h, self.hdc, 0, 0, SRCCOPY);
                let _ = DeleteDC(self.hdc);
                let _ = DeleteObject(bitmap);
            }
            let _ = EndPaint(self.hwnd, &self.ps);
        }
    }
}

/// Asks for a repaint of `rect` (client pixels, background included).
pub fn invalidate_rect(hwnd: HWND, rect: RECT) {
    // SAFETY: plain FFI call; the rect outlives it.
    unsafe {
        let _ = InvalidateRect(Some(hwnd), Some(&rect), true);
    }
}

/// Asks for a repaint of the whole client area (background included).
pub fn invalidate(hwnd: HWND) {
    // SAFETY: plain FFI call.
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, true);
    }
}

/// `WM_ERASEBKGND`: fills the client area with `color` (COLORREF 0x00BBGGRR) on the device
/// context the message brings (`hdc`, its wParam).
pub fn erase_background(hwnd: HWND, hdc: usize, color: u32) {
    // SAFETY: plain GDI calls on the DC of the message being handled; the brush is deleted
    // right after use.
    unsafe {
        let mut rc = RECT::default();
        let _ = GetClientRect(hwnd, &mut rc);
        let brush = CreateSolidBrush(COLORREF(color));
        FillRect(HDC(hdc as *mut core::ffi::c_void), &rc, brush);
        let _ = DeleteObject(HGDIOBJ(brush.0));
    }
}

/// Repaints what was invalidated before this returns (`WM_PAINT` is sent, not queued).
pub fn update_now(hwnd: HWND) {
    windows_core::link!("user32.dll" "system" fn UpdateWindow(hwnd: HWND) -> windows_core::BOOL);
    // SAFETY: plain FFI call; the window's paint handler runs inside it.
    unsafe {
        let _ = UpdateWindow(hwnd);
    }
}
