//! A line in the log when PecoFence keeps the processor busy (GitHub #241: on one machine a
//! quarter of a core went to PecoFence all the time, and its log could not say what did it).
//! Checked with the housekeeping tick once a minute: when the last stretch took 2 % of one
//! core or more, the line says which threads used it, what the UI thread handled most and
//! how many frames were drawn. At most one line every 15 minutes. The hourly `activity` line
//! gives the share of a core since the line before ([`BusyWatch::take_hour_share`]).
//! GitHub #270: a quarter of a core went to a worker that was started and ended twice a
//! second (the Recycle Bin asked after every shell notice), so no thread alive at the check
//! had the time and `threads=` was empty. The time of threads that ended is now named
//! ("ended threads"), with how often the Recycle Bin was asked and which shell notices came.

use super::App;
use pecofence_platform::busy;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// The share of one core over the last stretch from which the line is written. GitHub #251:
/// Task Manager's 1 to 2 % of a virtual machine's processors stayed under the first 10 %.
const BUSY_PERCENT: f64 = 2.0;
const QUIET_AFTER_LINE: Duration = Duration::from_secs(15 * 60);

#[derive(Default)]
pub(super) struct BusyWatch {
    since: Option<(Instant, Duration)>,
    threads: HashMap<u32, Duration>,
    logged: Option<Instant>,
    /// Frames drawn since the last check (`App::on_frame`).
    pub(super) frames: u32,
    /// When the stretch of the `activity` line began, and the processor time then.
    hour: Option<(Instant, Duration)>,
}

impl BusyWatch {
    /// The share of one core since the last call (None the first time), for the `activity` line.
    pub(super) fn take_hour_share(&mut self) -> Option<f64> {
        let now = (Instant::now(), busy::process_cpu()?);
        let (at, cpu) = self.hour.replace(now)?;
        Some(percent(now.1.saturating_sub(cpu), now.0.duration_since(at)))
    }
}

/// Whether a stretch of `over` at `used` % of a core writes the busy line, `since_line` after
/// the last one.
fn writes_line(used: f64, over: Duration, since_line: Option<Duration>) -> bool {
    used >= BUSY_PERCENT
        && over >= Duration::from_secs(30)
        && !since_line.is_some_and(|d| d < QUIET_AFTER_LINE)
}

/// The processor time of threads that had ended by the check: what the process used less
/// what the threads still alive used (a thread that ended takes its time with it).
fn ended_threads(process: Duration, alive: Duration) -> Duration {
    process.saturating_sub(alive)
}

/// Percent of one core that `used` is of `over`.
fn percent(used: Duration, over: Duration) -> f64 {
    if over.is_zero() {
        return 0.0;
    }
    (used.as_secs_f64() / over.as_secs_f64() * 1000.0).round() / 10.0
}

impl App {
    pub(super) fn check_busy(&mut self) {
        let now = Instant::now();
        let Some(cpu) = busy::process_cpu() else {
            return;
        };
        let listing = Instant::now();
        let threads = busy::thread_cpu();
        // How long the look at the threads took, on the thread of the windows.
        let threads_listed_ms = (listing.elapsed().as_secs_f64() * 10_000.0).round() / 10.0;
        let ui = busy::current_thread_id();
        let watch = &mut self.busy;
        let frames = std::mem::take(&mut watch.frames);
        let tally = busy::take_tally(4);
        let (bin_asks, bin_ask_time) = pecofence_platform::shell::take_recycle_bin_asks();
        let shell_notices = pecofence_platform::shell_notify::take_seen();
        let before = std::mem::take(&mut watch.threads);
        watch.threads = threads.iter().map(|(id, _, t)| (*id, *t)).collect();
        let Some((at, cpu_before)) = watch.since.replace((now, cpu)) else {
            return;
        };
        let over = now.duration_since(at);
        let process = cpu.saturating_sub(cpu_before);
        let used = percent(process, over);
        let busy_line = writes_line(used, over, watch.logged.map(|t| t.elapsed()));
        // The same facts at debug level every minute (the test boxes log at debug).
        if !busy_line && !tracing::enabled!(tracing::Level::DEBUG) {
            return;
        }
        if busy_line {
            watch.logged = Some(now);
        }
        // Threads of one name (the software renderer's workers, say) count together.
        let mut by_name: HashMap<String, (Duration, u32)> = HashMap::new();
        let mut alive = Duration::ZERO;
        for (id, name, t) in &threads {
            let label = if *id == ui {
                "ui".to_string()
            } else if name.is_empty() {
                "unnamed".to_string()
            } else {
                name.clone()
            };
            let was = before.get(id).copied().unwrap_or_default();
            let entry = by_name.entry(label).or_default();
            entry.0 += t.saturating_sub(was);
            entry.1 += 1;
            alive += t.saturating_sub(was);
        }
        let ended = ended_threads(process, alive);
        by_name.insert("ended threads".to_string(), (ended, 1));
        let mut by_thread: Vec<(String, u32, f64)> = by_name
            .into_iter()
            .map(|(label, (t, n))| (label, n, percent(t, over)))
            .filter(|(.., p)| *p >= 0.5)
            .collect();
        by_thread.sort_by(|a, b| b.2.total_cmp(&a.2));
        let threads_text = by_thread
            .iter()
            .take(4)
            .map(|(label, n, p)| match n {
                1 => format!("{label} {p} %"),
                _ => format!("{label} ({n} threads) {p} %"),
            })
            .collect::<Vec<_>>()
            .join(", ");
        let frame_run_s = self
            .frame_run
            .started
            .filter(|_| self.frame_prev.is_some())
            .map(|t| t.elapsed().as_secs());
        let cores = std::thread::available_parallelism().map_or(0, |n| n.get());
        let handled = tally.join(", ");
        if busy_line {
            tracing::info!(
                percent_of_a_core = used,
                cores,
                seconds = over.as_secs(),
                threads = %threads_text,
                ended_threads_percent = percent(ended, over),
                ui_thread_handled = %handled,
                frames,
                frame_run_s,
                recycle_bin_asks = bin_asks,
                recycle_bin_ask_ms = bin_ask_time.as_millis() as u64,
                shell_notices = %shell_notices,
                threads_listed_ms,
                "busy: PecoFence used the processor"
            );
        } else {
            tracing::debug!(
                percent_of_a_core = used,
                seconds = over.as_secs(),
                threads = %threads_text,
                ended_threads_percent = percent(ended, over),
                ui_thread_handled = %handled,
                frames,
                recycle_bin_asks = bin_asks,
                recycle_bin_ask_ms = bin_ask_time.as_millis() as u64,
                shell_notices = %shell_notices,
                threads_listed_ms,
                "processor over the last minute"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ended_threads, percent, writes_line};
    use std::time::Duration;

    #[test]
    fn a_minute_at_two_percent_of_a_core_writes_the_line_once_a_quarter_hour() {
        let s = Duration::from_secs;
        assert!(writes_line(2.0, s(60), None));
        assert!(!writes_line(1.9, s(60), None));
        assert!(!writes_line(50.0, s(20), None), "a stretch under 30 s");
        assert!(!writes_line(50.0, s(60), Some(s(14 * 60))));
        assert!(writes_line(2.0, s(60), Some(s(15 * 60))));
    }

    #[test]
    fn the_time_no_thread_alive_has_went_to_threads_that_ended() {
        let ms = Duration::from_millis;
        // GitHub #270: 15 s of a minute, 0.2 s of it in the threads alive at the check.
        let ended = ended_threads(ms(15_000), ms(200));
        assert_eq!(percent(ended, Duration::from_secs(60)), 24.7);
        // The two readings are taken a moment apart: never below zero.
        assert_eq!(ended_threads(ms(100), ms(101)), Duration::ZERO);
    }

    #[test]
    fn percent_is_of_one_core_with_one_decimal() {
        let s = Duration::from_secs;
        assert_eq!(percent(Duration::from_millis(15_000), s(60)), 25.0);
        assert_eq!(percent(Duration::from_millis(61), s(60)), 0.1);
        assert_eq!(percent(s(1), Duration::ZERO), 0.0);
    }
}
