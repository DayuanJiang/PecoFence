//! A window timer that is pushed back all the time.

use pecofence_platform::{HWND, window};
use std::cell::Cell;
use std::time::{Duration, Instant};

/// A timer that every step of something frequent pushes back (every surface drawn, every step
/// of a moving shadow). `arm` only notes when it is due. Windows' timer ticks every `tick` ms
/// meanwhile and is set once more for the rest when the time noted is less than a tick away,
/// so the timer is due as long after the last push as with a SetTimer at every push, and
/// pushes that follow each other within its time minus a tick cost no call into Windows.
/// Two SetTimer per drawn surface took 1.3 to 3.5 ms of every frame of a roll or an expansion
/// on a PC with its display on (the owner's PC, 2026-12-07: 43 of 175 frames over 3 ms, the
/// longest 15 to 22 ms; 0.1 to 0.4 ms without a display: the call waits inside Windows).
pub(crate) struct QuietTimer {
    id: usize,
    tick: u32,
    /// When it is due and the time it was last armed with; and when Windows' timer fires,
    /// unless it ticks.
    at: Cell<Option<(Instant, u32, Option<Instant>)>>,
}

impl QuietTimer {
    pub(crate) const fn new(id: usize, tick: u32) -> Self {
        Self {
            id,
            tick,
            at: Cell::new(None),
        }
    }

    /// Due `ms` from now, whatever it was armed for before (as SetTimer with that time).
    pub(crate) fn arm(&self, hwnd: HWND, ms: u32) {
        let due = Instant::now() + Duration::from_millis(ms as u64);
        let fires = match self.at.get() {
            // The tick, or a timer for the rest that fires first, looks at the new time.
            Some((_, _, fires)) if ms > self.tick && fires.is_none_or(|f| f <= due) => fires,
            Some((_, _, Some(fires))) if fires <= due => Some(fires),
            _ if ms > self.tick => {
                window::set_timer(hwnd, self.id, self.tick);
                None
            }
            _ => {
                window::set_timer(hwnd, self.id, ms);
                Some(due)
            }
        };
        self.at.set(Some((due, ms, fires)));
    }

    /// Windows' timer fired: whether the timer is due. When it is not, Windows' timer goes
    /// on ticking, or is set for the rest once that is less than a tick.
    pub(crate) fn due(&self, hwnd: HWND) -> bool {
        let now = Instant::now();
        let Some((due, ms, fires)) = self.at.get() else {
            return true;
        };
        if now >= due {
            return true;
        }
        let rest = (due - now).as_millis() as u32;
        if rest <= self.tick {
            window::set_timer(hwnd, self.id, rest.max(1));
            self.at.set(Some((due, ms, Some(due))));
        } else if fires.is_some() {
            window::set_timer(hwnd, self.id, self.tick);
            self.at.set(Some((due, ms, None)));
        }
        false
    }

    /// The timer is off (nothing is asked of Windows when it was off already); returns how
    /// long ago it was last pushed back, in ms.
    pub(crate) fn stop(&self, hwnd: HWND) -> u64 {
        let Some((due, ms, _)) = self.at.take() else {
            return 0;
        };
        window::kill_timer(hwnd, self.id);
        let pushed =
            (Instant::now() + Duration::from_millis(ms as u64)).saturating_duration_since(due);
        pushed.as_millis() as u64
    }

    /// It was due and what it is for could not be done now: again after the time it was last
    /// armed with, as Windows' own timer did.
    pub(crate) fn again(&self, hwnd: HWND) {
        if let Some((_, ms, _)) = self.at.get() {
            self.arm(hwnd, ms);
        }
    }
}
