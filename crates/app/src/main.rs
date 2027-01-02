//! PecoFence — open-source Fences-style desktop organizer for Windows 11.
// GUI subsystem: no console window when launched from Explorer. Logs go to a file (see
// `init_logging`).
#![windows_subsystem = "windows"]

mod anchor;
mod app;
mod commands;
mod desktop_peek;
mod dialog_jump;
mod double_ctrl;
mod drag_guides;
mod drop_preview;
mod edge_strip;
mod fence_window;
mod file_managers;
mod file_stream;
mod filter_box;
mod icons;
mod ipc_server;
mod layer_fade;
mod layout;
mod marquee_band;
mod marquee_offer;
mod note_edit;
mod notice;
mod peek;
mod peek_search;
mod quiet_timer;
mod rename;
mod scripts;
mod settings_host;
mod shadow;
mod share_log;
mod shell_dialog;
mod shell_host;
mod shell_shot;
mod state;
mod web_plugin;

use pecofence_core::log_file::{self, EXIT_WAIT};
use pecofence_core::second_start::{SecondStart, second_start};
use pecofence_platform::com::OleGuard;
use pecofence_platform::window;
use windows_core::Result;

/// The ZIP edition replaced its own files (`app::updates`): the new exe is started as this
/// process ends.
pub(crate) static START_NEW_VERSION: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// The Store edition's sign-in task started this process (`--autostart`).
pub(crate) static BY_SIGNIN_TASK: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// A start by the Store edition's sign-in task (`pecofence_core::signin_task`) follows Windows'
/// startup switch for the package. Switched off there (Task Manager, Settings > Apps > Startup)
/// while PecoFence did not look, the task is still in the library: it is deleted here and
/// nothing starts. A switch that cannot be read starts as usual and deletes nothing.
fn signin_task_switched_off() -> bool {
    use pecofence_core::signin_task::{Step, step};
    use pecofence_platform::{process, signin_task, store};
    if !process::is_packaged() || !store::startup_task_state().is_ok_and(|state| !state.is_on()) {
        return false;
    }
    if step(false, store::store_signed()) == Step::Delete {
        let _ = signin_task::delete();
    }
    true
}

/// The sign-in task starts PecoFence 0.3 to 0.8 s after the sign-in, before Explorer has made its
/// desktop (0.5 to 1 s after it on a fast PC, much later on a slow one). A start that went on
/// then put the fences on a bare screen within a second, could not read where Windows has the
/// desktop's icons, and took the kind of desktop (the one of Windows 11 24H2 or the one before)
/// from half of its signs. So this start waits for the desktop's icon view with nothing on
/// screen, for as long as that takes: a session without Explorer's desktop has no use for fences.
fn wait_for_the_desktop() {
    use pecofence_platform::desktop::{Generation, resolve_icon_host};
    let there = || resolve_icon_host(Generation::Legacy).is_some();
    let asked = std::time::Instant::now();
    if there() {
        tracing::info!("sign-in start: Explorer's desktop is there");
        return;
    }
    tracing::info!("sign-in start: Explorer's desktop is not there yet; nothing shows until it is");
    while !there() {
        // A sign-in is over in seconds; a desktop that does not come costs one look a second.
        let rest = if asked.elapsed().as_secs() < 30 {
            50
        } else {
            1000
        };
        std::thread::sleep(std::time::Duration::from_millis(rest));
    }
    tracing::info!(
        waited_ms = asked.elapsed().as_millis() as u64,
        "sign-in start: Explorer's desktop is there, the start goes on"
    );
}

/// Starts this program's exe again with the same arguments. After an update of the ZIP edition
/// the file at that place is the new version's; antivirus may hold it for a moment.
fn start_new_version() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let mut error = None;
    for _ in 0..20 {
        let started = std::process::Command::new(&exe)
            .args(std::env::args_os().skip(1))
            .spawn();
        match started {
            Ok(_) => return,
            Err(e) => error = Some(e),
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    if let Some(e) = error {
        tracing::warn!(error = %e, "update: the new version did not start; its files are in place");
    }
}

fn parse_args() -> app::Args {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| args.iter().any(|a| a == name);
    let value = |name: &str| -> Option<String> {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    app::Args {
        light: has("--light"),
        dark: has("--dark"),
        wallpaper_override: value("--wallpaper"),
        portable: has("--portable") || state::portable_marker().is_some(),
        no_hide_icons: has("--no-hide-icons"),
        exit_after_ms: value("--exit-after").and_then(|v| v.parse().ok()),
        dump_stats: has("--dump-stats"),
        open_settings: has(pecofence_core::second_start::OPEN_SETTINGS_ARG),
        new_fence: has(pecofence_core::second_start::NEW_FENCE_ARG),
        portal: value("--portal"),
        test_script: value("--test-script"),
        instance: None,
        restarted_after_crash: None,
        restart_times: None,
    }
}

/// `%LOCALAPPDATA%\PecoFence`: the logs (see `pecofence_core::brand::log_file_name`) and crash
/// dumps. Without `LOCALAPPDATA` in the environment, the folder Windows names.
pub(crate) fn log_dir() -> Option<std::path::PathBuf> {
    let (base, _) = pecofence_platform::shell::local_app_data().ok()?;
    let dir = base.join("PecoFence");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// The size at which a log file is put aside as the previous one while the app runs (every
/// roll of a fence, every menu writes a line or two: about 1 MB for 2,500 of them).
const LOG_MAX_BYTES: u64 = 16 << 20;

/// What `start_log` could not do as usual, said in the log once it is there.
static LOG_START_NOTES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn note_log_start(note: String) {
    LOG_START_NOTES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(note);
}

/// Starts this run's `current` log file, keeping the last run's as `previous` (a crash report
/// needs the log of the run that crashed). A second instance (PECOFENCE_INSTANCE) keeps its own
/// files.
fn start_log(
    dir: &std::path::Path,
    instance: Option<&str>,
    current: &str,
    previous: &str,
) -> Option<std::fs::File> {
    use pecofence_core::brand::log_file_name;
    let path = dir.join(log_file_name(instance, current));
    let prev = dir.join(log_file_name(instance, previous));
    // The Store edition installed on another drive cannot rename files in its copy of
    // %LOCALAPPDATA% (os error 17), and a viewer that holds the log without delete sharing
    // blocks the rename too: keep a copy instead.
    let kept = match std::fs::rename(&path, &prev) {
        Ok(()) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
        Err(e) => {
            let copied = std::fs::copy(&path, &prev).is_ok();
            let which = if current.is_empty() { "log" } else { current };
            note_log_start(format!("{which}: {e}; copied instead: {copied}"));
            copied
        }
    };
    if !kept {
        // Write on after the last run's lines rather than erase them.
        return std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(path)
            .ok();
    }
    // Emptied, then opened to append: a line goes to the file's end wherever it comes from. The
    // run before may still write its last line (it waits for what it was opening when it quit,
    // `app::wait_for_opens`), and when its log could only be copied above, this is the file it
    // writes to.
    std::fs::File::create(&path).ok()?;
    std::fs::OpenOptions::new().append(true).open(path).ok()
}

/// `RUST_LOG` takes `level` and `target=level` directives, e.g. `pecofence=debug` (default
/// `info`). `Targets` instead of `EnvFilter` keeps the regex engine out of the binary; span and
/// field filters are not supported. Output goes to the log file. The shareable log
/// (`share_log`) runs beside it. Nothing goes to stderr while there is a log file: a line
/// written there is written by the thread that logs it, under the log's lock, and a starter
/// that gave PecoFence a pipe for stderr and did not read it stopped the start after the
/// first 4 KB of lines (28 lines), every thread behind the one that waited; one that gave a
/// file made every line wait for the disk. A program started by Explorer, from a terminal or
/// by the test kit has no stderr at all (the handle is 0). Without a log folder the lines
/// still go to stderr, the only place left.
fn init_logging(instance: Option<&str>) {
    use pecofence_core::brand;
    use tracing_subscriber::filter::Targets;
    use tracing_subscriber::prelude::*;
    let filter = std::env::var("RUST_LOG")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .and_then(|s| s.parse::<Targets>().ok())
        .unwrap_or_else(|| Targets::new().with_default(tracing::Level::INFO));
    let dir = log_dir();
    // Both files are written on threads of their own: a line never waits for the disk on
    // the thread that logs it (`pecofence_core::log_file`).
    // A file that reached its size (`LOG_MAX_BYTES`; the shareable one `share_log::MAX_BYTES`)
    // becomes the previous log, as at a start, and the run goes on in a new one: a PC that
    // is never switched off wrote one file for weeks, and its shareable log stopped.
    let capped = |current: &'static str, previous: &'static str, max_bytes: u64| {
        let d = dir.clone()?;
        let instance = instance.map(str::to_owned);
        let file = start_log(&d, instance.as_deref(), current, previous)?;
        Some(log_file::background_capped(file, max_bytes, move || {
            start_log(&d, instance.as_deref(), current, previous)
        }))
    };
    let file = capped(brand::LOG, brand::PREVIOUS_LOG, LOG_MAX_BYTES);
    let share = capped(
        brand::SHARE_LOG,
        brand::PREVIOUS_SHARE_LOG,
        share_log::max_bytes(),
    )
    .map(share_log::ShareLayer::new);
    match file {
        Some(file) => {
            let file = std::sync::Mutex::new(file);
            tracing_subscriber::registry()
                .with(
                    tracing_subscriber::fmt::layer()
                        .with_ansi(false)
                        .with_writer(file),
                )
                .with(share)
                .with(filter)
                .init();
        }
        None => {
            tracing_subscriber::registry()
                .with(tracing_subscriber::fmt::layer().with_writer(std::io::stderr))
                .with(share)
                .with(filter)
                .init();
        }
    }
}

/// On a thread of its own, once the start is over and the fences show (not during the start:
/// what the start reads goes first), at background priority: Windows reads the whole of this
/// program's file into memory (`process::read_own_image_ahead`), so that the first run of a
/// piece of code (the first one-minute check, the first opening of Settings, the first
/// search) does not wait for the disk on the thread of the windows. The pages are the program's image, shared
/// and not counted as its private memory; Windows may take them back when memory is short,
/// and a piece of code used after that is read from the disk again.
pub(crate) fn read_own_file_ahead() {
    let _ = std::thread::Builder::new()
        .name("own-file-ahead".into())
        .spawn(|| {
            let started = std::time::Instant::now();
            let bytes = pecofence_platform::process::read_own_image_ahead();
            tracing::debug!(
                ms = started.elapsed().as_secs_f32() * 1000.0,
                bytes = bytes.unwrap_or(0),
                read = bytes.is_some(),
                "the program's own file read into memory ahead of its first uses"
            );
        });
}

/// Panics inside a window procedure or COM callback abort the process (GUI subsystem: no
/// console to print to), so the message and a backtrace go to the log first.
fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let location = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        // A literal panic message is code text; a formatted one may hold data, so it stays in
        // `detail`, which the shareable log omits.
        let payload = info
            .payload()
            .downcast_ref::<&'static str>()
            .copied()
            .unwrap_or("(formatted message)");
        let bt = std::backtrace::Backtrace::force_capture();
        let command = pecofence_platform::hangwatch::running_command();
        tracing::error!(%location, payload, command = command.as_deref(), detail = %info, backtrace = %bt, "PANIC");
        // The process ends when this returns: the line has to be in the file by then.
        log_file::written(EXIT_WAIT);
    }));
}

/// Asks the running instance to open its settings window, or for the new fence of Windows'
/// desktop menu. Fire and forget: it answers late while one of its menus is open, and this
/// process has nothing else to do. A start that did not name the window (`asked` false) does
/// not ask an instance that has only just started: two autostart entries (say the Store and
/// the ZIP edition) race at logon, and the loser must not open Settings. False when that instance
/// has no pipe: it is ending, or it has only just begun.
fn ask_running_copy(instance: Option<&str>, what: SecondStart) -> bool {
    use std::io::Write;
    use std::os::windows::fs::OpenOptionsExt;
    const SECURITY_IDENTIFICATION: u32 = 0x0001_0000;
    const STARTUP: std::time::Duration = std::time::Duration::from_secs(30);
    pecofence_platform::process::allow_foreground_handoff();
    let new_fence = what == SecondStart::NewFence;
    // A running copy that does not know the entry makes a plain new fence.
    let method = match new_fence {
        true => pecofence_ipc::Method::FencesCreate {
            title: None,
            rect: None,
            monitor: None,
            portal: None,
            tool: None,
            text: None,
            script: None,
            smart: None,
            smart_spec: None,
            smart_match: None,
        },
        false => pecofence_ipc::Method::SettingsOpenUi,
    };
    let mut request = pecofence_ipc::Request::new(method);
    let Ok(name) = pecofence_platform::pipe::ipc_pipe_name(instance) else {
        return true;
    };
    let pipe = std::fs::OpenOptions::new()
        .write(true)
        .security_qos_flags(SECURITY_IDENTIFICATION)
        .open(name);
    let Ok(mut pipe) = pipe else {
        return false;
    };
    if what == (SecondStart::Settings { asked: false })
        && pecofence_platform::process::pipe_server_age(&pipe).is_some_and(|age| age < STARTUP)
    {
        return true;
    }
    // For the running copy's log: which copy was started. This process writes no log.
    let running = pecofence_platform::process::pipe_server_image(&pipe);
    request.second_start = Some(pecofence_ipc::SecondStartNote {
        version: env!("CARGO_PKG_VERSION").to_string(),
        same_exe: running
            .zip(std::env::current_exe().ok())
            .map(|(running, this)| running.as_os_str().eq_ignore_ascii_case(this.as_os_str())),
        desktop_menu: new_fence,
    });
    if let Ok(line) = serde_json::to_string(&request) {
        let _ = writeln!(pipe, "{line}");
    }
    true
}

/// The name of an instance that is ending, once it gives it up: its windows have gone, and its
/// scripts have a second to tidy up. None when it still has the name after two seconds.
fn name_after_the_one_that_ends(name: &str) -> Option<window::SingleInstance> {
    (0..40).find_map(|_| {
        std::thread::sleep(std::time::Duration::from_millis(50));
        window::SingleInstance::acquire(name)
    })
}

/// Waits for the log's writer threads when dropped.
struct LogWritten;

impl Drop for LogWritten {
    fn drop(&mut self) {
        log_file::written(EXIT_WAIT);
    }
}

fn main() -> Result<()> {
    // Set by the watchdog when it starts PecoFence again after a crash (the exit code). Taken
    // out of the environment at once, so programs started from here (an update's setup) do not
    // inherit it.
    let restarted_after_crash = std::env::var("PECOFENCE_RESTARTED_AFTER").ok();
    let restart_times = std::env::var("PECOFENCE_RESTARTED_TIMES").ok();
    if restarted_after_crash.is_some() {
        // SAFETY: first statement of main, before any other thread exists.
        unsafe { std::env::remove_var("PECOFENCE_RESTARTED_AFTER") };
        unsafe { std::env::remove_var("PECOFENCE_RESTARTED_TIMES") };
    }
    // `PECOFENCE_INSTANCE=<name>` runs a second, independent instance (developer testing with
    // `--portable`); the default name keeps one PecoFence per session. Checked before logging
    // starts: a second launch must leave the running instance's log files alone (it used to
    // truncate the log on its way out).
    let instance_name = pecofence_core::brand::var("PECOFENCE_INSTANCE").ok();
    let instance = instance_name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_string);
    let [current_name, legacy_name] =
        pecofence_core::brand::instance_mutex_names(instance_name.as_deref());
    let mut held = window::SingleInstance::acquire(&current_name);
    if held.is_none() {
        // Started again from the Start menu or a shortcut: Windows 11 hides new tray icons
        // in the overflow, so show the running copy's settings rather than exit silently.
        // `--open-settings` alone asks for the same (the Store package's second Start menu
        // entry). With another argument it ends quietly with exit code 0: the ZIP edition of
        // an older version starts the new exe this way (`--update-probe`) before it replaces
        // its files, and the Store edition's sign-in task starts it with `--autostart`. So
        // does the Store package's own startup task, which comes 27 to 46 s after the sign-in
        // task on a PC with many startup programs, however long this instance has run by then.
        let args: Vec<String> = std::env::args().skip(1).collect();
        let by_startup_task =
            args.is_empty() && pecofence_platform::store::started_by_startup_task();
        match second_start(&args, by_startup_task) {
            SecondStart::Quiet => {}
            what => {
                if !ask_running_copy(instance.as_deref(), what) {
                    held = name_after_the_one_that_ends(&current_name);
                }
            }
        }
    }
    let Some(held) = held else {
        return Ok(());
    };
    // A pre-rename instance is running: exit it before starting PecoFence.
    let Some(held_legacy) = window::SingleInstance::acquire(&legacy_name) else {
        return Ok(());
    };

    // Before the log starts: a start that ends here leaves the last run's log as it is. The
    // exit code is what the task's "Last Run Result" shows.
    let by_signin_task =
        std::env::args().any(|arg| arg == pecofence_core::signin_task::AUTOSTART_ARG);
    if by_signin_task && signin_task_switched_off() {
        std::process::exit(2);
    }
    BY_SIGNIN_TASK.store(by_signin_task, std::sync::atomic::Ordering::Relaxed);

    init_logging(instance.as_deref());
    // Lines logged before an early return below (a start that failed) are waited for.
    let _log = LogWritten;
    for note in std::mem::take(&mut *LOG_START_NOTES.lock().unwrap_or_else(|e| e.into_inner())) {
        tracing::info!(%note, "log file: the last run's log was not put aside by a rename (a program holds it, or the run before is still ending)");
    }
    {
        use std::os::windows::io::AsRawHandle;
        let given = !std::io::stderr().as_raw_handle().is_null();
        tracing::debug!(
            given,
            "stderr of the starter: no log line goes there, the log file has them"
        );
    }
    install_panic_hook();
    if let Some(dir) = log_dir() {
        pecofence_platform::crashlog::install(dir, instance.as_deref().unwrap_or("main"));
    }

    // Before the watchdog or anything else of the program folder is used.
    app::finish_zip_update();

    let mut args = parse_args();
    args.instance = instance;
    args.restarted_after_crash = restarted_after_crash;
    args.restart_times = restart_times;
    let exit_after = args.exit_after_ms;
    // Back after an update closed it. Not named test instances: their environment would be
    // lost and the restart would take the main instance's place.
    if args.instance.is_none()
        && exit_after.is_none()
        && let Err(e) = pecofence_platform::process::register_restart_after_update()
    {
        tracing::warn!(error = %e, "restart after updates not registered");
    }

    if by_signin_task {
        wait_for_the_desktop();
    }
    window::set_process_dpi_awareness_v2();
    // Windows' one-time work for the first tooltip's text, off the UI thread.
    pecofence_platform::tooltip::prepare_text();
    let _ole = OleGuard::init()?;

    let cell = app::App::create(args)?;
    // Before Settings or the smart fence editor can ask for a WebView2 environment: its
    // library's file is read into memory on a thread of its own, once the start is over.
    settings_host::read_library_file_ahead();
    if let Some(ms) = exit_after {
        window::quit_after(ms);
    }

    let code = window::run_message_loop();
    let scripts = cell.borrow_mut().as_mut().and_then(app::App::shutdown);
    drop(cell);
    // Every window has gone. The name is still held: a new version does not start the same
    // scripts while these tidy up.
    if let Some(scripts) = scripts {
        scripts.wait();
    }
    // A new version of the ZIP edition that ends as it should runs: the old one's files go.
    if !START_NEW_VERSION.load(std::sync::atomic::Ordering::Relaxed) {
        app::confirm_zip_update();
    }
    // The next start looks for this line: a log without it ended in a hang or a kill.
    tracing::info!(
        code,
        icons_hidden = pecofence_platform::shell_icons::desktop_icons_hidden(),
        "process exiting"
    );
    // The next start reads this line as a normal end (`feedback::log_ends_normally`).
    log_file::written(EXIT_WAIT);
    // The name goes here: the new version, and a PecoFence that is started while this process
    // still waits below, would end as a second instance otherwise.
    drop(held_legacy);
    drop(held);
    if START_NEW_VERSION.load(std::sync::atomic::Ordering::Relaxed) {
        start_new_version();
        log_file::written(EXIT_WAIT);
    }
    // What was clicked right before the quit still starts (Windows took up to 5.9 s to start a
    // program on a test box). Only the process stays for it: the fences and the tray icon are
    // gone, the line of the end is written and the name is given up, so a PecoFence started
    // meanwhile starts as any other.
    if app::wait_for_opens(std::time::Duration::from_secs(10)) {
        log_file::written(EXIT_WAIT);
    }
    // The menus' helpers end in order first: Windows ends what is left of them with this
    // process. The wait for a helper that does not end is no stall of this thread.
    pecofence_platform::hangwatch::ending();
    if shell_host::end_at_quit() {
        log_file::written(EXIT_WAIT);
    }
    // The process ends here, and nothing of the program runs after this line.
    // `std::process::exit` goes through Windows' ExitProcess, which ends every other thread
    // first and then runs the destructors of this thread's values: a name box or a filter box
    // that was still open was destroyed there, its window procedure ran once more and
    // panicked (the box's own value was already going), and the panic's line waited 90 s for
    // the log's thread, which was gone. PecoFence stayed for those 90 s without a window and
    // then ended as a crash (0xC0000409), which the watchdog answers with a new start.
    // Everything that has to happen at the end is done above; Windows frees the rest.
    pecofence_platform::process::end_now(code as u32)
}
