//! pecofence-shell: PecoFence's helper for other programs' shell extensions.
//!
//! Windows loads the right-click menu extensions and property sheet pages of other programs
//! into whatever program asks for an item's menu or its 属性. Here that program is this helper:
//! an extension that crashes or hangs takes the helper down, and PecoFence, which only gets
//! the menu's rows as data, stays. The lines the two exchange, the two ways this program is
//! started and the rules both keep are in `pecofence_ipc::shell`.
//!
//! Usage (started by PecoFence only, with pipes as standard input and output):
//!   pecofence-shell --menu [--dumps <folder>]
//!   pecofence-shell --verb properties|runas [--dumps <folder>]
//!
//! This is the skeleton the helper is built from: menu mode says `ready` and answers every
//! request with `failed`; the single-shot mode reads its line and ends with `EXIT_FAILED`.

#![windows_subsystem = "windows"]

use pecofence_ipc::shell::{self, Line, Request, Selection};
use pecofence_platform::{crashlog, process};
use std::io::{BufRead, BufReader, Write};
use std::sync::{Arc, Mutex};

/// The pipe to PecoFence. Every line goes out whole, under the lock: requests are answered on
/// the main thread, and log lines come from any thread.
#[derive(Clone)]
struct Out(Arc<Mutex<std::fs::File>>);

impl Out {
    fn send(&self, line: &Line) {
        let text = shell::to_line(line);
        let mut pipe = self.0.lock().unwrap_or_else(|e| e.into_inner());
        // A failure means PecoFence is gone: the read of the next request ends this process.
        let _ = pipe.write_all(text.as_bytes());
    }
}

/// One log event on its way out as a [`Line::Log`]: PecoFence writes it to its own log file,
/// so a report has the helper's lines (its `CRASH` line with the module's name among them)
/// in the one log it carries.
struct LogLine {
    out: Out,
    level: &'static str,
    text: Vec<u8>,
}

impl Write for LogLine {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.text.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for LogLine {
    fn drop(&mut self) {
        self.out.send(&Line::Log {
            level: self.level.to_string(),
            text: String::from_utf8_lossy(&self.text).trim_end().to_string(),
        });
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Out {
    type Writer = LogLine;

    fn make_writer(&'a self) -> LogLine {
        LogLine {
            out: self.clone(),
            level: "info",
            text: Vec::new(),
        }
    }

    fn make_writer_for(&'a self, meta: &tracing::Metadata<'_>) -> LogLine {
        let level = match *meta.level() {
            tracing::Level::ERROR => "error",
            tracing::Level::WARN => "warn",
            tracing::Level::INFO => "info",
            _ => "debug",
        };
        LogLine {
            out: self.clone(),
            level,
            text: Vec::new(),
        }
    }
}

/// Log lines carry no time and no level of their own: PecoFence adds both. Debug lines go out
/// when PecoFence itself was started with them (`RUST_LOG`, which this process inherits).
fn init_logging(out: &Out) {
    let debug = std::env::var("RUST_LOG").is_ok_and(|v| v.contains("debug"));
    tracing_subscriber::fmt()
        .with_writer(out.clone())
        .with_ansi(false)
        .without_time()
        .with_level(false)
        .with_max_level(if debug {
            tracing::Level::DEBUG
        } else {
            tracing::Level::INFO
        })
        .init();
}

/// The argument after `name`.
fn arg_after<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    let at = args.iter().position(|a| a == name)?;
    args.get(at + 1).map(String::as_str)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // First thing, before any other program's code is in this process: the pipes are this
    // program's alone.
    let Some((input, output)) = process::private_std_pipes() else {
        std::process::exit(shell::EXIT_FAILED);
    };
    let out = Out(Arc::new(Mutex::new(output)));
    init_logging(&out);
    if let Some(dumps) = arg_after(&args, shell::ARG_DUMPS) {
        crashlog::install(dumps.into(), "shell");
    }
    let input = BufReader::new(input);
    if args.iter().any(|a| a == shell::ARG_MENU) {
        menu_mode(input, &out)
    } else if let Some(verb) = arg_after(&args, shell::ARG_VERB) {
        verb_mode(verb, input)
    } else {
        tracing::warn!(?args, "started without a mode");
        process::end_now(shell::EXIT_FAILED as u32)
    }
}

/// Serves requests until PecoFence closes the pipe, which ends this process at once: the
/// helper never outlives PecoFence, however PecoFence ended.
fn menu_mode(input: BufReader<std::fs::File>, out: &Out) -> ! {
    out.send(&Line::Ready {
        version: shell::VERSION,
        pid: process::current_pid(),
        packaged: process::is_packaged(),
        elevated: process::is_elevated(process::current_pid()).unwrap_or(false),
    });
    for line in input.lines() {
        let Ok(line) = line else { break };
        match shell::from_line::<Request>(&line) {
            Ok(Request::Retire) => break,
            Ok(
                Request::Prewarm { id, .. }
                | Request::Build { id, .. }
                | Request::Expand { id, .. }
                | Request::Invoke { id, .. },
            ) => out.send(&Line::Failed {
                id,
                error: "the helper is a skeleton: nothing is built yet".into(),
            }),
            Err(error) => tracing::warn!(%error, "a line that is no request"),
        }
    }
    process::end_now(0)
}

/// Reads the one line that says what the verb is for.
fn verb_mode(verb: &str, mut input: BufReader<std::fs::File>) -> ! {
    let mut line = String::new();
    let selection = input
        .read_line(&mut line)
        .ok()
        .and_then(|_| shell::from_line::<Selection>(&line).ok());
    tracing::info!(
        verb,
        items = selection.map(|s| s.paths.len()),
        "the helper is a skeleton: the verb is not run"
    );
    process::end_now(shell::EXIT_FAILED as u32)
}
