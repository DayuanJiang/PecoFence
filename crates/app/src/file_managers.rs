//! The file managers that plugins bring to 对话框跳转 (`permissions.fileManager` in plugin.json):
//! whose window is in front, and which folder it shows. PecoFence puts the question of the
//! manifest to the window; the plugin's main.js only reads the answer
//! (`pecofence_plugin_host::file_manager`), and only a folder that is in the answer counts.

use pecofence_core::file_manager::{FileManager, answered, text_of};
use pecofence_platform::{HWND, desktop, file_manager, process};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The question, its answer and the plugin that reads it, together: the dialog waits for them.
const TIME: Duration = Duration::from_secs(1);

#[derive(Debug, PartialEq)]
pub struct Manager {
    /// The plugin's id.
    pub plugin: String,
    pub about: FileManager,
    /// The folder of the version in use, with its main.js.
    pub dir: PathBuf,
    /// A local plugin's log file, for its author.
    pub log: Option<PathBuf>,
}

thread_local! {
    static MANAGERS: RefCell<Vec<Arc<Manager>>> = const { RefCell::new(Vec::new()) };
}

/// The file managers of the plugins that are installed now; of two for one window the first
/// counts.
pub fn set(managers: Vec<Manager>) {
    MANAGERS.with(|m| {
        let mut now = m.borrow_mut();
        if now.iter().map(|m| &**m).eq(managers.iter()) {
            return;
        }
        *now = managers.into_iter().map(Arc::new).collect();
        tracing::info!(
            count = now.len(),
            "dialog jump: the file managers of plugins"
        );
    });
}

/// The file manager `hwnd` is a window of.
pub fn of(hwnd: HWND) -> Option<Arc<Manager>> {
    MANAGERS.with(|m| m.borrow().iter().find(|m| m.is_window(hwnd)).cloned())
}

/// The file manager of `plugin` as it is installed now; None: the plugin is gone.
pub fn of_plugin(plugin: &str) -> Option<Arc<Manager>> {
    MANAGERS.with(|m| m.borrow().iter().find(|m| m.plugin == plugin).cloned())
}

impl Manager {
    fn say(&self, level: &str, text: &str) {
        say(&self.log, level, text);
    }

    pub fn is_window(&self, hwnd: HWND) -> bool {
        let class = desktop::class_name(hwnd);
        // (The class first: the program of a window is only looked up for one that has it.)
        self.about.window == class
            && process::image_path(desktop::window_pid(hwnd))
                .and_then(|p| Some(p.file_name()?.to_str()?.to_string()))
                .is_some_and(|program| self.about.owns(&class, &program))
    }
}

/// Why there is no folder: fixed words, and what Windows or the plugin said.
type Why = (&'static str, String);

/// The folder that window `hwnd` of `m` shows. Waits for the other program: on a worker thread.
pub fn folder(hwnd: HWND, m: &Manager) -> Option<PathBuf> {
    let (window, plugin) = (hwnd.0 as isize, m.plugin.as_str());
    let started = Instant::now();
    let mut answer_ms = 0;
    let read = read(hwnd, m, started, &mut answer_ms);
    let ms = started.elapsed().as_millis() as u64;
    match read {
        Ok(path) => {
            tracing::info!(window, plugin, answer_ms, ms, path = %path.display(), "dialog jump: folder read by a plugin");
            m.say("info", &format!("folder: {}", path.display()));
            Some(path)
        }
        Err((reason, detail)) => {
            tracing::info!(
                window,
                plugin,
                answer_ms,
                ms,
                reason,
                detail,
                "dialog jump: folder not read by a plugin"
            );
            m.say("warn", &format!("no folder: {reason} {detail}"));
            None
        }
    }
}

fn read(hwnd: HWND, m: &Manager, started: Instant, answer_ms: &mut u64) -> Result<PathBuf, Why> {
    let (about, until) = (&m.about, started + TIME);
    let limit = TIME.as_millis() as u32;
    let answer = file_manager::ask(hwnd, about.message, &about.question(), limit);
    *answer_ms = started.elapsed().as_millis() as u64;
    let answer = text_of(&answer.map_err(|reason| (reason, String::new()))?);
    let shown: String = answer.chars().take(2000).collect();
    m.say("info", &format!("answer after {answer_ms} ms: {shown}"));
    let code = crate::app::local_plugin::read_asset(&m.dir, "main.js")
        .and_then(|bytes| String::from_utf8(bytes).map_err(|e| e.to_string()))
        .map_err(|e| ("main.js cannot be read", e))?;
    let log = m.log.clone();
    let console = move |level: String, text: String| say(&log, &level, &text);
    let window = hwnd.0 as i64;
    let path = pecofence_plugin_host::file_manager::folder(&code, &answer, window, until, console)
        .map_err(|e| ("main.js ended with an error", e))?
        .ok_or(("the window shows no folder", String::new()))?;
    if !answered(&answer, &path) {
        let reason = "the plugin named no full path of the answer";
        return Err((reason, String::new()));
    }
    // In the usual form: Windows' dialogs answer doubled separators with an error box.
    std::path::absolute(path).map_err(|e| ("the path cannot be read", e.to_string()))
}

/// A line in a local plugin's own log file.
fn say(log: &Option<PathBuf>, level: &str, text: &str) {
    if let Some(log) = log {
        crate::app::dev_log(log, level, text);
    }
}
