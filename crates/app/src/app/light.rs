//! 插件的轻量层 in the app: plugin fences whose plugin's main.js runs on the plugin thread
//! (`pecofence_plugin_host`). The app starts and stops them, tells them when their fence is
//! shown, hidden or resized, when the time, their settings or the clipboard changed and what
//! the user clicked, draws the views they show, does their `pf` calls (`light_host.rs`, also
//! for web plugin pages through [`App::plugin_api`]) and starts a stopped plugin again: after
//! 5 s by itself, after the third stop within an hour only by 重新启动.

use super::light_host::{self, AppHost, UiJob};
use super::*;
use pecofence_plugin_host as host;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// A web page's `pf` call waiting for its answer: its page, whether it is a request
/// (`pf.http`), and what gets the answer.
type Reply = (
    std::rc::Weak<crate::web_plugin::WebFence>,
    bool,
    Box<dyn FnOnce(std::result::Result<Value, String>)>,
);

/// A stopped plugin starts again by itself this long after, unless it stopped this often in
/// the last hour (a web plugin's page too: it is made anew at once).
const RESTART_AFTER: std::time::Duration = std::time::Duration::from_secs(5);
const STOPS_AN_HOUR: usize = 3;
/// The most messages of plugins' main.js (`pf.post`) and their bytes that wait for this thread
/// together; more are dropped while it is busy.
const MAX_QUEUED_POSTS: usize = 1000;
const MAX_QUEUED_BYTES: usize = 16 * 1024 * 1024;

/// Records a stop of `fence`'s plugin or page in `stops` (those older than an hour dropped
/// first): how many there are now, and whether it may start again by itself.
pub(super) fn note_stop(
    stops: &mut HashMap<FenceId, Vec<Instant>>,
    fence: FenceId,
) -> (usize, bool) {
    let now = Instant::now();
    let times = stops.entry(fence).or_default();
    times.retain(|t| now.duration_since(*t) < std::time::Duration::from_secs(3600));
    times.push(now);
    (times.len(), times.len() < STOPS_AN_HOUR)
}

/// The rows of a fence whose plugin or page stays stopped: `why`, then a row of `buttons`
/// (`plugin`: a plugin's row).
pub(super) fn stopped_rows(
    why: &str,
    buttons: &[&str],
    plugin: bool,
) -> Vec<crate::fence_window::ScriptRowView> {
    use crate::fence_window::{ScriptCellView, ScriptRowView};
    let button = |text: &&str| ScriptCellView {
        text: text.to_string(),
        clickable: true,
        ..ScriptCellView::default()
    };
    let mut rows = ScriptRowView::failed(why, "");
    rows.push(ScriptRowView {
        cells: buttons.iter().map(button).collect(),
        plugin,
        ..ScriptRowView::default()
    });
    rows
}

#[derive(Default)]
pub(super) struct Light {
    thread: Option<(
        std::sync::mpsc::Sender<host::Command>,
        std::thread::JoinHandle<()>,
    )>,
    out: Arc<Mutex<Vec<host::Output>>>,
    /// The fences whose plugin runs: the rows it last showed (None before its first view),
    /// whether it was last told that the fence shows and how big it is, the number of its
    /// start (what an earlier runtime of the fence sent is dropped) and when it began.
    pub(super) running: HashMap<
        FenceId,
        (
            Option<Vec<crate::fence_window::ScriptRowView>>,
            bool,
            (f32, f32),
            u32,
            Instant,
        ),
    >,
    starts: u32,
    /// The plugins PecoFence stopped, and why.
    pub(super) stopped: HashMap<FenceId, String>,
    /// When PecoFence stopped each plugin within the last hour.
    stops: HashMap<FenceId, Vec<Instant>>,
    /// The app's side of the `pf` calls, and the work it hands to this thread.
    host: Option<Arc<AppHost>>,
    /// The fences whose plugin's main.js is being read for a start, each with what was sent
    /// to its plugin meanwhile.
    reading: std::cell::RefCell<HashMap<FenceId, Vec<host::Command>>>,
    pub(super) jobs: Arc<Mutex<Vec<UiJob>>>,
    replies: HashMap<u32, Reply>,
    next_reply: u32,
    /// The hidden window that hears of clipboard changes (made for the first plugin that may
    /// read the clipboard), and whether one came.
    clipboard: Option<(window::Window, window::WindowClass)>,
    clipboard_changed: Arc<AtomicBool>,
    /// The corner card of `pf.notify`.
    pub(super) notice: Option<crate::notice::Notice>,
    /// Interface 2 (`launch.rs`): each fence's `view.menu`, the files of its last drop, the
    /// shortcuts registered (by hotkey id) and the ones another program holds.
    pub(super) menus: HashMap<FenceId, Vec<host::view::MenuItem>>,
    /// Each fence's `view.caption`: what its title row shows while it is rolled up.
    pub(super) captions: HashMap<FenceId, String>,
    /// The events each fence's plugin has a handler for (`pf.on`), as its present start said.
    pub(super) listens: HashMap<FenceId, Vec<String>>,
    /// The `pf.theme` each fence's plugin was last told (true: light text), at its start or by
    /// a `theme` event. A window remembers one text colour, of the fence it showed then: the
    /// plugin of a tab that joined it, or that was hidden while the colour changed, is told
    /// when it is shown (`sync_light`).
    theme_told: std::cell::RefCell<HashMap<FenceId, bool>>,
    pub(super) menu_shown: std::cell::RefCell<Vec<String>>,
    /// The id of the row whose own menu is shown (Some(null): a row without an id).
    pub(super) menu_row: std::cell::RefCell<Option<serde_json::Value>>,
    pub(super) drops: Vec<(u64, FenceId, Vec<std::path::PathBuf>, Instant)>,
    pub(super) next_drop: u64,
    pub(super) keys: HashMap<i32, (FenceId, String, Hotkey)>,
    pub(super) keys_taken: Vec<(FenceId, String, Hotkey)>,
    /// The taken shortcuts the tray has told of (once each while PecoFence runs).
    pub(super) keys_told: Vec<(FenceId, String, Hotkey)>,
    /// Whether the programs are read for plugins (`apps`, every 5 s), and what each fence was
    /// last told (kept while the reads stop: a change meanwhile is told when they start again).
    apps: (bool, HashMap<FenceId, Value>),
    /// Interface 3: whether the pointer is read for the `pointer` event, and where it was last.
    pointer: (bool, Option<Value>),
    /// Whether the focus and the caret are wanted for the `focus` event, whether the thread that
    /// reads them runs (one long-lived thread: it keeps its UI Automation object), and what was
    /// last told.
    focus: (Arc<AtomicBool>, Arc<AtomicBool>, Option<Value>),
}

/// The control window's timer of the programs read for `pf.apps` and the `apps` event.
pub(super) const TIMER_PLUGIN_APPS: usize = 134;
const APPS_EVERY_MS: u32 = 5000;
/// The control window's timer of the `pointer` event (at most 30 a second).
pub(super) const TIMER_PLUGIN_POINTER: usize = 135;
const POINTER_EVERY_MS: u32 = 33;
/// How often the focus thread reads the focus and the caret.
const FOCUS_EVERY: std::time::Duration = std::time::Duration::from_millis(100);

/// How many of a plugin fence's saved settings hold something: a text the user typed (a box
/// emptied again is saved as an empty text and does not count), a choice, a device, a secret.
/// For the line of a plugin's start: feedback #354 said that the weather plugin shows the wrong
/// place, and the log could not tell a city left empty (the place is then the weather
/// service's guess from the network address) from a city typed.
fn typed_settings(saved: &serde_json::Map<String, Value>) -> usize {
    let holds = |v: &Value| match v {
        Value::Null => false,
        Value::String(text) => !text.trim().is_empty(),
        Value::Object(map) => !map.is_empty(),
        _ => true,
    };
    saved.values().filter(|v| holds(v)).count()
}

impl App {
    /// False: there is no plugin thread.
    pub(super) fn light_send(&self, cmd: host::Command) -> bool {
        // What is sent to a plugin whose main.js is still being read waits for its start and
        // follows it, in its order (a box's text that a held restart let through, a day
        // picked while the restart waited: the new run hears them, as it did when the start
        // was sent at once).
        let fence = match &cmd {
            host::Command::Shown(f, _) | host::Command::Event(f, ..) => Some(*f),
            host::Command::Message(f, ..) => Some(*f),
            host::Command::Method { fence, .. } => Some(*fence),
            _ => None,
        };
        let mut reading = self.light.reading.borrow_mut();
        if let Some(waiting) = fence.and_then(|f| reading.get_mut(&f)) {
            waiting.push(cmd);
            return true;
        }
        drop(reading);
        (self.light.thread.as_ref()).is_some_and(|(tx, _)| tx.send(cmd).is_ok())
    }

    pub(super) fn light_method_generation(
        &self,
        fence: FenceId,
        id: &str,
        version: &str,
    ) -> Option<u32> {
        let running = self.light.running.get(&fence)?;
        let manifest = self.light.host.as_ref()?.manifest(fence)?;
        (manifest.id == id && manifest.version == version).then_some(running.3)
    }

    /// The app's side of the `pf` calls (made with the first plugin or web page call).
    pub(super) fn light_host(&mut self) -> Arc<AppHost> {
        let data = self.plugins_data();
        let jobs = self.light.jobs.clone();
        let control = self.control.hwnd();
        (self
            .light
            .host
            .get_or_insert_with(|| Arc::new(AppHost::new(control, jobs, data))))
        .clone()
    }

    /// Hands `job` to this thread from another one.
    pub(super) fn post_job(jobs: &Mutex<Vec<UiJob>>, control: isize, job: UiJob) {
        if let Ok(mut jobs) = jobs.lock() {
            jobs.push(job);
        }
        window::post_message(
            HWND(control as *mut core::ffi::c_void),
            WM_APP_COMMAND,
            0,
            0,
        );
    }

    /// Fence `fence` shows its content now (the native clock asks the same before it draws), or
    /// rolled up its title row shows the plugin's caption (a clock's time goes on there); the
    /// content size, and whether the content itself shows (only then a size is news).
    ///
    /// The fence of a hidden tab does not show; its size is still the content area of its
    /// window, which its tabs share: a plugin that starts in a hidden tab was told 0 x 0, and
    /// one that lays out by the width drew wrong until its first `resize`.
    pub(super) fn light_shown(&self, fence: FenceId) -> (bool, (f32, f32), bool) {
        let Some(w) = self.fences.get(&self.state.host_of(fence)) else {
            return (false, (0.0, 0.0), false);
        };
        let size = w.content_dips();
        if w.active_fence() != fence {
            return (false, size, false);
        }
        let content = w.shows_content();
        (content || w.shows_rolled_caption(), size, content)
    }

    /// What a plugin is told as it starts, in either layer: `pf.lang`, `pf.theme` (what the fence
    /// draws: light text, a dark page, even in the light theme over a dark wallpaper),
    /// `pf.settings` (the fence's, the manifest's defaults for the rest) and `pf.fence` (its id
    /// and content size in DIPs).
    pub(super) fn plugin_init(
        &self,
        fence: FenceId,
        m: &pecofence_core::plugins::Manifest,
    ) -> Value {
        let saved = self.state.config.scripts.get(&fence);
        let saved = saved.map(|s| s.settings.clone()).unwrap_or_default();
        let dark = (self.window_for(fence)).map_or(self.theme_mode == ThemeMode::Dark, |w| {
            w.draws_light_text(self.theme_mode)
        });
        let (_, size, _) = self.light_shown(fence);
        self.light.theme_told.borrow_mut().insert(fence, dark);
        json!({
            "lang": pecofence_core::i18n::language().tag(),
            "theme": pecofence_core::plugins::theme(dark),
            "settings": super::plugins::plugin_settings(m, &saved),
            "fence": { "id": fence.to_string(), "dataId": self.data_id(fence), "width": size.0, "height": size.1 },
        })
    }

    /// Fence `fence`'s plugin runs, or starts again by itself (not stopped for good).
    pub(super) fn light_keeps_going(&self, fence: FenceId) -> bool {
        let stops = self.light.stops.get(&fence).map_or(0, Vec::len);
        self.light.running.contains_key(&fence)
            || (self.light.stopped.contains_key(&fence) && stops < STOPS_AN_HOUR)
    }

    /// Whether fence `fence`'s plugin has a handler for event `name` (`pf.on`).
    pub(super) fn light_listens(&self, fence: FenceId, name: &str) -> bool {
        let names = self.light.listens.get(&fence);
        names.is_some_and(|n| n.iter().any(|n| n == name))
    }

    pub(super) fn light_runs(&self, fence: FenceId) -> bool {
        self.light.running.contains_key(&fence) || self.light.stopped.contains_key(&fence)
    }

    /// Whether fence `fence`'s plugin declares less than PecoFence 0.5.7: its view keeps the
    /// sizes 0.5.6 gave its rows, so that it is no taller in a fence that was sized for it.
    pub(super) fn light_old_sizes(&self, fence: FenceId) -> bool {
        let first = pecofence_core::plugins::CONTAINERS_RELEASE;
        let m = self.light.host.as_ref().and_then(|h| h.manifest(fence));
        m.is_some_and(|m| pecofence_core::updates::is_newer(first, &m.min_pecofence))
    }

    /// The installed manifest of fence `fence`'s plugin, read once and kept until it stops.
    pub(super) fn light_manifest(
        &mut self,
        fence: FenceId,
    ) -> Option<Arc<pecofence_core::plugins::Manifest>> {
        let host = self.light_host();
        if let Some(m) = host.manifest(fence) {
            return Some(m);
        }
        let spec = self.state.config.scripts.get(&fence)?;
        let id = super::plugins::plugin_id(&spec.path)?.to_string();
        let m = Arc::new(self.plugin(&id)?.manifest.clone());
        if let Ok(mut plugins) = host.plugins.lock() {
            plugins.insert(fence, m.clone());
        }
        Some(m)
    }

    /// Starts plugin `id`'s `main` for fence `fence` (again, when it ran).
    pub(super) fn start_light(&mut self, fence: FenceId, id: &str, main: &std::path::Path) {
        if self.hold_light(fence, Some((id, main))) {
            return;
        }
        // A plugin that needs a newer PecoFence has its main.js on the disk and does not run; a
        // file manager's has nothing for a fence.
        let runs = |p: &&super::plugins::Installed| p.usable() && !p.has_no_fence();
        let Some(p) = self.plugin(id).filter(runs) else {
            return;
        };
        let (local, dir) = (p.local_source, p.dir.clone());
        let m = Arc::new(p.manifest.clone());
        let api = self.light_host();
        if let Ok(mut plugins) = api.plugins.lock() {
            plugins.insert(fence, m.clone());
        }
        // A local plugin's author reads what it says and why it stopped in its log file.
        if let Ok(mut logs) = api.logs.lock() {
            match local {
                true => logs.insert(fence, self.plugins.local_log(id)),
                false => logs.remove(&fence),
            };
        }
        if self.light.thread.is_none() {
            let (out, control) = (self.light.out.clone(), self.control.hwnd().0 as isize);
            let full = AtomicBool::new(false);
            let spawned = host::spawn(api, pecofence_platform::fileinfo::time_text, move |o| {
                let Ok(mut out) = out.lock() else {
                    return;
                };
                if let host::Output::Post(fence, _, json) = &o {
                    let posts = out.iter().filter_map(|o| match o {
                        host::Output::Post(_, _, j) => Some(j.len()),
                        _ => None,
                    });
                    let (count, bytes) = posts.fold((0, 0), |(n, b), len| (n + 1, b + len));
                    let over = count >= MAX_QUEUED_POSTS || bytes + json.len() > MAX_QUEUED_BYTES;
                    if over && !full.swap(true, Ordering::Relaxed) {
                        tracing::info!(%fence, count, bytes, "plugin messages dropped: too many wait for PecoFence");
                    }
                    if over {
                        return;
                    }
                    full.store(false, Ordering::Relaxed);
                }
                out.push(o);
                drop(out);
                window::post_message(
                    HWND(control as *mut core::ffi::c_void),
                    WM_APP_COMMAND,
                    0,
                    0,
                );
            });
            match spawned {
                Ok(thread) => self.light.thread = Some(thread),
                Err(e) => return tracing::warn!(error = %e, "plugin thread did not start"),
            }
        }
        let p = &m.permissions;
        if p.clipboard.reads() {
            self.ensure_clipboard_listener();
        }
        let (shown, size, _) = self.light_shown(fence);
        self.light.stopped.remove(&fence);
        self.light.starts += 1;
        let number = self.light.starts;
        self.light
            .running
            .insert(fence, (None, shown, size, number, Instant::now()));
        // What the start before had handlers for is not this one's.
        self.light.listens.remove(&fence);
        // main.js is read on a thread of its own, and the plugin starts when its text is in:
        // Windows can keep the file's open waiting (an antivirus reads a file that was just
        // written, a disk is busy), and read here every fence stood that long (1.7 s at a
        // plugin's first start on a new PC, 0.5.6 and earlier).
        let (jobs, control) = (self.light.jobs.clone(), self.control.hwnd().0 as isize);
        let main = main.to_path_buf();
        self.light.reading.borrow_mut().entry(fence).or_default();
        std::thread::spawn(move || {
            let begun = Instant::now();
            let code = match local {
                true => (super::local_plugin::read_asset(&dir, "main.js").ok())
                    .and_then(|b| String::from_utf8(b).ok()),
                false => std::fs::read_to_string(&main).ok(),
            };
            let ms = begun.elapsed().as_millis();
            let job: UiJob =
                Box::new(move |app: &mut App| app.light_code_read(fence, number, code, ms));
            Self::post_job(&jobs, control, job);
        });
        self.sync_plugin_keys();
        self.sync_media();
    }

    /// The main.js of fence `fence`'s plugin is read (start `number`, after `ms`): the plugin
    /// starts with it, unless it was stopped or started again meanwhile. A file that cannot
    /// be read starts nothing.
    fn light_code_read(&mut self, fence: FenceId, number: u32, code: Option<String>, ms: u128) {
        let current = self
            .light
            .running
            .get(&fence)
            .is_some_and(|r| r.3 == number);
        let Some((m, code)) = (self.light_manifest(fence).filter(|_| current)).zip(code) else {
            tracing::info!(%fence, ms, current, "plugin fence: its main.js was read for a start that is over, or could not be read: nothing starts");
            if current {
                self.light.running.remove(&fence);
                self.light.reading.borrow_mut().remove(&fence);
            }
            return;
        };
        let waiting = self.light.reading.borrow_mut().remove(&fence);
        let init = self.plugin_init(fence, &m);
        let (shown, size, _) = self.light_shown(fence);
        if let Some(run) = self.light.running.get_mut(&fence) {
            (run.1, run.2) = (shown, size);
        }
        let settings_typed = (self.state.config.scripts.get(&fence))
            .map_or(0, |spec| typed_settings(&spec.settings));
        tracing::info!(%fence, id = m.id, version = m.version, shown, ?size, background = m.permissions.background, settings_typed, read_ms = ms, "plugin fence starts its main.js");
        let config = self.state.config_path_on_disk();
        let cache = config
            .parent()
            .map(|d| d.join("plugins-host").join(format!("{fence}.view.json")));
        self.light_send(host::Command::Start(Box::new(host::Start {
            fence,
            id: m.id.clone(),
            version: m.version.clone(),
            permissions: m.permissions.clone(),
            code,
            init,
            shown,
            cache,
            number,
        })));
        for cmd in waiting.into_iter().flatten() {
            self.light_send(cmd);
        }
    }

    /// Plugin fence `fence` draws light text now, or dark: its plugin's `pf.theme` follows.
    pub(super) fn plugin_ink_changed(&mut self, fence: FenceId, light_text: bool) {
        if self.light_runs(fence) {
            let theme = pecofence_core::plugins::theme(light_text);
            tracing::debug!(%fence, theme, "plugin told of its fence's text colour");
            self.light.theme_told.borrow_mut().insert(fence, light_text);
            self.light_send(host::Command::Event(fence, "theme", json!(theme)));
        }
    }

    /// The display language changed: every plugin's main.js and page hear `lang` (`pf.lang`
    /// follows), so they show their texts in it without a restart.
    pub(super) fn plugins_lang_changed(&mut self) {
        let lang = pecofence_core::i18n::language().tag();
        let fences: Vec<FenceId> = self.light.running.keys().copied().collect();
        tracing::info!(
            lang,
            plugins = fences.len(),
            "plugins told of the new language"
        );
        for fence in fences {
            self.light_send(host::Command::Event(fence, "lang", json!(lang)));
        }
        self.web_events("lang", json!(lang));
    }

    /// A view of the plugin of fence `fence` takes its place: its rows, its menu and its
    /// caption. False: the plugin went or was started again since the view came (`number`).
    pub(super) fn show_plugin_view(
        &mut self,
        fence: FenceId,
        number: u32,
        rows: Vec<crate::fence_window::ScriptRowView>,
        menu: Vec<host::view::MenuItem>,
        caption: Option<String>,
    ) -> bool {
        let Some((shown, ..)) = (self.light.running.get_mut(&fence)).filter(|r| r.3 == number)
        else {
            return false;
        };
        *shown = Some(rows);
        self.light.menus.insert(fence, menu);
        match caption {
            Some(caption) => {
                self.light.captions.insert(fence, caption);
            }
            None => {
                self.light.captions.remove(&fence);
            }
        }
        true
    }

    pub(super) fn stop_light(&mut self, fence: FenceId) {
        if self.hold_light(fence, None) {
            return;
        }
        self.script_runs.rows_waiting.remove(&fence);
        self.light.stopped.remove(&fence);
        self.light.stops.remove(&fence);
        // (A start whose main.js is still being read is over: its number is no longer the
        // fence's, and what waited for it goes nowhere.)
        self.light.reading.borrow_mut().remove(&fence);
        if let Some(Ok(mut plugins)) = self.light.host.as_ref().map(|h| h.plugins.lock()) {
            plugins.remove(&fence);
        }
        if self.light.running.remove(&fence).is_some() {
            self.light_send(host::Command::Stop(fence));
        }
        self.light.menus.remove(&fence);
        self.light.captions.remove(&fence);
        self.light.listens.remove(&fence);
        self.light.theme_told.borrow_mut().remove(&fence);
        self.light.drops.retain(|d| d.1 != fence);
        self.sync_plugin_keys();
        self.sync_media();
    }

    /// Plugin `id` is being uninstalled: no call of its fences writes into its data folder from
    /// now on (call before the folder is deleted).
    pub(super) fn forget_light(&self, id: &str) {
        if let Some(host) = &self.light.host {
            host.forget(id);
        }
    }

    /// Exit: every plugin gets `stop` (each within its 50 ms), then the thread ends.
    pub(super) fn quit_light(&mut self) {
        if let Some((tx, thread)) = self.light.thread.take() {
            let _ = tx.send(host::Command::Quit);
            let _ = thread.join();
            tracing::info!(plugins = self.light.running.len(), "plugin thread ended");
        }
    }

    /// Tells each plugin whether its fence shows and how big it is, where that changed, and a
    /// plugin that shows the text colour of its window when it was told another.
    pub(super) fn sync_light(&mut self) {
        let fences: Vec<FenceId> = self.light.running.keys().copied().collect();
        for fence in fences {
            let (shown, size, content) = self.light_shown(fence);
            let Some((_, was_shown, was_size, ..)) = self.light.running.get_mut(&fence) else {
                continue;
            };
            // Rolled up with a caption, the plugin runs on but its content has no size to tell.
            let resized =
                content && (size.0 - was_size.0).abs() + (size.1 - was_size.1).abs() >= 1.0;
            let toggled = std::mem::replace(was_shown, shown) != shown;
            if resized {
                *was_size = size;
            }
            if toggled {
                self.light_send(host::Command::Shown(fence, shown));
            }
            if resized {
                let size = serde_json::json!({ "width": size.0, "height": size.1 });
                self.light_send(host::Command::Event(fence, "resize", size));
            }
            // The window draws another ink than the plugin was told: it became a tab of this
            // window, or the colour changed while another tab was shown.
            let ink = (self.window_for(fence).filter(|_| shown))
                .map(|w| w.draws_light_text(self.theme_mode));
            let told = self.light.theme_told.borrow().get(&fence).copied();
            if let (Some(ink), Some(told)) = (ink, told)
                && ink != told
            {
                self.plugin_ink_changed(fence, ink);
            }
        }
        self.sync_script_sizes();
        self.sync_media();
    }

    /// The system time, the time zone or the region's format changed.
    pub(super) fn light_time_changed(&self) {
        for fence in self.light.running.keys() {
            self.light_send(host::Command::Event(
                *fence,
                "timechange",
                serde_json::Value::Null,
            ));
        }
    }

    /// The user did something in plugin fence `fence` (click, dblclick, change, text, or a web
    /// plugin page's `message`): its plugin gets the event. (A click in a stopped plugin's
    /// fence, its 重新启动, is `plugin_row_clicked`'s.)
    pub(super) fn plugin_event(&mut self, fence: FenceId, name: &str, data: Value) {
        let Some(name) = host::EVENTS.iter().find(|e| **e == name).copied() else {
            return tracing::warn!(%fence, name, "plugin event of an unknown name dropped");
        };
        if name == "settings" {
            // A web plugin's page hears of its settings too.
            self.web_event(fence, name, data.clone());
        }
        if !self.light.running.contains_key(&fence) {
            return tracing::debug!(%fence, name, "plugin event dropped: the plugin does not run");
        }
        tracing::debug!(%fence, name, "plugin event");
        self.light_send(host::Command::Event(fence, name, data));
    }

    /// A web plugin page's `pf.post`: its main.js gets `message`; `waiting` counts the posts it
    /// has not had yet.
    pub(super) fn plugin_message(&mut self, fence: FenceId, data: Value, waiting: Arc<()>) {
        if !self.light.running.contains_key(&fence) {
            return tracing::debug!(%fence, "web plugin post dropped: its main.js does not run");
        }
        self.light_send(host::Command::Message(fence, data, waiting));
    }

    /// A web plugin page's `pf.<name>(args)`: the same check against the installed manifest
    /// and the same work as a light plugin's call; `reply` gets the answer on this thread.
    pub(super) fn plugin_api(
        &mut self,
        page: &std::rc::Weak<crate::web_plugin::WebFence>,
        fence: FenceId,
        name: &str,
        args: Value,
        reply: impl FnOnce(std::result::Result<Value, String>) + 'static,
    ) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        match name {
            "time.now" => return reply(Ok(json!(now.unwrap_or_default().as_millis() as u64))),
            "time.format" => {
                let kind = args[1]
                    .as_str()
                    .filter(|k| !k.is_empty())
                    .unwrap_or("short");
                let ms = args[0].as_f64().unwrap_or_default() as i64;
                return reply(Ok(pecofence_platform::fileinfo::time_text(ms, kind).into()));
            }
            _ => {}
        }
        let Some(m) = self.light_manifest(fence) else {
            return reply(Err("the plugin of this fence is not installed".into()));
        };
        if let Some(why) = host::refusal(&m.permissions, name, &args) {
            tracing::info!(%fence, plugin = m.id, name, why, "web plugin call refused");
            return reply(Err(why));
        }
        // The light layer's limits: at most 16 calls and 4 requests of a page at once (the calls
        // of the page before a reload or a crash no longer count).
        let request = name.starts_with("http.");
        let going = self.light.replies.values().filter(|r| r.0.ptr_eq(page));
        let (calls, requests) = going.fold((0, 0), |(c, r), g| (c + 1, r + usize::from(g.1)));
        if calls >= host::MAX_CALLS || (request && requests >= host::MAX_REQUESTS) {
            let (most_requests, most_calls) = (host::MAX_REQUESTS, host::MAX_CALLS);
            tracing::info!(%fence, plugin = m.id, name, calls, requests, "web plugin call refused: too many at once");
            return reply(Err(format!(
                "{name}: too many calls at once (at most {most_requests} requests and {most_calls} calls)"
            )));
        }
        self.light.next_reply += 1;
        let number = self.light.next_reply;
        let page = page.clone();
        (self.light.replies).insert(number, (page, request, Box::new(reply)));
        let api = self.light_host();
        let (jobs, control) = (self.light.jobs.clone(), self.control.hwnd().0 as isize);
        let (name, agent) = (
            name.to_string(),
            pecofence_core::brand::plugin_agent(&m.id, &m.version),
        );
        tracing::debug!(%fence, plugin = m.id, name, "web plugin call");
        let worker = std::thread::Builder::new()
            .name("pecofence-plugin-call".into())
            .spawn(move || {
                let result = host::perform(&*api, fence, &m.permissions, &agent, &name, args);
                let job: UiJob = Box::new(move |app: &mut App| {
                    if let Some((.., reply)) = app.light.replies.remove(&number) {
                        reply(result);
                    }
                });
                Self::post_job(&jobs, control, job);
            });
        if worker.is_err()
            && let Some((.., reply)) = self.light.replies.remove(&number)
        {
            reply(Err("no thread for the call".into()));
        }
    }

    /// The rows of a stopped plugin's fence: why, and when it starts again.
    pub(super) fn light_stopped_rows(
        &self,
        fence: FenceId,
    ) -> Option<Vec<crate::fence_window::ScriptRowView>> {
        use pecofence_core::i18n;
        let why = std::slice::from_ref(self.light.stopped.get(&fence)?);
        if self.light.stops.get(&fence).map_or(0, Vec::len) < STOPS_AN_HOUR {
            let text = i18n::format("插件停止了：{0}。5 秒后自动重新启动。", why);
            return Some(crate::fence_window::ScriptRowView::failed(&text, ""));
        }
        let text = i18n::format("插件停止了：{0}。一小时里停了三次，不再自动启动。", why);
        Some(stopped_rows(&text, &[i18n::text("重新启动")], true))
    }

    /// A plugin stopped by PecoFence: it starts again in 5 s, unless this is its third stop
    /// within an hour.
    fn light_stopped(&mut self, fence: FenceId, why: String) {
        let (stops, again) = note_stop(&mut self.light.stops, fence);
        tracing::warn!(%fence, why, stops, again, "plugin fence stopped");
        if self.light.running.remove(&fence).is_none() {
            return;
        }
        self.light.stopped.insert(fence, why);
        // No more media reads for it while it is stopped.
        self.sync_media();
        if !again {
            // Stopped for good: its shortcuts go until it is started again.
            return self.sync_plugin_keys();
        }
        let (jobs, control) = (self.light.jobs.clone(), self.control.hwnd().0 as isize);
        let _ = std::thread::Builder::new()
            .name("pecofence-plugin-restart".into())
            .spawn(move || {
                std::thread::sleep(RESTART_AFTER);
                let job: UiJob = Box::new(move |app: &mut App| {
                    if app.light.stopped.contains_key(&fence) {
                        tracing::info!(%fence, "plugin starts again by itself");
                        app.start_script(fence);
                    }
                });
                Self::post_job(&jobs, control, job);
            });
    }

    /// What the worker threads left for this thread, what the plugins showed, the ones
    /// PecoFence stopped, and a clipboard change.
    pub(super) fn drain_light(&mut self) {
        let jobs = self.light.jobs.lock().map(|mut j| std::mem::take(&mut *j));
        for job in jobs.unwrap_or_default() {
            job(self);
        }
        if self.light.clipboard_changed.swap(false, Ordering::Relaxed) {
            self.light_clipboard_changed();
        }
        let media = self.light.host.as_ref().map(|h| h.media.changed.clone());
        if media.is_some_and(|m| m.swap(false, Ordering::Relaxed)) {
            self.light_media_changed();
        }
        let outputs = match self.light.out.lock() {
            Ok(mut out) if !out.is_empty() => std::mem::take(&mut *out),
            _ => return,
        };
        // The fences whose view changed: each is pushed to its window when it is the one shown.
        let mut changed: Vec<FenceId> = Vec::new();
        // The boxes to open once their views are drawn (`autofocus`).
        let mut opens: Vec<(FenceId, usize)> = Vec::new();
        for output in outputs {
            let (host::Output::Show(fence, number, _)
            | host::Output::MethodReply(fence, number, ..)
            | host::Output::Post(fence, number, _)
            | host::Output::Stopped(fence, number, _)
            | host::Output::Listens(fence, number, _)
            | host::Output::Errored(fence, number)) = output;
            let start = self.light.running.get(&fence).filter(|r| r.3 == number);
            let Some(began) = start.map(|r| r.4) else {
                tracing::debug!(%fence, number, "plugin output of an earlier start dropped");
                continue;
            };
            match output {
                host::Output::MethodReply(fence, generation, id, answer) => {
                    self.finish_method(
                        fence,
                        super::plugin_methods::Runtime::Light(generation),
                        &id,
                        answer,
                    );
                }
                host::Output::Show(fence, _, mut view) => {
                    let menu = std::mem::take(&mut view.menu);
                    let caption = view.caption.take();
                    let by_user = view.user;
                    let rows = self.plugin_rows(fence, view);
                    self.plugin_line_gone(fence, &rows);
                    self.plugin_popup_gone(fence, &rows);
                    // A box with `autofocus` that comes into a view the user's action made.
                    let focus = by_user.then(|| self.autofocus_row(fence, &rows)).flatten();
                    // Shown now, or kept aside while its pictures are decoded (`hold_rows`).
                    let view = super::tools::RowsContent::Plugin(number, rows, menu, caption);
                    if let Some(super::tools::RowsContent::Plugin(number, rows, menu, caption)) =
                        self.hold_rows(fence, view)
                    {
                        self.show_plugin_view(fence, number, rows, menu, caption);
                        changed.push(fence);
                        opens.extend(focus.map(|row| (fence, row)));
                    }
                }
                host::Output::Post(fence, _, json) => {
                    let data = serde_json::from_str(&json).unwrap_or_default();
                    self.web_event(fence, "message", data);
                }
                host::Output::Stopped(fence, _, why) => {
                    use pecofence_core::i18n;
                    let why = match why {
                        host::Stopped::TooLong => i18n::text("一次运行超过了 50 毫秒").to_string(),
                        host::Stopped::TooBusy => {
                            i18n::text("每秒合计运行超过了 200 毫秒").to_string()
                        }
                        host::Stopped::TooMuchMemory => {
                            i18n::text("用的内存超过了 8 MB").to_string()
                        }
                        host::Stopped::Error(e) => e,
                    };
                    self.light_stopped(fence, why);
                    changed.push(fence);
                    // In the first minute after an update, back to the version before.
                    self.plugin_stopped(fence, began, false);
                }
                // So do three errors that escaped a handler (logged, the plugin went on).
                host::Output::Errored(fence, _) => self.plugin_stopped(fence, began, true),
                host::Output::Listens(fence, _, names) => {
                    tracing::debug!(%fence, ?names, "plugin fence: the events its plugin has a handler for");
                    // A plugin that begins or ends to listen to keys or to double-clicks: its
                    // fence's window is told with its view.
                    let told = ["keydown", "dblclick"];
                    let before = told.map(|n| self.light_listens(fence, n));
                    self.light.listens.insert(fence, names);
                    if told.map(|n| self.light_listens(fence, n)) != before {
                        changed.push(fence);
                    }
                }
            }
        }
        changed.dedup();
        // A plugin's new view is content refreshing itself, as a script's new output: it does
        // not hold back the memory housekeeping.
        pecofence_render::stack::quiet_draws(|| {
            for fence in changed {
                self.push_tool_view_of(fence);
            }
        });
        for (fence, row) in opens {
            self.open_autofocus(fence, row);
        }
        // A hide that came without its window message still pauses the plugin.
        self.sync_light();
    }

    /// Makes the hidden window that hears of clipboard changes, once.
    pub(super) fn ensure_clipboard_listener(&mut self) {
        if self.light.clipboard.is_some() {
            return;
        }
        let (changed, control) = (
            self.light.clipboard_changed.clone(),
            self.control.hwnd().0 as isize,
        );
        let made = window::WindowClass::register("PecoFence.PluginClipboard", Default::default())
            .and_then(|class| {
                // One copy can change the clipboard several times (emptied, then filled): the
                // plugins hear of it once, 100 ms after the last change.
                let handler = Box::new(move |hwnd: HWND, message: u32, wparam: usize, _: isize| {
                    match message {
                        WM_CLIPBOARDUPDATE => window::set_timer(hwnd, 1, 100),
                        msg::WM_TIMER if wparam == 1 => {
                            window::kill_timer(hwnd, 1);
                            changed.store(true, Ordering::Relaxed);
                            let control = HWND(control as *mut core::ffi::c_void);
                            window::post_message(control, WM_APP_COMMAND, 0, 0);
                        }
                        _ => return None,
                    }
                    Some(0)
                });
                let w = window::WindowBuilder::new(&class).create(handler)?;
                Ok((w, class))
            });
        match made {
            Ok((w, class)) => {
                let listens = pecofence_platform::clipboard::listen(w.hwnd());
                tracing::info!(listens, "plugins: the clipboard is listened to");
                self.light.clipboard = Some((w, class));
            }
            Err(e) => tracing::warn!(error = %e, "plugins: no clipboard listener"),
        }
    }

    /// The clipboard changed: the running plugins that may read it are told, unless its
    /// content is marked private.
    fn light_clipboard_changed(&mut self) {
        if pecofence_platform::clipboard::is_private() {
            return tracing::info!("clipboard changed, marked private: plugins are not told");
        }
        // The pages of web plugins that may read it.
        self.web_events("clipboard", Value::Null);
        let Some(api) = self.light.host.clone() else {
            return;
        };
        let readers: Vec<FenceId> = (self.light.running.keys())
            .filter(|f| {
                api.manifest(**f)
                    .is_some_and(|m| m.permissions.clipboard.reads())
            })
            .copied()
            .collect();
        tracing::debug!(plugins = readers.len(), "clipboard changed: plugins told");
        for fence in readers {
            self.light_send(host::Command::Event(fence, "clipboard", Value::Null));
        }
    }

    /// The media session is read while a plugin that may see it runs in a fence that shows (or
    /// in the background) or a web plugin's page that may see it is open; the same for the
    /// programs (`apps`, every 5 s).
    pub(super) fn sync_media(&mut self) {
        self.sync_media_keys();
        self.sync_seeing();
        // A page counts while it shows, or hidden with `background`.
        let pages: Vec<_> = self
            .fences
            .values()
            .flat_map(|w| w.webs())
            .filter(|w| w.runs())
            .collect();
        let media_page = pages.iter().any(|w| w.plugin.media);
        if self.light.host.is_none() && !media_page && !pages.iter().any(|w| w.plugin.apps) {
            return;
        }
        let api = self.light_host();
        let wants = |f: &FenceId, shown: bool| {
            let p = api.manifest(*f).map(|m| m.permissions.clone());
            p.is_some_and(|p| p.media.reads() && (shown || p.background))
        };
        let on = (self.light.running.iter()).any(|(f, (_, shown, ..))| wants(f, *shown));
        api.media
            .watch(on || media_page, self.control.hwnd().0 as isize);
        if !self.light.apps.0 && !self.apps_watchers().is_empty() {
            tracing::info!(
                "plugins: one may know of programs, they are read every 5 s from now on"
            );
            self.light.apps.0 = true;
            window::set_timer(self.control.hwnd(), TIMER_PLUGIN_APPS, APPS_EVERY_MS);
        }
    }

    /// The fences whose plugin may know of programs (`apps`) and runs in a fence that shows (or
    /// in the background), or whose web page runs.
    fn apps_watchers(&self) -> Vec<FenceId> {
        let Some(api) = self.light.host.as_ref() else {
            return Vec::new();
        };
        let wants = |f: &FenceId, shown: bool| {
            let p = api.manifest(*f).map(|m| m.permissions.clone());
            p.is_some_and(|p| !p.apps.is_empty() && (shown || p.background))
        };
        let running = self.light.running.iter();
        let mut fences: Vec<FenceId> = (running.filter(|(f, r)| wants(f, r.1)))
            .map(|(f, _)| *f)
            .collect();
        let pages = self
            .fences
            .values()
            .flat_map(|w| w.webs())
            .filter(|w| w.runs());
        fences.extend(pages.filter(|w| w.plugin.apps).map(|w| w.fence));
        fences.sort();
        fences.dedup();
        fences
    }

    /// `TIMER_PLUGIN_APPS`: the programs running and the one in front, read once for all the
    /// plugins on a worker thread; the reads stop when no plugin wants them.
    pub(super) fn poll_plugin_apps(&mut self) {
        if self.apps_watchers().is_empty() {
            self.light.apps.0 = false;
            return tracing::info!("plugins: none knows of programs now, the 5 s reads stop");
        }
        window::set_timer(self.control.hwnd(), TIMER_PLUGIN_APPS, APPS_EVERY_MS);
        let api = self.light_host();
        let (jobs, control) = (self.light.jobs.clone(), self.control.hwnd().0 as isize);
        let read = move || {
            // Read now, and kept as what `pf.apps` answers: calls and events agree.
            let super::light_host::Programs(running, front) = api.programs(true);
            let job: UiJob = Box::new(move |app: &mut App| app.plugin_apps_read(&running, front));
            Self::post_job(&jobs, control, job);
        };
        let spawned = std::thread::Builder::new()
            .name("pecofence-apps".into())
            .spawn(read);
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "plugins: no thread to read the programs");
        }
    }

    /// What each watching plugin may know of `running` and `front`; one whose part changed since
    /// the last read gets `apps` ({running, front}), its page too.
    fn plugin_apps_read(&mut self, running: &[String], front: Option<String>) {
        if !self.light.apps.0 {
            return;
        }
        for fence in self.apps_watchers() {
            let Some(m) = self.light_manifest(fence) else {
                continue;
            };
            let apps = &m.permissions.apps;
            let state = json!({
                "running": apps.iter().filter(|a| running.contains(&a.to_lowercase())).collect::<Vec<_>>(),
                "front": apps.iter().find(|a| front.as_deref() == Some(&*a.to_lowercase())),
            });
            let seen = &mut self.light.apps.1;
            if seen
                .insert(fence, state.clone())
                .is_some_and(|s| s != state)
            {
                tracing::info!(%fence, "plugin: a program of its apps started, ended or came to the front, it is told");
                self.plugin_event(fence, "apps", state.clone());
                self.web_event(fence, "apps", state);
            }
        }
    }

    /// Interface 3: the fences whose plugin may know where the pointer is (`pointer`) or where
    /// the focus and the caret are (`focus`), as `wants` and `page` say, and that show now (its
    /// plugin or its web page). A hidden fence is told nothing, `background` or not.
    fn seeing_watchers(
        &self,
        wants: fn(&pecofence_core::plugins::Permissions) -> bool,
        page: fn(&crate::web_plugin::Plugin) -> bool,
    ) -> Vec<FenceId> {
        let mut fences: Vec<FenceId> = match self.light.host.as_ref() {
            Some(api) => (self.light.running.iter())
                .filter(|(f, r)| {
                    let p = api.manifest(**f).map(|m| m.permissions.clone());
                    r.1 && p.is_some_and(|p| wants(&p))
                })
                .map(|(f, _)| *f)
                .collect(),
            None => Vec::new(),
        };
        let pages = self.fences.values().flat_map(|w| w.webs());
        fences.extend(
            pages
                .filter(|w| w.shows() && page(&w.plugin))
                .map(|w| w.fence),
        );
        fences.sort();
        fences.dedup();
        fences
    }

    /// Whether fence `fence` shows now (its plugin or its web page): `pf.pointer`, `pf.focus` and
    /// `pf.caret` answer null while it is hidden.
    pub(super) fn plugin_fence_shows(&self, fence: FenceId) -> bool {
        let light = self.light.running.get(&fence).is_some_and(|r| r.1);
        let page = self
            .fences
            .values()
            .flat_map(|w| w.webs())
            .any(|w| w.fence == fence && w.shows());
        light || page
    }

    /// The pointer and focus reads start with the first plugin that may know of them and shows.
    fn sync_seeing(&mut self) {
        let hwnd = self.control.hwnd();
        if !self.light.pointer.0
            && !self
                .seeing_watchers(|p| p.pointer, |w| w.pointer)
                .is_empty()
        {
            tracing::info!(
                "plugins: one may know where the pointer is, it is read 30 times a second from now on"
            );
            self.light.pointer.0 = true;
            window::set_timer(hwnd, TIMER_PLUGIN_POINTER, POINTER_EVERY_MS);
        }
        if !self.seeing_watchers(|p| p.focus, |w| w.focus).is_empty() {
            self.start_focus_reads();
        }
    }

    /// The focus thread: one long-lived thread (COM, its UI Automation object) reads the focus
    /// and the caret 10 times a second while they are wanted and hands each read to the UI
    /// thread (`plugin_focus_read`), which says when none wants them any more.
    fn start_focus_reads(&mut self) {
        let (wanted, running) = (self.light.focus.0.clone(), self.light.focus.1.clone());
        wanted.store(true, Ordering::Release);
        if running.swap(true, Ordering::AcqRel) {
            return;
        }
        tracing::info!(
            "plugins: one may know where the focus and the caret are, they are read 10 times a second from now on"
        );
        let api = self.light_host();
        let (jobs, control) = (self.light.jobs.clone(), self.control.hwnd().0 as isize);
        let ended = running.clone();
        let read = move || {
            // Made before the reader, so the reader's objects go first.
            let _com = pecofence_platform::com::MtaGuard::init();
            let mut reader = pecofence_platform::focus::Reader::default();
            loop {
                while wanted.load(Ordering::Acquire) {
                    let seen = api.focus_read(reader.read());
                    let job: UiJob = Box::new(move |app: &mut App| app.plugin_focus_read(seen));
                    Self::post_job(&jobs, control, job);
                    std::thread::sleep(FOCUS_EVERY);
                }
                running.store(false, Ordering::Release);
                // A start that came while this thread was ending found it running and started
                // none: this thread takes it up (unless another one runs by now).
                if !wanted.load(Ordering::Acquire) || running.swap(true, Ordering::AcqRel) {
                    break;
                }
            }
            drop(reader);
        };
        let spawned = std::thread::Builder::new()
            .name("pecofence-focus".into())
            .spawn(read);
        if let Err(e) = spawned {
            ended.store(false, Ordering::Release);
            tracing::warn!(error = %e, "plugins: no thread to read the focus");
        }
    }

    /// `TIMER_PLUGIN_POINTER`: where the pointer is; each watching plugin and page gets
    /// `pointer` ({x, y, monitor}) when it moved. The reads stop when none watches.
    pub(super) fn poll_plugin_pointer(&mut self) {
        let fences = self.seeing_watchers(|p| p.pointer, |w| w.pointer);
        if fences.is_empty() {
            self.light.pointer = (false, None);
            return tracing::info!("plugins: none knows where the pointer is now, its reads stop");
        }
        window::set_timer(self.control.hwnd(), TIMER_PLUGIN_POINTER, POINTER_EVERY_MS);
        let now = light_host::pointer_json();
        if self.light.pointer.1.as_ref() == Some(&now) {
            return;
        }
        self.light.pointer.1 = Some(now.clone());
        for fence in fences {
            self.plugin_event(fence, "pointer", now.clone());
            self.web_event(fence, "pointer", now.clone());
        }
    }

    /// A read of the focus thread: the watching plugins and pages get `focus` ({focus, caret})
    /// when either moved; with none watching, the thread is told to end.
    fn plugin_focus_read(&mut self, seen: light_host::Seen) {
        if !self.light.focus.0.load(Ordering::Acquire) {
            return;
        }
        if self.seeing_watchers(|p| p.focus, |w| w.focus).is_empty() {
            self.light.focus.0.store(false, Ordering::Release);
            self.light.focus.2 = None;
            // What was seen is old by the time anyone asks again.
            if let Some(api) = &self.light.host {
                api.focus_clear();
            }
            return tracing::info!(
                "plugins: none knows where the focus and the caret are now, their reads stop"
            );
        }
        let state = json!({
            "focus": light_host::rect_json(seen.0), "caret": light_host::rect_json(seen.1),
        });
        if self.light.focus.2.as_ref() == Some(&state) {
            return;
        }
        self.light.focus.2 = Some(state.clone());
        for fence in self.seeing_watchers(|p| p.focus, |w| w.focus) {
            self.plugin_event(fence, "focus", state.clone());
            self.web_event(fence, "focus", state.clone());
        }
    }

    /// The media session changed: the running plugins that may see it are told, and the pages.
    fn light_media_changed(&mut self) {
        self.web_events("media", Value::Null);
        let Some(api) = self.light.host.clone() else {
            return;
        };
        let told: Vec<FenceId> = (self.light.running.keys())
            .filter(|f| {
                api.manifest(**f)
                    .is_some_and(|m| m.permissions.media.reads())
            })
            .copied()
            .collect();
        tracing::debug!(plugins = told.len(), "media session changed: plugins told");
        for fence in told {
            self.light_send(host::Command::Event(fence, "media", Value::Null));
        }
    }

    /// `pf.folder.pick`: the user picks a folder the plugin fence may read, or with
    /// `folders: "readwrite"` read and write (kept in its settings under `__folders`); None when
    /// cancelled. A folder to write in is refused, with a message, when it is a link or junction
    /// or a file directly in it could not be written (plan v6 change 5).
    pub(super) fn pick_plugin_folder(&mut self, fence: FenceId) -> Value {
        let owner = self.window_for(fence).map(|w| w.hwnd());
        let writes = (self.light_manifest(fence)).is_some_and(|m| m.permissions.folders.writes());
        let title = if writes {
            pecofence_core::i18n::text("选择插件可以读写的文件夹")
        } else {
            pecofence_core::i18n::text("选择插件可以读取的文件夹")
        };
        let picked = pecofence_platform::filedialog::pick_folder(owner, title);
        let Ok(Some(path)) = picked else {
            tracing::info!(%fence, cancelled = picked.is_ok(), "plugin folder not picked");
            return Value::Null;
        };
        let link = std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink());
        let text = path.to_string_lossy();
        let refused = match std::fs::canonicalize(&path) {
            _ if !writes => None,
            _ if link => Some("a link or junction".to_string()),
            _ if text.starts_with(r"\\?\") || text.starts_with(r"\\.\") => {
                Some("a \\\\?\\ or \\\\.\\ path".to_string())
            }
            _ if light_host::share_of_this_computer(&text) => {
                Some("this computer's own folders over the network".to_string())
            }
            Ok(real) => {
                let forbidden = light_host::forbidden_places(&self.plugins_data());
                let child = real.join("x.txt");
                pecofence_core::folder_write::place_refusal(&child.to_string_lossy(), &forbidden)
            }
            Err(e) => Some(e.to_string()),
        };
        if let Some(why) = refused {
            tracing::info!(%fence, why, "plugin folder to write in refused");
            let text = pecofence_core::i18n::text(
                "插件不能写入这个文件夹。系统文件夹、程序文件夹、AppData、ProgramData、PecoFence 自己的文件夹、磁盘的根目录、你的用户文件夹本身、名字以点开头的文件夹，还有链接和目录连接点，都不能交给插件写入。请换一个文件夹，例如“文档”里的一个文件夹。",
            );
            pecofence_platform::window::warn(owner, text, "PecoFence");
            return Value::Null;
        }
        let path = path.to_string_lossy().to_string();
        self.remember_plugin_folder(fence, &path);
        tracing::info!(%fence, writes, "plugin folder picked");
        json!(path)
    }

    /// Puts `path` among the folders the user picked for plugin fence `fence` (`__folders`).
    fn remember_plugin_folder(&mut self, fence: FenceId, path: &str) {
        if let Some(spec) = self.state.config.scripts.get_mut(&fence) {
            let folders = spec
                .settings
                .entry("__folders")
                .or_insert_with(|| json!([]));
            if let Some(list) = folders.as_array_mut()
                && !list.contains(&json!(path))
            {
                list.push(json!(path));
            }
            self.state.mark_dirty();
            self.schedule_save();
        }
    }

    /// `pf.folder.pickFile(kinds)`: the user picks a file of one of `kinds` in Windows' file
    /// dialog (a playlist, say), and the folder that holds it becomes a folder the plugin may
    /// read, as if the user had picked it with `pf.folder.pick`: the dialog's title says so. The
    /// answer is the file's full path, None when cancelled (or when the name typed in the dialog
    /// is of another kind than asked for: its filter can be typed over).
    pub(super) fn pick_plugin_file(&mut self, fence: FenceId, kinds: &[String]) -> Value {
        let owner = self.window_for(fence).map(|w| w.hwnd());
        // A plugin with `folders: "readwrite"` may write in the folders the user picked, and the
        // folder of this file becomes one: the title says which of the two it is.
        let writes = (self.light_manifest(fence)).is_some_and(|m| m.permissions.folders.writes());
        let title = if writes {
            pecofence_core::i18n::text("选择一个文件：它所在的文件夹也会交给插件读写")
        } else {
            pecofence_core::i18n::text("选择一个文件：它所在的文件夹也会交给插件读取")
        };
        let patterns = kinds
            .iter()
            .map(|k| format!("*.{k}"))
            .collect::<Vec<_>>()
            .join(";");
        let picked = pecofence_platform::filedialog::open_file_of(owner, title, &patterns);
        let Ok(Some(path)) = picked else {
            tracing::info!(%fence, cancelled = picked.is_ok(), "plugin file not picked");
            return Value::Null;
        };
        let kind = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        let Some(folder) = path.parent().filter(|_| kinds.contains(&kind)) else {
            tracing::info!(%fence, kind, "plugin file of another kind than asked for refused");
            return Value::Null;
        };
        self.remember_plugin_folder(fence, &folder.to_string_lossy());
        tracing::info!(%fence, kind, writes, "plugin file picked");
        json!(path.to_string_lossy())
    }

    /// The folders the user picked for plugin fence `fence`.
    pub(super) fn plugin_folders(&self, fence: FenceId) -> Vec<String> {
        let spec = self.state.config.scripts.get(&fence);
        let folders = spec.and_then(|s| s.settings.get("__folders")?.as_array().cloned());
        let folders = folders.unwrap_or_default().into_iter();
        folders
            .filter_map(|f| f.as_str().map(str::to_string))
            .collect()
    }

    /// The folders the user picked in any fence of fence `fence`'s plugin (`pf.run` runs no
    /// program in one: the plugin could have written it there).
    pub(super) fn plugin_folders_of_plugin(&self, fence: FenceId) -> Vec<String> {
        let Some(path) = self
            .state
            .config
            .scripts
            .get(&fence)
            .map(|s| s.path.clone())
        else {
            return Vec::new();
        };
        let scripts = self.state.config.scripts.iter();
        let fences: Vec<FenceId> = (scripts.filter(|(_, s)| s.path == path))
            .map(|(f, _)| *f)
            .collect();
        fences
            .into_iter()
            .flat_map(|f| self.plugin_folders(f))
            .collect()
    }

    /// The device addresses the user typed for plugin fence `fence` (its `device` settings, of
    /// the keys its installed manifest declares).
    pub(super) fn plugin_devices(&mut self, fence: FenceId) -> Vec<String> {
        let (Some(m), Some(spec)) = (
            self.light_manifest(fence),
            self.state.config.scripts.get(&fence),
        ) else {
            return Vec::new();
        };
        let saved = pecofence_core::plugins::fence_settings(&m, &spec.settings);
        let devices = m.settings.iter().filter(|s| s.kind == "device");
        let typed = devices.filter_map(|s| saved.get(&s.key)?.as_str());
        typed.map(str::to_string).collect()
    }

    /// `pf.notify`: PecoFence's corner card with the plugin's name, and a system sound.
    pub(super) fn plugin_notify(&mut self, fence: FenceId, title: &str, body: &str, sound: bool) {
        let id = self
            .light_manifest(fence)
            .map(|m| m.id.clone())
            .unwrap_or_default();
        let title = format!("{} · {title}", self.plugin_name(&id));
        self.light.notice = None;
        let shown = crate::notice::Notice::show(
            &self.ctx,
            &title,
            body,
            pecofence_core::i18n::text("知道了"),
            crate::notice::locale(),
            &self.notice_avoid_rects(),
        );
        match shown {
            Ok(notice) => self.light.notice = Some(notice),
            Err(e) => tracing::warn!(error = %e, "plugin notice not shown"),
        }
        if sound {
            windows_core::link!("user32.dll" "system" fn MessageBeep(kind: u32) -> i32);
            // SAFETY: plain FFI call: the system's information sound (MB_ICONASTERISK).
            unsafe { MessageBeep(0x40) };
        }
        tracing::info!(%fence, plugin = id, sound, "plugin notice shown");
    }
}

const WM_CLIPBOARDUPDATE: u32 = 0x031D;

#[cfg(test)]
mod tests {
    use super::typed_settings;
    use serde_json::json;

    #[test]
    fn a_setting_left_empty_is_not_one_the_user_typed() {
        let saved = |v: serde_json::Value| v.as_object().cloned().unwrap();
        assert_eq!(typed_settings(&saved(json!({}))), 0);
        assert_eq!(typed_settings(&saved(json!({ "city": "" }))), 0);
        assert_eq!(
            typed_settings(&saved(json!({ "city": "  ", "note": null }))),
            0
        );
        assert_eq!(typed_settings(&saved(json!({ "city": "北京" }))), 1);
        // A choice, a number, and the devices and secrets kept under their own keys.
        let full = json!({ "city": "Tokyo", "units": false, "days": 0, "__devices": { "host": "nas.local" }, "__secrets": {} });
        assert_eq!(typed_settings(&saved(full)), 4);
    }
}
