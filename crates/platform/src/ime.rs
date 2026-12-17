//! The input method (IME) calls the Peek dimmer needs: a key the input method took there
//! (the first letter of a Chinese or Japanese word) is cancelled and typed again, so its
//! composition starts in the search box.

use crate::bindings::*;

windows_core::link!("imm32.dll" "system" fn ImmGetContext(hwnd: HWND) -> isize);
windows_core::link!("imm32.dll" "system" fn ImmReleaseContext(hwnd: HWND, himc: isize) -> windows_core::BOOL);
windows_core::link!("imm32.dll" "system" fn ImmNotifyIME(himc: isize, action: u32, index: u32, value: u32) -> windows_core::BOOL);
windows_core::link!("imm32.dll" "system" fn ImmGetVirtualKey(hwnd: HWND) -> u32);
windows_core::link!("imm32.dll" "system" fn ImmGetCompositionStringW(himc: isize, index: u32, buf: *mut core::ffi::c_void, len: u32) -> i32);
windows_core::link!("user32.dll" "system" fn GetMessageExtraInfo() -> isize);
windows_core::link!("imm32.dll" "system" fn ImmAssociateContextEx(hwnd: HWND, himc: isize, flags: u32) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn GetKeyboardState(state: *mut u8) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn ToUnicodeEx(vk: u32, scan: u32, state: *const u8, text: *mut u16, len: i32, flags: u32, layout: HKL) -> i32);

/// wParam of a `WM_KEYDOWN` the input method took for a composition.
pub const VK_PROCESSKEY: u32 = 0xE5;
const NI_COMPOSITIONSTR: u32 = 0x0015;
const CPS_CANCEL: u32 = 0x0004;
const GCS_COMPSTR: u32 = 0x0008;
const MAPVK_VSC_TO_VK: u32 = 1;
/// `dwExtraInfo` of the key [`type_again`] injects ("PFIM").
const TYPED_AGAIN: usize = 0x5046_494D;

/// The key behind a `WM_KEYDOWN` with [`VK_PROCESSKEY`] (`lparam` is the message's). Once
/// TranslateMessage has run, Windows answers VK_PROCESSKEY again: the scan code still says.
pub fn key_taken(hwnd: HWND, lparam: isize) -> u32 {
    // SAFETY: plain FFI calls.
    unsafe {
        let vk = ImmGetVirtualKey(hwnd);
        if vk != 0 && vk != VK_PROCESSKEY {
            return vk;
        }
        let scan = (lparam >> 16) as u32 & 0xFF;
        MapVirtualKeyExW(scan, MAPVK_VSC_TO_VK, Some(GetKeyboardLayout(0)))
    }
}

/// Whether an input method is composing a word in `hwnd` (letters typed and not yet put into
/// the text).
pub fn composing(hwnd: HWND) -> bool {
    // SAFETY: plain FFI calls; the context is released before returning.
    unsafe {
        let himc = ImmGetContext(hwnd);
        if himc == 0 {
            return false;
        }
        let open = ImmGetCompositionStringW(himc, GCS_COMPSTR, std::ptr::null_mut(), 0) > 0;
        let _ = ImmReleaseContext(hwnd, himc);
        open
    }
}

/// Takes the input method off window `hwnd` (`on` false) or gives it back. A window that
/// hands its keys to a plugin has none, as a web page has none outside a text field: letters
/// arrive as keys. Another window (an editor's popup) keeps its own.
pub fn set_enabled(hwnd: HWND, on: bool) {
    const IACE_DEFAULT: u32 = 0x0010;
    // SAFETY: a plain call on a window of this thread.
    unsafe {
        let _ = ImmAssociateContextEx(hwnd, 0, if on { IACE_DEFAULT } else { 0 });
    }
}

/// What a key makes as text with the keyboard as it stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyText {
    Text(String),
    /// A dead key: an accent that waits for its letter.
    Dead,
    None,
}

/// The text the key of a `WM_KEYDOWN` (`vk`, the message's `lparam`) makes: Shift, Caps Lock
/// and the keyboard's layout count; Ctrl does not (Ctrl+A is "a"), AltGr does. The keyboard's
/// state is left as it is (a dead key that waits still waits).
pub fn key_text(vk: u32, lparam: isize) -> KeyText {
    const VK_CTRL: [usize; 3] = [0x11, 0xA2, 0xA3];
    const VK_RMENU: usize = 0xA5;
    let mut state = [0u8; 256];
    let mut text = [0u16; 8];
    // SAFETY: the buffers are as long as the calls are told.
    let n = unsafe {
        let _ = GetKeyboardState(state.as_mut_ptr());
        if state[VK_RMENU] & 0x80 == 0 {
            VK_CTRL.iter().for_each(|k| state[*k] = 0);
        }
        let scan = ((lparam >> 16) & 0xFF) as u32;
        // Flag 4: the call does not change the keyboard's state.
        ToUnicodeEx(
            vk,
            scan,
            state.as_ptr(),
            text.as_mut_ptr(),
            8,
            4,
            GetKeyboardLayout(0),
        )
    };
    match n {
        n if n < 0 => KeyText::Dead,
        0 => KeyText::None,
        n => KeyText::Text(String::from_utf16_lossy(&text[..(n as usize).min(8)])),
    }
}

/// Drops the composition `hwnd` has open, with nothing committed. False when the window has
/// no input context or the input method refused.
pub fn cancel_composition(hwnd: HWND) -> bool {
    // SAFETY: the context is released before returning.
    unsafe {
        let himc = ImmGetContext(hwnd);
        if himc == 0 {
            return false;
        }
        let ok = ImmNotifyIME(himc, NI_COMPOSITIONSTR, CPS_CANCEL, 0).as_bool();
        let _ = ImmReleaseContext(hwnd, himc);
        ok
    }
}

/// Drops the word being composed in the window of this thread that has the keyboard, with
/// nothing committed. True when a word was being composed there.
pub fn drop_composition_in_focus() -> bool {
    // SAFETY: plain FFI calls; the context is released before returning.
    unsafe {
        let focus = GetFocus();
        if focus.0.is_null() {
            return false;
        }
        let himc = ImmGetContext(focus);
        if himc == 0 {
            return false;
        }
        let open = ImmGetCompositionStringW(himc, GCS_COMPSTR, std::ptr::null_mut(), 0) > 0;
        if open {
            let _ = ImmNotifyIME(himc, NI_COMPOSITIONSTR, CPS_CANCEL, 0);
        }
        let _ = ImmReleaseContext(focus, himc);
        open
    }
}

/// Presses and releases `vk` as if typed, marked so [`typed_again`] knows it: it reaches the
/// window that has the keyboard by the time it is read, input method included.
pub fn type_again(vk: u32, lparam: isize) {
    let scan = (lparam >> 16) as u8;
    // SAFETY: plain FFI calls injecting one key press.
    unsafe {
        keybd_event(vk as u8, scan, 0, TYPED_AGAIN);
        keybd_event(vk as u8, scan, KEYEVENTF_KEYUP as u32, TYPED_AGAIN);
    }
}

/// Whether the key message being handled is one [`type_again`] injected.
pub fn typed_again() -> bool {
    // SAFETY: plain FFI call.
    unsafe { GetMessageExtraInfo() as usize == TYPED_AGAIN }
}

// ---- A window that draws its own text (a plugin's box typed in on the fence): the input
// method's composition read by the window, its requests answered, its lists placed. After
// Microsoft's ImmPad level 3 sample (microsoft/Windows-classic-samples, MIT,
// Samples/Win7Samples/winui/input/tsf/tsfapps/immpad-level3-step3: TextInputCtrl.cpp,
// TextEditor.cpp).
windows_core::link!("imm32.dll" "system" fn ImmSetCompositionWindow(himc: isize, form: *const CompositionForm) -> windows_core::BOOL);
windows_core::link!("imm32.dll" "system" fn ImmSetCandidateWindow(himc: isize, form: *const CandidateForm) -> windows_core::BOOL);
windows_core::link!("imm32.dll" "system" fn ImmGetProperty(hkl: HKL, index: u32) -> u32);
windows_core::link!("user32.dll" "system" fn CreateCaret(hwnd: HWND, bitmap: isize, width: i32, height: i32) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn SetCaretPos(x: i32, y: i32) -> windows_core::BOOL);
windows_core::link!("user32.dll" "system" fn DestroyCaret() -> windows_core::BOOL);

#[repr(C)]
struct CompositionForm {
    style: u32,
    pos: POINT,
    area: RECT,
}

#[repr(C)]
struct CandidateForm {
    index: u32,
    style: u32,
    pos: POINT,
    area: RECT,
}

/// IMECHARPOSITION (imm.h), the lParam of IMR_QUERYCHARPOSITION.
#[repr(C)]
struct CharPosition {
    size: u32,
    char_pos: u32,
    pt: POINT,
    line_height: u32,
    document: RECT,
}

/// RECONVERTSTRING (imm.h): lengths count characters, offsets count bytes; the text follows.
#[repr(C)]
struct ReconvertString {
    size: u32,
    version: u32,
    str_len: u32,
    str_offset: u32,
    comp_len: u32,
    comp_offset: u32,
    target_len: u32,
    target_offset: u32,
}

pub const GCS_COMP_STR: u32 = 0x0008;
pub const GCS_COMP_ATTR: u32 = 0x0010;
pub const GCS_CURSOR_POS: u32 = 0x0080;
pub const GCS_RESULT_STR: u32 = 0x0800;
pub const IMR_RECONVERTSTRING: usize = 4;
pub const IMR_CONFIRMRECONVERTSTRING: usize = 5;
pub const IMR_QUERYCHARPOSITION: usize = 6;
pub const IMR_DOCUMENTFEED: usize = 7;

/// The string `index` (GCS_COMP_STR, GCS_RESULT_STR) of the composition in `hwnd`.
pub fn composition_string(hwnd: HWND, index: u32) -> Option<Vec<u16>> {
    // SAFETY: the buffer is as long as the first call said; the context is released.
    unsafe {
        let himc = ImmGetContext(hwnd);
        if himc == 0 {
            return None;
        }
        let bytes = ImmGetCompositionStringW(himc, index, std::ptr::null_mut(), 0);
        let text = (bytes >= 0).then(|| {
            let mut buf = vec![0u16; bytes as usize / 2];
            let got = ImmGetCompositionStringW(himc, index, buf.as_mut_ptr().cast(), bytes as u32);
            buf.truncate((got.max(0) as usize / 2).min(buf.len()));
            buf
        });
        let _ = ImmReleaseContext(hwnd, himc);
        text
    }
}

/// The caret's place inside the composition string (UTF-16 units) and the attribute of each
/// unit (0 input, 1 target converted, 2 converted, 3 target not converted).
pub fn composition_marks(hwnd: HWND) -> (usize, Vec<u8>) {
    // SAFETY: the buffer is as long as the first call said; the context is released.
    unsafe {
        let himc = ImmGetContext(hwnd);
        if himc == 0 {
            return (0, Vec::new());
        }
        let cursor = ImmGetCompositionStringW(himc, GCS_CURSOR_POS, std::ptr::null_mut(), 0);
        let bytes = ImmGetCompositionStringW(himc, GCS_COMP_ATTR, std::ptr::null_mut(), 0);
        let mut attrs = vec![0u8; bytes.max(0) as usize];
        if bytes > 0 {
            let _ = ImmGetCompositionStringW(
                himc,
                GCS_COMP_ATTR,
                attrs.as_mut_ptr().cast(),
                bytes as u32,
            );
        }
        let _ = ImmReleaseContext(hwnd, himc);
        ((cursor.max(0) as usize) & 0xFFFF, attrs)
    }
}

/// Tells the input method where the caret of `hwnd` stands (client px) and which rectangle
/// its candidate list `index` must keep free (the composition's line). Returns what the two
/// calls answered (the candidate window's, the composition window's). ImmPad SetCandidateForm,
/// SetCompositionForm.
pub fn place_at_caret(
    hwnd: HWND,
    index: u32,
    caret: (i32, i32, i32),
    keep_free: RECT,
) -> (bool, bool) {
    const CFS_POINT: u32 = 0x0002;
    const CFS_EXCLUDE: u32 = 0x0080;
    let (x, y, height) = caret;
    // SAFETY: plain calls with structures that outlive them; the context is released.
    unsafe {
        let himc = ImmGetContext(hwnd);
        if himc == 0 {
            return (false, false);
        }
        let candidate = CandidateForm {
            index,
            style: CFS_EXCLUDE,
            pos: POINT { x, y: y + height },
            area: keep_free,
        };
        let composition = CompositionForm {
            style: CFS_POINT,
            pos: POINT { x, y },
            area: keep_free,
        };
        let a = ImmSetCandidateWindow(himc, &candidate).as_bool();
        let b = ImmSetCompositionWindow(himc, &composition).as_bool();
        let _ = ImmReleaseContext(hwnd, himc);
        (a, b)
    }
}

/// IMR_QUERYCHARPOSITION: the place in the composition string the input method asks about.
/// None when the structure is not one.
pub fn asked_char(lparam: isize) -> Option<u32> {
    let p = lparam as *const CharPosition;
    // SAFETY: Windows hands a structure of the size it says.
    unsafe {
        (!p.is_null() && (*p).size as usize >= size_of::<CharPosition>()).then(|| (*p).char_pos)
    }
}

/// The answer to IMR_QUERYCHARPOSITION: the character's top left corner and the box, both in
/// screen px, and the line's height. ImmPad QueryCharPosition.
pub fn answer_char(lparam: isize, at: POINT, line_height: u32, document: RECT) {
    let p = lparam as *mut CharPosition;
    // SAFETY: checked by `asked_char` before.
    unsafe {
        (*p).pt = at;
        (*p).line_height = line_height;
        (*p).document = document;
    }
}

/// The answer to IMR_DOCUMENTFEED and IMR_RECONVERTSTRING: `text` with the part that is (or
/// is to become) the composition, `from` for `len` units. Returns the bytes needed, or 0
/// when the buffer is too small; with no buffer (lParam 0) only the size. ImmPad
/// OnDocumentFeed, OnReconvertString.
pub fn answer_reconvert(lparam: isize, text: &[u16], from: usize, len: usize) -> isize {
    let head = size_of::<ReconvertString>();
    let size = head + text.len() * 2;
    let p = lparam as *mut ReconvertString;
    if p.is_null() {
        return size as isize;
    }
    // SAFETY: the buffer is `(*p).size` bytes long, checked against what is written.
    unsafe {
        if ((*p).size as usize) < size {
            return 0;
        }
        (*p).version = 0;
        (*p).str_len = text.len() as u32;
        (*p).str_offset = head as u32;
        (*p).comp_len = len as u32;
        (*p).comp_offset = (from * 2) as u32;
        (*p).target_len = len as u32;
        (*p).target_offset = (from * 2) as u32;
        std::ptr::copy_nonoverlapping(
            text.as_ptr(),
            (p as *mut u8).add(head).cast::<u16>(),
            text.len(),
        );
    }
    size as isize
}

/// IMR_CONFIRMRECONVERTSTRING: the part the input method settled on, as (first unit, units)
/// inside the text that was handed to it.
pub fn confirmed_reconvert(lparam: isize) -> Option<(usize, usize)> {
    let p = lparam as *const ReconvertString;
    // SAFETY: Windows hands the structure back that `answer_reconvert` filled.
    unsafe { (!p.is_null()).then(|| ((*p).comp_offset as usize / 2, (*p).comp_len as usize)) }
}

/// What the keyboard layout of this thread says of its input method: IGP_PROPERTY (bit
/// 0x0001 0000 is IME_PROP_AT_CARET, 0x0002 0000 IME_PROP_SPECIAL_UI) and the layout's number.
pub fn layout_property() -> (u32, usize) {
    const IGP_PROPERTY: u32 = 4;
    // SAFETY: plain FFI calls.
    unsafe {
        let hkl = GetKeyboardLayout(0);
        (ImmGetProperty(hkl, IGP_PROPERTY), hkl.0 as usize)
    }
}

/// The text service that is active for the keyboard: its class id and its profile's id (all
/// zero for a plain keyboard layout), by ITfInputProcessorProfileMgr::GetActiveProfile.
pub fn active_profile() -> Option<(windows_core::GUID, windows_core::GUID, u16)> {
    use windows_core::{GUID, HRESULT, Interface};
    const PROFILES: GUID = GUID::from_u128(0x33c53a50_f456_4884_b049_85fd643ecfed);
    const MANAGER: GUID = GUID::from_u128(0x71c6e74c_0f28_11d8_a82a_00065b84435c);
    const KEYBOARD: GUID = GUID::from_u128(0x34745c63_b2f0_4784_8b67_5e12c8701a31);
    // TF_INPUTPROCESSORPROFILE (msctf.h).
    #[repr(C)]
    struct Profile {
        kind: u32,
        langid: u16,
        clsid: GUID,
        profile: GUID,
        category: GUID,
        substitute: HKL,
        caps: u32,
        hkl: HKL,
        flags: u32,
    }
    type Get =
        unsafe extern "system" fn(*mut core::ffi::c_void, *const GUID, *mut Profile) -> HRESULT;
    windows_core::link!("ole32.dll" "system" fn CoCreateInstance(class: *const GUID, outer: *mut core::ffi::c_void, context: u32, iid: *const GUID, out: *mut *mut core::ffi::c_void) -> HRESULT);
    let mut manager = core::ptr::null_mut();
    // SAFETY: a COM object made here; GetActiveProfile is the eleventh entry of its table
    // (IUnknown's three, then seven methods before it); released when `held` goes.
    unsafe {
        if CoCreateInstance(&PROFILES, core::ptr::null_mut(), 1, &MANAGER, &mut manager).is_err() {
            return None;
        }
        let held = windows_core::IUnknown::from_raw(manager);
        let table = *(manager as *const *const Get);
        let mut p: Profile = core::mem::zeroed();
        (*table.add(10))(held.as_raw(), &KEYBOARD, &mut p)
            .ok()
            .ok()?;
        Some((p.clsid, p.profile, p.langid))
    }
}

thread_local! {
    /// The window whose system caret this thread made, and the caret's height.
    static CARET: std::cell::Cell<(isize, i32)> = const { std::cell::Cell::new((0, 0)) };
}

/// The system caret of `hwnd` at client px (`x`, `y`), `height` tall. It is never shown:
/// Magnifier and input methods read its place (PadWrite UpdateSystemCaret).
pub fn system_caret(hwnd: HWND, x: i32, y: i32, height: i32) {
    // SAFETY: plain FFI calls on a window of this thread.
    unsafe {
        if CARET.get() != (hwnd.0 as isize, height) && CreateCaret(hwnd, 0, 1, height).as_bool() {
            CARET.set((hwnd.0 as isize, height));
        }
        let _ = SetCaretPos(x, y);
    }
}

/// Takes the system caret away when it is the one this thread made for `hwnd` (a caret of
/// another window, a name box's, is left alone).
pub fn drop_system_caret(hwnd: HWND) {
    if CARET.get().0 == hwnd.0 as isize {
        CARET.set((0, 0));
        // SAFETY: plain FFI call; the caret is this thread's own.
        unsafe {
            let _ = DestroyCaret();
        }
    }
}

/// Asks the input method to end the composition in `hwnd`: `commit` puts what is composed
/// into the text. True when it took the request, which is not yet the result string.
pub fn end_composition(hwnd: HWND, commit: bool) -> bool {
    const CPS_COMPLETE: u32 = 0x0001;
    // SAFETY: the context is released before returning.
    unsafe {
        let himc = ImmGetContext(hwnd);
        if himc == 0 {
            return false;
        }
        let how = if commit { CPS_COMPLETE } else { CPS_CANCEL };
        let ok = ImmNotifyIME(himc, NI_COMPOSITIONSTR, how, 0).as_bool();
        let _ = ImmReleaseContext(hwnd, himc);
        ok
    }
}

/// Whether `hwnd` has the keyboard focus of this thread, and whether it is the foreground
/// window.
pub fn focus_state(hwnd: HWND) -> (bool, bool) {
    // SAFETY: plain FFI calls.
    unsafe { (GetFocus() == hwnd, GetForegroundWindow() == hwnd) }
}
