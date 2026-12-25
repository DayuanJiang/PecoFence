//! 「双击 Ctrl」 as Peek's shortcut (settings `peek.doubleCtrl`): two short taps of Ctrl alone
//! open Peek with the search box, as in Listary. Keyboard raw input is only listened to (`RIDEV_INPUTSINK`), so no
//! key is held back and typing elsewhere does not slow down.
//!
//! The same raw input closes a settings window on Alt+F4 while its browser starts
//! ([`watch_close_key`]): in that time the key reaches neither the window nor its page.

use pecofence_platform::{HWND, desktop, msg, rawinput, window};
use std::cell::RefCell;
use std::time::{Duration, Instant};

/// Ctrl as raw input names it, the left key and the right one, also when a program sends
/// the key under the left or right key's own code (measured: 0x11, 0xA2 and 0xA3 sent
/// without a scan code all arrive as 0x11).
const VK_CONTROL: u16 = 0x11;
const VK_F4: u16 = 0x73;
/// Alt as raw input names it: either one, the left, the right.
const VK_ALT: [u16; 3] = [0x12, 0xA4, 0xA5];
/// A tap: Ctrl down and up again within this time.
const TAP_MAX: Duration = Duration::from_millis(350);
/// The second tap must start within this time after the first ended.
const GAP_MAX: Duration = Duration::from_millis(400);
/// For the log: a second press of Ctrl within this time after a lone one is a try at a
/// double tap, and one that made none is said with the rule that refused it.
const TRY_MAX: Duration = Duration::from_millis(1500);
/// At most this many "opened nothing" lines a minute (a game's crouch key is Ctrl); the others
/// are counted, and the line at the next change of the setting has the count.
const SAID_MAX: u32 = 6;

/// What came in since 「双击 Ctrl」 was switched on, for the line at its next change: after
/// "it opens nothing" a report then tells apart no key at all (the raw input never came),
/// keys but no Ctrl among them, presses that made no tap, and double taps that were refused.
#[derive(Default, Clone, Copy)]
struct Seen {
    /// Keys that went down (every key; only counted).
    keys: u32,
    /// Presses of Ctrl.
    presses: u32,
    /// Lone short presses of Ctrl.
    taps: u32,
    /// Double taps handed on to open the search.
    doubles: u32,
    /// Tries that opened nothing: two presses that made no double tap, and double taps the
    /// program refused ([`refused`]).
    refused: u32,
    /// Of those, the ones that got no line of their own (`SAID_MAX`).
    unsaid: u32,
}

/// The last lone press of Ctrl, kept for the line of a next press that made no double tap.
struct Lone {
    ended: Instant,
    held: Duration,
    /// The kind of the first key that went down since, if one did.
    key_since: Option<&'static str>,
}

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
    /// For the log only.
    lone: Option<Lone>,
    seen: Seen,
    /// The minute the "opened nothing" lines are counted in, and how many it has.
    said: Option<(Instant, u32)>,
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
            let seen = std::mem::take(&mut t.seen);
            (t.lone, t.said) = (None, None);
            if on {
                tracing::info!(on, "double Ctrl");
            } else {
                // Whether the raw input still came to this window: one registration a
                // process, and a later one by other code in it would have taken it away.
                let sink_ours = rawinput::keyboard_sink() == Some(control);
                tracing::info!(
                    on,
                    keys = seen.keys,
                    presses = seen.presses,
                    taps = seen.taps,
                    doubles = seen.doubles,
                    refused = seen.refused,
                    unsaid = seen.unsaid,
                    sink_ours,
                    "double Ctrl"
                );
            }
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
        if !up {
            t.seen.keys = t.seen.keys.saturating_add(1);
        }
        if vk != VK_CONTROL {
            if !up {
                t.combined = true;
                t.last_tap = None;
                if let Some(lone) = t.lone.as_mut() {
                    lone.key_since.get_or_insert(key_kind(vk));
                }
            }
            return false;
        }
        if !up {
            // Auto-repeat while held keeps the first time.
            if t.down_at.is_none() {
                t.seen.presses = t.seen.presses.saturating_add(1);
                t.down_at = Some(now);
                t.combined = false;
                t.mouse = rawinput::MouseWatch::start();
            }
            return false;
        }
        let Some(down) = t.down_at.take() else {
            return false;
        };
        let mouse = t.mouse.take().is_some_and(|m| m.used());
        let held = now - down;
        // Why this press is no tap.
        let no_tap = if mouse {
            Some("a mouse button or the wheel while Ctrl was held")
        } else if t.combined {
            Some("another key while Ctrl was held")
        } else if held > TAP_MAX {
            Some("the second press was held too long")
        } else {
            None
        };
        let first = (t.lone.take()).filter(|lone| down.saturating_duration_since(lone.ended) <= TRY_MAX);
        let gap = t.last_tap.map(|prev| down.saturating_duration_since(prev));
        if no_tap.is_none() && gap.is_some_and(|gap| gap <= GAP_MAX) {
            t.last_tap = None;
            t.seen.doubles = t.seen.doubles.saturating_add(1);
            return true;
        }
        // A second press soon after a lone one, and no double tap: the rule that said no.
        if let Some(first) = first {
            let reason = no_tap
                .or(first.key_since.map(|_| "another key between the presses"))
                .or((first.held > TAP_MAX).then_some("the first press was held too long"))
                .unwrap_or("the second press came too late");
            t.seen.refused = t.seen.refused.saturating_add(1);
            let key_kind = first.key_since.unwrap_or("none");
            if may_say(&mut t, now) {
                tracing::info!(
                    reason,
                    first_held_ms = first.held.as_millis() as u64,
                    gap_ms = down.saturating_duration_since(first.ended).as_millis() as u64,
                    held_ms = held.as_millis() as u64,
                    key_kind,
                    tap_max_ms = TAP_MAX.as_millis() as u64,
                    gap_max_ms = GAP_MAX.as_millis() as u64,
                    "double Ctrl: two presses of Ctrl made no double tap, nothing opens"
                );
            }
        }
        if !t.combined && !mouse {
            t.lone = Some(Lone {
                ended: now,
                held,
                key_since: None,
            });
        }
        if no_tap.is_some() {
            t.last_tap = None;
            return false;
        }
        t.seen.taps = t.seen.taps.saturating_add(1);
        t.last_tap = Some(now);
        false
    })
}

/// A double tap came and the program opened nothing for it: `reason` is the rule that said
/// no (a full-screen program in front, the program busy inside a menu or a dialog of its
/// own), `state` a number that goes with it. One info line, within `SAID_MAX` a minute.
pub fn refused(reason: &'static str, state: i32) {
    TRACKER.with(|t| {
        let mut t = t.borrow_mut();
        t.seen.refused = t.seen.refused.saturating_add(1);
        if may_say(&mut t, Instant::now()) {
            tracing::info!(reason, state, "double Ctrl: a double tap opened nothing");
        }
    });
}

/// Whether one more "opened nothing" line fits into this minute; counted when not.
fn may_say(t: &mut Tracker, now: Instant) -> bool {
    let (since, said) = t.said.unwrap_or((now, 0));
    let (since, said) = if now.duration_since(since) >= Duration::from_secs(60) {
        (now, 0)
    } else {
        (since, said)
    };
    t.said = Some((since, said + 1));
    if said >= SAID_MAX {
        t.seen.unsaid = t.seen.unsaid.saturating_add(1);
    }
    said < SAID_MAX
}

/// A key's kind for the log, never the key itself: what was typed stays out of the log.
fn key_kind(vk: u16) -> &'static str {
    match vk {
        0x10 | 0xA0 | 0xA1 => "shift",
        0x12 | 0xA4 | 0xA5 => "alt",
        0x5B | 0x5C => "win",
        // What Windows reports for part of a key's code that is no key of its own.
        0xFF => "no key (0xFF)",
        // An input method took the key.
        0xE5 => "input method",
        0x00 => "none (0)",
        0x70..=0x87 => "function key",
        _ => "other",
    }
}
