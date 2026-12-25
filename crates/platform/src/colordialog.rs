//! The system colour dialog (`ChooseColorW`) behind the settings page's 「自定义颜色」 swatch.

use crate::bindings::*;
use std::sync::Mutex;

/// The dialog's 16 "custom colours" slots, kept for the session like Paint does. `None` until
/// the first open, which starts them white with the Windows accent colour in the first slot.
static CUSTOM_COLORS: Mutex<Option<[COLORREF; 16]>> = Mutex::new(None);

fn colorref([r, g, b]: [u8; 3]) -> COLORREF {
    COLORREF(r as u32 | (g as u32) << 8 | (b as u32) << 16)
}

/// Where a dialog `w` x `h` pixels goes beside the rectangle `beside` inside `work`, its
/// monitor's work area: right of it, `gap` away; left of it when the right has no room; with
/// no room on either side, on the side that has more, as far in as the work area lets it.
/// Its top is the rectangle's, moved up when the dialog would end under the work area.
pub fn place_beside(beside: RECT, (w, h): (i32, i32), work: RECT, gap: i32) -> (i32, i32) {
    let (right, left) = (beside.right + gap, beside.left - gap - w);
    let x = if right + w <= work.right {
        right
    } else if left >= work.left {
        left
    } else if work.right - beside.right >= beside.left - work.left {
        (work.right - w).max(work.left)
    } else {
        work.left
    };
    (x, beside.top.min(work.bottom - h).max(work.top))
}

/// The hook of a dialog that opens beside a window (`pick_beside`): at its start the dialog
/// is moved beside the rectangle that `lCustData` points at, on that rectangle's monitor.
unsafe extern "system" fn place_hook(dialog: HWND, msg: u32, _: WPARAM, lparam: LPARAM) -> usize {
    const WM_INITDIALOG: u32 = 0x0110;
    if msg != WM_INITDIALOG {
        // The dialog's own procedure goes on with the message.
        return 0;
    }
    if lparam.0 != 0 {
        // SAFETY: at WM_INITDIALOG lParam is the CHOOSECOLORW of the call, whose lCustData
        // is the rectangle `pick_beside` keeps alive through the call; plain window calls.
        unsafe {
            let cc = &*(lparam.0 as *const CHOOSECOLORW);
            let beside = *(cc.lCustData.0 as *const RECT);
            let mut own = RECT::default();
            let _ = GetWindowRect(dialog, &mut own);
            let middle = (
                (beside.left + beside.right) / 2,
                (beside.top + beside.bottom) / 2,
            );
            let monitor =
                crate::monitors::query(crate::monitors::monitor_from_point(middle.0, middle.1));
            if let Some(m) = monitor {
                let size = (own.right - own.left, own.bottom - own.top);
                let gap = (8 * m.dpi as i32 + 48) / 96;
                let (x, y) = place_beside(beside, size, m.work_area, gap);
                tracing::debug!(
                    x,
                    y,
                    w = size.0,
                    h = size.1,
                    "colour dialog: placed beside its window"
                );
                let flags = (SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) as u32;
                let _ = SetWindowPos(dialog, None, x, y, 0, 0, flags);
            }
        }
    }
    // Windows gives the keyboard to the dialog's first control, as without a hook (zero
    // would say that the hook has set the focus itself: Enter and Esc then reach nothing).
    1
}

/// Opens the full dialog on `initial` (black when `None`). Returns the chosen colour, or
/// `None` when the user cancelled.
pub fn pick(owner: Option<HWND>, initial: Option<[u8; 3]>, accent: [u8; 3]) -> Option<[u8; 3]> {
    pick_beside(owner, initial, accent, None)
}

/// [`pick`], with the dialog opened beside `beside` (screen px) and not over it: a fence
/// whose colour field was clicked stays in sight.
pub fn pick_beside(
    owner: Option<HWND>,
    initial: Option<[u8; 3]>,
    accent: [u8; 3],
    beside: Option<RECT>,
) -> Option<[u8; 3]> {
    const CC_ENABLEHOOK: u32 = 0x10;
    // A copy, so the lock is not held through the dialog's modal loop.
    let mut custom = *CUSTOM_COLORS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(|| {
            let mut s = [COLORREF(0xFF_FFFF); 16];
            s[0] = colorref(accent);
            s
        });
    let mut cc = CHOOSECOLORW {
        lStructSize: std::mem::size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: owner.unwrap_or_default(),
        rgbResult: colorref(initial.unwrap_or_default()),
        lpCustColors: custom.as_mut_ptr(),
        Flags: (CC_RGBINIT | CC_FULLOPEN | CC_ANYCOLOR) as u32,
        ..Default::default()
    };
    if let Some(beside) = &beside {
        cc.Flags |= CC_ENABLEHOOK;
        cc.lCustData = LPARAM(beside as *const RECT as isize);
        cc.lpfnHook = Some(place_hook);
    }
    // SAFETY: `cc` and the 16 slots it points at outlive the modal call.
    let chosen = crate::window::pumping(|| unsafe { ChooseColorW(&mut cc) }).as_bool();
    // Slots edited before a cancel are kept too, as in Paint.
    *CUSTOM_COLORS.lock().unwrap_or_else(|e| e.into_inner()) = Some(custom);
    if !chosen {
        return None;
    }
    let c = cc.rgbResult.0;
    Some([c as u8, (c >> 8) as u8, (c >> 16) as u8])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The colour dialog of a fence's field opens beside the fence: right of it, left of it
    /// when the right has no room, and inside the work area when neither side has.
    #[test]
    fn a_dialog_goes_right_of_its_window_or_left_or_stays_inside_the_work_area() {
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let work = rect(0, 0, 1600, 860);
        let (size, gap) = ((463, 338), 8);
        // A fence at the screen's left: the dialog right of it, its top at the fence's.
        assert_eq!(
            place_beside(rect(60, 40, 460, 370), size, work, gap),
            (468, 40)
        );
        // No room on the right: left of it.
        assert_eq!(
            place_beside(rect(1100, 40, 1500, 370), size, work, gap),
            (629, 40)
        );
        // No room on either side: the side with more room, inside the work area.
        assert_eq!(
            place_beside(rect(300, 40, 1400, 370), size, work, gap),
            (0, 40)
        );
        assert_eq!(
            place_beside(rect(200, 40, 1300, 370), size, work, gap),
            (1137, 40)
        );
        // A fence near the bottom: the dialog ends at the work area's end; on a second
        // monitor left of the first the same rule in its own work area.
        assert_eq!(
            place_beside(rect(60, 700, 460, 850), size, work, gap),
            (468, 522)
        );
        let second = rect(-1920, 0, 0, 1040);
        assert_eq!(
            place_beside(rect(-500, 100, -100, 400), size, second, gap),
            (-971, 100)
        );
    }
}
