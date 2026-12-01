//! Where the keyboard focus and the text caret are on screen, for plugins (`pf.focus`,
//! `pf.caret`): the focus window and the caret Windows keeps for the foreground thread
//! (`GetGUIThreadInfo`), and through MSAA (oleacc) the caret object and the focused element of
//! that window. A classic Win32 control has the system caret; Chromium, Edge and Electron serve
//! the MSAA caret for magnifiers. Only where MSAA's focus has no size (in Chromium it stops at the
//! document) UI Automation is asked for the focused element: two calls on interfaces written out
//! here, no generated bindings.
//!
//! A control that has neither caret (File Explorer's address and search boxes, Windows Terminal,
//! XAML and WinUI text boxes, Word) still tells where its insertion point is through the UI
//! Automation text patterns, as the Windows Magnifier and Narrator read it. When the system caret
//! and MSAA's give none, [`text`] asks the focused element for it: the caret range of its
//! TextPattern2, else the end of the selection of its TextPattern.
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
        /// Where each came from, for the log: `gui`, `msaa`, `window` or `none`.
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

/// Reads the focus and the caret on one thread; holds that thread's UI Automation object (made
/// the first time MSAA's focus has no size) and the last focus found.
#[derive(Default)]
pub struct Reader {
    automation: Option<uia::Com>,
    last: Option<FocusSeen>,
    /// UI Automation for the text patterns (made the first time the caret has no other source).
    text: Option<IUIAutomation>,
    /// The window whose focused element had no text caret, and when: it is not asked again for
    /// [`FOCUS_AGAIN`] (a button, a list: nothing to find, and each ask makes the program answer).
    no_text_caret: Option<(isize, std::time::Instant)>,
}

impl Reader {
    /// The focus and the caret of the foreground thread, asked of the window in front now.
    pub fn read(&mut self) -> Reading {
        read(self)
    }

    /// The caret of the focused element's text pattern, for a window whose system caret and MSAA
    /// caret say none. Asked at every read while the element has one (the caret moves with each
    /// key), and only every [`FOCUS_AGAIN`] while it has none.
    fn text_caret(&mut self, window: HWND) -> Option<ScreenRect> {
        let key = window.0 as isize;
        if let Some((w, at)) = self.no_text_caret
            && w == key
            && at.elapsed() < FOCUS_AGAIN
        {
            return None;
        }
        let found = text::caret(&mut self.text);
        self.no_text_caret = found.is_none().then(|| (key, std::time::Instant::now()));
        found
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

/// UI Automation's focused element, for a window whose MSAA focus has no size: two calls on the
/// interfaces written out by their vtable slots (from UIAutomationClient.h), no generated
/// bindings. The automation object is made once a [`Reader`] needs it and released with it.
mod uia {
    use super::*;
    use core::ffi::c_void;
    use windows_core::{GUID, HRESULT};

    const CLSID_CUIAUTOMATION: GUID = GUID::from_u128(0xff48dba4_60ef_4201_aa87_54103eef594e);
    const IID_IUIAUTOMATION: GUID = GUID::from_u128(0x30cbe57d_d9d0_452a_ab13_7ac5ac4825ee);
    /// The vtable slots used: IUnknown::Release, IUIAutomation::GetFocusedElement,
    /// IUIAutomationElement::get_CurrentBoundingRectangle.
    const RELEASE: usize = 2;
    const GET_FOCUSED_ELEMENT: usize = 8;
    const CURRENT_BOUNDING_RECTANGLE: usize = 43;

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

    /// The bounding rectangle of the element that has the keyboard focus, in screen pixels.
    pub(super) fn focused(automation: &mut Option<Com>) -> Option<ScreenRect> {
        if automation.is_none() {
            windows_core::link!("ole32.dll" "system" fn CoCreateInstance(rclsid : *const GUID, outer : *mut c_void, context : u32, riid : *const GUID, ppv : *mut *mut c_void) -> HRESULT);
            let mut made = core::ptr::null_mut();
            // SAFETY: out-pointer to a local; an in-process server, as UI Automation's client is.
            let hr = unsafe {
                CoCreateInstance(
                    &CLSID_CUIAUTOMATION,
                    core::ptr::null_mut(),
                    CLSCTX_INPROC_SERVER,
                    &IID_IUIAUTOMATION,
                    &mut made,
                )
            };
            if hr.is_err() || made.is_null() {
                tracing::debug!(%hr, "focus: no UI Automation object");
                return None;
            }
            tracing::info!(
                "focus: UI Automation asked for the focused element (MSAA's had no size)"
            );
            *automation = Some(Com(made));
        }
        let auto = automation.as_ref()?.0;
        let mut element = core::ptr::null_mut();
        // SAFETY: `auto` is a live IUIAutomation; slot 8 is GetFocusedElement(**element).
        let hr = unsafe {
            let get: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT =
                core::mem::transmute(slot(auto, GET_FOCUSED_ELEMENT));
            get(auto, &mut element)
        };
        if hr.is_err() || element.is_null() {
            return None;
        }
        let element = Com(element);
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
}

/// The caret of the focused element through UI Automation's text patterns, from the most exact
/// source down: the caret range of a TextPattern2, then the end of the selection of a
/// TextPattern (where the caret is when the selection was made forward, and the insertion point
/// itself when it is empty). It is for the controls that keep no system caret and no MSAA caret.
mod text {
    use super::*;
    use windows_core::Interface;

    /// `UIA_TextPatternId` and `UIA_TextPattern2Id`.
    const TEXT_PATTERN: i32 = 10014;
    const TEXT_PATTERN2: i32 = 10024;
    /// `TextPatternRangeEndpoint_Start` and `TextUnit_Character`.
    const RANGE_START: i32 = 0;
    const TEXT_UNIT_CHARACTER: i32 = 0;

    /// A rectangle in screen pixels: `[left, top, right, bottom]`.
    type Edges = [i32; 4];

    /// The insertion point of the focused element, a thin rectangle. `automation` is made on the
    /// first call.
    pub(super) fn caret(automation: &mut Option<IUIAutomation>) -> Option<ScreenRect> {
        if automation.is_none() {
            // SAFETY: plain COM call; the class is in-process in Windows itself.
            *automation = unsafe {
                CoCreateInstance::<_, IUIAutomation>(
                    &CUIAutomation,
                    None::<&windows_core::IUnknown>,
                    CLSCTX_INPROC_SERVER,
                )
            }
            .map_err(
                |e| tracing::debug!(error = %e, "focus: no UI Automation object for the caret"),
            )
            .ok();
        }
        let ui = automation.as_ref()?;
        // SAFETY: plain COM calls on a live interface and the element it just gave.
        let element = unsafe { ui.GetFocusedElement() }.ok()?;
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

    /// The caret range of a TextPattern2, when the control has the keyboard focus.
    fn caret2(element: &IUIAutomationElement) -> Option<Edges> {
        // SAFETY: plain COM calls on live interfaces; the pattern is asked of the focused element.
        unsafe {
            let p = element.GetCurrentPattern(PATTERNID(TEXT_PATTERN2)).ok()?;
            let pattern = p.cast::<IUIAutomationTextPattern2>().ok()?;
            let mut active = windows_core::BOOL(0);
            let range = pattern.GetCaretRange(&mut active).ok()?;
            active.as_bool().then(|| range_end(&range)).flatten()
        }
    }

    /// The end of the selection of a TextPattern.
    fn selection_end(element: &IUIAutomationElement) -> Option<Edges> {
        // SAFETY: plain COM calls on live interfaces; the pattern is asked of the focused element.
        unsafe {
            let p = element.GetCurrentPattern(PATTERNID(TEXT_PATTERN)).ok()?;
            let pattern = p.cast::<IUIAutomationTextPattern>().ok()?;
            let selection = pattern.GetSelection().ok()?;
            if selection.Length().ok()? < 1 {
                return None;
            }
            range_end(&selection.GetElement(0).ok()?)
        }
    }

    /// A rectangle with an area or at least a place: an empty one at 0,0 is "nowhere".
    fn usable(r: Edges) -> Option<Edges> {
        (r[2] >= r[0] && r[3] >= r[1] && (r[2] > r[0] || r[3] > r[1] || r[0] != 0 || r[1] != 0))
            .then_some(r)
    }

    /// A thin rectangle at the end of a text range: the right edge of the last rectangle it
    /// covers (a selection of several words or lines ends where the caret is, not in its
    /// middle). A range with none (the insertion point between two characters) takes the left
    /// edge of the character after it, or at the end of the text, where typing goes, the right
    /// edge of the one before.
    ///
    /// # Safety
    /// `range` is a live text range.
    unsafe fn range_end(range: &IUIAutomationTextRange) -> Option<Edges> {
        // SAFETY: the caller's.
        unsafe {
            if let Some(last) = rects_of(range).last() {
                return usable([last[2], last[1], last[2], last[3]]);
            }
            // The character after the insertion point (on a copy: the range stays as it is).
            if let Ok(after) = range.Clone() {
                let _ = after.ExpandToEnclosingUnit(TEXT_UNIT_CHARACTER);
                if let Some(first) = rects_of(&after).first() {
                    return usable([first[0], first[1], first[0], first[3]]);
                }
            }
            // None: the end of the text. The character before it ends where the caret is.
            let before = range.Clone().ok()?;
            before
                .MoveEndpointByUnit(RANGE_START, TEXT_UNIT_CHARACTER, -1)
                .ok()?;
            let last = *rects_of(&before).last()?;
            usable([last[2], last[1], last[2], last[3]])
        }
    }

    /// The rectangles of a range, one per line (a SAFEARRAY of doubles: left, top, width,
    /// height, ...).
    ///
    /// # Safety
    /// `range` is a live text range.
    unsafe fn rects_of(range: &IUIAutomationTextRange) -> Vec<Edges> {
        let mut out = Vec::new();
        // SAFETY: the array is the range's to give; it is read between a lock and an unlock, and
        // destroyed once, as the caller owns it.
        unsafe {
            let Ok(array) = range.GetBoundingRectangles() else {
                return out;
            };
            if array.is_null() {
                return out;
            }
            let low = SafeArrayGetLBound(array, 1);
            let high = SafeArrayGetUBound(array, 1);
            let mut data: *mut core::ffi::c_void = core::ptr::null_mut();
            if let (Ok(low), Ok(high)) = (low, high)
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
