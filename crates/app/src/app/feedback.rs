//! The 「反馈」 section of the settings page's 「关于」 page: what it may send along with the user's text (system facts
//! and the shareable log, see `crate::share_log`) and the offer to report a crash on the next
//! start. The page itself posts to the feedback service; nothing here touches the network.

use super::*;
use pecofence_core::config_store::ReadError;

/// The feedback service (the Cloudflare Worker in `services/feedback`), which files each report
/// as an issue in a private repository. `PECOFENCE_FEEDBACK_URL` points a test instance
/// elsewhere (e.g. `wrangler dev`).
const FEEDBACK_URL: &str = "https://api.pecofence.jiang.jp/feedback";
/// How much shareable log goes with a report, at most, all runs together (the service takes
/// 52 KB); a long message leaves less room, see [`log_budget`].
const LOG_MAX_BYTES: usize = 50 * 1024;
/// The service refuses a body over 64 KB (bytes); this leaves one free.
const BODY_MAX_BYTES: usize = 63 * 1024;
/// What a body holds besides the message and the log: 12 system facts of up to 200
/// characters, the e-mail address, the JSON keys, and the escapes the log's lines need.
const REPORT_OVERHEAD_BYTES: usize = 4 * 1024;
/// The first lines of a longer log that go with it: the startup lines (monitors, config,
/// desktop generation, icon host, settings), which the end of a long run no longer shows.
const LOG_HEAD_BYTES: usize = 8 * 1024;
/// At most this much of the stretch a long log leaves out is kept: its warnings, errors and
/// [`KEY_MESSAGES`] lines, the newest when they do not all fit.
const LOG_KEPT_BYTES: usize = 8 * 1024;
/// The previous run's log goes along too when this run's leaves at least this much room (this
/// run just started: the user may have restarted PecoFence after the trouble).
const PREVIOUS_RUN_MIN_BYTES: usize = 4 * 1024;
/// Room for the lines that mark where runs and left-out stretches begin.
const MARKER_BYTES: usize = 128;
/// The start of the messages kept from a left-out stretch besides warnings and errors: the
/// events reports most often turn on. `tests::key_messages_are_logged` pins them to the code.
const KEY_MESSAGES: &[&str] = &[
    "display changed",
    "fence placed on display change",
    "fence DPI changed",
    "fence WM_DPICHANGED",
    "fence rect saved",
    "fence rect not saved",
    "fences covered",
    "fence hidden/minimized",
    "fence minimized by another program",
    "session changed",
    "quitting",
    "work area changed",
    "icon host changed",
    // Logged when what the backdrop is built from changes, not at every new picture.
    "wallpaper read",
    "show desktop",
    "fences visibility toggled",
    "double-click on empty desktop",
    "windows desktop",
    "settings changed",
    "rules applied",
    "fence created",
    "fence deleted",
    "GPU device rebuilt",
    "TaskbarCreated",
    "system suspending",
    "system resumed",
    "session ending",
    "UI thread",
];
/// Key messages a run writes once, near its start, that say what the PC has: the menu
/// extensions of other programs that the shell helper loaded, and whether Windows' part of the
/// item menus is off. The newest key lines alone always pushed them out of a long run's excerpt
/// (feedback #352: "the menu has no entry of IP-guard", and nothing in the log named a module),
/// so they are kept first, within [`ONCE_BYTES`].
const ONCE_MESSAGES: &[&str] = &[
    "shell extension loaded",
    "shell helper ready",
    "item menu: without the Windows part",
];
/// Room for the lines of [`ONCE_MESSAGES`] in a left-out stretch: about fourteen lines.
const ONCE_BYTES: usize = 2 * 1024;
/// The feedback service refuses a system fact longer than this (UTF-16 units).
const FACT_MAX: usize = 200;

/// Feedback-page state the app keeps between page loads.
#[derive(Default)]
pub(super) struct FeedbackState {
    /// The page to show once the freshly opened settings page is ready (`Some(crash)`).
    pub(super) focus: Option<bool>,
    /// The previous run ended in a panic or an unhandled exception (its shareable log says so).
    previous_run_crashed: bool,
    /// The previous run's shareable log stops without its last line: it hung and was ended, or
    /// was ended from Task Manager. Its log goes with a report too.
    previous_run_unfinished: bool,
    /// What a usage report says about such an end ([`end_words`]).
    previous_run_words: Vec<(&'static str, &'static str)>,
    /// The crash balloon is up; clicking it opens the feedback form.
    crash_offer_pending: bool,
}

/// Whether Windows' part of the item menus is off from the start: `marker`
/// (`windows-menu-off.marker` beside the config) is there with the name of a module in it.
/// The shell helper died three times in ten minutes in an earlier run, and a menu extension
/// that crashes every time must not cost three menus at every start; the tray menu turns the
/// part back on. An empty marker is one of 0.4.0 to 0.5.5, from a crash in a menu extension
/// inside PecoFence itself: that cannot happen any more, and the marker goes.
pub(super) fn windows_menu_off_at_start(marker: &Path) -> bool {
    let Ok(module) = std::fs::read_to_string(marker) else {
        return false;
    };
    let module = module.trim();
    if module.is_empty() {
        let removed = std::fs::remove_file(marker).is_ok();
        tracing::info!(
            removed,
            "marker of an earlier version for menus without the Windows part removed"
        );
        return false;
    }
    tracing::info!(
        module,
        "item menus are built without the Windows part: the shell helper died three times"
    );
    true
}

/// Whether a shareable log records a crash: the panic hook's `PANIC` or crashlog's line.
fn log_records_crash(log: &str) -> bool {
    log.lines().any(|line| {
        line.contains(": PANIC location=")
            || line.contains(": CRASH (unhandled exception)")
            || line.contains(HANG_END)
    })
}

/// The hang watch's line when it ended a run stuck inside another program's module
/// (`pecofence_platform::hangwatch`); it has the fields of crashlog's line.
const HANG_END: &str = ": HANG: ending to restart";

/// A field of crashlog's line, or of the hang watch's, in a shareable log (`at`,
/// `module_owner`, `command`).
fn crash_field<'a>(log: &'a str, name: &str) -> Option<&'a str> {
    let line = log
        .lines()
        .find(|line| line.contains(": CRASH (unhandled exception)") || line.contains(HANG_END))?;
    line_field(line, name)
}

/// The value of the field `name` in a line of a shareable log, or in a log line the shell
/// helper sent, where a word stands in quotes (`module_owner="other"`).
fn line_field<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    line.split_whitespace()
        .find_map(|w| w.strip_prefix(name)?.strip_prefix('='))
        .map(|value| value.trim_matches('"'))
}

/// What a usage report says about a run that crashed or was cut off, read from its shareable
/// log: `health` names with one of the fixed words written here, never a word of the log
/// (`docs/USAGE_STATS.md` explains each).
/// - `crashKind`: `panic`, `exception`, or `hang` when the hang watch ended the run.
/// - `crashIn`, whose code it was in: `pecofence`, `windows` or `other` (another program's
///   module), as crashlog's `module_owner`; a panic is PecoFence's own.
/// - `stoppedIn`, where the log stops, the first of these that applies: `session_end` (Windows
///   had announced the end of the session), `exiting` (PecoFence had begun to quit),
///   `startup` (the start was not done), `shell_menu` or `command` (inside a command, by the
///   crash line or the hang watch's last word; `shell_menu`: one that builds Windows' menu
///   for a file), `not_responding` (the UI thread had stopped answering outside a command),
///   `asleep` (the PC had gone to sleep and not come back), else `running`.
fn end_words(log: &str) -> Vec<(&'static str, &'static str)> {
    let mut words = Vec::new();
    let crash = log.lines().find(|line| log_records_crash(line));
    if let Some(line) = crash {
        let panic = line.contains(": PANIC location=");
        let kind = match line.contains(HANG_END) {
            true => "hang",
            false if panic => "panic",
            false => "exception",
        };
        words.push(("crashKind", kind));
        let owner = match line_field(line, "module_owner") {
            Some("pecofence") => Some("pecofence"),
            Some("windows") => Some("windows"),
            Some("other") => Some("other"),
            _ => panic.then_some("pecofence"),
        };
        words.extend(owner.map(|owner| ("crashIn", owner)));
    }
    // The hang watch's last word, when it is that the UI thread does not answer.
    let stuck = log
        .rfind(": UI thread not responding")
        .filter(|&at| !log[at..].contains(": UI thread responding again"))
        .and_then(|at| log[at..].lines().next());
    // The command a line names, as a word (the hang watch writes `none` for none).
    let inside = |line: &str| match line_field(line, "command")? {
        "none" => None,
        "ItemMenu" | "PeekSearchRowMenu" | "Prewarm" => Some("shell_menu"),
        _ => Some("command"),
    };
    let asleep = log
        .rfind(": system suspending")
        .is_some_and(|at| !log[at..].contains(": system resumed"));
    let stopped = if log.contains(": session ending") {
        "session_end"
    } else if log.contains(": quitting") {
        "exiting"
    } else if !log.contains(": startup done") {
        "startup"
    } else if let Some(word) = crash.and_then(inside) {
        word
    } else if let Some(line) = stuck {
        inside(line).unwrap_or("not_responding")
    } else if asleep {
        "asleep"
    } else {
        "running"
    };
    words.push(("stoppedIn", stopped));
    words
}

/// The module crashlog's line in a shareable log names as the faulting one
/// (`at=ExplorerPatcher.amd64.dll+0xc0c1`).
fn crash_module(log: &str) -> Option<&str> {
    let at = crash_field(log, "at")?;
    at.split_once('+').map(|(module, _)| module)
}

/// The faulting module when it belongs to another program installed on the PC: crashlog found
/// it outside the Windows folder and PecoFence's own (`module_owner=other`), as WPS Office's
/// shell extension `qingshellext64.dll` (feedback #97, GitHub #167).
fn other_programs_module(log: &str) -> Option<&str> {
    (crash_field(log, "module_owner") == Some("other"))
        .then(|| crash_module(log))
        .flatten()
}

/// ExplorerPatcher's DLL: registered as a shell extension, it loads into every program that
/// shows the shell's folders, PecoFence included (feedback #81).
fn is_explorer_patcher(module: &str) -> bool {
    module.to_ascii_lowercase().starts_with("explorerpatcher.")
}

/// Whether a shareable log ends as a normal exit does (`main` writes `process exiting` last;
/// at a sign-out Windows may end the process before that, after `session ending`), or cannot
/// tell: an empty log, one that stopped at its size limit, or one of a version before the hang
/// watch, which wrote no `process exiting` (the first start after an update from 0.2.3).
fn log_ends_normally(log: &str) -> bool {
    log.trim().is_empty()
        || !log.contains(": hang watch started")
        || [
            ": process exiting",
            ": session ending",
            "(size limit reached",
        ]
        .iter()
        .any(|line| log.contains(line))
}

/// The last whole lines of `text` within `max` bytes.
fn tail(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut start = text.len() - max;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    let cut = &text[start..];
    cut.find('\n').map(|i| &cut[i + 1..]).unwrap_or(cut)
}

/// How much of the watchdog's log a report carries.
const WATCHDOG_BYTES: usize = 2048;

/// The watchdog's log for a report: its last lines under a heading; nothing without a log.
/// It tells what PecoFence's own log cannot: what happened after a run was gone (its exit
/// code, started again or why not, the desktop icons). The watchdog writes fixed words and
/// numbers only.
fn watchdog_lines(log: Option<&str>) -> String {
    match log.map(str::trim_end).filter(|log| !log.is_empty()) {
        Some(log) => format!(
            "--- the watchdog's last lines ---\n{}\n",
            tail(log, WATCHDOG_BYTES)
        ),
        None => String::new(),
    }
}

/// The first whole lines of `text` within `max` bytes.
fn head(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].rfind('\n').map(|i| &text[..=i]).unwrap_or("")
}

/// Whether a shareable log line (`time LEVEL target: message fields`) is one an excerpt keeps
/// from the stretch it leaves out.
fn is_key_line(line: &str) -> bool {
    let level = line.split_whitespace().nth(1).unwrap_or("");
    if level == "WARN" || level == "ERROR" {
        return true;
    }
    let message = line.split_once(": ").map_or("", |(_, m)| m);
    KEY_MESSAGES.iter().any(|k| message.starts_with(k)) || is_once_line(line)
}

/// Whether a shareable log line is one of [`ONCE_MESSAGES`].
fn is_once_line(line: &str) -> bool {
    let message = line.split_once(": ").map_or("", |(_, m)| m);
    ONCE_MESSAGES.iter().any(|k| message.starts_with(k))
}

/// The lines of `stretch` an excerpt keeps ([`is_key_line`]), each with the lines that go on
/// from it (a crash's stack, a repeat count), within `max` bytes: when they do not all fit, the
/// lines a run writes once ([`ONCE_MESSAGES`], the oldest first) and then the newest of the
/// others. Returns them and how many lines they are.
fn key_lines(stretch: &str, max: usize) -> (String, usize) {
    let mut records: Vec<String> = Vec::new();
    let mut keeping = false;
    for line in stretch.split_inclusive('\n') {
        // A field written over several lines (a stack) goes on indented; a repeat count names
        // no message of its own.
        if line.starts_with(' ') || line.contains(": (the previous message repeated") {
            if keeping && let Some(last) = records.last_mut() {
                last.push_str(line);
            }
            continue;
        }
        keeping = is_key_line(line);
        if keeping {
            records.push(line.to_string());
        }
    }
    let mut keep = vec![false; records.len()];
    let mut bytes = 0;
    for (i, record) in records.iter().enumerate() {
        if is_once_line(record) && bytes + record.len() <= ONCE_BYTES.min(max) {
            bytes += record.len();
            keep[i] = true;
        }
    }
    for (i, record) in records.iter().enumerate().rev() {
        if keep[i] {
            continue;
        }
        if bytes + record.len() > max {
            break;
        }
        bytes += record.len();
        keep[i] = true;
    }
    let text: String = (records.iter().zip(&keep))
        .filter(|(_, keep)| **keep)
        .map(|(record, _)| record.as_str())
        .collect();
    let lines = text.lines().count();
    (text, lines)
}

/// A run's log within `max` bytes: all of it, or its first lines and its last lines, and
/// between them a line saying how many were left out, followed by the warnings, errors and
/// key events among those.
fn excerpt(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let head = head(text, LOG_HEAD_BYTES.min(max / 4));
    let rest = &text[head.len()..];
    let room = max.saturating_sub(head.len() + 2 * MARKER_BYTES);
    // The key lines of what the longest tail leaves out take that much room from the tail (up
    // to their share); the shorter tail leaves more out, whose newest key lines may take it.
    let longest = tail(rest, room);
    let share = LOG_KEPT_BYTES.min(room / 4);
    let (first, _) = key_lines(&rest[..rest.len() - longest.len()], share);
    let tail = tail(rest, room - first.len());
    let stretch = &rest[..rest.len() - tail.len()];
    let (kept, kept_lines) = key_lines(stretch, first.len());
    let left = stretch.lines().count() - kept_lines;
    if kept.is_empty() {
        return format!("{head}--- {left} lines left out ---\n{tail}");
    }
    format!(
        "{head}--- {left} lines left out; the {kept_lines} warning, error and key event lines among them follow ---\n{kept}--- end of the lines kept from that stretch ---\n{tail}"
    )
}

/// The room for the log in a report whose message is `message_bytes` long (UTF-8): all of
/// [`LOG_MAX_BYTES`] for the usual short message, less for a long one, so that a 5000-character
/// Chinese message (15 KB) still fits the service's body limit.
fn log_budget(message_bytes: usize) -> usize {
    BODY_MAX_BYTES
        .saturating_sub(message_bytes + REPORT_OVERHEAD_BYTES)
        .min(LOG_MAX_BYTES)
}

/// The log that goes with a report, within `budget` bytes: this run's, after the previous
/// run's when that one crashed or did not end normally (`how`), or when this run's leaves room.
fn report_log(previous: Option<&str>, how: Option<&str>, current: &str, budget: usize) -> String {
    let previous = previous.filter(|p| !p.trim().is_empty());
    let (previous, current) = match (previous, how) {
        (Some(previous), Some(_)) => {
            // The run that went wrong first; this one gets at most half.
            let mine = current.len().min(budget / 2);
            let previous = excerpt(previous, budget.saturating_sub(mine + 2 * MARKER_BYTES));
            let room = budget.saturating_sub(previous.len() + 2 * MARKER_BYTES);
            (Some(previous), excerpt(current, room))
        }
        (Some(previous), None) => {
            let current = excerpt(current, budget.saturating_sub(2 * MARKER_BYTES));
            let room = budget.saturating_sub(current.len() + 2 * MARKER_BYTES);
            let previous = (room >= PREVIOUS_RUN_MIN_BYTES).then(|| excerpt(previous, room));
            (previous, current)
        }
        (None, _) => (None, excerpt(current, budget)),
    };
    let Some(previous) = previous else {
        return current;
    };
    let how = how.map_or(String::new(), |how| format!(" ({how})"));
    format!("--- previous run{how} ---\n{previous}\n--- this run ---\n{current}")
}

/// A system fact cut to what the feedback service accepts.
fn fact(text: String) -> String {
    if text.encode_utf16().count() <= FACT_MAX {
        return text;
    }
    let mut cut: String = text.chars().take(FACT_MAX - 1).collect();
    while cut.encode_utf16().count() > FACT_MAX - 1 {
        cut.pop();
    }
    cut.push('…');
    cut
}

/// What starts PecoFence at sign-in, in a report's `startup` fact: the Run entry and Windows'
/// own switch for it (`pecofence_platform::autostart::ProductEntry`).
fn autostart_words(entry: pecofence_platform::autostart::ProductEntry) -> String {
    let run = match entry.this_copy {
        None => "none",
        Some(true) => "this copy",
        Some(false) => "another copy",
    };
    let windows = match entry.windows_on {
        None => "not set",
        Some(true) => "on",
        Some(false) => "off",
    };
    format!(", Run entry {run}, Windows' switch {windows}")
}

/// What starts the Store edition at sign-in, in a report's `startup` fact: the state Windows
/// keeps for the package's startup task, and with a policy state Windows' two values behind it
/// (`pecofence_platform::store::StartupPolicy`).
fn store_startup_words(
    state: pecofence_platform::store::StartupState,
    policy: pecofence_platform::store::StartupPolicy,
) -> String {
    use pecofence_platform::store::StartupState;
    match state {
        StartupState::DisabledByPolicy | StartupState::EnabledByPolicy => {
            format!(", startup task {state:?} ({})", policy.words())
        }
        _ => format!(", startup task {state:?}"),
    }
}

/// One line on what starts the installer or ZIP edition at sign-in: at the start, and after
/// 「随 Windows 启动」 was switched (`switched`). Feedback #355 said that PecoFence does not
/// start with Windows although the setting is on, and neither the log nor the report's facts
/// had anything but the setting.
pub(super) fn log_autostart(wanted: bool, switched: bool) {
    if pecofence_platform::process::is_packaged() {
        return;
    }
    let entry = pecofence_platform::autostart::product_entry();
    tracing::info!(
        setting_on = wanted,
        switched,
        this_copy = ?entry.this_copy,
        windows_on = ?entry.windows_on,
        "autostart: the Run entry (this_copy: None there is none, false it starts another copy) and Windows' own switch for it (windows_on: None no record, false switched off in Windows' Startup apps, where the entry is then passed by at sign-in)"
    );
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

fn yes_no(yes: bool) -> &'static str {
    if yes { "yes" } else { "no" }
}

/// The drive a path is on (`D: (removable)`), or the kind of place without a letter: a report
/// needs to know whether the program or its configuration sit on another drive (os error 17).
fn drive_of(path: &std::path::Path) -> String {
    let kind = shell::drive_kind(path);
    let text = path.to_string_lossy();
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(letter), Some(':')) if letter.is_ascii_alphabetic() => {
            format!("{}: ({kind})", letter.to_ascii_uppercase())
        }
        _ => kind.to_string(),
    }
}

/// How this copy was installed: the Store, Setup (which leaves its uninstaller next to the
/// program; winget runs the same Setup) or a ZIP; `portable` runs keep their configuration
/// next to the program.
pub(super) fn install_kind(portable: bool) -> String {
    let kind = if pecofence_platform::process::is_packaged() {
        "Microsoft Store"
    } else if std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("unins000.exe").exists()))
        .unwrap_or(false)
    {
        "installer"
    } else {
        "ZIP"
    };
    if portable {
        format!("{kind}, portable")
    } else {
        kind.to_string()
    }
}

impl App {
    fn share_log(&self, suffix: &str) -> Option<String> {
        self.read_share_log(suffix).ok()
    }

    /// A shareable log's text; a file that exists but cannot be read is logged.
    fn read_share_log(&self, suffix: &str) -> std::io::Result<String> {
        let dir = crate::log_dir().ok_or(std::io::ErrorKind::NotFound)?;
        let name = pecofence_core::brand::log_file_name(self.instance.as_deref(), suffix);
        let read = std::fs::read(dir.join(name));
        if let Err(e) = &read
            && e.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(error = %e, "shareable log unreadable");
        }
        read.map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    }

    /// The previous run ended normally: it neither crashed nor stopped without its last line
    /// (known once `offer_crash_feedback` ran).
    pub(super) fn previous_run_ended_normally(&self) -> bool {
        !self.feedback.previous_run_crashed && !self.feedback.previous_run_unfinished
    }

    /// How the previous run ended, as `(crashed, cut off, words)`: a crash its log records, or
    /// a log that stops without its last line, and what a usage report says about either
    /// ([`end_words`]; known once `offer_crash_feedback` ran).
    pub(super) fn previous_run_end(&self) -> (bool, bool, Vec<(&'static str, &'static str)>) {
        (
            self.feedback.previous_run_crashed,
            self.feedback.previous_run_unfinished,
            self.feedback.previous_run_words.clone(),
        )
    }

    /// At startup: if the last run crashed, offer to report it from a tray balloon.
    pub(super) fn offer_crash_feedback(&mut self) {
        let previous = self.share_log(pecofence_core::brand::PREVIOUS_SHARE_LOG);
        let crashed = previous.as_deref().is_some_and(log_records_crash);
        self.feedback.previous_run_crashed = crashed;
        self.feedback.previous_run_unfinished = !crashed
            && previous
                .as_deref()
                .is_some_and(|log| !log_ends_normally(log));
        if self.feedback.previous_run_unfinished {
            tracing::info!("previous run did not end normally");
        }
        if !self.previous_run_ended_normally() {
            let words = end_words(previous.as_deref().unwrap_or_default());
            for (what, outcome) in &words {
                tracing::info!(what, outcome, "previous run: how it ended");
            }
            self.feedback.previous_run_words = words;
        }
        // Item menus without the Windows part (`windows_menu_off_at_start`): the way back
        // is in the tray menu, so the icon shows until it was taken.
        if self.windows_menu_off() && !self.state.config.settings.show_tray_icon {
            self.apply_tray_wanted("item menus are without the Windows part");
        }
        if !crashed {
            return;
        }
        tracing::info!("previous run crashed; offering to send feedback");
        let log = previous.as_deref().unwrap_or_default();
        let text = if crash_module(log).is_some_and(is_explorer_patcher) {
            tracing::info!("the crash was inside ExplorerPatcher");
            pecofence_core::i18n::text(
                "请在 ExplorerPatcher 的 Properties › File Explorer 里取消“Register as shell extension”并重启资源管理器。上次因它出错而关闭。",
            )
            .to_string()
        } else if let Some(module) = other_programs_module(log) {
            tracing::info!(module, "the crash was inside another program's module");
            pecofence_core::i18n::format(
                "更新或卸载 {0} 所属的程序可能会解决：上次 PecoFence 因这个文件出错而关闭。点击这里报告问题。",
                &[module.to_string()],
            )
        } else {
            pecofence_core::i18n::text("PecoFence 上次意外关闭了。点击这里报告问题。").to_string()
        };
        if let Some(t) = &self.tray {
            t.show_info("PecoFence", &text, true);
            self.feedback.crash_offer_pending = true;
        }
    }

    /// Item menus are built without Windows' part (see `windows_menu_off_at_start`).
    pub(super) fn windows_menu_off(&self) -> bool {
        self.shell_host.borrow().is_off()
    }

    /// A shell helper died; `crash`: the `CRASH` line a helper logged last. With `off` it was
    /// the third death in ten minutes and Windows' part of the item menus is off: the marker
    /// keeps it off at the next start, and one notice says so and names the module.
    pub(super) fn on_shell_helper_died(&mut self, crash: Option<&str>, off: bool) {
        // The helper itself when no other program's module is named.
        let module = crash
            .and_then(other_programs_module)
            .unwrap_or(pecofence_ipc::shell::EXE);
        tracing::info!(
            module,
            off,
            "shell helper died: the module its crash was in"
        );
        if !off {
            return;
        }
        tracing::warn!(
            module,
            "Windows entries turned off after three deaths of the shell helper"
        );
        if let Err(e) = std::fs::write(self.state.windows_menu_marker(), module) {
            tracing::warn!(error = %e, "marker for menus without the Windows part not written");
        }
        if !self.state.config.settings.show_tray_icon {
            self.apply_tray_wanted("item menus are without the Windows part");
        }
        // What the user can do comes first, the file last ({0} is another program's file or
        // the helper's own, so the sentence names no owner). Windows' banner shows 4 lines of
        // about 36 Latin or 18 Chinese characters and cuts the rest: keep every language
        // inside that with a 24-character file name (`i18n` tests the length).
        self.toast(pecofence_core::i18n::format(
            "右键菜单里的 Windows 菜单项已暂时关闭，可以在托盘菜单里恢复。建菜单时 {0} 连续出错。",
            &[module.to_string()],
        ));
    }

    /// The tray menu's entry: Windows' part is in the item menus again.
    pub(super) fn turn_windows_menu_on(&mut self) {
        let marker = self.state.windows_menu_marker();
        if let Err(e) = std::fs::remove_file(&marker)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(error = %e, "marker for menus without the Windows part not removed");
        }
        self.shell_host.borrow_mut().turn_on();
        tracing::info!("the Windows part of item menus turned back on from the tray menu");
        if !self.state.config.settings.show_tray_icon {
            self.apply_tray_wanted("the Windows part of item menus is back");
        }
    }

    /// A tray balloon was clicked; only the crash offer reacts to it.
    pub(super) fn on_balloon_click(&mut self) {
        if std::mem::take(&mut self.feedback.crash_offer_pending) {
            self.open_feedback(true);
        }
    }

    /// The balloon went away unclicked (or another one replaced it).
    pub(super) fn on_balloon_gone(&mut self) {
        self.feedback.crash_offer_pending = false;
    }

    /// Opens the settings window at the 「反馈」 form (on 「关于」); `crash` says it reports the last crash.
    pub(super) fn open_feedback(&mut self, crash: bool) {
        self.open_settings();
        let Some(host) = &self.settings else {
            return;
        };
        if host.ready {
            self.post_show_feedback(crash);
        } else {
            // The page is still loading; `ready` delivers the state and then the latest
            // request: this form, or a fence's options.
            self.feedback.focus = Some(crash);
            self.settings_focus_fence = None;
        }
    }

    /// `ready` from a freshly loaded page: show the feedback form if that is why it opened.
    pub(super) fn show_pending_feedback(&mut self) {
        if let Some(crash) = self.feedback.focus.take() {
            self.post_show_feedback(crash);
        }
    }

    fn post_show_feedback(&self, crash: bool) {
        if let Some(h) = &self.settings {
            h.post_json(&serde_json::json!({ "type": "showFeedback", "crash": crash }).to_string());
        }
    }

    /// What the page may send besides the user's own text, shown to them before sending.
    /// `message_bytes`: how long the user's message is now (UTF-8), which the log makes room for.
    pub(super) fn feedback_info_json(&self, message_bytes: usize) -> serde_json::Value {
        let install = install_kind(self.portable);
        let displays: Vec<String> = monitors::enumerate()
            .iter()
            .map(|m| {
                let b = m.bounds;
                format!(
                    "{}x{} @{},{} {:.0}%{}",
                    b.right - b.left,
                    b.bottom - b.top,
                    b.left,
                    b.top,
                    m.scale() * 100.0,
                    if m.primary { " primary" } else { "" }
                )
            })
            .collect();
        let settings = &self.state.config.settings;
        // Task Manager's number first, then where else memory sits: private commit counts
        // pages Windows trimmed, GPU memory the surfaces and textures.
        const MB: f64 = 1024.0 * 1024.0;
        let mem = pecofence_platform::memstats::MemoryStats::current().unwrap_or_default();
        let gpu = match self.ctx.stack.gpu_memory() {
            Some((local, shared)) => format!(
                "GPU {:.1} MB dedicated, {:.1} MB shared",
                local as f64 / MB,
                shared as f64 / MB,
            ),
            None => "GPU unknown".to_string(),
        };
        let memory = format!(
            "{:.1} MB (commit {:.1} MB, {gpu})",
            mem.private_working_set as f64 / MB,
            mem.private_commit as f64 / MB,
        );
        // 全透明 fences: one that "does not look transparent" is one the pointer is over.
        let clear: Vec<&pecofence_core::AppearanceOverride> = (self.state.fences().iter())
            .filter_map(|f| f.appearance.as_ref())
            .filter(|a| a.opacity.is_some_and(|o| o <= 0.0))
            .collect();
        // Windows itself: its build, where it sends the wheel (to the window with the keyboard,
        // a fence scrolls only after a click), and a Desktop folder labelled low, at which
        // Windows asks or refuses at every open. (The service takes twelve facts: no new one.)
        let mut windows_facts = format!(
            "build {}, wheel to {}",
            pecofence_platform::desktop::os_build(),
            sysparams::wheel_goes_to()
        );
        if super::DESKTOP_LABEL
            .get()
            .is_some_and(|label| *label == "low")
        {
            windows_facts.push_str(", Desktop folder's integrity label low");
        }
        // The settings that change how the fences sit on the desktop.
        let behavior = format!(
            "showDesktop {:?}, zorder {:?}, hideIcons {}, quickHide {}, peek {} (dim {}, {}, active {}), windowsDesktop hotkey {}, autostart {}, iconSize {}",
            settings.show_desktop,
            settings.zorder,
            on_off(settings.hide_real_icons),
            on_off(settings.quick_hide.enabled),
            on_off(settings.peek.enabled),
            on_off(settings.peek.dim),
            // 「双击 Ctrl」 chosen: no combination is registered, the fact says which it is.
            if settings.peek.double_ctrl {
                "double Ctrl".to_string()
            } else {
                settings.peek.chosen_hotkey().to_string()
            },
            self.peek_hotkey
                .map_or_else(|| "none".to_string(), |h| h.to_string()),
            settings
                .windows_desktop_hotkey()
                .map_or_else(|| "none".to_string(), |h| h.to_string()),
            on_off(settings.autostart),
            settings.icon_size,
        );
        // The fence windows as they are while the user writes the report.
        let windows = match self
            .anchor
            .try_borrow()
            .ok()
            .and_then(|a| a.as_ref().map(|a| a.window_report()))
        {
            Some(w) => format!(
                "{} fences: {} visible, {} cloaked, {} topmost, {} below the desktop, {} above other windows{}, {} off screen, {} resize strips over other programs; hidden by double-click {}, peek {}, show desktop {}, windows desktop {}; host {}",
                w.fences,
                w.visible,
                w.cloaked,
                w.topmost,
                w.below_host,
                w.above_windows,
                if w.covered_classes.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", w.covered_classes.join(", "))
                },
                w.off_screen,
                w.strips_above_windows,
                on_off(w.quick_hidden),
                on_off(w.peeking),
                on_off(w.show_desktop),
                on_off(self.windows_desktop),
                w.host.map_or("none".to_string(), |k| format!("{k:?}")),
            ),
            None => "unknown".to_string(),
        };
        let elevated = match process::is_elevated(process::current_pid()) {
            Some(true) => "yes",
            Some(false) => "no",
            None => "unknown",
        };
        let mut startup = format!(
            "started {} after Explorer, elevated {elevated}, Explorer elevated {}, config in {}, app on {}, config on {}",
            seconds_after_explorer().map_or("?".to_string(), |s| format!("{s} s")),
            explorer_elevated(),
            self.state.storage_kind(),
            std::env::current_exe().map_or("?".to_string(), |exe| drive_of(&exe)),
            drive_of(&self.state.config_path()),
        );
        // What starts it at sign-in besides the setting (the Store edition's is Windows' own).
        if !pecofence_platform::process::is_packaged() {
            startup.push_str(&autostart_words(
                pecofence_platform::autostart::product_entry(),
            ));
        } else if let Some(state) = self.store_startup_state {
            // The Store edition: Windows' switch for the package, and for a policy state the
            // two values of Windows that give it (forum linux.do 3135080 #37).
            startup.push_str(&store_startup_words(
                state,
                pecofence_platform::store::startup_policy(),
            ));
        }
        // Files the start could not use, by their OS error (the log may be unreadable too).
        for (what, _, error) in &self.state.load_failures {
            let reason = match error {
                ReadError::Io(e) => e
                    .raw_os_error()
                    .map_or_else(|| format!("{:?}", e.kind()), |c| format!("os error {c}")),
                ReadError::Invalid(_) => "invalid".to_string(),
            };
            startup.push_str(&format!(", {what} unusable ({reason})"));
        }
        // This run so far: what the questions after a report were about.
        let mut session = format!(
            "run {} min, remote desktop {}",
            self.started.elapsed().as_secs() / 60,
            yes_no(sysparams::remote_session()),
        );
        match self.live.first() {
            Some(live) => session.push_str(&format!(
                ", live wallpaper on {} of {} monitors ({})",
                self.live.len(),
                self.state.work_areas.len(),
                live.class()
            )),
            None => session.push_str(", no live wallpaper"),
        }
        match &self.last_display_change {
            Some((at, d)) => session.push_str(&format!(
                ", last display change {} min ago: {} monitors, layout {}, {} fences placed, {} moved",
                at.elapsed().as_secs() / 60,
                d.monitors,
                d.layout,
                d.placed,
                d.moved
            )),
            None => session.push_str(", no display change"),
        }
        // The service takes 12 facts at most: this is the 12th.
        let system = serde_json::json!({
            "app": format!("PecoFence {} ({install})", env!("CARGO_PKG_VERSION")),
            "windows": fact(windows_facts),
            "displays": fact(displays.join(", ")),
            "settings": fact(behavior),
            "state": fact(windows),
            "startup": fact(startup),
            "language": pecofence_core::i18n::language().tag(),
            // With 自动隐藏滚动条 (设置 › 外观; off as installed: the bar of a fence that scrolls
            // always shows). It stands here because the settings line is at its 200 characters.
            "theme": format!(
                "{}{}, {}, hideScrollbar {}, {}{}",
                if self.ctx.theme.borrow().liquid_glass { "LiquidGlass" } else { "Fluent" },
                match (settings.custom_theme.as_deref(), &self.custom_theme_error) {
                    (None, _) => String::new(),
                    (Some(_), Some(_)) => " (custom theme not loaded)".to_string(),
                    // A ready-made theme by its name; a theme file's name stays out.
                    (name, None) => match super::visuals::theme_label(name) {
                        "file" => " (custom theme)".to_string(),
                        ready => format!(" ({ready})"),
                    },
                },
                if self.theme_mode == ThemeMode::Dark { "dark" } else { "light" },
                on_off(settings.roll_up.hide_inactive_scrollbar),
                // The backdrop's brightness beside the desktop's own (feedback #313), and the
                // redraws that failed, when any did.
                super::visuals::backdrop_check_words(),
                match self.fences.values().map(|w| w.redraws_failed()).sum::<u32>() {
                    0 => String::new(),
                    failed => format!(", {failed} redraws failed"),
                },
            ),
            "workspace": format!(
                "{} fences, {} items, {} fully transparent ({} keep clear under the pointer)",
                self.state.fences().len(),
                self.state.workspace_item_count(),
                clear.len(),
                clear.iter().filter(|a| a.transparent_on_hover).count(),
            ),
            "memory": memory,
            "gpu": fact(self.ctx.stack.adapter().unwrap_or_else(|| "unknown".to_string())),
            "session": fact(session),
        });
        let previous_run = if self.feedback.previous_run_crashed {
            Some("crashed")
        } else if self.feedback.previous_run_unfinished {
            Some("did not end normally")
        } else {
            None
        };
        let previous = self.share_log(pecofence_core::brand::PREVIOUS_SHARE_LOG);
        // The newest lines may still be with the log's writer thread (a busy disk).
        pecofence_core::log_file::written(pecofence_core::log_file::LINE_WAIT);
        let current = self
            .read_share_log(pecofence_core::brand::SHARE_LOG)
            // The report still says why it has no log.
            .unwrap_or_else(|e| format!("--- the log could not be read: {e} ---\n"));
        let watchdog = watchdog_lines(
            self.share_log(pecofence_core::brand::WATCHDOG_LOG)
                .as_deref(),
        );
        // This run's log went on in a new file: the previous one is this run's too, and the
        // newest lines come first in the room.
        let continued = current.starts_with(pecofence_core::log_file::CONTINUED);
        let log = report_log(
            previous.as_deref(),
            previous_run.filter(|_| !continued),
            &current,
            log_budget(message_bytes).saturating_sub(watchdog.len()),
        );
        let log = if continued {
            log.replacen(
                "--- previous run ---\n",
                "--- this run, before its log went on in a new file ---\n",
                1,
            )
        } else {
            log
        };
        let log = format!("{watchdog}{log}");
        let url = pecofence_core::brand::var("PECOFENCE_FEEDBACK_URL")
            .ok()
            .filter(|u| u.starts_with("https://") || u.starts_with("http://127.0.0.1:"))
            .unwrap_or_else(|| FEEDBACK_URL.to_string());
        serde_json::json!({
            "type": "feedbackInfo",
            "url": url,
            "app": env!("CARGO_PKG_VERSION"),
            "language": pecofence_core::i18n::language().tag(),
            "crashed": self.feedback.previous_run_crashed,
            "system": system,
            "log": log,
            // The page asks again when the message has grown since (see `log_budget`).
            "messageBytes": message_bytes,
        })
    }

    /// `{"type": "action", "name": "feedback…"}` messages from the page.
    pub(super) fn on_feedback_action(&mut self, name: &str, v: &serde_json::Value) {
        match name {
            "feedbackInfo" => {
                let message_bytes =
                    v.get("messageBytes").and_then(|b| b.as_u64()).unwrap_or(0) as usize;
                if let Some(h) = &self.settings {
                    h.post_json(&self.feedback_info_json(message_bytes).to_string());
                }
            }
            "feedbackResult" => {
                let status = v.get("status").and_then(|s| s.as_u64()).unwrap_or(0);
                if (200..300).contains(&status) {
                    tracing::info!(status, "feedback sent");
                    // A crash report went out; the next one starts from this run.
                    self.feedback.previous_run_crashed = false;
                    self.feedback.previous_run_unfinished = false;
                } else {
                    tracing::warn!(status, "feedback not sent");
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crash_lines_are_recognised() {
        assert!(log_records_crash(
            "2026-10-04T12:00:00Z ERROR pecofence: PANIC location=crates/app/src/x.rs:1:2 payload=boom\n"
        ));
        assert!(log_records_crash(
            "t ERROR pecofence_platform::crashlog: CRASH (unhandled exception) code=0xc0000005\n"
        ));
        assert!(!log_records_crash(
            "t  INFO pecofence::app: config loaded fences=7\n"
        ));
    }

    #[test]
    fn the_faulting_module_is_read_from_the_crash_line() {
        // As feedback #81's log has it: the stack follows on the next lines.
        let log = "t  INFO pecofence::app: process started\n\
            t ERROR pecofence_platform::crashlog: CRASH (unhandled exception) code=0xc0000005 at=ExplorerPatcher.amd64.dll+0xc0c1 module_version=26100.8457.70.3 access=write stack=  ExplorerPatcher.amd64.dll+0xc0c1\n  combase.dll+0x1c6e85\n";
        assert_eq!(crash_module(log), Some("ExplorerPatcher.amd64.dll"));
        assert!(is_explorer_patcher("ExplorerPatcher.amd64.dll"));
        assert!(is_explorer_patcher("explorerpatcher.IA-32.dll"));
        let ours = "t ERROR pecofence_platform::crashlog: CRASH (unhandled exception) code=0xc0000005 at=pecofence.exe+0x1f368 stack=  ExplorerPatcher.amd64.dll+0x19b37\n";
        assert!(!crash_module(ours).is_some_and(is_explorer_patcher));
        // A panic names no module.
        assert_eq!(
            crash_module("t ERROR pecofence: PANIC location=crates/app/src/x.rs:1:2\n"),
            None
        );
    }

    #[test]
    fn another_programs_module_is_named_only_when_crashlog_says_so() {
        // As GitHub #167's line, with the owner 0.2.5's crashlog adds.
        let wps = "t ERROR pecofence_platform::crashlog: CRASH (unhandled exception) code=0xc0000005 at=qingshellext64.dll+0x1b7b3 module_version=12.1.0.29162 module_owner=other access=read stack=  qingshellext64.dll+0x1b7b3\n  shell32.dll+0x349ac\n";
        assert_eq!(other_programs_module(wps), Some("qingshellext64.dll"));
        // Windows' own DLLs and PecoFence's are not another program's.
        let gpu = "t ERROR pecofence_platform::crashlog: CRASH (unhandled exception) code=0xc0000005 at=amdxx64.dll+0xd0c82 module_owner=windows stack=  amdxx64.dll+0xd0c82\n";
        assert_eq!(other_programs_module(gpu), None);
        let ours = "t ERROR pecofence_platform::crashlog: CRASH (unhandled exception) code=0xc0000005 at=pecofence.exe+0x1f368 module_owner=pecofence stack=  qingshellext64.dll+0x1\n";
        assert_eq!(other_programs_module(ours), None);
        // A log of 0.2.4 or earlier does not say: the plain notice.
        let old = "t ERROR pecofence_platform::crashlog: CRASH (unhandled exception) code=0xc0000005 at=qingshellext64.dll+0xbf23 module_version=12.1.0.29161 stack=  qingshellext64.dll+0xbf23\n";
        assert_eq!(other_programs_module(old), None);
        // Only crashlog's line counts, and only a field of that very name.
        assert_eq!(crash_field(wps, "module"), None);
        assert_eq!(
            other_programs_module("t  INFO x: module_owner=other\n"),
            None
        );
    }

    #[test]
    fn the_marker_of_three_deaths_keeps_windows_entries_off_and_an_older_one_goes() {
        let marker = std::env::temp_dir().join(format!("pf-marker-{}", std::process::id()));
        let _ = std::fs::remove_file(&marker);
        assert!(!windows_menu_off_at_start(&marker));
        // 0.4.0 to 0.5.5 wrote an empty file after a crash while a menu was built.
        std::fs::write(&marker, b"").unwrap();
        assert!(!windows_menu_off_at_start(&marker));
        assert!(!marker.exists());
        // Three deaths of the shell helper write the module's name.
        std::fs::write(&marker, "qingshellext64.dll").unwrap();
        assert!(windows_menu_off_at_start(&marker));
        assert!(marker.exists());
        let _ = std::fs::remove_file(&marker);
        // The helper's crash line reads as PecoFence's own, and so does the hang watch's.
        let crash = "pecofence_platform::crashlog: CRASH (unhandled exception) code=0xc0000005 at=pf_shellext_fault.dll+0x3350 command=\"ItemMenu\" module_owner=\"other\" access=\"read\" stack=  pf_shellext_fault.dll+0x3350\n  pecofence-shell.exe+0x2f1\n";
        assert_eq!(other_programs_module(crash), Some("pf_shellext_fault.dll"));
        assert_eq!(crash_field(crash, "command"), Some("ItemMenu"));
        let hang = "t ERROR pecofence_platform::hangwatch: HANG: ending to restart at=YunShellExt64.dll+0x4c2 command=ItemMenu module_owner=other stack=  ntdll.dll+0x1\n";
        assert!(log_records_crash(hang));
        assert_eq!(other_programs_module(hang), Some("YunShellExt64.dll"));
    }

    #[test]
    fn unfinished_runs_are_recognised() {
        assert!(log_ends_normally(""));
        assert!(log_ends_normally(
            "t  INFO pecofence::app: process started\nt  INFO pecofence: process exiting code=0\n"
        ));
        assert!(log_ends_normally(
            "t  INFO pecofence::app: process started\nt  INFO pecofence::app: session ending: quitting close_app=false\n"
        ));
        assert!(log_ends_normally(
            "t  INFO pecofence::app: process started\n(size limit reached: only errors are recorded from here on)\n"
        ));
        assert!(!log_ends_normally(
            "t  INFO pecofence::app: process started\nt  INFO pecofence_platform::hangwatch: hang watch started\nt  WARN pecofence_platform::hangwatch: UI thread not responding ms=5000\n"
        ));
        // 0.2.3 and earlier wrote no `process exiting`: a log of theirs cannot tell.
        assert!(log_ends_normally(
            "t  INFO pecofence::app: process started\nt  INFO pecofence::app: tray exit\n"
        ));
    }

    #[test]
    fn a_usage_report_gets_fixed_words_for_how_a_run_ended() {
        let start = "t  INFO pecofence::app: process started\nt  INFO pecofence_platform::hangwatch: hang watch started\n";
        let up = format!("{start}t  INFO pecofence::app: startup done ms=420 windows=6\n");
        let words = |log: &str| {
            let words = end_words(log);
            let word = |name| words.iter().find(|(n, _)| *n == name).map(|(_, w)| *w);
            (
                word("crashKind"),
                word("crashIn"),
                word("stoppedIn").unwrap(),
            )
        };
        // Cut off: only where the log stops.
        assert_eq!(words(start), (None, None, "startup"));
        assert_eq!(words(&up), (None, None, "running"));
        let asleep = format!("{up}t  INFO pecofence::app: system suspending\n");
        assert_eq!(words(&asleep), (None, None, "asleep"));
        let awake = format!("{asleep}t  INFO pecofence::app: system resumed\n");
        assert_eq!(words(&awake), (None, None, "running"));
        // The hang watch's last word: outside a command, inside one, inside a menu's.
        let stuck = format!(
            "{up}t  WARN pecofence_platform::hangwatch: UI thread not responding ms=5000 command=none\nt  WARN pecofence_platform::hangwatch: UI thread stack stack=  C:\\Users\\me\\x.dll+0x1\n"
        );
        assert_eq!(words(&stuck), (None, None, "not_responding"));
        let in_command = stuck.replace("command=none", "command=LaunchItem");
        assert_eq!(words(&in_command), (None, None, "command"));
        let in_menu = stuck.replace("command=none", "command=ItemMenu");
        assert_eq!(words(&in_menu), (None, None, "shell_menu"));
        let back = format!(
            "{in_menu}t  INFO pecofence_platform::hangwatch: UI thread responding again ms=9000 command=ItemMenu\n"
        );
        assert_eq!(words(&back), (None, None, "running"));
        let exiting = format!("{back}t  INFO pecofence::app: quitting reason=tray\n");
        assert_eq!(words(&exiting), (None, None, "exiting"));
        // Crashes: the kind, whose module, and the command the crash line names.
        let wps = format!(
            "{up}t ERROR pecofence_platform::crashlog: CRASH (unhandled exception) code=0xc0000005 at=qingshellext64.dll+0x1b7b3 command=ItemMenu module_owner=other access=read stack=  qingshellext64.dll+0x1b7b3\n"
        );
        assert_eq!(
            words(&wps),
            (Some("exception"), Some("other"), "shell_menu")
        );
        let gpu = format!(
            "{up}t ERROR pecofence_platform::crashlog: CRASH (unhandled exception) code=0xc0000005 at=amdxx64.dll+0xd0c82 module_owner=windows stack=  amdxx64.dll+0xd0c82\n"
        );
        assert_eq!(words(&gpu), (Some("exception"), Some("windows"), "running"));
        let panic = format!(
            "{up}t ERROR pecofence: PANIC location=crates/app/src/x.rs:1:2 payload=boom command=MoveItems\n"
        );
        assert_eq!(words(&panic), (Some("panic"), Some("pecofence"), "command"));
        let hang = format!(
            "{in_menu}t ERROR pecofence_platform::hangwatch: HANG: ending to restart at=YunShellExt64.dll+0x4c2 command=ItemMenu module_owner=other stack=  ntdll.dll+0x1\n"
        );
        assert_eq!(words(&hang), (Some("hang"), Some("other"), "shell_menu"));
        // During the start, and after Windows announced the end of the session.
        let early = wps.replace("startup done", "tray icon at start");
        assert_eq!(words(&early), (Some("exception"), Some("other"), "startup"));
        let late = format!(
            "{up}t  INFO pecofence::app: session ending: quitting close_app=false\n{}",
            &gpu[up.len()..]
        );
        assert_eq!(
            words(&late),
            (Some("exception"), Some("windows"), "session_end")
        );
        // Only the words written in `end_words` come out, whatever the log holds.
        let odd = wps.replace("module_owner=other", "module_owner=C:\\Users\\me");
        assert_eq!(words(&odd), (Some("exception"), None, "shell_menu"));
    }

    /// Feedback #355: the report's facts say what starts PecoFence at sign-in, not only that
    /// the setting is on.
    #[test]
    fn the_startup_fact_names_the_store_task_and_the_values_behind_a_policy_state() {
        use pecofence_platform::store::{StartupPolicy, StartupState};
        let policy = |enable, support| StartupPolicy { enable, support };
        assert_eq!(
            store_startup_words(StartupState::Enabled, policy(Some(2), Some(1))),
            ", startup task Enabled"
        );
        assert_eq!(
            store_startup_words(StartupState::DisabledByPolicy, policy(Some(0), Some(1))),
            ", startup task DisabledByPolicy (enable 0, support 1)"
        );
        assert_eq!(
            store_startup_words(StartupState::DisabledByPolicy, policy(Some(2), None)),
            ", startup task DisabledByPolicy (enable 2, support none)"
        );
    }

    #[test]
    fn the_startup_fact_names_the_run_entry_and_windows_switch() {
        use pecofence_platform::autostart::ProductEntry;
        let words = |this_copy, windows_on| {
            autostart_words(ProductEntry {
                this_copy,
                windows_on,
            })
        };
        assert_eq!(
            words(Some(true), Some(false)),
            ", Run entry this copy, Windows' switch off"
        );
        assert_eq!(
            words(Some(false), Some(true)),
            ", Run entry another copy, Windows' switch on"
        );
        let longest = words(None, None);
        assert_eq!(longest, ", Run entry none, Windows' switch not set");
        // The fact before it is about 125 characters on an ordinary PC: both fit the limit.
        assert!(longest.len() <= 50 && words(Some(false), None).len() <= 50);
    }

    #[test]
    fn tails_start_on_a_whole_line() {
        let log = "first line\nsecond line\nthird\n";
        assert_eq!(tail(log, 100), log);
        assert_eq!(tail(log, 14), "third\n");
        assert_eq!(tail("一二三\n四五\n", 8), "四五\n");
    }

    #[test]
    fn excerpts_keep_the_start_and_the_end() {
        let short = "a\nb\n";
        assert_eq!(excerpt(short, 100), short);
        let log: String = (0..10_000).map(|i| format!("line {i:05}\n")).collect();
        let cut = excerpt(&log, LOG_MAX_BYTES);
        assert!(cut.len() <= LOG_MAX_BYTES);
        assert!(cut.starts_with("line 00000\n"));
        assert!(cut.ends_with("line 09999\n"));
        let head_lines = head(&log, LOG_HEAD_BYTES).lines().count();
        let marker = cut.lines().nth(head_lines).unwrap();
        let skipped: usize = marker
            .trim_start_matches("--- ")
            .trim_end_matches(" lines left out ---")
            .parse()
            .unwrap();
        assert_eq!(cut.lines().count() - 1 + skipped, 10_000);
    }

    /// A shareable log line as the share layer writes it.
    fn line(i: usize, level: &str, message: &str) -> String {
        format!(
            "2026-11-02T10:{:02}:{:02}.{i:06}Z {level:>5} pecofence::app: {message}\n",
            i / 60 % 60,
            i % 60
        )
    }

    #[test]
    fn excerpts_keep_the_warnings_and_key_events_they_leave_out() {
        let mut log = String::new();
        for i in 0..4000 {
            let text = match i {
                1500 => line(i, "WARN", "anchor SetWindowPos failed error=0x80070005"),
                1501 => line(i, "WARN", "anchor SetWindowPos failed error=0x80070005"),
                1502 => line(i, "WARN", "(the previous message repeated 7 more times)"),
                1800 => line(
                    i,
                    "INFO",
                    "display changed monitors=2 new_setup=true layout=1",
                ),
                2000 => format!(
                    "{}  combase.dll+0x1c6e85\n  pecofence.exe+0x1f368\n",
                    line(
                        i,
                        "ERROR",
                        "CRASH (unhandled exception) code=0xc0000005 stack=  ntdll.dll+0x1"
                    )
                ),
                _ => line(i, "INFO", "slow command ms=60.5 command=RaiseFence"),
            };
            log.push_str(&text);
        }
        let cut = excerpt(&log, LOG_MAX_BYTES);
        assert!(cut.len() <= LOG_MAX_BYTES, "{}", cut.len());
        assert!(cut.starts_with(&line(0, "INFO", "slow command ms=60.5 command=RaiseFence")));
        assert!(cut.ends_with(&line(
            3999,
            "INFO",
            "slow command ms=60.5 command=RaiseFence"
        )));
        let kept = cut
            .split_once("among them follow ---\n")
            .and_then(|(_, rest)| rest.split_once("--- end of the lines kept"))
            .map(|(kept, _)| kept)
            .unwrap();
        let expected = [1500, 1501, 1502, 1800]
            .iter()
            .map(|&i| log.lines().nth(i).unwrap())
            .chain(log.lines().skip(2000).take(3))
            .collect::<Vec<_>>();
        assert_eq!(kept.lines().collect::<Vec<_>>(), expected);
        // Every line of the log is shown or counted.
        let marker = cut
            .lines()
            .find(|l| l.contains(" lines left out; "))
            .unwrap();
        let left: usize = marker
            .trim_start_matches("--- ")
            .split(' ')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(cut.lines().count() - 2 + left, log.lines().count());
    }

    #[test]
    fn a_full_shareable_log_keeps_its_key_events() {
        // A run's log at its 2 MB limit, of lines as feedback #96 had them, with a display
        // change in the middle.
        let filler = [
            "INFO pecofence::app: slow command ms=62.5 command=FenceMenu",
            "INFO pecofence::app::motion: animation run stuttered frames=27 total_ms=505.7 max_gap_ms=188.4 max_frame_ms=2",
            "INFO pecofence::app::sync: desktop resynced report=SyncReport { added: 0, removed: 0, updated: 1, by_rule: 0, by_default: 0, unrouted: 0, unread: 0 }",
            "INFO pecofence::app::visuals: wallpaper refreshed reason=poll cache_hit=false elapsed_ms=135 last_setting_change_ms=None last_desktop_key_ms=None last_desktops_key_ms=None",
        ];
        let mut log = String::new();
        let mut i = 0;
        while log.len() < 2 * 1024 * 1024 {
            let text = if i == 9000 {
                "INFO pecofence::app::fences: display changed monitors=2 new_setup=true layout=2 from_layout=1 fences_to_place=5".to_string()
            } else if (9001..9006).contains(&i) {
                format!(
                    "INFO pecofence::app::fences: fence placed on display change id=c40efadc-e13d-4d4a-aabc-90153a2b968{} from=Some((0, 0, 320, 400)) want=(1920, 0, 2240, 400) to=(1920, 0, 2320, 500) rolled=false monitor=Some(1) dpi=Some(120) reason=saved for these monitors",
                    i - 9001
                )
            } else {
                filler[i % filler.len()].to_string()
            };
            log.push_str(&format!(
                "2026-11-01T15:{:02}:{:02}.{i:06}Z {text}\n",
                i / 60 % 60,
                i % 60
            ));
            i += 1;
        }
        let started = std::time::Instant::now();
        let cut = excerpt(&log, LOG_MAX_BYTES);
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
        assert!(cut.len() <= LOG_MAX_BYTES);
        assert!(cut.starts_with(log.lines().next().unwrap()));
        assert!(cut.ends_with(&format!("{}\n", log.lines().last().unwrap())));
        assert!(cut.contains(": display changed monitors=2"));
        assert_eq!(cut.matches(": fence placed on display change").count(), 5);
    }

    #[test]
    fn too_many_key_lines_keep_the_newest() {
        let log: String = (0..6000)
            .map(|i| line(i, "WARN", "hiding desktop icons failed"))
            .collect();
        let cut = excerpt(&log, LOG_MAX_BYTES);
        assert!(cut.len() <= LOG_MAX_BYTES);
        let kept = cut
            .split_once("among them follow ---\n")
            .and_then(|(_, rest)| rest.split_once("--- end of the lines kept"))
            .map(|(kept, _)| kept)
            .unwrap();
        assert!(kept.len() <= LOG_KEPT_BYTES);
        // The newest of the left-out stretch: right before the tail.
        let last_kept = kept.lines().last().unwrap();
        let tail_first = cut
            .split_once("--- end of the lines kept from that stretch ---\n")
            .unwrap()
            .1
            .lines()
            .next()
            .unwrap();
        let at = |l: &str| log.lines().position(|x| x == l).unwrap();
        assert_eq!(at(last_kept) + 1, at(tail_first));
    }

    /// Feedback #352: a run of eight hours, and the report said that the menu has no entry of
    /// one program. The lines that name the menu extensions the helper loaded are written two
    /// seconds after the start; the excerpt's head was full of a first run's own lines and the
    /// newest key lines filled the room of the stretch left out.
    #[test]
    fn the_lines_a_run_writes_once_stay_in_a_long_runs_excerpt() {
        let mut log: String = (0..120)
            .map(|i| line(i, "INFO", "desktop item routed reason=new item"))
            .collect();
        let once = [
            "shell helper ready pid=9696 version=2 packaged=false elevated=false ms=93.5",
            "shell extension loaded module=rarext.dll by=Prewarm in=helper",
            "shell extension loaded module=other.dll by=Prewarm in=helper",
        ];
        for (i, message) in once.iter().enumerate() {
            log.push_str(&line(120 + i, "INFO", message));
        }
        log.extend((0..6000).map(|i| line(200 + i, "INFO", "fence rect saved by=fit")));
        // The head ends before the three lines: they are in the stretch left out.
        assert!(!head(&log, LOG_HEAD_BYTES).contains("shell helper ready"));
        let cut = excerpt(&log, LOG_MAX_BYTES);
        assert!(cut.len() <= LOG_MAX_BYTES);
        let kept = cut
            .split_once("among them follow ---\n")
            .and_then(|(_, rest)| rest.split_once("--- end of the lines kept"))
            .map(|(kept, _)| kept)
            .unwrap();
        assert!(kept.len() <= LOG_KEPT_BYTES);
        let lines: Vec<&str> = kept.lines().collect();
        for (i, message) in once.iter().enumerate() {
            assert!(lines[i].ends_with(message), "{}", lines[i]);
        }
        // After them the newest of the others, up to the tail.
        assert!(lines.len() > 20 && lines[3..].iter().all(|l| l.contains("fence rect saved")));
        // More of them than their room: the first ones stay, and the newest key lines too.
        let many: String = (0..200)
            .map(|i| {
                line(
                    i,
                    "INFO",
                    &format!("shell extension loaded module=m{i}.dll"),
                )
            })
            .collect();
        let (kept, _) = key_lines(&(many + &log), LOG_KEPT_BYTES);
        assert!(kept.contains("module=m0.dll") && !kept.contains("module=m199.dll"));
        assert!(kept.len() <= LOG_KEPT_BYTES && kept.ends_with("fence rect saved by=fit\n"));
    }

    #[test]
    fn key_messages_are_logged() {
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut sources = String::new();
        let mut dirs = vec![crates];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() && path.file_name().is_some_and(|n| n != "target") {
                    dirs.push(path);
                } else if path.extension().is_some_and(|e| e == "rs")
                    // The list itself is no log message.
                    && path.file_name().is_some_and(|n| n != "feedback.rs")
                {
                    sources.push_str(&std::fs::read_to_string(&path).unwrap());
                }
            }
        }
        for key in KEY_MESSAGES.iter().chain(ONCE_MESSAGES) {
            assert!(
                sources.contains(&format!("\"{key}")),
                "no log message starts with {key:?}"
            );
        }
    }

    #[test]
    fn reports_bring_the_previous_run_along_when_it_matters_or_there_is_room() {
        let long = |tag: &str| -> String {
            (0..20_000)
                .map(|i| line(i, "INFO", &format!("{tag} {i}")))
                .collect()
        };
        let (old, now) = (long("old"), long("now"));
        // Crashed: both go, each within the budget together.
        let log = report_log(Some(&old), Some("crashed"), &now, LOG_MAX_BYTES);
        assert!(log.len() <= LOG_MAX_BYTES, "{}", log.len());
        assert!(log.starts_with("--- previous run (crashed) ---\n"));
        assert!(log.contains("\n--- this run ---\n"));
        assert!(log.contains(": old 19999\n") && log.ends_with(": now 19999\n"));
        // A normal previous run goes only into the room this run leaves.
        assert!(!report_log(Some(&old), None, &now, LOG_MAX_BYTES).contains("previous run"));
        let started = line(1, "INFO", "process started");
        let log = report_log(Some(&old), None, &started, LOG_MAX_BYTES);
        assert!(log.len() <= LOG_MAX_BYTES);
        assert!(log.starts_with("--- previous run ---\n"));
        assert!(log.ends_with(&format!("--- this run ---\n{started}")));
        // No previous run, or an empty one.
        assert_eq!(report_log(None, None, &started, LOG_MAX_BYTES), started);
        assert_eq!(
            report_log(Some(" \n"), Some("crashed"), &started, LOG_MAX_BYTES),
            started
        );
    }

    #[test]
    fn a_full_report_fits_the_feedback_service() {
        // services/feedback: Content-Length (bytes) at most 64 KB, log at most 52 KB (UTF-16).
        const MAX_BODY: usize = 64 * 1024;
        const MAX_LOG: usize = 52 * 1024;
        let old: String = (0..30_000)
            .map(|i| line(i, "WARN", "anchor SetWindowPos failed"))
            .collect();
        // The longest message the page takes: 5000 characters, 3 bytes each in UTF-8.
        let message = "错".repeat(5000);
        assert_eq!(log_budget(0), LOG_MAX_BYTES);
        let log = report_log(Some(&old), Some("crashed"), &old, log_budget(message.len()));
        assert!(log.encode_utf16().count() <= MAX_LOG);
        assert!(log.len() > 40 * 1024, "{}", log.len());
        let system: serde_json::Map<String, serde_json::Value> = (0..12)
            .map(|i| {
                (
                    format!("fact{i:02}"),
                    serde_json::Value::String("x".repeat(FACT_MAX)),
                )
            })
            .collect();
        let report = serde_json::json!({
            "kind": "bug",
            "message": message,
            "email": format!("{}@example.com", "a".repeat(242)),
            "app": "0.2.4",
            "crash": true,
            "language": "zh-CN",
            "system": system,
            "log": log,
        });
        let body = report.to_string();
        assert!(body.len() <= MAX_BODY, "{} bytes", body.len());
    }

    #[test]
    fn facts_fit_the_service_limit() {
        assert_eq!(fact("short".to_string()), "short");
        let long = fact("x".repeat(500));
        assert_eq!(long.encode_utf16().count(), FACT_MAX);
        assert!(long.ends_with('…'));
    }
}
