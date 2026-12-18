//! pecofence-watchdog: waits for the main process to exit. After a crash it starts PecoFence
//! again with the same arguments, and that run takes over the hidden desktop icons. When no
//! PecoFence runs afterwards and the icons are still hidden (marker file still present), it
//! sends the "show desktop icons" toggle itself. While PecoFence runs, the watchdog attends
//! it (`process::attend`): the dump of a crash is written here, from outside the crashing
//! process, and a PecoFence whose dump does not finish is ended.
//!
//! It keeps a small log of its own beside PecoFence's (`Log`): what it saw and what it decided.
//!
//! Usage: `pecofence-watchdog <parent-pid> <marker-path> [<parent arguments>...]`

#![windows_subsystem = "windows"]

use pecofence_platform::{desktop, process, shell_icons, window};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The watchdog's log, `pecofence[.name].watchdog.log` beside PecoFence's own: a line for
/// each thing it saw and each decision (started, PecoFence's end with its exit code, started
/// again or why not, the desktop icons). PecoFence's log cannot say these: the watchdog acts
/// when PecoFence is gone, and a report after "it was ended from outside and nothing came
/// back" had nothing to read (feedback #328, #276). Fixed words and numbers only, no path and
/// no argument, so that a problem report can carry its last lines.
struct Log(Option<std::fs::File>);

/// A log file longer than this at a start loses its older half.
const LOG_MAX_BYTES: u64 = 64 * 1024;

impl Log {
    fn open(instance: Option<&str>) -> Self {
        let file = pecofence_platform::shell::local_app_data()
            .ok()
            .and_then(|(base, _)| {
                let dir = base.join("PecoFence");
                std::fs::create_dir_all(&dir).ok()?;
                let name = pecofence_core::brand::log_file_name(
                    instance,
                    pecofence_core::brand::WATCHDOG_LOG,
                );
                Self::open_at(&dir.join(name))
            });
        Self(file)
    }

    fn open_at(path: &Path) -> Option<std::fs::File> {
        if std::fs::metadata(path).is_ok_and(|m| m.len() > LOG_MAX_BYTES)
            && let Ok(old) = std::fs::read(path)
        {
            let _ = std::fs::write(path, newer_half(&old, LOG_MAX_BYTES));
        }
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .ok()
    }

    /// One line: the time (UTC), this watchdog's process id, the text.
    fn say(&mut self, text: std::fmt::Arguments) {
        if let Some(file) = &mut self.0 {
            let _ = writeln!(
                file,
                "{} watchdog={} {text}",
                utc(now_ms()),
                std::process::id()
            );
        }
    }
}

/// The last `max / 2` bytes of `old`, from the first whole line on.
fn newer_half(old: &[u8], max: u64) -> &[u8] {
    if old.len() as u64 <= max / 2 {
        return old;
    }
    let keep = &old[old.len() - (max / 2) as usize..];
    let line = keep.iter().position(|b| *b == b'\n').map_or(0, |at| at + 1);
    &keep[line..]
}

/// Milliseconds of the Unix clock as `2026-12-18T14:04:38.000Z`, the form of PecoFence's log.
fn utc(ms: u64) -> String {
    let (days, of_day) = ((ms / 86_400_000) as i64, ms % 86_400_000);
    // Days since 1970-01-01 to a date (Howard Hinnant's civil_from_days).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (
        doy - (153 * mp + 2) / 5 + 1,
        if mp < 10 { mp + 3 } else { mp - 9 },
    );
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        of_day / 3_600_000,
        of_day / 60_000 % 60,
        of_day / 1000 % 60,
        of_day % 1000
    )
}

/// A run that crashed sooner than this is started again only when the watchdog did not already
/// restart PecoFence within `QUICK_RESTART_GAP`: a start that crashes every time must not loop.
const RESTART_MIN_RUN: Duration = Duration::from_secs(60);
const QUICK_RESTART_GAP: Duration = Duration::from_secs(600);
/// How long a PecoFence the watchdog started has to take over the hidden icons before the
/// watchdog shows them itself.
const RESTART_WAIT: Duration = Duration::from_secs(5);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(pid) = args.first().and_then(|a| a.parse::<u32>().ok()) else {
        return;
    };
    let Some(marker) = args.get(1).map(PathBuf::from) else {
        return;
    };
    let instance = pecofence_core::brand::var("PECOFENCE_INSTANCE").ok();
    let [mutex, _] = pecofence_core::brand::instance_mutex_names(instance.as_deref());
    let mut log = Log::open(instance.as_deref());
    log.say(format_args!(
        "started: it waits for the end of PecoFence pid={pid}"
    ));

    // Block until the parent exits (or fails to open → it is already gone). Meanwhile its
    // crash dump is written from here, and a PecoFence whose dump does not finish is ended.
    let exit = process::attend(pid);
    let seen = now_ms();
    // When the last restart happened (Unix seconds), kept beside the marker.
    let stamp = marker.with_extension("restarted");
    match exit {
        None => log.say(format_args!(
            "PecoFence's process could not be opened: taken for ended, not started again"
        )),
        Some((code, ran, stuck, ended)) => {
            log.say(format_args!(
                "PecoFence ended: exit_code={code:#010X} ran_s={} crash={} dump_stuck={stuck}",
                ran.as_secs(),
                crashed(code)
            ));
            // The first rule that says no; none: PecoFence is started again.
            let kept_from = if !crashed(code) {
                Some(
                    "the exit code is no crash (an end in order, an end from outside such as Task Manager's, a sign-out)",
                )
            } else if ran < RESTART_MIN_RUN && restarted_within(&stamp, QUICK_RESTART_GAP) {
                Some(
                    "it ran under 60 s and the watchdog started it within the last 10 minutes already",
                )
            } else if window::SingleInstance::is_held(&mutex) {
                Some("another PecoFence runs")
            } else if window::session_ending() {
                Some("Windows is ending the session")
            } else {
                None
            };
            match kept_from {
                Some(why) => log.say(format_args!("not started again: {why}")),
                None => {
                    let _ = std::fs::write(&stamp, now_secs().to_string());
                    // PecoFence first: the new run takes over the icons the crashed one hid
                    // (the marker tells it), so Windows' own icons do not show for a moment
                    // in between. They are shown below only when no PecoFence runs a while
                    // later.
                    match restart(&args[2..], code, ran, stuck, [ended, seen]) {
                        Ok(pid) => {
                            log.say(format_args!("PecoFence started again pid={pid}"));
                            std::thread::sleep(RESTART_WAIT);
                        }
                        Err(why) => log.say(format_args!("not started again: {why}")),
                    }
                }
            }
        }
    }
    let icons = restore_icons(&marker, &mutex);
    log.say(format_args!("desktop icons: {icons}; the watchdog ends"));
}

fn now_secs() -> u64 {
    now_ms() / 1000
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Whether the stamp file says the watchdog restarted PecoFence less than `gap` ago.
fn restarted_within(stamp: &Path, gap: Duration) -> bool {
    std::fs::read_to_string(stamp)
        .ok()
        .and_then(|t| t.trim().parse::<u64>().ok())
        .is_some_and(|at| now_secs().saturating_sub(at) < gap.as_secs())
}

/// Tells the restarted run why it was started (its log's first line says so).
const RESTARTED_AFTER: &str = "PECOFENCE_RESTARTED_AFTER";
/// With it: when the crashed run ended, when the watchdog saw its end and when it asked for the
/// new run (milliseconds of the Unix clock). The restarted run's first line says where the
/// time between the two runs went.
const RESTARTED_TIMES: &str = "PECOFENCE_RESTARTED_TIMES";

/// An exception ended the process: an NTSTATUS error such as an access violation (0xC0000005)
/// or a Rust panic's fail-fast (0xC0000409), or a C++ exception; or Windows ended it because
/// it did not respond (0xCFFFFFFF, the user chose "Close the program"): the fences should come
/// back either way. Not Ctrl+C, a kill (exit code 1 or -1) or a sign-out.
fn crashed(code: u32) -> bool {
    const CONTROL_C_EXIT: u32 = 0xC000_013A;
    const CPP_EXCEPTION: u32 = 0xE06D_7363;
    (code & 0xF000_0000 == 0xC000_0000 && code != CONTROL_C_EXIT) || code == CPP_EXCEPTION
}

/// Starts `pecofence.exe` beside this program with the crashed run's arguments and environment
/// (`PECOFENCE_INSTANCE` included): the new process's id, or why nothing was started (for the
/// log). Not test runs: their script would run again.
fn restart(
    args: &[String],
    code: u32,
    ran: Duration,
    stuck: bool,
    [ended, seen]: [u64; 2],
) -> Result<u32, String> {
    if args
        .iter()
        .any(|a| a == "--test-script" || a == "--exit-after")
    {
        return Err("a test run, whose script would run again".into());
    }
    // The restarted run's first line says why it was started.
    let why = if stuck {
        ": its crash dump did not finish in 15 s, the watchdog ended it"
    } else {
        ""
    };
    // SAFETY: the watchdog runs no other threads that could read the environment meanwhile.
    unsafe {
        std::env::set_var(
            RESTARTED_AFTER,
            format!("{code:#010X} after {} s{why}", ran.as_secs()),
        )
    };
    let Some(exe) = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("pecofence.exe")))
    else {
        return Err("the watchdog's own folder is not known".into());
    };
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    // SAFETY: as above.
    unsafe { std::env::set_var(RESTARTED_TIMES, format!("{ended} {seen} {}", now_ms())) };
    // Windows' error code only: its text may name the path.
    process::spawn_detached(&exe.to_string_lossy(), &args).map_err(|e| {
        format!(
            "the start of pecofence.exe failed, error={:#010X}",
            e.code().0
        )
    })
}

/// Shows Windows' desktop icons again when PecoFence left them hidden; what it came to, for
/// the log.
fn restore_icons(marker: &Path, mutex: &str) -> String {
    if !marker.exists() {
        // A clean shutdown restored the icons already.
        return "no marker of hidden icons, nothing to show".into();
    }
    // Give Explorer a moment, then restore if still hidden. Explorer may be restarting or hung,
    // so keep trying for a while; if it never works the marker stays, and the next start adopts
    // the hidden icons and restores them at exit. A PecoFence started meanwhile takes them
    // over: the icons and the marker are its own then.
    std::thread::sleep(Duration::from_millis(300));
    for attempt in 0..10 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_secs(1));
        }
        if window::SingleInstance::is_held(mutex) {
            return "a PecoFence runs and takes the hidden icons over".into();
        }
        let restored = !shell_icons::desktop_icons_hidden()
            || desktop::resolve_icon_host(desktop::detect_generation()).is_some_and(|host| {
                // One toggle at a time, sent after Explorer has handled what PecoFence sent
                // before it quit: a second one while Explorer is busy hid the icons again.
                shell_icons::set_desktop_icons_hidden_within(
                    false,
                    host.def_view,
                    host.host,
                    Duration::from_secs(10),
                ) == shell_icons::IconToggle::Done(false)
            });
        if restored {
            let _ = std::fs::remove_file(marker);
            return format!("shown again, tries={}", attempt + 1);
        }
    }
    "still hidden after 10 tries (Explorer gave no icon window, or did not take the request); the marker stays for the next start of PecoFence".into()
}

#[cfg(test)]
mod tests {
    use super::{crashed, newer_half, now_secs, restarted_within, utc};

    #[test]
    fn the_log_s_time_is_utc_in_the_form_of_pecofence_s_log() {
        assert_eq!(utc(0), "1970-01-01T00:00:00.000Z");
        // 2026-12-14T14:04:38.000Z, a leap day, the last millisecond of a year.
        assert_eq!(utc(1_797_257_078_000), "2026-12-14T14:04:38.000Z");
        assert_eq!(utc(1_709_210_096_789), "2024-02-29T12:34:56.789Z");
        assert_eq!(utc(1_735_689_599_999), "2024-12-31T23:59:59.999Z");
    }

    #[test]
    fn a_long_log_keeps_its_newer_half_from_a_whole_line_on() {
        let old = b"first line\nsecond line\nthird line\n";
        // Half of 40 is 20 bytes: "ne\nthird line\n" and a cut line before it.
        assert_eq!(newer_half(old, 40), b"third line\n");
        assert_eq!(newer_half(b"short\n", 4096), b"short\n");
        assert_eq!(newer_half(b"", 4096), b"");
    }

    #[test]
    fn exceptions_and_hang_kills_count_as_crashes() {
        // Access violation, a Rust panic's fail-fast, heap corruption, a C++ exception, Windows
        // ending a program that does not respond, the watchdog ending one whose dump hangs.
        for code in [
            pecofence_platform::crashlog::DUMP_STUCK,
            0xC000_0005,
            0xC000_0409,
            0xC000_0374,
            0xE06D_7363,
            0xCFFF_FFFF,
        ] {
            assert!(crashed(code), "{code:#x}");
        }
        // A clean exit, Task Manager (1), TerminateProcess(-1), Ctrl+C, a sign-out.
        for code in [0, 1, 0xFFFF_FFFF, 0xC000_013A, 0x4001_0004] {
            assert!(!crashed(code), "{code:#x}");
        }
    }

    #[test]
    fn a_quick_restart_happens_once_per_gap() {
        let stamp = std::env::temp_dir().join(format!("pf-wd-stamp-{}", std::process::id()));
        let _ = std::fs::remove_file(&stamp);
        let gap = std::time::Duration::from_secs(600);
        assert!(!restarted_within(&stamp, gap), "no stamp yet");
        std::fs::write(&stamp, now_secs().to_string()).unwrap();
        assert!(restarted_within(&stamp, gap));
        std::fs::write(&stamp, (now_secs() - 601).to_string()).unwrap();
        assert!(!restarted_within(&stamp, gap));
        std::fs::write(&stamp, "garbage").unwrap();
        assert!(!restarted_within(&stamp, gap));
        let _ = std::fs::remove_file(&stamp);
    }
}
