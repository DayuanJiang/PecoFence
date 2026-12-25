//! The shareable log: a second `tracing` layer beside the file log that keeps only what may
//! leave the machine with feedback (「附带诊断日志（不含个人信息）」 on the settings page).
//!
//! Nothing user-provided reaches it, by construction rather than by scrubbing afterwards:
//! - messages are the literals written in the code (`tests::callsites_are_shareable` rejects
//!   info / warn / error callsites that format values into the message);
//! - numbers and booleans are kept;
//! - text is kept only for fields whose values the code defines (enum names, static reasons,
//!   module offsets), each binding pinned by the same test; `error` keeps only its HRESULT /
//!   OS error code and `location` only the crate-relative source position;
//! - any other text survives only when it is numeric in shape (HWNDs, rects, ids). Paths, file
//!   and fence names, titles and every other string become [`OMITTED`].
//!
//! Debug / trace events, other crates' events and the test-script driver are left out. Runs of
//! one message (an anchor error repeating every frame) collapse into a count, and a file that
//! reaches [`MAX_BYTES`] is put aside as the previous one while the run goes on in a new one.

use std::fmt::{self, Write as _};
use std::io::Write;
use std::sync::Mutex;

use tracing::field::{Field, Visit};
use tracing::{Event, Level, Metadata, Subscriber};
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::fmt::time::{FormatTime, SystemTime};
use tracing_subscriber::layer::{Context, Layer};

/// Stands in for a value that may carry user data.
pub const OMITTED: &str = "<omitted>";
/// A shareable log file that has this much is put aside as the previous one and the run goes
/// on in a new file (`main::init_logging` gives the size to the file's writer, and `Sink`
/// counts the same bytes). The log used to stop here for the rest of the run: a PC that is
/// never switched off then sent reports without its newest lines (feedback #320 ended 41
/// hours before its report was sent, #337 nine and a half).
pub const MAX_BYTES: u64 = 2 * 1024 * 1024;

/// [`MAX_BYTES`], or what `PECOFENCE_SHARE_LOG_BYTES` says for the tests (a run would have to
/// write for days to get there).
pub fn max_bytes() -> u64 {
    static MAX: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *MAX.get_or_init(|| {
        pecofence_core::brand::var("PECOFENCE_SHARE_LOG_BYTES")
            .ok()
            .and_then(|bytes| bytes.parse().ok())
            .filter(|bytes| *bytes >= 4096)
            .unwrap_or(MAX_BYTES)
    })
}
/// Identical consecutive lines written out before the rest of the run is only counted.
const REPEATS_SHOWN: u32 = 3;
/// Consecutive lines of one message with other fields (one per fence after a display change)
/// written out before the rest of the run is only counted: one per fence at the fence limit.
const VARIED_REPEATS_SHOWN: u32 = 64;

/// Fields whose text the code itself defines. Binding one of these names to a new expression
/// fails `tests::callsites_are_shareable` until the binding is reviewed and listed there.
const CODE_TEXT_FIELDS: &[&str] = &[
    "access",
    "at",
    "behavior",
    "by",
    "class",
    "command",
    "controls",
    "differs",
    "effect",
    "family",
    "file_ext",
    "folder_from",
    "generation",
    "hotkey",
    "host_kind",
    "in",
    "install",
    "key_kind",
    "language",
    "layers",
    "media_app",
    "memory",
    "method",
    "mode",
    "module",
    "module_owner",
    "new",
    "old",
    "opens_with",
    "outcome",
    "owned_by",
    "payload",
    "place",
    "position",
    "prop",
    "queue",
    "reason",
    "report",
    "source",
    "stack",
    "storage",
    "style",
    "target_ext",
    "target_place",
    "verb",
    "wanted",
    "what",
];

/// A duration in milliseconds rounded to a tenth, for a log field: an `f32` logged as it is
/// prints a dozen noise digits (`ms=13.804499626159668`).
pub fn millis(d: std::time::Duration) -> f64 {
    (d.as_secs_f64() * 10_000.0).round() / 10.0
}

/// The text the shareable log writes for a text value of field `name`.
pub fn safe_text(name: &str, value: &str) -> String {
    let kept = match name {
        "error" => error_codes(value),
        "location" => source_location(value),
        _ if CODE_TEXT_FIELDS.contains(&name) => code_text(value),
        _ => numeric_shape(value).then(|| value.to_string()),
    };
    kept.unwrap_or_else(|| OMITTED.to_string())
}

/// Code-defined text, still refused when it looks like it could be anything else (a path, a
/// quoted string, non-ASCII text). `;` is let through for the class of a WPF window
/// (`HwndWrapper[Program.exe;;id]`): feedback #306 named the window that ended a Peek
/// `class=<omitted>`.
fn code_text(value: &str) -> Option<String> {
    let plain = value.len() <= 4096
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " _.:;+-()[]{},=#<>!*&|`'\n".contains(c));
    plain.then(|| value.to_string())
}

/// The machine-readable part of an error: `0x80070005` (HRESULT) and `os error 5` (Win32).
fn error_codes(value: &str) -> Option<String> {
    let mut codes = Vec::new();
    let bytes = value.as_bytes();
    let mut i = 0;
    while i + 10 <= bytes.len() {
        let hex = |b: &u8| b.is_ascii_hexdigit();
        if bytes[i] == b'0'
            && bytes[i + 1].eq_ignore_ascii_case(&b'x')
            && bytes[i + 2..i + 10].iter().all(hex)
            && !bytes.get(i + 10).is_some_and(hex)
            && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric())
        {
            codes.push(value[i..i + 10].to_string());
            i += 10;
        } else {
            i += 1;
        }
    }
    let mut rest = value;
    while let Some(at) = rest.find("os error ") {
        rest = &rest[at + "os error ".len()..];
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if !digits.is_empty() {
            codes.push(format!("os error {digits}"));
        }
    }
    (!codes.is_empty()).then(|| codes.join(" "))
}

/// A panic location (`file:line:col`). Source paths are the build machine's, so only the part
/// below the workspace (`crates/app/src/x.rs`), the registry (`serde_json-1.0.140/src/de.rs`)
/// or the toolchain (`/rustc/<hash>/library/...`) is kept.
fn source_location(value: &str) -> Option<String> {
    let path = value.replace('\\', "/");
    let tail = if let Some(at) = path.find("/registry/src/") {
        let rest = &path[at + "/registry/src/".len()..];
        rest.split_once('/').map(|(_, crate_path)| crate_path)?
    } else if let Some(at) = path.find("/rustc/") {
        &path[at..]
    } else {
        &path[path.find("crates/")?..]
    };
    let plain = tail.len() <= 300
        && tail
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_.-/:".contains(c));
    plain.then(|| tail.to_string())
}

/// Numbers, `0x` hex, UUIDs and the few words their `Debug` output wraps them in
/// (`HWND(0x1014e)`, `Some((300, 1280))`, `RECT { left: 0, top: 0, .. }`).
fn numeric_shape(value: &str) -> bool {
    const WORDS: &[&str] = &[
        "Some", "None", "Ok", "Err", "true", "false", "HWND", "HKEY", "HMONITOR", "RECT", "POINT",
        "SIZE", "left", "top", "right", "bottom", "x", "y", "cx", "cy", "w", "h", "width",
        "height", "inf", "NaN",
    ];
    if value.len() > 512 {
        return false;
    }
    let bytes = value.as_bytes();
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if !word(c) {
            if !b" ()[]{},.:;+-=#|".contains(&c) {
                return false;
            }
            i += 1;
            continue;
        }
        let start = i;
        if is_uuid_at(bytes, i) {
            i += 36;
        } else if c == b'0'
            && bytes
                .get(i + 1)
                .is_some_and(|b| b.eq_ignore_ascii_case(&b'x'))
        {
            i += 2;
            let digits = i;
            while i < bytes.len() && bytes[i].is_ascii_hexdigit() {
                i += 1;
            }
            if i == digits {
                return false;
            }
        } else if c.is_ascii_digit() {
            i = number_end(bytes, i);
        } else {
            while i < bytes.len() && word(bytes[i]) {
                i += 1;
            }
            if !WORDS.contains(&&value[start..i]) {
                return false;
            }
        }
        // A number must not run into letters (`12abc`).
        if bytes.get(i).is_some_and(|&b| word(b)) {
            return false;
        }
    }
    true
}

/// End of the decimal number starting at `i`: digits, an optional fraction, an optional exponent.
fn number_end(bytes: &[u8], mut i: usize) -> usize {
    let digits = |bytes: &[u8], mut i: usize| {
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        i
    };
    i = digits(bytes, i);
    if bytes.get(i) == Some(&b'.') && bytes.get(i + 1).is_some_and(u8::is_ascii_digit) {
        i = digits(bytes, i + 1);
    }
    if bytes.get(i).is_some_and(|b| b.eq_ignore_ascii_case(&b'e')) {
        let sign = usize::from(matches!(bytes.get(i + 1), Some(b'+' | b'-')));
        if bytes.get(i + 1 + sign).is_some_and(u8::is_ascii_digit) {
            i = digits(bytes, i + 1 + sign);
        }
    }
    i
}

/// `8-4-4-4-12` hex digits starting at `i`.
fn is_uuid_at(bytes: &[u8], i: usize) -> bool {
    let Some(candidate) = bytes.get(i..i + 36) else {
        return false;
    };
    candidate.iter().enumerate().all(|(k, b)| match k {
        8 | 13 | 18 | 23 => *b == b'-',
        _ => b.is_ascii_hexdigit(),
    })
}

/// Whether an event goes to the shareable log at all.
fn shared(meta: &Metadata<'_>) -> bool {
    *meta.level() <= Level::INFO
        && meta.target().starts_with("pecofence")
        && meta.target() != "pecofence::test"
        // What a shell helper sends for the log is written with whatever its fields hold.
        && meta.target() != crate::shell_host::LOG_TARGET
        && !meta
            .module_path()
            .is_some_and(|m| m.ends_with("::testscript"))
}

/// One event, already reduced to its shareable text.
#[derive(Default)]
struct SafeFields {
    message: String,
    rest: String,
}

impl SafeFields {
    fn push(&mut self, name: &str, value: &str) {
        let _ = write!(self.rest, " {name}={value}");
    }

    fn text(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.message = value.to_string();
        } else {
            self.push(field.name(), &safe_text(field.name(), value));
        }
    }
}

impl Visit for SafeFields {
    fn record_f64(&mut self, field: &Field, value: f64) {
        self.push(field.name(), &value.to_string());
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.push(field.name(), &value.to_string());
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.push(field.name(), &value.to_string());
    }

    fn record_i128(&mut self, field: &Field, value: i128) {
        self.push(field.name(), &value.to_string());
    }

    fn record_u128(&mut self, field: &Field, value: u128) {
        self.push(field.name(), &value.to_string());
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.push(field.name(), &value.to_string());
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.text(field, value);
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.text(field, &format!("{value:?}"));
    }
}

/// A run of consecutive lines of one message.
struct Run {
    key: (Level, &'static str, String),
    /// The fields of the last line written.
    fields: String,
    shown: u32,
    hidden: u32,
}

struct Sink {
    out: Box<dyn Write + Send>,
    /// Bytes since the file began. The file's writer counts the same way
    /// (`log_file::background_capped`: one write a line) and puts the file aside behind the
    /// line that reaches `max`.
    written: u64,
    max: u64,
    run: Option<Run>,
    /// Bytes per message since the file began: the next file's first line names the largest.
    most: std::collections::HashMap<String, u64>,
}

impl Sink {
    fn event(&mut self, time: &str, level: Level, target: &'static str, fields: SafeFields) {
        let key = (level, target, fields.message);
        match &mut self.run {
            Some(run) if run.key == key => {
                let limit = if run.fields == fields.rest {
                    REPEATS_SHOWN
                } else {
                    VARIED_REPEATS_SHOWN
                };
                if run.shown >= limit {
                    run.hidden += 1;
                    return;
                }
                run.shown += 1;
                run.fields.clone_from(&fields.rest);
            }
            _ => {
                self.end_run(time);
                self.run = Some(Run {
                    key: key.clone(),
                    fields: fields.rest.clone(),
                    shown: 1,
                    hidden: 0,
                });
            }
        }
        let (level, target, message) = key;
        self.write(
            Some(&format!("{target}: {message}")),
            &format!("{time} {level:>5} {target}: {message}{}\n", fields.rest),
        );
    }

    fn end_run(&mut self, time: &str) {
        if let Some(run) = self.run.take()
            && run.hidden > 0
        {
            let (level, target, _) = run.key;
            self.write(
                None,
                &format!(
                    "{time} {level:>5} {target}: (the previous message repeated {} more times)\n",
                    run.hidden
                ),
            );
        }
    }

    /// Writes one line (`message`: what it is a line of, for the count). The line that fills
    /// the file is the old file's last: the writer goes on in a new one, whose first line of
    /// ours says how much went before and which messages made most of it.
    fn write(&mut self, message: Option<&str>, line: &str) {
        let _ = self.out.write_all(line.as_bytes());
        self.written += line.len() as u64;
        if let Some(message) = message {
            *self.most.entry(message.to_string()).or_default() += line.len() as u64;
        }
        if self.written < self.max {
            return;
        }
        let mut most: Vec<(String, u64)> = self.most.drain().collect();
        most.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let named: Vec<String> = (most.iter().take(3))
            .map(|(message, bytes)| format!("{message} ({} KB)", bytes / 1024))
            .collect();
        let first = format!(
            "(the {} KB before this line are in the previous log; most of them: {})\n",
            self.written / 1024,
            named.join("; ")
        );
        let _ = self.out.write_all(first.as_bytes());
        self.written = first.len() as u64;
    }
}

/// The layer; see the module docs.
pub struct ShareLayer {
    sink: Mutex<Sink>,
}

impl ShareLayer {
    pub fn new(out: impl Write + Send + 'static) -> Self {
        Self {
            sink: Mutex::new(Sink {
                out: Box::new(out),
                written: 0,
                max: max_bytes(),
                run: None,
                most: Default::default(),
            }),
        }
    }
}

impl<S: Subscriber> Layer<S> for ShareLayer {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let meta = event.metadata();
        if !shared(meta) {
            return;
        }
        let mut fields = SafeFields::default();
        event.record(&mut fields);
        let mut time = String::new();
        let _ = SystemTime.format_time(&mut Writer::new(&mut time));
        // A panic while the lock was held must not silence the rest of the run.
        let mut sink = self.sink.lock().unwrap_or_else(|e| e.into_inner());
        sink.event(&time, *meta.level(), meta.target(), fields);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use tracing_subscriber::prelude::*;

    #[derive(Clone, Default)]
    struct Shared(Arc<Mutex<Vec<u8>>>);

    impl Write for Shared {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Runs `f` under a subscriber with only the share layer; returns what it wrote, without
    /// the timestamps.
    fn capture(f: impl FnOnce()) -> Vec<String> {
        let out = Shared::default();
        let subscriber = tracing_subscriber::registry().with(ShareLayer::new(out.clone()));
        tracing::subscriber::with_default(subscriber, f);
        let text = String::from_utf8(out.0.lock().unwrap().clone()).unwrap();
        text.lines()
            .map(|l| {
                l.split_once(' ')
                    .map(|(_, rest)| rest.trim_start())
                    .unwrap_or(l)
            })
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn user_text_never_reaches_the_shareable_log() {
        let path =
            std::path::PathBuf::from(r"C:\Users\jane.doe\OneDrive\デスクトップ\游戏\resume.pdf");
        let title = "Jane's taxes 2026";
        let lines = capture(|| {
            tracing::info!(path = %path.display(), folder = ?path, %title, count = 12, "portal refreshed");
            tracing::warn!(error = "拒绝访问。 (0x80070005)", hwnd = ?pecofence_platform::HWND(0x105bc as _), "anchor SetWindowPos failed");
            tracing::warn!(
                error = "The system cannot find the file C:\\Users\\jane.doe\\a.txt. (os error 2)",
                "rename failed"
            );
            tracing::info!(
                reason = "startup",
                new = "Some(IconHost { host: HWND(0x1014e), kind: Progman })",
                "icon host changed"
            );
            tracing::info!(
                reason = r"C:\Users\jane.doe",
                what = "\"quoted\"",
                "reasons are code text only"
            );
            tracing::info!(
                name = "jane.doe",
                id = "1024b90d-d073-490c-9380-8143c3d89172",
                rect = "(0, 0, 3840, 2064)",
                "mixed"
            );
            tracing::error!(
                location = r"C:\Users\builder\src\pecofence\crates\app\src\main.rs:12:5",
                "PANIC"
            );
            tracing::debug!(path = "debug events are left out", "debug");
        });
        assert_eq!(
            lines,
            [
                "INFO pecofence::share_log::tests: portal refreshed path=<omitted> folder=<omitted> title=<omitted> count=12",
                "WARN pecofence::share_log::tests: anchor SetWindowPos failed error=0x80070005 hwnd=HWND(0x105bc)",
                "WARN pecofence::share_log::tests: rename failed error=os error 2",
                "INFO pecofence::share_log::tests: icon host changed reason=startup new=Some(IconHost { host: HWND(0x1014e), kind: Progman })",
                "INFO pecofence::share_log::tests: reasons are code text only reason=<omitted> what=<omitted>",
                "INFO pecofence::share_log::tests: mixed name=<omitted> id=1024b90d-d073-490c-9380-8143c3d89172 rect=(0, 0, 3840, 2064)",
                "ERROR pecofence::share_log::tests: PANIC location=crates/app/src/main.rs:12:5",
            ]
        );
    }

    #[test]
    fn a_wpf_window_class_is_written() {
        let class = "HwndWrapper[Listary.exe;;c55bfaee-1452-4cc1-92a1-b86890842080]";
        assert_eq!(safe_text("class", class), class);
        assert_eq!(safe_text("class", r"C:\Users\jane\a;b"), OMITTED);
    }

    #[test]
    fn numeric_shapes() {
        for ok in [
            "0",
            "-12.5",
            "1e-3",
            "0x80070005",
            "HWND(0x105bc)",
            "Some((300, 1280))",
            "None",
            "[255, 0, 128]",
            "RECT { left: 0, top: 0, right: 10, bottom: 20 }",
            "1024b90d-d073-490c-9380-8143c3d89172",
        ] {
            assert!(numeric_shape(ok), "{ok}");
        }
        for refused in [
            "jane",
            "\"2024\"",
            "C:\\x",
            "a/b",
            "12abc",
            "0x",
            "face",
            "d073-490c",
            "Some(\"x\")",
            "张三",
            "jane@example.com",
        ] {
            assert!(!numeric_shape(refused), "{refused}");
        }
    }

    #[test]
    fn errors_keep_only_their_codes() {
        assert_eq!(
            error_codes("拒绝访问。 (0x80070005)").as_deref(),
            Some("0x80070005")
        );
        assert_eq!(
            error_codes("Access is denied. (os error 5)").as_deref(),
            Some("os error 5")
        );
        assert_eq!(error_codes("file jane0x12345678.txt is busy"), None);
        assert_eq!(error_codes("expected value at line 1 column 1"), None);
    }

    /// The fields of the lines a failed update writes (feedback #303): an HTTP status and an
    /// exit code are numbers and stay; the error text of a refused download has no Windows
    /// code and goes, so its status has a field of its own.
    #[test]
    fn a_failed_updates_numbers_are_written() {
        let refused = "HTTP 403 from https://github.com/a/b/releases/download/v1/x.zip";
        assert_eq!(safe_text("error", refused), OMITTED);
        assert_eq!(safe_text("http_status", "Some(403)"), "Some(403)");
        assert_eq!(safe_text("http_status", "None"), "None");
        let blocked = "This program is blocked by group policy. (os error 1260)";
        assert_eq!(safe_text("error", blocked), "os error 1260");
        assert_eq!(safe_text("code", "Some(1260)"), "Some(1260)");
        assert_eq!(safe_text("code", "Some(-1073741819)"), "Some(-1073741819)");
        // A second start's version comes from another process: numbers stay, text goes.
        assert_eq!(safe_text("version", "0.5.7"), "0.5.7");
        assert_eq!(safe_text("version", r"0.5.7 C:\Users\jane"), OMITTED);
    }

    #[test]
    fn source_locations_drop_the_build_machine_path() {
        assert_eq!(
            source_location(r"C:\Users\me\.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\serde_json-1.0.140\src\de.rs:10:2").as_deref(),
            Some("serde_json-1.0.140/src/de.rs:10:2")
        );
        assert_eq!(
            source_location("/rustc/abc123/library/core/src/option.rs:1:2").as_deref(),
            Some("/rustc/abc123/library/core/src/option.rs:1:2")
        );
        assert_eq!(
            source_location(r"crates\app\src\main.rs:5:9").as_deref(),
            Some("crates/app/src/main.rs:5:9")
        );
        assert_eq!(source_location(r"C:\Users\jane\elsewhere\lib.rs:1:1"), None);
    }

    #[test]
    fn repeated_messages_collapse_into_a_count() {
        let lines = capture(|| {
            for _ in 0..10 {
                tracing::warn!(hwnd = 7, "anchor SetWindowPos failed");
            }
            tracing::info!("desktop icons already hidden by user/other tool; leaving as is");
        });
        assert_eq!(
            lines,
            [
                "WARN pecofence::share_log::tests: anchor SetWindowPos failed hwnd=7",
                "WARN pecofence::share_log::tests: anchor SetWindowPos failed hwnd=7",
                "WARN pecofence::share_log::tests: anchor SetWindowPos failed hwnd=7",
                "WARN pecofence::share_log::tests: (the previous message repeated 7 more times)",
                "INFO pecofence::share_log::tests: desktop icons already hidden by user/other tool; leaving as is",
            ]
        );
    }

    #[test]
    fn one_line_per_fence_is_kept() {
        // After a display change: one line per fence, the same message with other fields.
        let lines = capture(|| {
            for fence in 0..5 {
                tracing::info!(fence, "fence placed on display change");
            }
            for hwnd in 0..70 {
                tracing::warn!(hwnd, "anchor SetWindowPos failed");
            }
            tracing::info!("done");
        });
        let shown = 5 + VARIED_REPEATS_SHOWN as usize;
        assert_eq!(lines.len(), shown + 2);
        assert!(lines[4].ends_with("fence placed on display change fence=4"));
        assert!(lines[shown].ends_with("(the previous message repeated 6 more times)"));
    }

    #[test]
    fn a_full_file_ends_and_the_run_goes_on_with_what_filled_it() {
        let out = Shared::default();
        let mut sink = Sink {
            out: Box::new(out.clone()),
            written: 0,
            max: MAX_BYTES,
            run: None,
            most: Default::default(),
        };
        let filler = format!("t  INFO pecofence: filler {}\n", "x".repeat(1000));
        sink.write(
            Some("pecofence::app: seldom"),
            "t  INFO pecofence::app: seldom\n",
        );
        // Until the file is full: the line that fills it is followed by the new file's first.
        while (out.0.lock().unwrap().len() as u64) <= MAX_BYTES {
            sink.write(Some("pecofence: filler"), &filler);
        }
        sink.write(Some("pecofence: newest"), "t  INFO pecofence: newest\n");
        let text = String::from_utf8(out.0.lock().unwrap().clone()).unwrap();
        // Nothing is dropped, and the new file's first line names what filled the old one.
        assert!(text.ends_with("t  INFO pecofence: newest\n"));
        let first = text.lines().rev().nth(1).unwrap();
        assert!(first.starts_with("(the 204"), "{first}");
        assert!(
            first.contains(
                " KB before this line are in the previous log; most of them: pecofence: filler (204"
            ),
            "{first}"
        );
        assert!(first.ends_with("pecofence::app: seldom (0 KB))"), "{first}");
        // The count is the new file's: that line and the newest one.
        let newest = "t  INFO pecofence: newest\n".len();
        assert_eq!(sink.written as usize, first.len() + 1 + newest);
        assert_eq!(sink.most.len(), 1);
    }

    // ---- Source audit: every info / warn / error callsite in the workspace -------------------

    /// Bindings of [`CODE_TEXT_FIELDS`] (and `location`) reviewed as code-defined, whitespace
    /// removed. Before adding one, check that the value cannot hold a path, a file / folder /
    /// fence name, a title or anything else the user typed.
    const REVIEWED: &[(&str, &str)] = &[
        ("access", "access"),       // crashlog: read / write / execute / other
        ("at", "%at"),              // crashlog: `module+rva`
        ("at", "script"),           // settings page script: fixed names
        ("at", "?args.position()"), // where a drag began in a web page: two numbers
        ("behavior", "?behavior"),  // ShowDesktopBehavior enum
        ("by", "by"),               // `&'static str`: what saved a fence rect / changed settings
        ("by", "%by"),              // class of the window that covers a live wallpaper's monitor
        ("differs", "differs"),     // wallpaper_refresh::key_change: fixed words
        ("class", "%class"),        // window class (under the cursor / above the desktop)
        ("class", "%cls"),          // class of the window that ended a peek
        ("class", "%desktop::class_name(front)"), // class of the window in front
        ("class", "%desktop::class_name(by)"), // class of the window that covered the fences
        ("class", "%desktop::class_name(under)"), // class of the window the floating fences go under
        // Class of the window the fences go above.
        ("class", "%desktop::class_name(h)"),
        // Explorer's desktop windows: class names, handles and counts.
        ("layers", "%desktop::describe_desktop_windows()"),
        // dialogs::file_list_controls: window classes and control ids of a dialog's controls.
        ("controls", "controls.as_deref()"),
        ("command", "name"), // `Command` variant name
        // A plugin's command id: from its reviewed plugin.json (letters, digits, -).
        ("command", "command"),
        ("command", "k.1"),
        // shell::OpenFacts::command, a bool: the kind's verb has a command line.
        ("command", "f.command"),
        // shell::path_place: fixed words for the kind of place a path is on.
        ("place", "shell::path_place(&primary)"),
        ("place", "shell::path_place(path)"),
        ("place", "shell::path_place(&dir)"),
        ("place", "shell::path_place(dir)"),
        ("place", "shell::path_place(&path)"),
        ("place", "shell::path_place(&target)"),
        ("place", "shell::path_place(&folder)"),
        ("place", "shell::path_place(&real)"),
        ("place", "shell::path_place(&dest)"),
        ("place", "crate::shell::path_place(&dir)"),
        ("place", "place"), // shell::drive_kind of a script picture: fixed names
        ("command", "a.worst_command"), // `Command` variant name (command_name)
        ("command", "command.as_deref()"), // hangwatch::running_command: a `Command` variant name
        // The same name, in the line of a browser process that was ended for giving no answer.
        (
            "command",
            "running_command().as_deref().unwrap_or(\"none\")",
        ),
        // media session: the AppUserModelID of the program that plays (`QQMusic.exe`, `MSEdge`,
        // a package's id); one with a path or other text in it is refused by `code_text`.
        ("media_app", "%app"),
        ("effect", "?effect"),         // DropEffect enum
        ("effect", "?outcome.effect"), // DropEffect enum (a drag out of a plugin row)
        ("family", "%f.family"),       // installed font family
        // menu_w11: the family of the menus' text, Windows' menu font or a Han UI face.
        ("family", "family.as_str()"),
        // shell::log_ext: an extension of up to 10 ASCII letters and digits, `other`, `none`.
        ("file_ext", "ext.as_str()"),
        ("target_ext", "target_ext.as_deref()"),
        // shell::log_program: `folder`, `none`, `other`, `itself`, or the file name of the
        // program Windows has for a kind of file, in lower case, when it is up to 40 ASCII
        // letters, digits and `._-+` (`winword.exe`): a program's name, as `module` is a DLL's.
        ("opens_with", "opens_with.as_str()"),
        // shell::path_place of a shortcut's target.
        ("target_place", "target_place.as_deref()"),
        ("generation", "?generation"), // DesktopGeneration enum
        ("generation", "generation"),  // GPU device generation (u64)
        ("hotkey", "%c"),              // Hotkey: modifier and key names ("Ctrl+Alt+Space")
        ("hotkey", "%h"),              // Hotkey
        ("hotkey", "%k.2"),            // Hotkey of a plugin command
        ("hotkey", "?h.map(|h|h.to_string())"), // Hotkey of a plugin command, or none
        ("host_kind", "?host_kind"),   // Option<HostKind> enum
        ("install", "install.as_str()"), // feedback::install_kind: fixed names
        ("source", "source.as_str()"), // smart fence: where its results came from (fixed names)
        ("source", "r.source.as_str()"), // the same, of a smart fence worker's result
        ("language", "language.tag()"), // BCP 47 tag of a Language variant
        ("location", "%location"),     // panic `file:line`
        ("memory", "%m.summary()"),    // MemoryStats::summary: numbers only
        ("method", "method"),          // IPC method, or a plugin's (reviewed plugin.json)
        ("mode", "?mode"),             // ThemeMode enum
        ("module", "%file"),           // shell_menu::LoadWatch: file name of a loaded DLL
        ("module", "module"),          // feedback: file name of the DLL a crash line names
        ("module_owner", "owner"),     // crashlog: windows / pecofence / other
        ("new", "?resolved"),          // Option<IconHost>: HWNDs + kind enum
        ("new", "?after"),             // store::StartupState enum
        ("new", "?state"),             // store::StartupState enum
        ("old", "?self.host"),         // Option<IconHost>
        ("old", "?before"),            // store::StartupState enum
        ("old", "?self.store_startup_state"), // Option<store::StartupState>
        ("outcome", "?effect.as_ref().map(|r|(r.dropped,r.effect))"), // (bool, DropEffect)
        ("outcome", "?e.code"),        // ipc::ErrorCode enum
        ("outcome", "outcome.kind()"), // scripts::Outcome::kind: fixed names
        ("outcome", "?outcome"),       // dialogs::JumpOutcome enum (dialog_jump.rs)
        ("outcome", "outcome"),        // fixed words: log_route outcomes, search menu choice
        // shell::owned_by: fixed words for who owns a file (user, administrators, system, ...).
        ("owned_by", "owned_by(path)"),
        ("owned_by", "owned_by"),
        ("place", "path_place(path)"), // shell::path_place of a refused operation's item
        ("payload", "payload"),        // panic payload when `&'static str`
        ("position", "?snapshot.position"), // WallpaperPosition enum
        ("prop", "prop"),              // fence property key from our settings page
        ("queue", "stack.queue_path"), // composition queue kind, static
        ("place", "place"),            // shell::path_place of a delete's first file: fixed words
        ("key_kind", "key_kind"), // double_ctrl::key_kind: fixed words for a key's kind, never the key
        ("reason", "reason"),     // `&'static str` reasons (reanchor / sync)
        ("report", "?report"),    // SyncReport: counts
        ("source", "source"),     // fixed names of the file the settings came from
        ("source", "?report.menu_style"), // MenuStyleFrom: Default, MigratedOnce, Chosen
        ("stack", "%frames.join(\"\\n\")"), // crashlog: `module+rva` per frame
        ("stack", "%halfway.join(\"\\n\")"), // hang watch: the same, halfway to the limit
        ("storage", "state.storage_kind()"), // fixed names of the config folder's kind
        ("style", "?style"),      // backdrop style enum
        ("style", "?config.settings.menu_style"), // MenuStyle enum
        ("verb", "verb"),         // shell verb (canonical name)
        ("verb", "%verb"),
        ("wanted", "%h"),          // Hotkey
        ("what", "what"),          // `&'static str` operation names, rules::category_name
        ("what", "row_kind"),      // App::row_kind: fixed words for a search row
        ("what", "e.step"),        // ConfigStore::save step name
        ("what", "kind"),          // JavaScript error type from a fixed list
        ("what", "what.as_str()"), // settings::changed_settings: `Settings` field names
        ("what", "event"),         // sysparams::session_event_name: fixed names
        // state::FolderFrom::as_str: fixed names of how the config folder was found.
        ("folder_from", "state.folder_from.as_str()"),
        ("folder_from", "self.state.folder_from.as_str()"),
        // shell_host: the file name of a DLL another program's menu extension brought into
        // the shell helper, and that it was there.
        ("module", "%module"),
        ("in", "%\"helper\""),
        // shell_host::Without: why an icon menu or Peek's menu has no Windows part.
        ("reason", "?without"),
        ("reason", "?reason"),
    ];

    struct Callsite {
        at: String,
        target: Option<String>,
        message: Option<String>,
        positional: usize,
        fields: Vec<(String, String)>,
    }

    /// Splits a macro body on top-level commas (strings, char literals, comments and nesting
    /// respected).
    fn split_args(body: &str) -> Vec<String> {
        let mut parts = Vec::new();
        let mut current = String::new();
        let mut depth = 0i32;
        let mut chars = body.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '"' => {
                    current.push(c);
                    while let Some(s) = chars.next() {
                        current.push(s);
                        if s == '\\' {
                            if let Some(e) = chars.next() {
                                current.push(e);
                            }
                        } else if s == '"' {
                            break;
                        }
                    }
                }
                '/' if chars.peek() == Some(&'/') => {
                    for s in chars.by_ref() {
                        if s == '\n' {
                            break;
                        }
                    }
                }
                '(' | '[' | '{' => {
                    depth += 1;
                    current.push(c);
                }
                ')' | ']' | '}' => {
                    depth -= 1;
                    current.push(c);
                }
                ',' if depth == 0 => parts.push(std::mem::take(&mut current)),
                _ => current.push(c),
            }
        }
        parts.push(current);
        parts
            .into_iter()
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .collect()
    }

    /// The body of the macro call whose `(` ends at `open` (exclusive).
    fn macro_body(src: &str, open: usize) -> &str {
        let bytes = src.as_bytes();
        let (mut depth, mut i) = (1, open);
        while i < bytes.len() && depth > 0 {
            match bytes[i] {
                b'"' => {
                    i += 1;
                    while i < bytes.len() && bytes[i] != b'"' {
                        i += if bytes[i] == b'\\' { 2 } else { 1 };
                    }
                }
                b'/' if bytes.get(i + 1) == Some(&b'/') => {
                    while i < bytes.len() && bytes[i] != b'\n' {
                        i += 1;
                    }
                }
                b'(' => depth += 1,
                b')' => depth -= 1,
                _ => {}
            }
            i += 1;
        }
        &src[open..i - 1]
    }

    fn callsites(path: &std::path::Path, src: &str) -> Vec<Callsite> {
        let mut out = Vec::new();
        for level in ["info", "warn", "error"] {
            let needle = format!("tracing::{level}!(");
            for (start, _) in src.match_indices(&needle) {
                let body = macro_body(src, start + needle.len());
                let line = src[..start].matches('\n').count() + 1;
                let mut site = Callsite {
                    at: format!("{}:{line}", path.display()),
                    target: None,
                    message: None,
                    positional: 0,
                    fields: Vec::new(),
                };
                for part in split_args(body) {
                    if let Some(target) = part.strip_prefix("target:") {
                        site.target = Some(target.trim().trim_matches('"').to_string());
                    } else if part.starts_with('"') {
                        site.message = Some(part);
                    } else if site.message.is_some() {
                        site.positional += 1;
                    } else {
                        let (name, expr) = match part.split_once('=') {
                            Some((name, expr)) if !name.contains(['(', '"']) => {
                                (name.trim().to_string(), expr.to_string())
                            }
                            _ => {
                                let name = part.trim_start_matches(['%', '?']).trim();
                                (name.to_string(), part.clone())
                            }
                        };
                        let expr: String = expr.chars().filter(|c| !c.is_whitespace()).collect();
                        site.fields.push((name, expr));
                    }
                }
                out.push(site);
            }
        }
        out
    }

    fn rust_sources(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path.file_name().is_some_and(|n| n != "target") {
                    rust_sources(&path, out);
                }
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }

    /// The guarantee the module docs make, checked against the source: no info / warn / error
    /// message formats a value in, and code-text fields only bind reviewed expressions. The
    /// test-script driver is exempt: the layer drops its events.
    #[test]
    fn callsites_are_shareable() {
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut files = Vec::new();
        rust_sources(&crates, &mut files);
        let mut failures = Vec::new();
        let mut seen = 0;
        for file in files {
            let name = file.file_name().unwrap().to_string_lossy();
            if name == "bindings.rs" || name == "gpu_bindings.rs" || name == "testscript.rs" {
                continue;
            }
            // This file's own tests log user-like text on purpose.
            if name == "share_log.rs" {
                continue;
            }
            let src = std::fs::read_to_string(&file).unwrap();
            for site in callsites(&file, &src) {
                seen += 1;
                if site.target.as_deref() == Some("pecofence::test") {
                    continue;
                }
                let message = site.message.as_deref().unwrap_or("");
                let literal = message.replace("{{", "").replace("}}", "");
                if site.positional > 0 || literal.contains('{') {
                    failures.push(format!(
                        "{}: message {message} formats values in; pass them as fields",
                        site.at
                    ));
                }
                for (field, expr) in &site.fields {
                    let pinned = CODE_TEXT_FIELDS.contains(&field.as_str()) || field == "location";
                    if pinned && !REVIEWED.contains(&(field.as_str(), expr.as_str())) {
                        failures.push(format!(
                            "{}: `{field} = {expr}` is kept as text in the shareable log; review that it cannot carry user data, then add it to REVIEWED",
                            site.at
                        ));
                    }
                }
            }
        }
        assert!(seen > 150, "callsite scan found only {seen} callsites");
        assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    }
}
