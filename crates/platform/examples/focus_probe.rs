//! Read-only diagnostics for `pf.focus` and `pf.caret`: prints where the focus and the text caret
//! are, and which source gave each (`gui` the system caret, `msaa`, `uia` a UI Automation text
//! pattern, `window`, `none`), for twenty seconds. Click into a text box of the program to try
//! (File Explorer's address or search box, Notepad, a browser) while it runs.
//!
//! `cargo run -p pecofence-platform --example focus_probe`
use pecofence_platform::com::MtaGuard;
use pecofence_platform::focus::{Reader, Reading};
use std::time::{Duration, Instant};

fn main() {
    // As PecoFence runs: without it Windows scales what other programs answer on a 125 % screen.
    pecofence_platform::window::set_process_dpi_awareness_v2();
    let Ok(_mta) = MtaGuard::init() else {
        println!("COM did not start");
        return;
    };
    let mut reader = Reader::default();
    let mut last = None;
    let end = Instant::now() + Duration::from_secs(20);
    println!("Click into a text box of another program; reading for 20 seconds.");
    while Instant::now() < end {
        let now = reader.read();
        if last != Some(now) {
            match now {
                Reading::Seen {
                    focus,
                    caret,
                    focus_by,
                    caret_by,
                } => println!("focus {focus:?} by {focus_by}; caret {caret:?} by {caret_by}"),
                Reading::Own => println!("one of this program's own windows is in front"),
                Reading::Unknown => println!("no window in front, or one that does not answer"),
            }
            last = Some(now);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}
