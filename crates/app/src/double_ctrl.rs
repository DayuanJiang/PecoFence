//! 「双击 Ctrl」 as Peek's shortcut (settings `peek.doubleCtrl`): two short taps of Ctrl alone
//! open Peek with the search box, as in Listary. Keyboard raw input is only listened to (`RIDEV_INPUTSINK`), so no
//! key is held back and typing elsewhere does not slow down.
//!
//! The same raw input closes a settings window on Alt+F4 while its browser starts
//! ([`watch_close_key`]): in that time the key reaches neither the window nor its page.

use pecofence_platform::{HWND, desktop, msg, rawinput, window};
use std::cell::RefCell;
use std::time::{Duration, Instant};

const VK_CONTROL: u16 = 0x11;
const VK_F4: u16 = 0x73;
/// Alt as raw input names it: either one, the left, the right.
const VK_ALT: [u16; 3] = [0x12, 0xA4, 0xA5];
/// A tap: Ctrl down and up again within this time.
const TAP_MAX: Duration = Duration::from_millis(350);
/// The second tap must start within this time after the first ended.
const GAP_MAX: Duration = Duration::from_millis(400);

#[derive(Default)]
struct Tracker {
    /// 「双击 Ctrl」 is wanted.
    on: bool,
    /// The window raw keyboard input goes to (the control window), once known.
    control: Option<HWND>,
    /// Raw keyboard input is registered.
    listening: bool,
    /// The settings window and the smart fence editor whose browsers start (both can).
    close_for: Vec<HWND>,
    /// Alt is held, as far as the raw input told.
    alt_down: bool,
    /// When Ctrl went down, while it is held.
    down_at: Option<Instant>,
    /// Another key was pressed while Ctrl was held (Ctrl+C and so on).
    combined: bool,
    /// When the last lone tap ended.
    last_tap: Option<Instant>,
    /// Watches the mouse while Ctrl is held (Ctrl+click, Ctrl+wheel are no taps).
    mouse: Option<rawinput::MouseWatch>,
}

thread_local! {
    static TRACKER: RefCell<Tracker> = RefCell::new(Tracker::default());
}

/// Registers or removes the raw keyboard input as the two users want it.
fn sync(t: &mut Tracker) {
    let want = t.on || !t.close_for.is_empty();
    let Some(control) = t.control.filter(|_| want != t.listening) else {
        return;
    };
    let result = if want {
        rawinput::register_keyboard_sink(control)
    } else {
        rawinput::unregister_keyboard_sink()
    };
    match result {
        Ok(()) => {
            t.listening = want;
            tracing::debug!(
                want,
                double_ctrl = t.on,
                close_key = t.close_for.len(),
                "raw keyboard input"
            );
        }
        Err(e) => tracing::warn!(error = %e, want, "raw keyboard registration failed"),
    }
}

/// Starts or stops listening for 「双击 Ctrl」 (raw keyboard input to `control`).
pub fn set_enabled(on: bool, control: HWND) {
    TRACKER.with(|t| {
        let mut t = t.borrow_mut();
        t.control = Some(control);
        if on != t.on {
            t.on = on;
            (t.down_at, t.combined, t.last_tap, t.mouse) = (None, false, None, None);
            tracing::info!(on, "double Ctrl");
        }
        sync(&mut t);
    });
}

/// `on`: from now on Alt+F4 closes `host` while it is the window in front; off again once its
/// page has the keyboard or the window went. Between the moment a settings window shows and
/// the moment its browser is ready the key reaches neither of them, and this thread reads
/// nothing for part of that time: raw input waits in the queue and comes in the order typed.
pub fn watch_close_key(host: HWND, on: bool) {
    TRACKER.with(|t| {
        let mut t = t.borrow_mut();
        if on {
            if !t.close_for.contains(&host) {
                t.close_for.push(host);
            }
            t.alt_down = window::key_down_async(msg::VK_MENU);
        } else if t.close_for.contains(&host) {
            t.close_for.retain(|h| *h != host);
        } else {
            return;
        }
        sync(&mut t);
    });
}

/// A `WM_INPUT` on the control window: true when it completed a double tap.
pub fn on_input(lparam: isize) -> bool {
    let Some((vk, up)) = rawinput::key_from_wm_input(lparam) else {
        return false;
    };
    TRACKER.with(|t| {
        let mut t = t.borrow_mut();
        if VK_ALT.contains(&vk) {
            t.alt_down = !up;
        }
        if vk == VK_F4 && !up && t.alt_down && !t.close_for.is_empty() {
            let front = desktop::root_ancestor(desktop::foreground_window());
            let ours = t.close_for.contains(&front);
            tracing::info!(
                ours,
                "Alt+F4 while a settings window's browser starts: the window closes when it is in front"
            );
            if ours {
                window::post_message(front, msg::WM_CLOSE, 0, 0);
            }
        }
        if !t.on {
            return false;
        }
        let now = Instant::now();
        if vk != VK_CONTROL {
            if !up {
                t.combined = true;
                t.last_tap = None;
            }
            return false;
        }
        if !up {
            // Auto-repeat while held keeps the first time.
            if t.down_at.is_none() {
                t.down_at = Some(now);
                t.combined = false;
                t.mouse = rawinput::MouseWatch::start();
            }
            return false;
        }
        let Some(down) = t.down_at.take() else {
            return false;
        };
        if t.mouse.take().is_some_and(|m| m.used()) {
            t.combined = true;
        }
        if t.combined || now - down > TAP_MAX {
            t.last_tap = None;
            return false;
        }
        match t.last_tap {
            Some(prev) if down - prev <= GAP_MAX => {
                t.last_tap = None;
                true
            }
            _ => {
                t.last_tap = Some(now);
                false
            }
        }
    })
}
