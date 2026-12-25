//! Where the keyboard focus and the text caret are on screen, for plugins (`pf.focus`,
//! `pf.caret`): the focus window and the caret Windows keeps for the foreground thread
//! (`GetGUIThreadInfo`), and through MSAA (oleacc) the caret object and the focused element of
//! that window. A classic Win32 control has the system caret; Chromium, Edge and Electron serve
//! the MSAA caret for magnifiers. Only where MSAA's focus has no size (in Chromium it stops at the
//! document) UI Automation is asked for the focused element.
//!
//! A control that has neither caret (File Explorer's address and search boxes, Windows Terminal,
//! XAML and WinUI text boxes, Word) still tells where its insertion point is through the UI
//! Automation text patterns, as the Windows Magnifier and Narrator read it. When the system caret
//! and MSAA's give none, the focused element is asked for it: the caret range of its
//! TextPattern2, else the end of the selection of its TextPattern.
//!
//! Every UI Automation call is in [`uia`], on interfaces written out by their vtable slots: a
//! dozen calls, no generated bindings.
//!
//! A [`Reader`] lives on one worker thread with COM initialized ([`crate::com::MtaGuard`], made
//! before the reader so that it outlives it): MSAA and UI Automation ask the focused program, and
//! one that does not answer must not hold up the UI thread.

use crate::bindings::*;

/// A rectangle in screen pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl ScreenRect {
    fn from_rect(r: RECT) -> Option<Self> {
        (r.right > r.left || r.bottom > r.top).then_some(Self {
            x: r.left,
            y: r.top,
            width: r.right - r.left,
            height: r.bottom - r.top,
        })
    }
}

/// What [`Reader::read`] found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    /// The focused element and the caret of the window in front (each None when it has none).
    Seen {
        focus: Option<ScreenRect>,
        caret: Option<ScreenRect>,
        /// Where each came from, for the log: `gui`, `msaa`, `uia`, `window` or `none`.
        focus_by: &'static str,
        caret_by: &'static str,
    },
    /// The window in front is one of this process's: what was seen before still holds.
    Own,
    /// No window in front, or one that does not answer (hung): nothing is asked of it.
    Unknown,
}

/// How often the focused element is looked up again while the window and the caret stay as they
/// were (a Tab onto a button moves the focus without a caret). Each lookup asks the program in
/// front (MSAA, maybe UI Automation) and makes it answer: measured in Edge on ec2-4 at 10 a
/// second, 2 to 3 % of a core in Edge and as much in PecoFence.
const FOCUS_AGAIN: std::time::Duration = std::time::Duration::from_millis(500);

/// What the focused element was last looked up for (window, caret), when, and what was found.
type FocusSeen = (
    isize,
    Option<ScreenRect>,
    std::time::Instant,
    Option<ScreenRect>,
    &'static str,
);

/// How long after the text pattern's caret last moved it is asked at every read. A caret that
/// rests is asked every [`FOCUS_AGAIN`], and at the next read after a key or the mouse was used:
/// each ask makes the program in front answer (Explorer's address box, ec2-14, 10 asks a second
/// with nothing typed: about 3 % of a core in Explorer).
const TEXT_CARET_LIVELY: std::time::Duration = std::time::Duration::from_secs(1);

/// The last answer of a window's text pattern.
#[derive(Clone, Copy)]
struct TextSeen {
    window: isize,
    asked: std::time::Instant,
    caret: Option<ScreenRect>,
    /// When `caret` last became another one.
    moved: std::time::Instant,
    /// Windows' time of the last key or mouse input when it was asked.
    input: u32,
}

impl TextSeen {
    /// Whether the text pattern is asked again `now`, with Windows' last input at `input`.
    /// Without a caret (a button, a list: nothing to find) only every [`FOCUS_AGAIN`]; with one
    /// also while it moves and when the user did something since the last ask.
    fn stale(&self, now: std::time::Instant, input: u32) -> bool {
        now.duration_since(self.asked) >= FOCUS_AGAIN
            || (self.caret.is_some()
                && (input != self.input || now.duration_since(self.moved) < TEXT_CARET_LIVELY))
    }
}

/// Reads the focus and the caret on one thread; holds that thread's UI Automation object (made
/// the first time MSAA's focus has no size or the caret has no other source), the last focus
/// found and the last answer of a text pattern.
#[derive(Default)]
pub struct Reader {
    automation: Option<uia::Com>,
    last: Option<FocusSeen>,
    text: Option<TextSeen>,
    /// The log has the line that says a text pattern answered.
    text_logged: bool,
}

impl Reader {
    /// The focus and the caret of the foreground thread, asked of the window in front now.
    pub fn read(&mut self) -> Reading {
        read(self)
    }

    /// The caret of the focused element's text pattern, for a window whose system caret and MSAA
    /// caret say none: asked when the last answer is [`TextSeen::stale`], else that answer.
    fn text_caret(&mut self, window: HWND) -> Option<ScreenRect> {
        let key = window.0 as isize;
        let now = std::time::Instant::now();
        let input = last_input();
        let before = self.text.filter(|seen| seen.window == key);
        if let Some(seen) = before
            && !seen.stale(now, input)
        {
            return seen.caret;
        }
        let caret = uia::text_caret(&mut self.automation);
        if caret.is_some() && !self.text_logged {
            self.text_logged = true;
            tracing::info!(
                "focus: the caret comes from a UI Automation text pattern (no system caret, no MSAA caret)"
            );
        }
        self.text = Some(TextSeen {
            window: key,
            asked: now,
            caret,
            moved: before
                .filter(|seen| seen.caret == caret)
                .map_or(now, |seen| seen.moved),
            input,
        });
        caret
    }

    /// The focused element (and where it came from), looked up again when the window or the
    /// caret changed or [`FOCUS_AGAIN`] after the last time: MSAA's, else UI Automation's when
    /// MSAA's has no size, else the window's own rectangle.
    fn focus(
        &mut self,
        window: HWND,
        caret: Option<ScreenRect>,
    ) -> (Option<ScreenRect>, &'static str) {
        if let Some((w, c, at, focus, by)) = self.last
            && w == window.0 as isize
            && c == caret
            && at.elapsed() < FOCUS_AGAIN
        {
            return (focus, by);
        }
        let (focus, by) = match msaa_focus(window) {
            Some(r) => (Some(r), "msaa"),
            None => match uia::focused(&mut self.automation) {
                Some(r) => (Some(r), "uia"),
                None => (
                    ScreenRect::from_rect(crate::window::window_rect(window)),
                    "window",
                ),
            },
        };
        let now = std::time::Instant::now();
        self.last = Some((window.0 as isize, caret, now, focus, by));
        (focus, by)
    }
}

fn read(reader: &mut Reader) -> Reading {
    let mut info = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` is a live GUITHREADINFO with its size set; thread 0 is the foreground one.
    if !unsafe { GetGUIThreadInfo(0, &mut info) }.as_bool() {
        return Reading::Unknown;
    }
    let window = if info.hwndFocus.0.is_null() {
        info.hwndActive
    } else {
        info.hwndFocus
    };
    if window.0.is_null() {
        return Reading::Unknown;
    }
    // One of ours by its top-level window: the settings page's focus is in WebView2's child
    // window, whose process is the browser's.
    let top = crate::desktop::root_ancestor(window);
    let ours = |h: HWND| !h.0.is_null() && crate::desktop::window_pid(h) == std::process::id();
    if ours(window) || ours(top) || ours(info.hwndActive) {
        return Reading::Own;
    }
    // SAFETY: plain FFI call on a window handle (a stale one gives false).
    if unsafe { IsHungAppWindow(top) }.as_bool() {
        return Reading::Unknown;
    }
    let (caret, caret_by) = match system_caret(&info) {
        Some(r) => (Some(r), "gui"),
        None => match msaa_caret(window) {
            Some(r) => (Some(r), "msaa"),
            None => match reader.text_caret(window) {
                Some(r) => (Some(r), "uia"),
                None => (None, "none"),
            },
        },
    };
    let (focus, focus_by) = reader.focus(window, caret);
    Reading::Seen {
        focus,
        caret,
        focus_by,
        caret_by,
    }
}

/// Windows' tick count at the last key or mouse input of this session (0 when it does not say).
fn last_input() -> u32 {
    #[repr(C)]
    struct LastInput {
        size: u32,
        time: u32,
    }
    windows_core::link!("user32.dll" "system" fn GetLastInputInfo(info : *mut LastInput) -> windows_core::BOOL);
    let mut info = LastInput { size: 8, time: 0 };
    // SAFETY: out-pointer to a local LASTINPUTINFO with its size set.
    if unsafe { GetLastInputInfo(&mut info) }.as_bool() {
        info.time
    } else {
        0
    }
}

/// The caret Windows keeps for the thread (`rcCaret`, in its window's client coordinates).
fn system_caret(info: &GUITHREADINFO) -> Option<ScreenRect> {
    let r = info.rcCaret;
    if info.hwndCaret.0.is_null() || r.bottom <= r.top {
        return None;
    }
    let mut corners = [
        POINT {
            x: r.left,
            y: r.top,
        },
        POINT {
            x: r.right,
            y: r.bottom,
        },
    ];
    for p in &mut corners {
        // SAFETY: out-pointer to a local POINT; a stale window leaves it false.
        if !unsafe { ClientToScreen(info.hwndCaret, p) }.as_bool() {
            return None;
        }
    }
    ScreenRect::from_rect(RECT {
        left: corners[0].x,
        top: corners[0].y,
        right: corners[1].x,
        bottom: corners[1].y,
    })
}

fn child(id: i32) -> VARIANT {
    let mut v = VARIANT::default();
    // SAFETY: writing the tag and the matching union member of a zeroed VARIANT.
    unsafe {
        let inner = &mut *v.Anonymous.Anonymous;
        inner.vt = VARTYPE(VT_I4 as u16);
        inner.Anonymous.lVal = id;
    }
    v
}

fn location(acc: &IAccessible, id: i32) -> Option<ScreenRect> {
    let (mut x, mut y, mut w, mut h) = (0, 0, 0, 0);
    // SAFETY: out-pointers to locals; the VARIANT is a VT_I4 child id.
    unsafe { acc.accLocation(&mut x, &mut y, &mut w, &mut h, &child(id)) }
        .ok()
        .ok()?;
    (w > 0 || h > 0).then_some(ScreenRect {
        x,
        y,
        width: w,
        height: h,
    })
}

/// Where child `id` (from 1) of the control `window` is on screen, by MSAA.
pub(crate) fn child_location(window: HWND, id: i32) -> Option<ScreenRect> {
    // SAFETY: plain FFI call; it asks the window's program (WM_GETOBJECT).
    let acc: IAccessible =
        unsafe { AccessibleObjectFromWindow(window, OBJID_CLIENT as u32) }.ok()?;
    location(&acc, id)
}

/// The MSAA caret object of the focus window (what Chromium keeps for magnifiers).
fn msaa_caret(window: HWND) -> Option<ScreenRect> {
    // SAFETY: plain FFI call; it asks the window's program (WM_GETOBJECT).
    let acc: IAccessible =
        unsafe { AccessibleObjectFromWindow(window, OBJID_CARET as u32) }.ok()?;
    // Chromium leaves its caret where the last text box had it, 0 wide, once the focus is on a
    // button: a caret that is not drawn is none.
    location(&acc, CHILDID_SELF).filter(|r| r.width > 0 && r.height > 0)
}

/// The focused element of the focus window: MSAA's focus, followed down through the objects
/// that hold it (at most 12 levels).
fn msaa_focus(window: HWND) -> Option<ScreenRect> {
    // SAFETY: plain FFI call; it asks the window's program (WM_GETOBJECT).
    let mut acc: IAccessible =
        unsafe { AccessibleObjectFromWindow(window, OBJID_CLIENT as u32) }.ok()?;
    for depth in 0..12 {
        // SAFETY: a live IAccessible; the VARIANT is ours to clear.
        let Ok(mut v) = (unsafe { acc.accFocus() }) else {
            return None;
        };
        // SAFETY: reading the tag, then the member it names.
        let (vt, next, id) = unsafe {
            let inner = &*v.Anonymous.Anonymous;
            let next = if inner.vt == VARTYPE(VT_DISPATCH as u16) {
                (*inner.Anonymous.pdispVal)
                    .as_ref()
                    .and_then(|d| windows_core::Interface::cast::<IAccessible>(d).ok())
            } else {
                None
            };
            (inner.vt.0, next, inner.Anonymous.lVal)
        };
        // SAFETY: the VARIANT came from accFocus; clearing releases its object.
        unsafe {
            let _ = VariantClear(&mut v as *mut VARIANT as *mut VARIANTARG);
        }
        match (vt, next) {
            (t, _) if t == VT_I4 as u16 => return location(&acc, id),
            (_, Some(next)) => acc = next,
            // Nothing below holds the focus: the object reached is the focused one (none at all
            // at the top: the window's own rectangle stands in).
            _ if depth > 0 => return location(&acc, CHILDID_SELF),
            _ => return None,
        }
    }
    location(&acc, CHILDID_SELF)
}

/// UI Automation, on the interfaces written out by their vtable slots (from UIAutomationClient.h),
/// no generated bindings: the focused element's rectangle, for a window whose MSAA focus has no
/// size, and the caret of its text pattern, for a control without a system caret and an MSAA
/// caret, from the most exact source down: the caret range of a TextPattern2, then the end of the
/// selection of a TextPattern (where the caret is when the selection was made forward, and the
/// insertion point itself when it is empty). The automation object is made once a [`Reader`]
/// needs it and released with it.
mod uia {
    use super::*;
    use core::ffi::c_void;
    use core::ptr::null_mut;
    use windows_core::{GUID, HRESULT};

    const CLSID_CUIAUTOMATION: GUID = GUID::from_u128(0xff48dba4_60ef_4201_aa87_54103eef594e);
    const IID_IUIAUTOMATION: GUID = GUID::from_u128(0x30cbe57d_d9d0_452a_ab13_7ac5ac4825ee);
    const IID_TEXT_PATTERN: GUID = GUID::from_u128(0x32eba289_3583_42c9_9c59_3b6d9a1e9b6a);
    const IID_TEXT_PATTERN2: GUID = GUID::from_u128(0x506a921a_fcc9_409f_b23b_37eb74106872);
    // The vtable slots used. IUnknown:
    const RELEASE: usize = 2;
    // IUIAutomation:
    const GET_FOCUSED_ELEMENT: usize = 8;
    // IUIAutomationElement:
    const GET_CURRENT_PATTERN_AS: usize = 14;
    const CURRENT_BOUNDING_RECTANGLE: usize = 43;
    // IUIAutomationTextPattern, and IUIAutomationTextPattern2 after its nine slots:
    const GET_SELECTION: usize = 5;
    const GET_CARET_RANGE: usize = 10;
    // IUIAutomationTextRange:
    const CLONE: usize = 3;
    const EXPAND_TO_ENCLOSING_UNIT: usize = 6;
    const GET_BOUNDING_RECTANGLES: usize = 10;
    const MOVE_ENDPOINT_BY_UNIT: usize = 14;
    // IUIAutomationTextRangeArray:
    const LENGTH: usize = 3;
    const GET_ELEMENT: usize = 4;
    /// `UIA_TextPatternId` and `UIA_TextPattern2Id`.
    const TEXT_PATTERN: i32 = 10014;
    const TEXT_PATTERN2: i32 = 10024;
    /// `TextPatternRangeEndpoint_Start` and `TextUnit_Character`.
    const RANGE_START: i32 = 0;
    const TEXT_UNIT_CHARACTER: i32 = 0;

    windows_core::link!("ole32.dll" "system" fn CoCreateInstance(rclsid : *const GUID, outer : *mut c_void, context : u32, riid : *const GUID, ppv : *mut *mut c_void) -> HRESULT);
    windows_core::link!("oleaut32.dll" "system" fn SafeArrayGetLBound(array : *mut c_void, dimension : u32, bound : *mut i32) -> HRESULT);
    windows_core::link!("oleaut32.dll" "system" fn SafeArrayGetUBound(array : *mut c_void, dimension : u32, bound : *mut i32) -> HRESULT);
    windows_core::link!("oleaut32.dll" "system" fn SafeArrayAccessData(array : *mut c_void, data : *mut *mut c_void) -> HRESULT);
    windows_core::link!("oleaut32.dll" "system" fn SafeArrayUnaccessData(array : *mut c_void) -> HRESULT);
    windows_core::link!("oleaut32.dll" "system" fn SafeArrayDestroy(array : *mut c_void) -> HRESULT);

    /// A COM object this module holds one reference to.
    pub(super) struct Com(*mut c_void);

    /// Slot `i` of `this`'s vtable.
    ///
    /// # Safety
    /// `this` is a live COM object whose vtable has more than `i` slots.
    unsafe fn slot(this: *mut c_void, i: usize) -> *const c_void {
        // SAFETY: a COM object starts with a pointer to its vtable of function pointers.
        unsafe { *(*(this as *const *const *const c_void)).add(i) }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            // SAFETY: `self.0` is a live object we hold one reference to; Release takes it.
            unsafe {
                let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                    core::mem::transmute(slot(self.0, RELEASE));
                release(self.0);
            }
        }
    }

    impl Com {
        /// The object a call gave through its out-pointer, when the call succeeded with one.
        fn from_out(hr: HRESULT, out: *mut c_void) -> Option<Self> {
            // Made only when there is an object: a `Com` of a null pointer would be released.
            (hr.is_ok() && !out.is_null()).then(|| Self(out))
        }

        /// The object slot `i` gives: a method whose only argument is that object's out-pointer.
        ///
        /// # Safety
        /// Slot `i` of this object's interface is such a method.
        unsafe fn object(&self, i: usize) -> Option<Self> {
            let mut out = null_mut();
            // SAFETY: the caller's.
            let hr = unsafe {
                let get: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT =
                    core::mem::transmute(slot(self.0, i));
                get(self.0, &mut out)
            };
            Self::from_out(hr, out)
        }
    }

    /// The element that has the keyboard focus; `automation` is made on the first call.
    fn focused_element(automation: &mut Option<Com>) -> Option<Com> {
        if automation.is_none() {
            let mut made = null_mut();
            // SAFETY: out-pointer to a local; an in-process server, as UI Automation's client is.
            let hr = unsafe {
                CoCreateInstance(
                    &CLSID_CUIAUTOMATION,
                    null_mut(),
                    CLSCTX_INPROC_SERVER,
                    &IID_IUIAUTOMATION,
                    &mut made,
                )
            };
            if hr.is_err() || made.is_null() {
                tracing::debug!(%hr, "focus: no UI Automation object");
                return None;
            }
            *automation = Some(Com(made));
        }
        // SAFETY: a live IUIAutomation; slot 8 is GetFocusedElement(**element).
        unsafe { automation.as_ref()?.object(GET_FOCUSED_ELEMENT) }
    }

    /// The bounding rectangle of the element that has the keyboard focus, in screen pixels.
    pub(super) fn focused(automation: &mut Option<Com>) -> Option<ScreenRect> {
        if automation.is_none() {
            tracing::info!(
                "focus: UI Automation asked for the focused element (MSAA's had no size)"
            );
        }
        let element = focused_element(automation)?;
        let mut r = RECT::default();
        // SAFETY: a live IUIAutomationElement; slot 43 is get_CurrentBoundingRectangle(*RECT).
        let hr = unsafe {
            let rect: unsafe extern "system" fn(*mut c_void, *mut RECT) -> HRESULT =
                core::mem::transmute(slot(element.0, CURRENT_BOUNDING_RECTANGLE));
            rect(element.0, &mut r)
        };
        if hr.is_err() {
            return None;
        }
        ScreenRect::from_rect(r).filter(|s| s.width > 0 && s.height > 0)
    }

    /// A rectangle in screen pixels: `[left, top, right, bottom]`.
    type Edges = [i32; 4];

    /// The insertion point of the focused element's text pattern, a thin rectangle.
    pub(super) fn text_caret(automation: &mut Option<Com>) -> Option<ScreenRect> {
        let element = focused_element(automation)?;
        let e = caret2(&element).or_else(|| selection_end(&element))?;
        // A caret that is drawn has a height, and a width of at least one pixel, as the system
        // caret's and MSAA's have: the range's edge has none.
        ScreenRect::from_rect(RECT {
            left: e[0],
            top: e[1],
            right: e[2].max(e[0] + 1),
            bottom: e[3],
        })
        .filter(|r| r.height > 0)
    }

    /// The pattern `id` of `element` as the interface `iid`, when the element has it.
    fn pattern(element: &Com, id: i32, iid: &GUID) -> Option<Com> {
        let mut out = null_mut();
        // SAFETY: a live IUIAutomationElement; slot 14 is GetCurrentPatternAs(id, riid, **object).
        let hr = unsafe {
            let get: unsafe extern "system" fn(
                *mut c_void,
                i32,
                *const GUID,
                *mut *mut c_void,
            ) -> HRESULT = core::mem::transmute(slot(element.0, GET_CURRENT_PATTERN_AS));
            get(element.0, id, iid, &mut out)
        };
        Com::from_out(hr, out)
    }

    /// The caret range of a TextPattern2, when the control has the keyboard focus.
    fn caret2(element: &Com) -> Option<Edges> {
        let pattern = pattern(element, TEXT_PATTERN2, &IID_TEXT_PATTERN2)?;
        let (mut active, mut range) = (0, null_mut());
        // SAFETY: a live IUIAutomationTextPattern2; slot 10 is GetCaretRange(*BOOL, **range).
        let hr = unsafe {
            let get: unsafe extern "system" fn(*mut c_void, *mut i32, *mut *mut c_void) -> HRESULT =
                core::mem::transmute(slot(pattern.0, GET_CARET_RANGE));
            get(pattern.0, &mut active, &mut range)
        };
        let range = Com::from_out(hr, range)?;
        (active != 0).then(|| range_end(&range)).flatten()
    }

    /// The end of the selection of a TextPattern.
    fn selection_end(element: &Com) -> Option<Edges> {
        let pattern = pattern(element, TEXT_PATTERN, &IID_TEXT_PATTERN)?;
        // SAFETY: a live IUIAutomationTextPattern; slot 5 is GetSelection(**ranges).
        let selection = unsafe { pattern.object(GET_SELECTION) }?;
        let (mut count, mut first) = (0, null_mut());
        // SAFETY: a live IUIAutomationTextRangeArray; slot 3 is get_Length(*i32), slot 4 is
        // GetElement(index, **range).
        let hr = unsafe {
            let length: unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT =
                core::mem::transmute(slot(selection.0, LENGTH));
            if length(selection.0, &mut count).is_err() || count < 1 {
                return None;
            }
            let get: unsafe extern "system" fn(*mut c_void, i32, *mut *mut c_void) -> HRESULT =
                core::mem::transmute(slot(selection.0, GET_ELEMENT));
            get(selection.0, 0, &mut first)
        };
        range_end(&Com::from_out(hr, first)?)
    }

    /// A rectangle with an area or at least a place: an empty one at 0,0 is "nowhere".
    fn usable(r: Edges) -> Option<Edges> {
        (r[2] >= r[0] && r[3] >= r[1] && (r[2] > r[0] || r[3] > r[1] || r[0] != 0 || r[1] != 0))
            .then_some(r)
    }

    /// A thin rectangle at the end of the text range `range`: the right edge of the last
    /// rectangle it covers (a selection of several words or lines ends where the caret is, not
    /// in its middle). A range with none (the insertion point between two characters) takes the
    /// left edge of the character after it, or at the end of the text, where typing goes, the
    /// right edge of the one before.
    fn range_end(range: &Com) -> Option<Edges> {
        if let Some(last) = rects_of(range).last() {
            return usable([last[2], last[1], last[2], last[3]]);
        }
        // The character after the insertion point (on a copy: the range stays as it is).
        // SAFETY: a live IUIAutomationTextRange; slot 3 is Clone(**range).
        if let Some(after) = unsafe { range.object(CLONE) } {
            // SAFETY: the copy is a live text range; slot 6 is ExpandToEnclosingUnit(unit).
            unsafe {
                let expand: unsafe extern "system" fn(*mut c_void, i32) -> HRESULT =
                    core::mem::transmute(slot(after.0, EXPAND_TO_ENCLOSING_UNIT));
                let _ = expand(after.0, TEXT_UNIT_CHARACTER);
            }
            if let Some(first) = rects_of(&after).first() {
                return usable([first[0], first[1], first[0], first[3]]);
            }
        }
        // None: the end of the text. The character before it ends where the caret is.
        // SAFETY: as above.
        let before = unsafe { range.object(CLONE) }?;
        let mut moved = 0;
        // SAFETY: a live text range; slot 14 is MoveEndpointByUnit(endpoint, unit, count, *moved).
        let hr = unsafe {
            let step: unsafe extern "system" fn(*mut c_void, i32, i32, i32, *mut i32) -> HRESULT =
                core::mem::transmute(slot(before.0, MOVE_ENDPOINT_BY_UNIT));
            step(before.0, RANGE_START, TEXT_UNIT_CHARACTER, -1, &mut moved)
        };
        if hr.is_err() {
            return None;
        }
        let last = *rects_of(&before).last()?;
        usable([last[2], last[1], last[2], last[3]])
    }

    /// The rectangles of the text range `range`, one per line (a SAFEARRAY of doubles: left,
    /// top, width, height, ...).
    fn rects_of(range: &Com) -> Vec<Edges> {
        let mut out = Vec::new();
        let mut array = null_mut();
        // SAFETY: a live IUIAutomationTextRange; slot 10 is GetBoundingRectangles(**SAFEARRAY).
        // The array is the range's to give; it is read between a lock and an unlock, and
        // destroyed once, as the caller owns it.
        unsafe {
            let get: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT =
                core::mem::transmute(slot(range.0, GET_BOUNDING_RECTANGLES));
            if get(range.0, &mut array).is_err() || array.is_null() {
                return out;
            }
            let (mut low, mut high) = (0, -1);
            let mut data = null_mut();
            if SafeArrayGetLBound(array, 1, &mut low).is_ok()
                && SafeArrayGetUBound(array, 1, &mut high).is_ok()
                && high >= low
                && SafeArrayAccessData(array, &mut data).is_ok()
            {
                let count = (high - low + 1) as usize;
                let values = std::slice::from_raw_parts(data as *const f64, count);
                out.extend(values.as_chunks::<4>().0.iter().filter_map(|q| {
                    usable([
                        q[0].floor() as i32,
                        q[1].floor() as i32,
                        (q[0] + q[2]).ceil() as i32,
                        (q[1] + q[3]).ceil() as i32,
                    ])
                }));
                let _ = SafeArrayUnaccessData(array);
            }
            let _ = SafeArrayDestroy(array);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// The text pattern is asked again every half second at rest, at every read for a second
    /// after its caret moved, and at the next read after a key or the mouse; where it gave no
    /// caret, every half second whatever the user does.
    #[test]
    fn a_resting_text_caret_is_asked_twice_a_second_and_a_moving_one_at_every_read() {
        let t0 = Instant::now();
        let caret = Some(ScreenRect {
            x: 10,
            y: 20,
            width: 1,
            height: 16,
        });
        let seen = |caret, moved_ago: u64| TextSeen {
            window: 1,
            asked: t0,
            caret,
            moved: t0 - Duration::from_millis(moved_ago),
            input: 700,
        };
        let later = |ms| t0 + Duration::from_millis(ms);
        // At rest: the last answer holds for half a second.
        assert!(!seen(caret, 5000).stale(later(100), 700));
        assert!(!seen(caret, 5000).stale(later(499), 700));
        assert!(seen(caret, 5000).stale(later(500), 700));
        // It moved 0.6 s before the last ask: asked at the next read, 0.1 s later.
        assert!(seen(caret, 600).stale(later(100), 700));
        assert!(!seen(caret, 950).stale(later(100), 700));
        // A key or the mouse since the last ask.
        assert!(seen(caret, 5000).stale(later(100), 701));
        // No caret there: input does not hurry it.
        assert!(!seen(None, 0).stale(later(100), 701));
        assert!(seen(None, 0).stale(later(500), 700));
    }
}
