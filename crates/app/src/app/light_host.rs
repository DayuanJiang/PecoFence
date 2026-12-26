//! 插件的轻量层: what PecoFence does for a plugin's `pf` calls (the plugin host checked them
//! against the installed manifest already). They run on worker threads; what needs this
//! thread's windows (the folder dialog, the corner card, the shell, the system switch) goes to
//! the UI thread as a job and its answer comes back.

use super::{App, HWND, WM_APP_COMMAND};
use pecofence_core::FenceId;
use pecofence_core::folder_write;
use pecofence_core::plugins::Manifest;
use pecofence_platform::{clipboard, sysinfo, window};
use pecofence_plugin_host::view::{MAX_IMAGE_BYTES, MAX_IMAGE_SIDE};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Work a worker thread hands to the UI thread.
pub(super) type UiJob = Box<dyn FnOnce(&mut App) + Send>;

const MAX_TEXT: usize = 256 * 1024;
const MAX_DATA: u64 = 200 * 1024 * 1024;
const MAX_FILE: u64 = 20 * 1024 * 1024;
#[path = "plugin_files.rs"]
mod files;
/// The most bytes `pf.http.save` takes from a server for one picture.
const MAX_PICTURE: usize = 10 * 1024 * 1024;
/// The most bytes of a dropped file `pf.drop.read` and `pf.drop.text` give a plugin: in base64
/// with its JSON copy, 4 MB would not fit the plugin's 8 MB.
const MAX_DROP_READ: u64 = 1024 * 1024;
const RUN_TIME: Duration = Duration::from_secs(30);
const RUN_OUTPUT: usize = 1024 * 1024;

pub(super) struct AppHost {
    control: isize,
    pub(super) jobs: Arc<Mutex<Vec<UiJob>>>,
    /// The plugin fences that ran: the installed manifest of each (read once a start).
    pub(super) plugins: Mutex<HashMap<FenceId, Arc<Manifest>>>,
    /// `<config>\plugins-data`.
    data: PathBuf,
    transfers: Mutex<HashMap<String, files::Transfer>>,
    /// Held while a call writes into a data folder, and by an uninstall while it forgets the
    /// plugin ([`Self::forget`]): a write either ends before the folder goes or finds no plugin.
    writing: Mutex<()>,
    cpu: Mutex<Option<sysinfo::CpuTimes>>,
    /// For `pf.sys.gpu`: Windows' counters of the graphics cards' load (opened with the first
    /// call on a PC that has a card), and what the last call logged.
    gpu: Mutex<GpuRead>,
    /// The media session for `pf.media` (its thread starts with the first plugin that may see it).
    pub(super) media: super::media::MediaWatch,
    /// The programs running and the one in front, as last read for `pf.apps` and the `apps`
    /// event (one read every 5 s at most, for all plugins).
    programs: Mutex<Option<(std::time::Instant, Programs)>>,
    /// The keyboard focus and the caret as the focus thread last read them (10 times a second
    /// while a fence of a plugin that may know of them shows), for `pf.focus` and `pf.caret`.
    focus: Mutex<Seen>,
    /// The fences that run a local plugin, each with the plugin's log file (`dev_log`).
    pub(super) logs: Mutex<HashMap<FenceId, PathBuf>>,
}

/// The most bytes of a local plugin's log file: over it the older half goes.
const MAX_LOG: u64 = 256 * 1024;

/// A line for the author of a local plugin, into the plugin's log file `file`
/// (`<config>\local-plugin-logs\<id>.log`, which 打开插件日志 in the fence's menu opens): the
/// time, the level, the text. Never called on the UI thread: Windows can keep a file's open
/// waiting.
pub(super) fn dev_log(file: &Path, level: &str, text: &str) {
    use std::io::Write;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let now = now.map_or(0, |d| d.as_millis() as i64);
    let time = pecofence_platform::fileinfo::time_text(now, "seconds");
    let line = format!("{time} {level} {}\r\n", text.replace('\n', "\r\n    "));
    let _ = std::fs::create_dir_all(file.parent().unwrap_or(file));
    if std::fs::metadata(file).is_ok_and(|m| m.len() > MAX_LOG)
        && let Ok(old) = std::fs::read(file)
    {
        // The newer half, from the start of a line.
        let half = &old[old.len() / 2..];
        let from = half.iter().position(|&b| b == b'\n').map_or(0, |i| i + 1);
        let _ = std::fs::write(file, &half[from..]);
    }
    let opened = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file);
    if let Ok(mut f) = opened {
        let _ = f.write_all(line.as_bytes());
    }
}

/// What `pf.sys.gpu` keeps between calls.
#[derive(Default)]
struct GpuRead {
    /// None before the first call with a card, and while they could not be opened.
    loads: Option<sysinfo::GpuLoads>,
    /// When the last try to open them failed (the performance counters are not always ready
    /// right after sign-in): the next try waits [`GPU_RETRY`].
    failed: Option<Instant>,
    /// The loads of the last read that answered: shown again when one read fails, so the row
    /// does not come and go.
    last: Option<Vec<((i32, u32), u32)>>,
    /// The adapters and the counters' state as last logged: logged again when they change.
    logged: String,
}

/// How long after a failed open of the GPU Engine counters `pf.sys.gpu` tries again.
const GPU_RETRY: Duration = Duration::from_secs(60);

/// Whether a `pf.sys.gpu` call at `now` opens the counters: they are not open, and the last
/// try that failed, if any, is at least [`GPU_RETRY`] old.
fn opens_gpu_counters(open: bool, failed: Option<Instant>, now: Instant) -> bool {
    !open && failed.is_none_or(|at| now.saturating_duration_since(at) >= GPU_RETRY)
}

/// The focused element and the caret (screen pixels, None for none).
pub(super) type Seen = (
    Option<pecofence_platform::focus::ScreenRect>,
    Option<pecofence_platform::focus::ScreenRect>,
);

/// A rectangle as `pf.focus`, `pf.caret` and the `focus` event give it, or null.
pub(super) fn rect_json(r: Option<pecofence_platform::focus::ScreenRect>) -> Value {
    r.map_or(
        Value::Null,
        |r| json!({ "x": r.x, "y": r.y, "width": r.width, "height": r.height }),
    )
}

/// Where the pointer is (screen pixels) and the rectangle of its monitor: `pf.pointer` and the
/// `pointer` event.
pub(super) fn pointer_json() -> Value {
    let p = window::cursor_pos();
    let monitor = pecofence_platform::monitors::monitor_from_point(p.x, p.y);
    let m = pecofence_platform::monitors::query(monitor).map(|m| m.bounds);
    let m = m.map_or(Value::Null, |b| {
        json!({ "x": b.left, "y": b.top, "width": b.right - b.left, "height": b.bottom - b.top })
    });
    json!({ "x": p.x, "y": p.y, "monitor": m })
}

/// The programs running and the program of the window in front (lowercase file names).
#[derive(Clone, Default)]
pub(super) struct Programs(pub Arc<Vec<String>>, pub Option<String>);

fn io(e: std::io::Error) -> String {
    e.to_string()
}

fn text_of(v: &Value) -> String {
    v.as_str().map_or_else(|| v.to_string(), str::to_string)
}

impl AppHost {
    /// `data`: the folder of the plugins' data folders.
    pub(super) fn new(control: HWND, jobs: Arc<Mutex<Vec<UiJob>>>, data: PathBuf) -> Self {
        Self {
            control: control.0 as isize,
            jobs,
            plugins: Mutex::default(),
            data,
            transfers: Mutex::default(),
            writing: Mutex::default(),
            cpu: Mutex::default(),
            gpu: Mutex::default(),
            media: Default::default(),
            programs: Mutex::default(),
            focus: Mutex::default(),
            logs: Mutex::default(),
        }
    }

    /// The focus and the caret as last read (`pf.focus`, `pf.caret`): none before the focus
    /// thread's first read.
    pub(super) fn focus_seen(&self) -> Seen {
        self.focus.lock().map_or((None, None), |s| *s)
    }

    /// The reads stopped: nothing is kept (a later answer is null until the next read).
    pub(super) fn focus_clear(&self) {
        if let Ok(mut last) = self.focus.lock() {
            *last = (None, None);
        }
    }

    /// Keeps the focus thread's `reading` and gives what is seen now: PecoFence's own window in
    /// front, or one that does not answer, keeps what was seen before.
    pub(super) fn focus_read(&self, reading: pecofence_platform::focus::Reading) -> Seen {
        use pecofence_platform::focus::Reading;
        let Ok(mut last) = self.focus.lock() else {
            return (None, None);
        };
        if let Reading::Seen {
            focus,
            caret,
            focus_by,
            caret_by,
        } = reading
        {
            if (focus, caret) != *last {
                tracing::debug!(
                    ?focus,
                    ?caret,
                    focus_by,
                    caret_by,
                    "plugins: the focus or the caret moved"
                );
            }
            *last = (focus, caret);
        }
        *last
    }

    fn control(&self) -> HWND {
        HWND(self.control as *mut core::ffi::c_void)
    }

    pub(super) fn manifest(&self, fence: FenceId) -> Option<Arc<Manifest>> {
        self.plugins.lock().ok()?.get(&fence).cloned()
    }

    /// Runs `f` on the UI thread and waits for its answer.
    fn on_ui<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut App) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let (tx, rx) = std::sync::mpsc::channel();
        let job: UiJob = Box::new(move |app| {
            let _ = tx.send(f(app));
        });
        self.jobs
            .lock()
            .map_err(|_| "PecoFence is closing")?
            .push(job);
        window::post_message(self.control(), WM_APP_COMMAND, 0, 0);
        rx.recv().map_err(|_| "PecoFence is closing".to_string())?
    }

    /// The plugin's data folder, `<config>\plugins-data\<id>`.
    fn data_dir(&self, fence: FenceId) -> Result<PathBuf, String> {
        let m = self.manifest(fence).ok_or("the plugin does not run")?;
        Ok(self.data.join(&m.id))
    }

    /// Runs `write` in fence `fence`'s data folder (made first) while its plugin is still
    /// installed: an uninstall waits for it, and a write after the uninstall finds no plugin.
    /// Writes go one at a time, each after the check that `bytes` more in `file` keep the folder
    /// within 200 MB: two at once cannot both pass it.
    pub(super) fn write_data<T>(
        &self,
        fence: FenceId,
        file: &Path,
        bytes: u64,
        write: impl FnOnce(&Path) -> Result<T, String>,
    ) -> Result<T, String> {
        let _writing = self.writing.lock().map_err(|_| "PecoFence is closing")?;
        let dir = self.data_dir(fence)?;
        if file.parent() != Some(dir.as_path()) {
            return Err("Plugin changed".into());
        }
        let _held = if self.manifest(fence).is_some_and(|m| m.supports_data()) {
            super::local_plugin::ensure_dirs(&dir).map_err(io)?
        } else {
            std::fs::create_dir_all(&dir).map_err(io)?;
            Vec::new()
        };
        Self::room(&dir, file, bytes)?;
        write(&dir)
    }

    /// Plugin `id` is being uninstalled: its fences' calls find no plugin from now on, and a
    /// write already going ends first.
    pub(super) fn forget(&self, id: &str) {
        let _writing = self.writing.lock();
        if let Ok(mut plugins) = self.plugins.lock() {
            plugins.retain(|_, m| m.id != id);
        }
        self.drop_transfers(id);
        tracing::info!(id, "plugin forgotten: its data folder takes no more writes");
    }

    /// Bytes in the data folder, without `except` (a file about to be written again).
    fn data_used(dir: &Path, except: &Path) -> u64 {
        let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
        let files = files.filter(|f| f.path() != except);
        files
            .filter_map(|f| f.metadata().ok())
            .map(|m| m.len())
            .sum()
    }

    fn data(&self, fence: FenceId, name: &str, args: &Value) -> Result<Value, String> {
        let dir = self.data_dir(fence)?;
        let file = dir.join(args[0].as_str().unwrap_or_default());
        let big = || format!("{} is larger than 20 MB", args[0]);
        match name {
            "data.read" => match std::fs::metadata(&file) {
                Ok(m) if m.len() > MAX_FILE => Err(big()),
                Ok(_) => Ok(String::from_utf8_lossy(&std::fs::read(&file).map_err(io)?).into()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Value::Null),
                Err(e) => Err(io(e)),
            },
            "data.write" => {
                let text = text_of(&args[1]);
                if text.len() as u64 > MAX_FILE {
                    return Err(big());
                }
                let bytes = text.len() as u64;
                self.write_data(fence, &file, bytes, |dir| {
                    replace_file(dir, &file, text.as_bytes(), false)
                })?;
                Ok(Value::Null)
            }
            "data.remove" => {
                let _writing = self.writing.lock().map_err(|_| "PecoFence is closing")?;
                self.data_dir(fence)?;
                match std::fs::remove_file(&file) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(io(e)),
                    _ => Ok(Value::Null),
                }
            }
            _ => {
                let entries = std::fs::read_dir(&dir).into_iter().flatten().flatten();
                // Without the temporary files of writes going on (no plain name starts with a dot).
                let mut names: Vec<String> = entries
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .filter(|n| !n.starts_with('.'))
                    .collect();
                names.sort();
                Ok(json!(names))
            }
        }
    }

    /// Err when `bytes` more in `file` would take the data folder past 200 MB.
    fn room(dir: &Path, file: &Path, bytes: u64) -> Result<(), String> {
        let used = Self::data_used(dir, file);
        if used + bytes > MAX_DATA {
            tracing::info!(
                used,
                bytes,
                "plugin data refused: the folder would pass 200 MB"
            );
            return Err(format!(
                "the plugin's data folder would pass 200 MB ({used} bytes used)"
            ));
        }
        Ok(())
    }

    fn clipboard(&self, fence: FenceId, name: &str, args: &Value) -> Result<Value, String> {
        let arg = args[0].as_str();
        match name {
            "clipboard.text" => Ok(clipboard::read_text(MAX_TEXT).map_or(
                Value::Null,
                |(text, cut)| json!({ "text": text, "truncated": cut }),
            )),
            "clipboard.files" => Ok(clipboard::read_files().map_or(Value::Null, |paths| {
                json!(
                    paths
                        .iter()
                        .map(|p| p.to_string_lossy())
                        .collect::<Vec<_>>()
                )
            })),
            "clipboard.image" => {
                let (w, h, bgra) = match clipboard::read_image(MAX_IMAGE_SIDE) {
                    None => return Ok(Value::Null),
                    Some(Err((w, h))) => {
                        return Err(format!(
                            "the picture is larger than 4096 x 4096 ({w} x {h})"
                        ));
                    }
                    Some(Ok(picture)) => picture,
                };
                let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
                let ms = ms.unwrap_or_default().as_millis();
                let name = arg.map_or_else(|| format!("clipboard-{ms}.png"), str::to_string);
                let dir = self.data_dir(fence)?;
                let file = dir.join(&name);
                let _com = pecofence_platform::com::MtaGuard::init();
                self.write_data(fence, &file, bgra.len() as u64, |_| {
                    clipboard::save_png(&file, w, h, &bgra).map_err(|e| e.to_string())
                })?;
                let size = std::fs::metadata(&file).map_or(0, |m| m.len());
                if size > MAX_IMAGE_BYTES {
                    let _ = std::fs::remove_file(&file);
                    return Err("the picture is larger than 20 MB as a PNG".into());
                }
                tracing::info!(%fence, w, h, size, "plugin: clipboard picture saved");
                Ok(name.into())
            }
            "clipboard.setText" => {
                let ok = clipboard::set_text(self.control(), &text_of(&args[0]));
                ok.then_some(Value::Null)
                    .ok_or_else(|| "the clipboard is busy".into())
            }
            "clipboard.setImage" => {
                let file = self.data_dir(fence)?.join(arg.unwrap_or_default());
                let _com = pecofence_platform::com::MtaGuard::init();
                let picture = pecofence_platform::wallpaper::decode_native(
                    &file,
                    MAX_IMAGE_SIDE,
                    MAX_IMAGE_SIDE,
                    false,
                );
                let p = picture.map_err(|e| format!("{}: {e}", file.display()))?;
                let ok = clipboard::set_image(self.control(), p.width, p.height, &p.bgra);
                ok.then_some(Value::Null)
                    .ok_or_else(|| "the clipboard is busy".into())
            }
            _ => {
                let paths: Vec<PathBuf> = (args[0].as_array().into_iter().flatten())
                    .filter_map(Value::as_str)
                    .map(PathBuf::from)
                    .collect();
                // A plugin that only writes the clipboard never read a file list from it: it may
                // only put files of its data folder and of the folders the user picked. (One
                // that reads it, a clipboard history, puts back what was copied.)
                let reads = self
                    .manifest(fence)
                    .is_some_and(|m| m.permissions.clipboard.reads());
                if !reads {
                    let mut roots = self.picked(fence)?;
                    roots.push(self.data_dir(fence)?);
                    for p in &paths {
                        inside(&p.to_string_lossy(), &roots).map_err(|why| {
                            tracing::info!(%fence, why, "plugin clipboard.setFiles refused");
                            format!("clipboard.setFiles: {why}")
                        })?;
                    }
                }
                // The shell's data object lives on the UI thread, as Explorer's copy does.
                self.on_ui(move |_| {
                    let paths: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
                    clipboard::set_files(&paths, false).map_err(|e| e.to_string())?;
                    Ok(Value::Null)
                })
            }
        }
    }

    /// `pf.sys.gpu`: each graphics card with its load since the last call (the busiest
    /// engine, from Windows' performance counters) and its temperature. A PC without a card
    /// answers an empty list and never opens the counters; a card whose counters cannot be
    /// read has no load.
    fn gpu(&self) -> Value {
        // A debug build counts Windows' software renderer as a card when a test asks (the
        // test boxes have no other).
        let software =
            cfg!(debug_assertions) && std::env::var_os("PECOFENCE_TEST_SOFTWARE_GPU").is_some();
        let (cards, seen) = sysinfo::gpus(software);
        let Ok(mut state) = self.gpu.lock() else {
            return json!([]);
        };
        let mut counters = "not opened: no card";
        let mut loads = None;
        if !cards.is_empty() {
            let now = Instant::now();
            if opens_gpu_counters(state.loads.is_some(), state.failed, now) {
                match sysinfo::GpuLoads::open() {
                    Ok(opened) => {
                        // A load is measured between two samples: the first call waits.
                        std::thread::sleep(Duration::from_millis(250));
                        if state.failed.take().is_some() {
                            tracing::info!(
                                "pf.sys.gpu: the GPU Engine counters opened on a later try"
                            );
                        }
                        state.loads = Some(opened);
                    }
                    Err(status) => {
                        // The first failure is a warning; the tries after it, one a minute,
                        // are told at debug level only.
                        let status = format!("{status:#x}");
                        if state.failed.is_none() {
                            tracing::warn!(
                                status,
                                retry_s = GPU_RETRY.as_secs(),
                                "pf.sys.gpu: the GPU Engine counters did not open; cards show no load until a later try opens them"
                            );
                        } else {
                            tracing::debug!(
                                status,
                                "pf.sys.gpu: the GPU Engine counters did not open again"
                            );
                        }
                        state.failed = Some(now);
                    }
                }
            }
            counters = "not there";
            if let Some(opened) = state.loads.as_mut() {
                match opened.read() {
                    Ok(read) => {
                        counters = "read";
                        state.last = Some(read);
                    }
                    Err(status) => {
                        counters = "failed";
                        tracing::debug!(
                            status = format!("{status:#x}"),
                            "pf.sys.gpu: the counters did not answer; the last loads stay"
                        );
                    }
                }
                loads = state.last.clone();
            }
        }
        // Once, and again when the adapters or the counters' state change (a new driver, a
        // dock): which adapters Windows lists and why each counts as a card or not.
        let now = format!("counters={counters} {seen}");
        if state.logged != now {
            tracing::info!(cards = cards.len(), seen = %now, "pf.sys.gpu: graphics cards read");
            state.logged = now;
        }
        let cards = (cards.iter())
            .map(|g| {
                // A card no program used since the last call is at 0.
                let load = (loads.as_ref()).map(|l| {
                    l.iter()
                        .find(|(id, _)| *id == g.id)
                        .map_or(0, |(_, load)| *load)
                });
                json!({ "name": g.name, "load": load, "temperature": g.temperature })
            })
            .collect::<Vec<_>>();
        json!(cards)
    }

    fn sys(&self, name: &str) -> Value {
        match name {
            "sys.cpu" => {
                let mut last = self.cpu.lock().ok().and_then(|mut c| c.take());
                if last.is_none() {
                    last = sysinfo::CpuTimes::now();
                    std::thread::sleep(Duration::from_millis(250));
                }
                let now = sysinfo::CpuTimes::now();
                if let Ok(mut c) = self.cpu.lock() {
                    *c = now;
                }
                json!(now.zip(last).map(|(n, l)| n.load_since(&l)))
            }
            "sys.gpu" => self.gpu(),
            "sys.memory" => json!(sysinfo::memory_load()),
            "sys.drives" => json!(
                sysinfo::local_drives()
                    .iter()
                    .map(|d| json!({ "letter": d.letter.to_string(), "free": d.free, "size": d.size }))
                    .collect::<Vec<_>>()
            ),
            "sys.ip" => json!(sysinfo::pick_ipv4(&sysinfo::adapters()).map(|ip| ip.to_string())),
            "sys.network" => json!(
                sysinfo::adapters()
                    .iter()
                    .map(|a| json!({
                        "up": a.up, "gateway": a.gateway, "physical": a.physical,
                        "addresses": a.addresses.iter().map(|ip| ip.to_string()).collect::<Vec<_>>(),
                        "bytesReceived": a.received, "bytesSent": a.sent,
                    }))
                    .collect::<Vec<_>>()
            ),
            _ => sysinfo::battery().map_or(Value::Null, |(percent, plugged)| {
                json!({ "percent": percent, "plugged": plugged })
            }),
        }
    }

    /// `pf.run`: only with 允许插件使用 Windows 底层功能 on, a program the manifest names (the
    /// plugin host checked that), at most 30 s and 1 MB of output. A batch file goes through
    /// Rust's `Command`, which quotes each argument for cmd.exe or refuses one it cannot (so no
    /// argument becomes a command of its own); a PowerShell script through System32's
    /// powershell.exe with RemoteSigned. Never a program marked as coming from the internet, nor
    /// one inside a folder the plugin may write (a folder picked in any of its fences, its data
    /// folder): it could have written the program there itself.
    fn run(&self, fence: FenceId, args: &Value) -> Result<Value, String> {
        use std::io::Read;
        use std::os::windows::process::CommandExt;
        let on = self.on_ui(|app| Ok(app.state.config.settings.tools.allow_system))?;
        let program = args[0].as_str().unwrap_or_default();
        if !on {
            tracing::info!(%fence, program, "pf.run refused: the system switch is off");
            return Err(
                "pf.run needs 允许插件使用 Windows 底层功能 (设置 › 小工具), which is off".into(),
            );
        }
        let path = if Path::new(program).is_absolute() {
            PathBuf::from(program)
        } else {
            let system = std::env::var_os("SystemRoot")
                .map(PathBuf::from)
                .unwrap_or_default();
            let named = system.join("System32").join(program);
            if named.extension().is_some() {
                named
            } else {
                named.with_extension("exe")
            }
        };
        if !path.is_file() || program.contains(['/', '\\']) && !Path::new(program).is_absolute() {
            return Err(format!("{program}: no such program"));
        }
        let zone = std::fs::read_to_string(format!("{}:Zone.Identifier", path.display()));
        if let Some(unread) = marked_or_unread(zone) {
            match unread.is_empty() {
                true => {
                    tracing::info!(%fence, program, "pf.run refused: the program carries the Mark of the Web");
                }
                false => {
                    tracing::info!(%fence, program, error = %unread, "pf.run refused: the program carries the Mark of the Web (its Zone.Identifier is there and could not be read)");
                }
            }
            return Err(format!(
                "{program} came from the internet (it carries the Mark of the Web): pf.run does not run it"
            ));
        }
        let mut writable = self.on_ui(move |app| Ok(app.plugin_folders_of_plugin(fence)))?;
        writable.push(self.data_dir(fence)?.to_string_lossy().into_owned());
        let writable: Vec<PathBuf> = writable.into_iter().map(PathBuf::from).collect();
        if in_real_folder(&path, &writable) {
            tracing::info!(%fence, program, "pf.run refused: the program is in a folder the plugin may write");
            return Err(format!(
                "{program} is in a folder the plugin may write: pf.run does not run it"
            ));
        }
        let list: Vec<String> = (args[1].as_array().into_iter().flatten())
            .map(text_of)
            .collect();
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        tracing::info!(%fence, program, args = list.len(), "pf.run: starting");
        let mut child = program_command(&path)
            .args(&list)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(io)?;
        // What the program starts goes with it: the job ends them all when the program ends
        // or runs too long, which closes the pipes, so the readers below finish too.
        let Some(job) = pecofence_platform::job::KillOnCloseJob::new().filter(|j| j.assign(&child))
        else {
            let _ = child.kill();
            tracing::warn!(%fence, program, "pf.run: no job object, the program was ended");
            return Err(format!("{program} could not be run (no job object)"));
        };
        let begun = Instant::now();
        // Both pipes are read to the end (a full pipe would stall the program); 1 MB is kept.
        let drain = |pipe: Option<Box<dyn Read + Send>>| {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let (mut kept, mut chunk) = (Vec::new(), [0u8; 16 * 1024]);
                if let Some(mut pipe) = pipe {
                    while let Ok(n @ 1..) = pipe.read(&mut chunk) {
                        let room = RUN_OUTPUT.saturating_sub(kept.len());
                        kept.extend_from_slice(&chunk[..n.min(room)]);
                    }
                }
                let _ = tx.send(kept);
            });
            rx
        };
        let out = drain(
            child
                .stdout
                .take()
                .map(|p| Box::new(p) as Box<dyn Read + Send>),
        );
        let err = drain(
            child
                .stderr
                .take()
                .map(|p| Box::new(p) as Box<dyn Read + Send>),
        );
        let code = loop {
            if let Some(status) = child.try_wait().map_err(io)? {
                break status.code();
            }
            if begun.elapsed() > RUN_TIME {
                job.terminate();
                let _ = child.wait();
                tracing::info!(%fence, program, "pf.run: the program ran 30 s and was ended with what it started");
                return Err(format!("{program} ran longer than 30 s and was ended"));
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let left = job.has_processes();
        drop(job);
        let wait = Duration::from_secs(1);
        let mut bytes = out.recv_timeout(wait).unwrap_or_default();
        bytes.extend(err.recv_timeout(wait).unwrap_or_default());
        bytes.truncate(RUN_OUTPUT);
        let output = match std::str::from_utf8(&bytes) {
            Ok(s) => s.to_string(),
            Err(_) => pecofence_platform::wide::from_ansi(&bytes),
        };
        tracing::info!(%fence, program, ?code, ms = begun.elapsed().as_millis(), bytes = bytes.len(), left, "pf.run: the program ended (left: what it started was still running and was ended)");
        Ok(json!({ "code": code, "output": output }))
    }

    /// The programs running and the one in front, read again when the last read is 5 s old or
    /// (`fresh`: the 5 s reads of the `apps` event) at once; what `pf.apps` answers is that read.
    pub(super) fn programs(&self, fresh: bool) -> Programs {
        let Ok(mut last) = self.programs.lock() else {
            return Programs::default();
        };
        match &*last {
            Some((at, p)) if !fresh && at.elapsed() < std::time::Duration::from_secs(5) => {
                p.clone()
            }
            _ => {
                let running = pecofence_platform::process::running_programs();
                let p = Programs(Arc::new(running), front_program());
                tracing::debug!(
                    programs = p.0.len(),
                    fresh,
                    "plugins: the running programs read (kept 5 s)"
                );
                *last = Some((std::time::Instant::now(), p.clone()));
                p
            }
        }
    }

    /// File `args[0]` of drop `args[2]` (the plugin host adds the last drop's number):
    /// `drop.read` gives its bytes in base64 and `drop.text` its text, each up to 1 MB;
    /// `drop.save` copies it into the data folder as `args[1]` (up to 20 MB), so that a larger
    /// file never goes through the plugin's memory. The file is opened once and read up to one
    /// byte past the limit: one that grows meanwhile is refused all the same.
    fn dropped(&self, fence: FenceId, name: &str, args: &Value) -> Result<Value, String> {
        use std::io::Read;
        let (i, drop) = (args[0].as_u64().unwrap_or(u64::MAX), args[2].as_u64());
        let path = self.on_ui(move |app| app.dropped_file(fence, drop, i as usize))?;
        let limit = if name == "drop.save" {
            MAX_FILE
        } else {
            MAX_DROP_READ
        };
        let mut bytes = Vec::new();
        let file = std::fs::File::open(&path).map_err(io)?;
        file.take(limit + 1).read_to_end(&mut bytes).map_err(io)?;
        let size = bytes.len() as u64;
        if size > limit {
            tracing::info!(%fence, name, limit, "plugin: a dropped file refused, too large");
            return Err(format!(
                "{name}: the file has more than {limit} bytes (pf.drop.save copies up to 20 MB into the data folder)"
            ));
        }
        tracing::info!(%fence, name, size, "plugin: a dropped file read");
        match name {
            "drop.text" => drop_text(bytes).map(Value::from),
            "drop.read" => Ok(base64(&bytes).into()),
            _ => {
                let file = self
                    .data_dir(fence)?
                    .join(args[1].as_str().unwrap_or_default());
                let size = bytes.len() as u64;
                self.write_data(fence, &file, size, |dir| {
                    replace_file(dir, &file, &bytes, false)
                })?;
                Ok(Value::Null)
            }
        }
    }

    /// `pf.media.current()`: what plays, or null. Its cover goes into the plugin's data folder
    /// (`media-cover-<hash>.png` or `.jpg`, the one before deleted) for the view to show; `app`
    /// only when it is one of the plugin's `apps`.
    fn media_current(&self, fence: FenceId) -> Result<Value, String> {
        let m = self.manifest(fence).ok_or("the plugin does not run")?;
        let Some(p) = self.media.now.lock().ok().and_then(|n| n.clone()) else {
            return Ok(Value::Null);
        };
        // A cover that cannot be saved is none; the rest still comes.
        let cover = (p.cover.as_ref()).and_then(|(hash, bytes)| {
            let saved = self.save_cover(fence, *hash, bytes);
            if let Err(e) = &saved {
                tracing::info!(%fence, error = e, "plugin: the media cover not saved, given as null");
            }
            saved.ok()
        });
        // The session names its app by its AppUserModelID: `Spotify.exe`, `MSEdge` (msedge.exe),
        // `Chrome`; a Store app's (`Microsoft.ZuneMusic_…!…`) is no program name.
        let apps = &m.permissions.apps;
        let named = |a: &&String| {
            let stem = a.get(..a.len().saturating_sub(4)).unwrap_or_default();
            a.eq_ignore_ascii_case(&p.app) || stem.eq_ignore_ascii_case(&p.app)
        };
        let app = apps.iter().find(named);
        tracing::debug!(%fence, listed = app.is_some(), "plugin: what plays, its app named only when listed in apps");
        Ok(json!({
            "app": app, "title": p.title, "artist": p.artist, "album": p.album,
            "playing": p.playing, "position": p.position, "duration": p.duration, "cover": cover,
        }))
    }

    /// `pf.http.save`: `bytes`, a picture a server sent, become the data file `name` (replaced
    /// whole). Only a PNG, JPEG, GIF or WebP is kept: anything else is refused, so the call
    /// cannot store other files, and the picture's decoder meets nothing it was not made for.
    fn save_picture(&self, fence: FenceId, name: &str, bytes: &[u8]) -> Result<(), String> {
        if !is_picture(bytes) {
            tracing::info!(%fence, file = name, bytes = bytes.len(), "plugin: a downloaded file refused, not a PNG, JPEG, GIF or WebP picture");
            return Err("pf.http.save: the answer is not a PNG, JPEG, GIF or WebP picture".into());
        }
        let file = self.data_dir(fence)?.join(name);
        self.write_data(fence, &file, bytes.len() as u64, |dir| {
            replace_file(dir, &file, bytes, false)
        })?;
        tracing::info!(%fence, file = name, bytes = bytes.len(), "plugin: a picture saved into its data folder");
        Ok(())
    }

    fn save_cover(&self, fence: FenceId, hash: u64, bytes: &[u8]) -> Result<String, String> {
        let kind = if bytes.starts_with(b"\x89PNG") {
            "png"
        } else {
            "jpg"
        };
        let name = format!("media-cover-{hash:016x}.{kind}");
        let dir = self.data_dir(fence)?;
        let file = dir.join(&name);
        if file.exists() {
            return Ok(name);
        }
        self.write_data(fence, &file, bytes.len() as u64, |dir| {
            let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
            for old in
                entries.filter(|e| e.file_name().to_string_lossy().starts_with("media-cover-"))
            {
                let _ = std::fs::remove_file(old.path());
            }
            replace_file(dir, &file, bytes, false)
        })?;
        tracing::debug!(%fence, bytes = bytes.len(), kind, "plugin: the media cover put into its data folder");
        Ok(name)
    }

    /// A `lan` request goes only to a host the user typed in a `device` setting of this fence.
    fn typed_device(&self, fence: FenceId, url: &str) -> Result<(), String> {
        let typed = self.on_ui(move |app| Ok(app.plugin_devices(fence)))?;
        tracing::info!(%fence, "plugin lan request: its host against the device addresses typed");
        device_typed(url, &typed)
    }

    /// The folders the user picked for fence `fence`'s plugin.
    fn picked(&self, fence: FenceId) -> Result<Vec<PathBuf>, String> {
        let picked = self.on_ui(move |app| Ok(app.plugin_folders(fence)))?;
        Ok(picked.into_iter().map(PathBuf::from).collect())
    }

    /// `pf.folder.list` / `read`: inside a folder the user picked for this fence, read only.
    /// `list` answers `{items, cut}`: at most [`MAX_LIST`] entries (`cut` when the folder has
    /// more), as many small objects fill the plugin's memory long before 2 MB of JSON.
    fn folder(&self, fence: FenceId, name: &str, args: &Value) -> Result<Value, String> {
        let asked = args[0].as_str().unwrap_or_default();
        let path = inside(asked, &self.picked(fence)?).map_err(|why| {
            tracing::info!(%fence, name, why, "plugin folder call refused");
            format!("{name}: {why}")
        })?;
        if name == "folder.url" {
            // For a web page's `pf.folder.url`: the file's real path and the type it is served
            // as (`App::web_call` makes the address); only a file of a kind a page may play,
            // see, or read as lyrics, never a program, a script or a page.
            let meta = std::fs::metadata(&path).map_err(io)?;
            let kind = pecofence_core::web_files::type_of_path(&path)
                .filter(|_| meta.is_file())
                .ok_or_else(|| {
                    format!("{asked} is not a sound, video, picture, lyrics or subtitles file")
                })?;
            tracing::debug!(%fence, kind, "plugin asked for the address of a picked folder's file");
            return Ok(json!({ "path": path.to_string_lossy(), "type": kind }));
        }
        if name == "folder.read" {
            let size = std::fs::metadata(&path).map_err(io)?.len();
            if size > MAX_FILE {
                return Err(format!("{asked} is larger than 20 MB"));
            }
            return Ok(String::from_utf8_lossy(&std::fs::read(&path).map_err(io)?).into());
        }
        let entries = std::fs::read_dir(&path).map_err(io)?.flatten();
        let mut list: Vec<Value> = entries
            .filter_map(|e| {
                let meta = e.metadata().ok()?;
                let modified = meta
                    .modified()
                    .ok()?
                    .duration_since(std::time::UNIX_EPOCH)
                    .ok()?;
                Some(json!({
                    "name": e.file_name().to_string_lossy(),
                    "path": Path::new(asked).join(e.file_name()).to_string_lossy(),
                    "folder": meta.is_dir(),
                    "size": meta.len(),
                    "modified": modified.as_millis() as u64,
                }))
            })
            .take(MAX_LIST + 1)
            .collect();
        let cut = list.len() > MAX_LIST;
        list.truncate(MAX_LIST);
        tracing::debug!(%fence, items = list.len(), cut, "plugin listed a picked folder");
        Ok(json!({ "items": list, "cut": cut }))
    }

    /// `pf.folder.write` / `mkdir` / `trash` (`folders: "readwrite"`): inside a folder the user
    /// picked for this fence, and every call checked (plan v6 change 5) first by the path's text,
    /// then by its real path (links resolved; a new file's parent). `write` takes a data file of
    /// up to 20 MB, written to a temporary file and renamed over it; `trash` moves a data file
    /// or an empty folder below the picked one to the Recycle Bin (never a link or junction,
    /// never a folder with something in it, which could hold a place no plugin may touch), and
    /// never deletes for good.
    fn folder_change(&self, fence: FenceId, name: &str, args: &Value) -> Result<Value, String> {
        let asked = args[0].as_str().unwrap_or_default();
        let refuse = |why: &str| {
            tracing::info!(%fence, name, why, "plugin folder change refused");
            format!("{name}: {why}")
        };
        if let Some(why) = folder_write::name_refusal(asked) {
            return Err(refuse(why));
        }
        let picked = self.picked(fence)?;
        let real = inside(asked, &picked).map_err(|why| refuse(&why))?;
        let forbidden = forbidden_places(&self.data);
        if let Some(why) = folder_write::place_refusal(&real.to_string_lossy(), &forbidden) {
            return Err(refuse(&why));
        }
        // `folders: "any"` (interface 3) writes and moves any kind of file; `readwrite` data files.
        let any = self
            .manifest(fence)
            .is_some_and(|m| m.permissions.folders.any_kind());
        match name {
            "folder.write" | "folder.writeBytes" => {
                let file_name = real.file_name().unwrap_or_default().to_string_lossy();
                let data = folder_write::is_data_file(&file_name);
                if !data && !any {
                    let kinds = folder_write::DATA_TYPES.join(" ");
                    return Err(refuse(&format!(
                        "only these kinds of files: {kinds} (permissions.folders any writes any kind)"
                    )));
                }
                let bytes = if name == "folder.write" {
                    text_of(&args[1]).into_bytes()
                } else {
                    let text = args[1].as_str().unwrap_or_default();
                    folder_write::decode_base64(text).ok_or_else(|| refuse("not base64"))?
                };
                if bytes.len() as u64 > MAX_FILE {
                    return Err(refuse("the file is larger than 20 MB"));
                }
                let dir = real.parent().ok_or("folder.write: no folder")?;
                // A file that is no data file goes out marked as coming from the internet.
                replace_file(dir, &real, &bytes, !data)?;
                tracing::info!(%fence, bytes = bytes.len(), marked = !data, "plugin wrote a file into a picked folder");
                Ok(Value::Null)
            }
            "folder.mkdir" => match std::fs::create_dir(&real) {
                Err(e) if !(e.kind() == std::io::ErrorKind::AlreadyExists && real.is_dir()) => {
                    Err(io(e))
                }
                _ => {
                    tracing::info!(%fence, "plugin made a folder in a picked folder");
                    Ok(Value::Null)
                }
            },
            _ => {
                let mut roots = picked.iter().filter_map(|f| std::fs::canonicalize(f).ok());
                if roots.any(|r| r == real) {
                    return Err(refuse("the picked folder itself stays"));
                }
                // Itself, not what a link or junction points to (which the real path is).
                let own = std::fs::symlink_metadata(asked).map_err(|e| format!("{asked}: {e}"))?;
                if own.file_type().is_symlink() {
                    return Err(refuse("a link or junction"));
                }
                if real.is_dir() {
                    let mut entries = std::fs::read_dir(&real).map_err(io)?;
                    if entries.next().is_some() {
                        return Err(refuse("only an empty folder goes to the Recycle Bin"));
                    }
                } else if !any && !folder_write::is_data_file(&real.to_string_lossy()) {
                    let kinds = folder_write::DATA_TYPES.join(" ");
                    return Err(refuse(&format!("only these kinds of files: {kinds}")));
                }
                // The shell takes no `\\?\` path.
                let text = real.to_string_lossy();
                let plain = match text.strip_prefix(r"\\?\UNC\") {
                    Some(unc) => format!(r"\\{unc}"),
                    None => text.strip_prefix(r"\\?\").unwrap_or(&text).to_string(),
                };
                let _com = pecofence_platform::com::OleGuard::init();
                let moved = pecofence_platform::shell::recycle_quietly(Path::new(&plain));
                if let Err(e) = moved {
                    tracing::info!(%fence, error = %e, "plugin: a file or folder of a picked folder not moved to the Recycle Bin");
                    return Err(format!("{name}: {asked}: {}", e.message()));
                }
                tracing::info!(%fence, "plugin moved a file or folder of a picked folder to the Recycle Bin");
                Ok(json!(true))
            }
        }
    }
}

/// The folders no plugin writes in (plan v6 change 5), as real paths: Windows, the program
/// folders, ProgramData, AppData, PecoFence's own folders (the configuration's beside `data`,
/// the program's), and the home folder and the folder of homes themselves; and this computer's
/// names and addresses ([`own_names`]), whose shares lead to all of them.
pub(super) fn forbidden_places(data: &Path) -> folder_write::Forbidden {
    let real = |p: &Path| {
        let p = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        p.to_string_lossy().into_owned()
    };
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let home = env("USERPROFILE");
    let mut below = Vec::new();
    for (k, what) in [
        ("SystemRoot", "Windows"),
        ("ProgramFiles", "a program folder"),
        ("ProgramFiles(x86)", "a program folder"),
        ("ProgramW6432", "a program folder"),
        ("ProgramData", "ProgramData"),
        ("APPDATA", "AppData"),
        ("LOCALAPPDATA", "AppData"),
    ] {
        below.extend(env(k).map(|p| (real(&p), what)));
    }
    below.extend(home.as_ref().map(|h| (real(&h.join("AppData")), "AppData")));
    let exe = std::env::current_exe().ok();
    for own in [data.parent(), exe.as_deref().and_then(Path::parent)] {
        below.extend(own.map(|p| (real(p), "PecoFence's own folder")));
    }
    let mut itself = Vec::new();
    if let Some(h) = &home {
        itself.push((real(h), "the home folder"));
        itself.extend(h.parent().map(|p| (real(p), "the folder of homes")));
    }
    let this_computer = own_names();
    folder_write::Forbidden {
        below,
        itself,
        this_computer,
    }
}

/// This computer's names and addresses in lowercase: `localhost`, its name and the addresses
/// its name resolves to (Windows answers that itself, no network is asked).
fn own_names() -> Vec<String> {
    use std::net::ToSocketAddrs;
    let mut names = vec!["localhost".to_string()];
    if let Ok(name) = std::env::var("COMPUTERNAME") {
        let found = (name.as_str(), 0).to_socket_addrs().into_iter().flatten();
        names.extend(found.map(|a| a.ip().to_string()));
        names.push(name.to_lowercase());
    }
    names
}

/// For a folder picked to write in: whether `path` is a share whose server resolves to this
/// computer (a loopback address or one of [`own_names`]), whatever name it goes by. Asks the
/// network, which the folder dialog just reached.
pub(super) fn share_of_this_computer(path: &str) -> bool {
    use std::net::ToSocketAddrs;
    let Some((root, _)) = folder_write::split(path) else {
        return false;
    };
    let Some(server) = root.strip_prefix(r"\\").and_then(|r| r.split('\\').next()) else {
        return false;
    };
    let own = own_names();
    let found = (server, 445).to_socket_addrs().into_iter().flatten();
    let here = found
        .map(|a| a.ip().to_string())
        .any(|ip| folder_write::this_computer(&ip, &own));
    tracing::info!(
        server,
        here,
        "plugin folder to write in: a share, is it this computer"
    );
    here
}

/// The real path of `path`: itself with its links resolved, or for one that does not exist yet
/// its parent's real path with its name.
fn real_path(path: &Path) -> std::io::Result<PathBuf> {
    match std::fs::canonicalize(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
                return Err(e);
            };
            Ok(std::fs::canonicalize(parent)?.join(name))
        }
        real => real,
    }
}

/// The folder of `folders` that `asked` is inside by its text alone (a full path, no `..`, any
/// letter case): nothing on disk (or on the network) is touched.
pub(super) fn inside_by_text(asked: &str, folders: &[PathBuf]) -> Result<PathBuf, String> {
    let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let path = Path::new(asked);
    let up = path
        .components()
        .any(|c| c == std::path::Component::ParentDir);
    let outside = || format!("{asked} is not inside a folder the user picked");
    let found = folders.iter().find(|f| lower(path).starts_with(lower(f)));
    match found {
        Some(f) if path.is_absolute() && !up => Ok(f.clone()),
        _ => Err(outside()),
    }
}

/// `asked`, resolved ([`real_path`]), when it is inside one of `folders`: first by its text
/// ([`inside_by_text`]), then as Windows resolves both, so no link leads out.
pub(super) fn inside(asked: &str, folders: &[PathBuf]) -> Result<PathBuf, String> {
    inside_by_text(asked, folders)?;
    let outside = || format!("{asked} is not inside a folder the user picked");
    let path = real_path(Path::new(asked)).map_err(|e| format!("{asked}: {e}"))?;
    let mut resolved = folders.iter().filter_map(|f| std::fs::canonicalize(f).ok());
    resolved
        .any(|f| path.starts_with(f))
        .then_some(path)
        .ok_or_else(outside)
}

/// Whether the host of `url` (as the request check reads it) is one of the device addresses
/// `typed` (any letter case).
fn device_typed(url: &str, typed: &[String]) -> Result<(), String> {
    let host = pecofence_plugin_host::url_host(url).unwrap_or_default();
    let found = !host.is_empty() && typed.iter().any(|d| d.eq_ignore_ascii_case(&host));
    tracing::info!(
        host,
        devices = typed.len(),
        found,
        "plugin lan request: the host against the device addresses typed"
    );
    if found {
        Ok(())
    } else {
        Err(format!(
            "{host} is not the address of a device typed in this fence's settings: refused"
        ))
    }
}

/// The program of the window in front (`spotify.exe`, in lowercase).
pub(super) fn front_program() -> Option<String> {
    use pecofence_platform::desktop;
    let pid = desktop::window_pid(desktop::foreground_window());
    let path = pecofence_platform::process::image_path(pid)?;
    Some(path.file_name()?.to_string_lossy().to_lowercase())
}

/// Whether `bytes` start as a PNG, JPEG, GIF or WebP file.
fn is_picture(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(&[0xFF, 0xD8, 0xFF])
        || bytes.starts_with(b"GIF87a")
        || bytes.starts_with(b"GIF89a")
        || (bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
}

/// Standard base64 with padding.
fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for k in 0..4 {
            let c = ABC[(n >> (18 - 6 * k)) as usize & 63] as char;
            out.push(if k <= chunk.len() { c } else { '=' });
        }
    }
    out
}

/// The most entries `pf.folder.list` answers with.
const MAX_LIST: usize = 2_000;

/// Whether `program` lies inside one of `folders` as Windows resolves both (links, junctions and
/// short 8.3 names): what `pf.run` refuses. No text step first, which another spelling of the
/// same place would get past; a folder that cannot be resolved (gone) holds nothing.
fn in_real_folder(program: &Path, folders: &[PathBuf]) -> bool {
    let Ok(real) = std::fs::canonicalize(program) else {
        return false;
    };
    let roots = folders.iter().filter_map(|f| std::fs::canonicalize(f).ok());
    roots.into_iter().any(|root| real.starts_with(root))
}

/// How `pf.run` starts `path`: a PowerShell script through System32's powershell.exe
/// (RemoteSigned: a script from the internet runs only when signed), anything else itself. For
/// a `.bat` or `.cmd`, Rust's `Command` goes through cmd.exe and quotes each argument so that
/// cmd reads it as text (`&calc` stays an argument), or refuses one it cannot quote.
fn program_command(path: &Path) -> std::process::Command {
    let script = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("ps1"));
    if !script {
        return std::process::Command::new(path);
    }
    let system = std::env::var_os("SystemRoot").map(PathBuf::from);
    let shell = system
        .unwrap_or_default()
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let mut c = std::process::Command::new(shell);
    c.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "RemoteSigned",
        "-File",
    ])
    .arg(path);
    c
}

/// The number in the name of the next temporary file of [`replace_file`].
static TEMP_NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

/// What `pf.run` makes of a program's `Zone.Identifier` stream as it was `read` (its text, or
/// the error of reading it): Some when the program counts as marked as coming from the
/// internet, with the error's text when that is why ("" for a stream that was read). No
/// stream, no file and a drive that keeps no streams are no mark. A stream of zone 3 or 4 is
/// one, and so is a stream that is there and cannot be read (another program holds it open,
/// its bytes are no text): a mark that cannot be seen is not taken for none.
fn marked_or_unread(read: std::io::Result<String>) -> Option<String> {
    /// `ERROR_INVALID_NAME`: what a drive without streams (FAT, exFAT) answers to `file:stream`.
    const INVALID_NAME: i32 = 123;
    match read {
        Ok(text) => folder_write::marked_from_web(&text).then(String::new),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) if e.raw_os_error() == Some(INVALID_NAME) => None,
        Err(e) => Some(e.to_string()),
    }
}

/// Writes `bytes` to `file` whole: into a temporary file in `dir` first, then renamed over it,
/// so a failed write (a full disk) leaves the file as it was. The temporary file is always a
/// new one (another name while one is there): a file or a hard link someone put at that name
/// beforehand is never opened, so nothing it leads to is written. With `mark` the temporary
/// file gets the Mark of the Web before the rename (which keeps it); on a drive that cannot
/// keep one (FAT, exFAT, some network drives) nothing is written.
fn replace_file(dir: &Path, file: &Path, bytes: &[u8], mark: bool) -> Result<(), String> {
    replace_checked(dir, file, bytes, mark, |_| Ok(()))
}

fn replace_checked(
    dir: &Path,
    file: &Path,
    bytes: &[u8],
    mark: bool,
    check: impl FnOnce(&Path) -> std::io::Result<()>,
) -> Result<(), String> {
    use std::io::Write;
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let mut made = None;
    for _ in 0..100 {
        let n = TEMP_NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let temp = dir.join(format!(".{name}.{n}.tmp"));
        let new = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp);
        match new {
            Ok(handle) => {
                made = Some((temp, handle));
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(io(e)),
        }
    }
    let (temp, mut handle) = made.ok_or("no free name for a temporary file")?;
    let written = handle.write_all(bytes).and_then(|_| handle.flush());
    drop(handle);
    let stream = mark.then(|| format!("{}:Zone.Identifier", temp.display()));
    let written = written
        .and_then(|_| check(&temp))
        .and_then(|_| stream.map_or(Ok(()), |s| std::fs::write(s, folder_write::MARK_OF_THE_WEB)))
        .and_then(|_| std::fs::rename(&temp, file));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&temp);
        tracing::info!(file = %file.display(), error = %e, "plugin data not written, the old file stays");
        return Err(io(e));
    }
    Ok(())
}

impl pecofence_plugin_host::Host for AppHost {
    fn thread_time(&self) -> Option<Duration> {
        pecofence_platform::process::thread_run_time()
    }

    fn call(&self, fence: FenceId, name: &str, args: Value) -> Result<Value, String> {
        let arg = |i: usize| args[i].as_str().unwrap_or_default().to_string();
        match name {
            "http.get" | "http.post" | "http.save" => {
                let options = &args[1];
                // `pf.http.save`: a 200 answer goes into the data file named, never into the
                // plugin's memory, and the plugin gets the status and headers with no body.
                let save = options["save"].as_str().filter(|_| name == "http.save");
                let mut agent = String::new();
                let mut lines = String::new();
                for (k, v) in options["headers"].as_object().into_iter().flatten() {
                    let v = v.as_str().unwrap_or_default();
                    if k.eq_ignore_ascii_case("user-agent") {
                        agent = v.to_string();
                    } else if !k.contains(['\r', '\n', ':']) && !v.contains(['\r', '\n']) {
                        lines.push_str(&format!("{k}: {v}\r\n"));
                    }
                }
                let body = options["body"]
                    .as_str()
                    .map(str::as_bytes)
                    .unwrap_or_default();
                let verb = if name == "http.post" { "POST" } else { "GET" };
                let url = arg(0);
                let begun = Instant::now();
                let max = if save.is_some() {
                    MAX_PICTURE
                } else {
                    pecofence_plugin_host::MAX_ANSWER
                };
                let local = options["local"].as_str();
                // A `local.lan` port goes only to the device the user typed; a host `network`
                // declared (interface 3) was shown before install and goes by the lan rules.
                if local == Some("lan") && options["declared"] != json!(true) {
                    self.typed_device(fence, &url)?;
                }
                let (status, head, bytes) = match local {
                    None => pecofence_platform::http::fetch(
                        verb,
                        &url,
                        &agent,
                        lines.trim_end(),
                        body,
                        max,
                    ),
                    Some(class) => {
                        let lan = class == "lan";
                        pecofence_platform::http::fetch_local(
                            verb,
                            &url,
                            &agent,
                            lines.trim_end(),
                            body,
                            max,
                            lan,
                        )
                    }
                }?;
                tracing::info!(%fence, host = pecofence_plugin_host::url_host(&url), local, status, bytes = bytes.len(), ms = begun.elapsed().as_millis(), "plugin request answered");
                let headers: serde_json::Map<String, Value> = (head.lines().skip(1))
                    .filter_map(|l| l.split_once(':'))
                    .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().into()))
                    .collect();
                if let Some(save) = save {
                    if status == 200 {
                        self.save_picture(fence, save, &bytes)?;
                    }
                    return Ok(json!({ "status": status, "headers": headers, "body": "" }));
                }
                let body = String::from_utf8_lossy(&bytes);
                Ok(json!({ "status": status, "headers": headers, "body": body }))
            }
            "data.reveal" | "folder.reveal" | "image.read" | "image.start" | "action.open"
            | "action.save" | "transfer.next" | "transfer.append" | "transfer.abort"
            | "transfer.finish" => self.plugin_file(fence, name, &args),
            n if n.starts_with("data.") => self.data(fence, name, &args),
            n if n.starts_with("drop.") => self.dropped(fence, name, &args),
            n if n.starts_with("clipboard.") => self.clipboard(fence, name, &args),
            n if n.starts_with("sys.") => Ok(self.sys(name)),
            "run" => self.run(fence, &args),
            "folder.pick" => self.on_ui(move |app| Ok(app.pick_plugin_folder(fence))),
            "folder.pickFile" => {
                let kinds = pecofence_core::web_files::pick_kinds(&args[0]).unwrap_or_default();
                self.on_ui(move |app| Ok(app.pick_plugin_file(fence, &kinds)))
            }
            "folder.list" | "folder.read" | "folder.url" => self.folder(fence, name, &args),
            "folder.write" | "folder.writeBytes" | "folder.mkdir" | "folder.trash" => {
                self.folder_change(fence, name, &args)
            }
            // Windows is asked on this thread, the call's own: `ShellExecuteEx` comes back only
            // once the program has started or a box of Windows is answered, and on the UI thread
            // no fence did anything until then. The UI thread only says which item it is.
            "launch.open" => {
                let id = arg(0);
                // With the owner of what Windows shows for it, made on the UI thread
                // (`open_owner`: the UAC prompt of an item that asks for administrator rights).
                let (path, owner) = self.on_ui(move |app| {
                    let at = (app.window_for(fence)).map_or(app.control.hwnd(), |w| w.hwnd());
                    Ok((
                        app.launch_path(fence, &id)?,
                        super::items::open_owner(at, None),
                    ))
                })?;
                let _under_way = super::items::OpenUnderWay::new();
                let _sta = pecofence_platform::com::OleGuard::init();
                let _loads = pecofence_platform::shell_menu::LoadWatch::new("Launch");
                let began = Instant::now();
                let opened =
                    pecofence_platform::shell::shell_execute(&path, None, Some(owner.hwnd()));
                tracing::info!(%fence, id = arg(0), ok = opened.is_ok(), kind = pecofence_platform::shell::log_ext(&path), ms = began.elapsed().as_millis() as u64, "launcher item opened");
                opened.map(|_| Value::Null).map_err(|e| e.to_string())
            }
            n if n.starts_with("launch.") => {
                let name = name.to_string();
                self.on_ui(move |app| app.launch_call(fence, &name, &args))
            }
            "open" | "openSystem" => {
                let target = if name == "open" {
                    arg(0)
                } else {
                    "taskmgr.exe".into()
                };
                // The owner of what Windows shows for it, at the plugin's fence (`open_owner`).
                let owner = self.on_ui(move |app| {
                    Ok(app
                        .window_for(fence)
                        .map(|w| super::items::open_owner(w.hwnd(), None)))
                })?;
                let owner = owner.as_ref().map(|o| o.hwnd());
                let _under_way = super::items::OpenUnderWay::new();
                let _sta = pecofence_platform::com::OleGuard::init();
                let began = Instant::now();
                let opened =
                    pecofence_platform::shell::shell_execute(Path::new(&target), None, owner);
                tracing::info!(%fence, ok = opened.is_ok(), ms = began.elapsed().as_millis() as u64, "plugin opened a page or Task Manager");
                opened.map(|_| Value::Null).map_err(|e| e.to_string())
            }
            "media.current" => self.media_current(fence),
            "media.control" => Ok(json!(self.media.control(&arg(0), self.control)?)),
            "apps.running" => {
                let m = self.manifest(fence).ok_or("the plugin does not run")?;
                let running = self.programs(false).0;
                let apps =
                    (m.permissions.apps.iter()).filter(|a| running.contains(&a.to_lowercase()));
                Ok(json!(apps.collect::<Vec<_>>()))
            }
            // The program of `apps` in front, as the manifest names it, or null.
            "apps.front" => {
                let m = self.manifest(fence).ok_or("the plugin does not run")?;
                let front = self.programs(false).1;
                let app = (m.permissions.apps.iter()).find(|a| front == Some(a.to_lowercase()));
                Ok(json!(app))
            }
            // Null while the fence is hidden (`background` or not): asked of the UI thread, which
            // knows what shows.
            "pointer" | "focus" | "caret" => {
                let shows = self.on_ui(move |app| Ok(app.plugin_fence_shows(fence)))?;
                Ok(match name {
                    _ if !shows => Value::Null,
                    "pointer" => pointer_json(),
                    "focus" => rect_json(self.focus_seen().0),
                    _ => rect_json(self.focus_seen().1),
                })
            }
            "notify" => {
                let (title, body, sound) =
                    (arg(0), arg(1), args[2]["sound"].as_bool() == Some(true));
                self.on_ui(move |app| {
                    app.plugin_notify(fence, &title, &body, sound);
                    Ok(Value::Null)
                })
            }
            _ => Err(format!("{name}: no such pf function")),
        }
    }

    fn wants_notes(&self) -> bool {
        false
    }

    fn log(&self, fence: FenceId, level: &str, text: &str) {
        let file = (self.logs.lock().ok()).and_then(|logs| logs.get(&fence).cloned());
        if let Some(file) = file {
            dev_log(&file, level, text);
        }
    }
}

/// `pf.drop.text`: a dropped file's text. A file with a NUL or that is not UTF-8 is refused (a
/// lossy string of a binary file grows about six times in JSON, past the plugin's memory).
fn drop_text(bytes: Vec<u8>) -> Result<String, String> {
    match String::from_utf8(bytes) {
        Ok(text) if !text.contains('\0') => Ok(text),
        _ => Err("drop.text: not a text file; use pf.drop.read".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pecofence_plugin_host::Host;

    /// A local plugin's log file: a line an entry, a text of several lines indented under its
    /// first, and a full file keeps its newer half from the start of a line.
    #[test]
    fn a_local_plugins_log_keeps_its_newer_half_when_it_is_full() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let file = dir.join("logs").join("p.log");
        let long = "x".repeat(1000);
        for i in 0..400 {
            dev_log(&file, "log", &format!("line {i} {long}"));
        }
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.len() as u64 <= MAX_LOG + 2000, "{}", text.len());
        assert!(text.contains("line 399 ") && !text.contains("line 0 "));
        let first = text.lines().next().unwrap();
        assert!(
            first.contains(" log line ") && first.ends_with('x'),
            "{first}"
        );
        dev_log(&file, "error", "a\nb");
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(
            text.ends_with(" error a\r\n    b\r\n"),
            "{:?}",
            &text[text.len() - 40..]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn gpu_counters_that_did_not_open_are_tried_again_a_minute_later() {
        let failed = Instant::now();
        // Never tried: the first call opens them. Open: nothing to open.
        assert!(opens_gpu_counters(false, None, failed));
        assert!(!opens_gpu_counters(true, None, failed));
        // A failed try (the counters not ready right after sign-in): the calls of the next
        // minute, one every 2 s, leave them alone; then one tries again.
        assert!(!opens_gpu_counters(
            false,
            Some(failed),
            failed + Duration::from_secs(2)
        ));
        assert!(!opens_gpu_counters(
            false,
            Some(failed),
            failed + Duration::from_secs(59)
        ));
        assert!(opens_gpu_counters(false, Some(failed), failed + GPU_RETRY));
        assert!(opens_gpu_counters(
            false,
            Some(failed),
            failed + Duration::from_secs(3600)
        ));
    }

    #[test]
    fn drop_text_takes_text_and_refuses_binary_files() {
        assert_eq!(
            drop_text("à la carte\n".as_bytes().to_vec()),
            Ok("à la carte\n".into())
        );
        for bad in [
            b"PNG\0\x01".to_vec(),
            vec![0xff, 0xfe, 0x41],
            vec![b'a', 0xc3],
        ] {
            assert!(drop_text(bad).unwrap_err().contains("not a text file"));
        }
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pf-light-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A host whose plugin `t` runs in one fence (no UI thread: only calls that need none).
    fn host(data: &Path) -> (AppHost, FenceId) {
        let host = AppHost::new(HWND(std::ptr::null_mut()), Arc::default(), data.into());
        let m: Manifest = serde_json::from_value(json!({
            "id": "t", "version": "1.0.0", "api": 1, "layer": "light",
            "name": { "en": "T" }, "description": { "en": "T" },
            "author": "a", "minPecoFence": "0.4.0", "permissions": {},
        }))
        .unwrap();
        let fence = FenceId::new_v4();
        host.plugins.lock().unwrap().insert(fence, Arc::new(m));
        (host, fence)
    }

    /// L11: an argument a batch file gets is text, never a command of its own (BatBadBut).
    #[test]
    fn a_batch_argument_with_an_ampersand_stays_an_argument() {
        let dir = temp("bat");
        let bat = dir.join("echo.bat");
        std::fs::write(&bat, "@echo off\r\necho [%1]\r\n").unwrap();
        use std::os::windows::process::CommandExt;
        let out = program_command(&bat)
            .arg("&echo INJECTED")
            .creation_flags(crate::scripts::CREATE_NO_WINDOW)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert_eq!(text.trim(), "[\"&echo INJECTED\"]", "{text}");
        let ps1 = dir.join("args.ps1");
        std::fs::write(&ps1, "Write-Output \"[$($args[0])]\"\r\n").unwrap();
        let out = program_command(&ps1)
            .arg("a; echo INJECTED")
            .creation_flags(crate::scripts::CREATE_NO_WINDOW)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert_eq!(text.trim(), "[a; echo INJECTED]", "{text}");
    }

    /// L11: a program in a folder the plugin may write is found however its path is written:
    /// through a junction, by its short name, in another letter case.
    #[test]
    fn a_program_in_a_writable_folder_is_found_by_its_real_path() {
        let dir = temp("real");
        let (notes, other) = (dir.join("Notes Folder"), dir.join("Other"));
        std::fs::create_dir_all(&notes).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        let program = notes.join("drop.cmd");
        std::fs::write(&program, "@echo off\r\n").unwrap();
        let junction = dir.join("J");
        use std::os::windows::process::CommandExt;
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(&junction)
            .arg(&notes)
            .creation_flags(crate::scripts::CREATE_NO_WINDOW)
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        let folders = [notes.clone()];
        assert!(in_real_folder(&program, &folders));
        assert!(in_real_folder(&junction.join("drop.cmd"), &folders));
        let upper = PathBuf::from(program.to_string_lossy().to_uppercase());
        assert!(in_real_folder(&upper, &folders));
        // The folder named through the junction holds the program too.
        assert!(in_real_folder(&program, std::slice::from_ref(&junction)));
        // Its short 8.3 name, where the drive keeps short names.
        // The command line as written (raw_arg): `arg` would escape the quotes for cmd.
        let short = std::process::Command::new("cmd")
            .raw_arg(format!(
                "/c for %I in (\"{}\") do @echo %~sI",
                program.display()
            ))
            .creation_flags(crate::scripts::CREATE_NO_WINDOW)
            .output()
            .unwrap();
        let short = String::from_utf8_lossy(&short.stdout).trim().to_string();
        let names_it = std::fs::canonicalize(&short).ok() == std::fs::canonicalize(&program).ok();
        if short.contains('~') && names_it {
            assert!(in_real_folder(Path::new(&short), &folders), "{short}");
        } else {
            eprintln!("no short names on this drive: {short}");
        }
        assert!(!in_real_folder(&program, &[other]));
        assert!(!in_real_folder(&program, &[dir.join("gone")]));
        assert!(!in_real_folder(&dir.join("none.cmd"), &folders));
    }

    /// L10, L11: a written file that is no data file carries the Mark of the Web, which
    /// `pf.run` reads as coming from the internet.
    #[test]
    fn a_written_program_carries_the_mark_of_the_web() {
        let dir = temp("mark");
        let (file, data) = (dir.join("tool.exe"), dir.join("notes.txt"));
        replace_file(&dir, &file, b"MZ", true).unwrap();
        replace_file(&dir, &data, b"text", false).unwrap();
        let zone = |p: &Path| std::fs::read_to_string(format!("{}:Zone.Identifier", p.display()));
        assert!(folder_write::marked_from_web(&zone(&file).unwrap()));
        assert!(zone(&data).is_err());
        // No temporary file is left.
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
    }

    /// L11: `pf.run` takes a program without a `Zone.Identifier` stream, refuses one whose
    /// stream names the internet, and refuses one whose stream is there and cannot be read
    /// (here: another handle holds it open without sharing): a mark that cannot be seen is
    /// not taken for none.
    #[test]
    fn a_mark_of_the_web_that_cannot_be_read_counts_as_a_mark() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = temp("unread");
        let zone = |p: &Path| std::fs::read_to_string(format!("{}:Zone.Identifier", p.display()));
        let (plain, web) = (dir.join("plain.cmd"), dir.join("web.cmd"));
        std::fs::write(&plain, "@echo off").unwrap();
        std::fs::write(&web, "@echo off").unwrap();
        let stream = format!("{}:Zone.Identifier", web.display());
        std::fs::write(&stream, folder_write::MARK_OF_THE_WEB).unwrap();
        // No stream, and no such file: no mark.
        assert_eq!(marked_or_unread(zone(&plain)), None);
        assert_eq!(marked_or_unread(zone(&dir.join("none.cmd"))), None);
        // A stream that names the internet, and one that names this computer.
        assert_eq!(marked_or_unread(zone(&web)), Some(String::new()));
        assert_eq!(
            marked_or_unread(Ok("[ZoneTransfer]\r\nZoneId=0\r\n".into())),
            None
        );
        // The stream held by another handle that shares nothing: the read fails, and that
        // counts as a mark, with the error for the log.
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&stream)
            .unwrap();
        let read = zone(&web);
        assert!(read.is_err(), "{read:?}");
        let why = marked_or_unread(read).expect("an unread stream counts as a mark");
        assert!(!why.is_empty());
        drop(held);
        assert_eq!(marked_or_unread(zone(&web)), Some(String::new()));
        // Bytes that are no text cannot be read either.
        std::fs::write(&stream, [0xFF, 0xFE, b'[', 0]).unwrap();
        assert!(marked_or_unread(zone(&web)).is_some_and(|why| !why.is_empty()));
        // A drive that keeps no streams (FAT, exFAT) answers ERROR_INVALID_NAME: no mark.
        let no_streams = std::io::Error::from_raw_os_error(123);
        assert_eq!(marked_or_unread(Err(no_streams)), None);
        let denied = std::io::Error::from_raw_os_error(5);
        assert!(marked_or_unread(Err(denied)).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dropped_bytes_come_in_standard_base64() {
        let cases = [("", ""), ("M", "TQ=="), ("Ma", "TWE="), ("Man", "TWFu")];
        for (bytes, text) in cases {
            assert_eq!(base64(bytes.as_bytes()), text);
        }
        assert_eq!(base64(&[0xFB, 0xFF]), "+/8=");
    }

    #[test]
    fn only_pictures_are_saved_from_the_network() {
        assert!(is_picture(b"\x89PNG\r\n\x1a\n...."));
        assert!(is_picture(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10]));
        assert!(is_picture(b"GIF89a...."));
        assert!(is_picture(b"RIFF\x10\0\0\0WEBPVP8 "));
        assert!(!is_picture(b"RIFF\x10\0\0\0WAVEfmt "));
        assert!(!is_picture(b"MZ\x90\0"));
        assert!(!is_picture(b"<html>"));
        assert!(!is_picture(b""));
        let dir = temp("picture");
        let (host, fence) = host(&dir);
        let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 0, 1, 2, 3];
        host.save_picture(fence, "a.jpg", &jpeg).unwrap();
        assert_eq!(std::fs::read(dir.join("t").join("a.jpg")).unwrap(), jpeg);
        let why = host.save_picture(fence, "b.jpg", b"<html>").unwrap_err();
        assert!(why.contains("not a PNG"), "{why}");
        assert!(!dir.join("t").join("b.jpg").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn image_reads_reserve_space_before_io_and_release_it_on_error() {
        let dir = temp("plugin-transfer-limit");
        let (host, fence) = host(&dir);
        let mut m = (*host.manifest(fence).unwrap()).clone();
        m.api = 3;
        m.min_pecofence = pecofence_core::plugins::DATA_RELEASE.into();
        host.plugins.lock().unwrap().insert(fence, Arc::new(m));
        let call = |name: &str, args| host.call(fence, name, args);
        for _ in 0..3 {
            let error = call("image.read", json!(["missing.png"])).unwrap_err();
            assert_ne!(error, "Too many transfers");
            assert!(host.transfers.lock().unwrap().is_empty());
        }
        let first = call("image.start", json!(["one.png"])).unwrap();
        call("image.start", json!(["two.png"])).unwrap();
        assert_eq!(
            call("image.read", json!(["missing.png"])).unwrap_err(),
            "Too many transfers"
        );
        call("transfer.abort", json!([first["id"]])).unwrap();
        call("image.start", json!(["three.png"])).unwrap();
        host.forget("t");
        assert!(host.transfers.lock().unwrap().is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn plugin_data_image_round_trip_is_atomic_and_isolated() {
        let dir = temp("plugin-data-image");
        let (host, fence) = host(&dir);
        let mut m = (*host.manifest(fence).unwrap()).clone();
        m.api = 3;
        m.min_pecofence = "0.5.8".into();
        let shared = Arc::new(m);
        host.plugins.lock().unwrap().insert(fence, shared.clone());
        let other = FenceId::new_v4();
        host.plugins.lock().unwrap().insert(other, shared);
        let call = |name: &str, args| host.call(fence, name, args);
        let png = folder_write::decode_base64("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=").unwrap();
        let id = call("image.start", json!(["one.png"])).unwrap()["id"].clone();
        assert!(
            host.call(other, "transfer.append", json!([id, 0, "eA=="]))
                .is_err()
        );
        assert!(call("transfer.append", json!([id, 1, "eA=="])).is_err());
        assert!(call("transfer.append", json!([id, 0, "---"])).is_err());
        for (i, part) in png.chunks(39).enumerate() {
            call("transfer.append", json!([id, i, base64(part)])).unwrap();
        }
        call("transfer.finish", json!([id, 2])).unwrap();
        assert!(call("transfer.finish", json!([id, 2])).is_err());
        let id = call("image.read", json!(["one.png"])).unwrap()["id"].clone();
        assert_eq!(call("transfer.next", json!([id, 0])).unwrap(), base64(&png));
        assert_eq!(call("transfer.next", json!([id, 1])).unwrap(), Value::Null);
        let id = call("image.start", json!(["one.png"])).unwrap()["id"].clone();
        call("transfer.append", json!([id, 0, "eA=="])).unwrap();
        assert!(call("transfer.finish", json!([id, 1])).is_err());
        let file = dir.join("t").join("one.png");
        assert_eq!(std::fs::read(&file).unwrap(), png);
        assert!(call("data.reveal", json!(["../one.png"])).is_err());
        std::fs::hard_link(&file, dir.join("other.png")).unwrap();
        assert!(call("image.read", json!(["one.png"])).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn data_files_are_replaced_whole_and_hold_at_most_20_mb() {
        let dir = temp("data");
        let (host, fence) = host(&dir);
        let call = |name: &str, args: Value| host.call(fence, name, args);
        call("data.write", json!(["a.txt", "one"])).unwrap();
        call("data.write", json!(["a.txt", "two"])).unwrap();
        assert_eq!(call("data.read", json!(["a.txt"])), Ok(json!("two")));
        // No temporary file is left or listed.
        assert_eq!(call("data.list", json!([])), Ok(json!(["a.txt"])));
        assert_eq!(std::fs::read_dir(dir.join("t")).unwrap().count(), 1);
        let big = "x".repeat(MAX_FILE as usize + 1);
        let why = call("data.write", json!(["big.txt", big])).unwrap_err();
        assert!(why.contains("20 MB"), "{why}");
        std::fs::write(dir.join("t").join("big.txt"), &big).unwrap();
        let why = call("data.read", json!(["big.txt"])).unwrap_err();
        assert!(why.contains("20 MB"), "{why}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_or_link_at_the_temporary_name_is_never_written_through() {
        let dir = temp("link");
        let outside = dir.join("outside.txt");
        std::fs::write(&outside, "keep").unwrap();
        let data = dir.join("data");
        std::fs::create_dir_all(&data).unwrap();
        // The temporary names `replace_file` would take next lead to a file outside.
        let next = TEMP_NEXT.load(std::sync::atomic::Ordering::Relaxed);
        for n in next..next + 50 {
            std::fs::hard_link(&outside, data.join(format!(".a.txt.{n}.tmp"))).unwrap();
        }
        replace_file(&data, &data.join("a.txt"), b"new", false).unwrap();
        assert_eq!(std::fs::read_to_string(data.join("a.txt")).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(&outside).unwrap(), "keep");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn two_writes_at_once_cannot_both_pass_200_mb() {
        let dir = temp("room");
        let (host, fence) = host(&dir);
        std::fs::create_dir_all(dir.join("t")).unwrap();
        let filler = std::fs::File::create(dir.join("t").join("filler")).unwrap();
        filler.set_len(MAX_DATA - 15 * 1024 * 1024).unwrap();
        let text = "x".repeat(10 * 1024 * 1024);
        let start = std::sync::Barrier::new(2);
        let results: Vec<bool> = std::thread::scope(|s| {
            let write = |name: &'static str| {
                let (host, text, start) = (&host, &text, &start);
                s.spawn(move || {
                    start.wait();
                    host.call(fence, "data.write", json!([name, text])).is_ok()
                })
            };
            let both = [write("a.txt"), write("b.txt")];
            both.map(|w| w.join().unwrap()).to_vec()
        });
        assert_eq!(results.iter().filter(|ok| **ok).count(), 1, "{results:?}");
        drop(filler);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn after_an_uninstall_no_write_makes_the_data_folder_again() {
        let dir = temp("forget");
        let (host, fence) = host(&dir);
        host.call(fence, "data.write", json!(["a.txt", "one"]))
            .unwrap();
        host.forget("t");
        std::fs::remove_dir_all(dir.join("t")).unwrap();
        assert!(
            host.call(fence, "data.write", json!(["a.txt", "two"]))
                .is_err()
        );
        assert!(!dir.join("t").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn paths_outside_the_picked_folders_are_refused_before_anything_is_read() {
        let dir = temp("inside");
        let picked = dir.join("Picked");
        std::fs::create_dir_all(picked.join("sub")).unwrap();
        std::fs::create_dir_all(dir.join("Picked2")).unwrap();
        std::fs::write(picked.join("sub").join("a.txt"), "a").unwrap();
        let folders = [picked.clone()];
        let ask = |p: &Path| inside(&p.to_string_lossy(), &folders);
        assert!(ask(&picked.join("sub").join("a.txt")).is_ok());
        let upper = PathBuf::from(picked.to_string_lossy().to_uppercase()).join("SUB");
        assert!(ask(&upper).is_ok(), "{upper:?}");
        for outside in [
            dir.join("Picked2"),
            picked.join("..").join("Picked2"),
            PathBuf::from(r"C:\Windows\win.ini"),
            PathBuf::from("sub"),
        ] {
            let why = ask(&outside).unwrap_err();
            assert!(why.contains("not inside a folder"), "{outside:?}: {why}");
        }
        // A network path is refused at once, without asking the network.
        let begun = Instant::now();
        let why = inside(r"\\pf-no-such-host.invalid\share\x", &folders).unwrap_err();
        assert!(why.contains("not inside a folder"), "{why}");
        assert!(begun.elapsed() < Duration::from_millis(200));
        assert!(inside(r"C:\x", &[]).is_err());
        // A junction is followed: out of the folder refused, to a folder inside it allowed.
        let junction = |at: PathBuf, to: PathBuf| {
            use std::os::windows::process::CommandExt;
            let made = std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J"])
                .args([at, to])
                .creation_flags(crate::scripts::CREATE_NO_WINDOW)
                .output()
                .unwrap();
            assert!(made.status.success(), "{made:?}");
        };
        junction(picked.join("out"), dir.join("Picked2"));
        junction(picked.join("in"), picked.join("sub"));
        // Reveal and native file transfers reject even a junction pointing back inside.
        for j in ["out", "in"] {
            assert!(crate::app::local_plugin::pin_dirs(&picked.join(j)).is_err());
        }
        let why = ask(&picked.join("out").join("new.txt")).unwrap_err();
        assert!(why.contains("not inside a folder"), "{why}");
        let real = ask(&picked.join("in").join("a.txt")).unwrap();
        assert!(real.ends_with(r"Picked\sub\a.txt"), "{real:?}");
        for j in ["out", "in"] {
            let _ = std::fs::remove_dir(picked.join(j));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_lan_request_goes_only_to_a_device_address_typed() {
        let typed = [
            "192.168.1.20".to_string(),
            "homeassistant.local".to_string(),
        ];
        assert!(device_typed("http://192.168.1.20:8123/api", &typed).is_ok());
        assert!(device_typed("https://HomeAssistant.local:8123/", &typed).is_ok());
        for bad in [
            "http://192.168.1.21:8123/",
            "http://evil@192.168.1.20/",
            "http://192.168.1.20.evil.example/",
            "http://homeassistant.local.evil.example/",
            "no address",
        ] {
            assert!(device_typed(bad, &typed).is_err(), "{bad}");
        }
        assert!(device_typed("http://192.168.1.20/", &[]).is_err());
        assert!(device_typed("no address", &[String::new()]).is_err());
    }

    #[test]
    fn the_forbidden_places_are_this_computer_s_own() {
        let f = forbidden_places(Path::new(r"C:\pf-no-such\config\plugins-data"));
        let why = |p: &str| folder_write::place_refusal(p, &f).unwrap_or_default();
        let appdata = std::env::var("APPDATA").unwrap();
        assert!(why(&format!(r"{appdata}\x\a.txt")).contains("AppData"));
        let local = std::env::var("LOCALAPPDATA").unwrap();
        assert!(why(&format!(r"{local}\PecoFence\a.txt")).contains("AppData"));
        let windows = std::env::var("SystemRoot").unwrap();
        assert!(why(&format!(r"{windows}\Temp\a.txt")).contains("Windows"));
        assert!(why(r"C:\pf-no-such\config\x.txt").contains("PecoFence's own"));
        let exe = std::env::current_exe().unwrap();
        let beside = exe.with_file_name("a.txt");
        assert!(why(&beside.to_string_lossy()).contains("PecoFence's own"));
        let me = std::env::var("COMPUTERNAME").unwrap();
        for unc in [
            r"\\localhost\C$\x\a.txt".to_string(),
            format!(r"\\{me}\share\x\a.txt"),
            format!(r"\\{}\share\x\a.txt", me.to_lowercase()),
        ] {
            assert!(why(&unc).contains("this computer"), "{unc}");
        }
        let home = std::env::var("USERPROFILE").unwrap();
        let docs = format!(r"{home}\Documents\Notes\a.txt");
        assert_eq!(folder_write::place_refusal(&docs, &f), None, "{docs}");
    }
}
