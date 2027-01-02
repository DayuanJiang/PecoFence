//! 小工具: fences that show a tool in place of desktop items. 便签与待办 shows lines of text (a
//! line starting with `[ ]` is a to-do whose check box ticks with a click); 时钟与日期 shows the
//! time and date.

use super::*;
use crate::fence_window::{ScriptRowView, ScriptTarget, ScriptView};
use crate::rename::RenameTarget;
use crate::scripts::Outcome;
use pecofence_core::{FenceTool, ScriptSpec};
use std::collections::HashMap;
use std::time::Instant;

/// The entries of 新建小工具 (tray and fence menus): 从插件商店添加… and up to 9 installed plugins.
/// The menus reserve this many command ids.
pub(super) const TOOL_MENU_ENTRIES: u32 = 10;

/// 脚本栅栏 at run time (nothing of it is saved): each fence's last result and when it came,
/// the fences whose script is running (with the script it runs), when each is next due, a
/// click that came while its script ran, and the streaming scripts that keep running.
pub(super) struct ScriptRuns {
    last: HashMap<FenceId, (Outcome, i64)>,
    running: HashMap<FenceId, String>,
    due: HashMap<FenceId, Instant>,
    /// The runs clicks asked for while the script was running (their `action=`, None for a
    /// plain refresh), in order: each starts when the run before it ends.
    pending: HashMap<FenceId, std::collections::VecDeque<Option<String>>>,
    /// Streaming scripts: the script, the start's number (a late end of an earlier start is
    /// not this one's) and the process.
    streams: HashMap<FenceId, (String, u64, crate::scripts::Stream)>,
    next_stream: u64,
    /// PecoFence quits (`App::ask_scripts_to_end`): no script starts any more.
    pub(super) ending: Option<EndingScripts>,
    /// What the header of each fence's script asked for when the script was started last, and
    /// the content size a streaming script was told last.
    wants: HashMap<FenceId, pecofence_core::script_output::Wants>,
    told_size: HashMap<FenceId, (u32, u32)>,
    /// What was typed in a script fence's text boxes (each box's action and its text): shown in
    /// the box until the script has had it and prints again.
    typed: HashMap<FenceId, Vec<(String, String)>>,
    /// The runs PecoFence started by itself (the interval came round) and when: their footer
    /// goes on showing the last run's time until the run has taken [`QUIET_RUN`], so a
    /// script that answers at once does not make the footer blink at every run.
    quiet: HashMap<FenceId, Instant>,
    /// New rows of script and plugin fences kept aside while their pictures are decoded
    /// (`App::hold_rows`).
    pub(super) rows_waiting: HashMap<FenceId, RowsWaiting>,
    /// Per fence window (its host): the fence whose tool view it was last told
    /// (`App::push_tool_view`). Another fence's rows are no new rows of the same view.
    tool_shown: std::cell::RefCell<HashMap<FenceId, FenceId>>,
    tx: std::sync::mpsc::Sender<ScriptMsg>,
    rx: std::sync::mpsc::Receiver<ScriptMsg>,
}

/// New rows of a script or plugin fence that wait for their pictures: since when, the number
/// its window gave the wait, and what is shown once the pictures are decoded.
pub(super) struct RowsWaiting {
    since: Instant,
    serial: u32,
    /// The fence window that decodes the pictures: the rows are shown when it goes.
    window: isize,
    content: RowsContent,
    /// The newest rows that came meanwhile (a script that keeps printing): they have their
    /// turn when `content` is shown; rows between the two were overtaken and are not shown.
    next: Option<RowsContent>,
    /// How many rows `next` overtook.
    overtaken: u32,
}

pub(super) enum RowsContent {
    /// A script's output and when it came.
    Script(Outcome, i64),
    /// A plugin's view: the number of its start, its rows, its menu and its caption.
    Plugin(
        u32,
        Vec<ScriptRowView>,
        Vec<pecofence_plugin_host::view::MenuItem>,
        Option<String>,
    ),
}

/// How long a run PecoFence started by itself goes on without 「正在运行…」 in the footer.
const QUIET_RUN: std::time::Duration = std::time::Duration::from_secs(1);

/// What the script workers send back.
enum ScriptMsg {
    /// A run ended (`ms` it took).
    Ran {
        id: FenceId,
        outcome: Outcome,
        at: i64,
        ms: u128,
    },
    /// A streaming script printed a block or ended.
    Stream {
        id: FenceId,
        start: u64,
        event: crate::scripts::StreamEvent,
        at: i64,
    },
    /// A row's `run=` program ended and the row asked for `refresh=true`.
    Refresh(FenceId),
}

impl Default for ScriptRuns {
    fn default() -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        Self {
            last: HashMap::new(),
            running: HashMap::new(),
            due: HashMap::new(),
            pending: HashMap::new(),
            streams: HashMap::new(),
            wants: HashMap::new(),
            told_size: HashMap::new(),
            typed: HashMap::new(),
            next_stream: 0,
            ending: None,
            quiet: HashMap::new(),
            rows_waiting: HashMap::new(),
            tool_shown: Default::default(),
            tx,
            rx,
        }
    }
}

/// The scripts that kept running when the quit began, their input closed.
pub(crate) struct EndingScripts {
    asked: Instant,
    streams: Vec<crate::scripts::Stream>,
}

impl EndingScripts {
    pub(super) fn running(&self) -> usize {
        self.streams.iter().filter(|s| s.running()).count()
    }

    /// Gives the scripts the rest of a second, counted from the begin of the quit, to end by
    /// themselves (one that keeps files only while it runs removes them), and ends the ones
    /// that still run then. For the end of `main`, when no window is left to stand still.
    pub(crate) fn wait(self) {
        const GRACE: std::time::Duration = std::time::Duration::from_millis(1000);
        if self.streams.is_empty() {
            return;
        }
        let more = || self.running() > 0 && self.asked.elapsed() < GRACE;
        if super::items::opens_under_way() > 0 {
            // Windows calls into this thread for an open it still has.
            window::pump_while(more, GRACE);
        }
        // Else no message is taken: one for Settings would wait for a browser that is silent.
        while more() {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        tracing::info!(
            scripts = self.streams.len(),
            still_running = self.running(),
            asked_ms = self.asked.elapsed().as_millis() as u64,
            "quit: streaming scripts asked to end; the ones still running are ended now"
        );
    }
}

/// A tool fence to make and what it starts with.
pub(super) enum NewTool {
    /// A note with this text.
    Note(String),
    Clock,
    /// A script fence running this file.
    Script(String),
}

impl NewTool {
    fn tool(&self) -> FenceTool {
        match self {
            Self::Note(_) => FenceTool::Note,
            Self::Clock => FenceTool::Clock,
            Self::Script(_) => FenceTool::Script,
        }
    }
}

impl App {
    /// 对话框跳转 follows its switch.
    pub(super) fn sync_dialog_jump(&self) {
        let settings = &self.state.config.settings;
        self.sync_file_managers();
        crate::dialog_jump::set_enabled(settings.tools.dialog_jump, self.control.hwnd());
        self.sync_dialog_jump_offer();
    }

    /// Makes a tool fence at `rect` (physical px; None = a free spot near (`x`, `y`)), titled
    /// `title` or after the tool, switching the tool on first. None when the fence limit is
    /// reached or no monitor is connected.
    pub(super) fn create_tool_fence(
        &mut self,
        tool: NewTool,
        title: Option<&str>,
        rect: Option<RECT>,
        x: i32,
        y: i32,
    ) -> Option<FenceId> {
        let kind = tool.tool();
        if !self.fence_room_or_notice() {
            return None;
        }
        if self.held_scripts_wait() {
            // Switching 小工具 on for this fence would start the scripts of an imported
            // configuration: the user turns the switch himself, on the page that lists them.
            tracing::info!(
                ?kind,
                "new tool fence refused: imported scripts wait for 小工具"
            );
            self.open_settings_page("tools", None);
            self.settings_error(super::settings::scripts_held_text());
            return None;
        }
        self.ensure_tool_on(kind);
        let (w, h) = match kind {
            FenceTool::Note => (280.0, 240.0),
            FenceTool::Clock => (240.0, 140.0),
            FenceTool::Script => (280.0, 160.0),
        };
        let rect = rect.unwrap_or_else(|| self.place_new_tool(w, h, x, y));
        let default_title = match &tool {
            NewTool::Note(_) => pecofence_core::i18n::text("便签").to_string(),
            NewTool::Clock => pecofence_core::i18n::text("时钟").to_string(),
            // The title the script asks for, else its file name.
            NewTool::Script(path) => crate::scripts::title_of(std::path::Path::new(path))
                .or_else(|| {
                    std::path::Path::new(path)
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                })
                .unwrap_or_else(|| pecofence_core::i18n::text("脚本").to_string()),
        };
        let title = title
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_string)
            .unwrap_or(default_title);
        let id = match &tool {
            NewTool::Note(text) => self.state.new_note(&title, rect, text)?,
            _ => self.state.new_tool_fence(&title, rect, kind)?,
        };
        if let NewTool::Script(path) = &tool {
            self.state.config.scripts.insert(id, ScriptSpec::new(path));
            self.state.mark_dirty();
        }
        self.resync_windows();
        self.show_new_fence(id);
        self.schedule_save();
        if kind == FenceTool::Script {
            self.start_script(id);
        }
        Some(id)
    }

    /// Where a new tool fence of `w` x `h` DIPs goes: a free spot near (`x`, `y`), or, made
    /// from the settings page, a spot its window does not cover (`place_clear_of`).
    pub(super) fn place_new_tool(&self, w: f32, h: f32, x: i32, y: i32) -> RECT {
        self.tool_clear_of
            .and_then(|win| self.place_clear_of(w, h, win))
            .unwrap_or_else(|| self.place_new_fence_dip(w, h, x, y, None))
    }

    /// 脚本栅栏 for `fence get` / `fence list`: the script and its last run.
    pub(super) fn script_dto(&self, id: FenceId) -> Option<pecofence_ipc::ScriptDto> {
        let spec = self.state.config.scripts.get(&id)?;
        // A plugin that cannot run: the sentence its fence shows in place of rows.
        let plugin = super::plugins::plugin_id(&spec.path);
        if let Some(text) = plugin.and_then(|p| self.plugin_blocked_text(p)) {
            return Some(pecofence_ipc::ScriptDto {
                path: spec.path.clone(),
                interval_minutes: spec.interval_minutes,
                outcome: None,
                output: Some(text),
                last_run: None,
                running: false,
            });
        }
        // A light plugin: the texts of its rows, or why it stopped.
        if let Some(view) = self.web_stopped_view(id).or_else(|| self.light_view(id)) {
            // A row of cells shows their texts (its own is not drawn), a row of spans theirs.
            let text: Vec<String> = (view.rows.iter())
                .map(|r| match r.cells.as_slice() {
                    [] if r.text.is_empty() => r.spans.iter().map(|s| s.text.as_str()).collect(),
                    [] => r.text.clone(),
                    cells => cells
                        .iter()
                        .map(|c| c.text.as_str())
                        .collect::<Vec<_>>()
                        .join(" "),
                })
                .collect();
            return Some(pecofence_ipc::ScriptDto {
                path: spec.path.clone(),
                interval_minutes: spec.interval_minutes,
                outcome: None,
                output: Some(text.join("\n")),
                last_run: None,
                running: self.light.running.contains_key(&id),
            });
        }
        let last = self.script_runs.last.get(&id);
        let outcome = last.map(|(o, _)| match o {
            Outcome::Done(_) => "done",
            Outcome::Failed { .. } => "failed",
            Outcome::TimedOut => "timedOut",
            Outcome::Missing => "missing",
            Outcome::Unsupported => "unsupported",
            Outcome::NotStarted(_) => "notStarted",
        });
        let output = last.and_then(|(o, _)| match o {
            Outcome::Done(t) => Some(t.clone()),
            // As before the two were kept apart: the error text of a run that printed nothing.
            Outcome::Failed { text, error, .. } => {
                Some(if text.is_empty() { error } else { text }.clone())
            }
            _ => None,
        });
        Some(pecofence_ipc::ScriptDto {
            path: spec.path.clone(),
            interval_minutes: spec.interval_minutes,
            outcome: outcome.map(str::to_string),
            output,
            last_run: last.map(|(_, at)| *at),
            // A streaming script runs as long as it is in `streams`.
            running: self.script_runs.running.contains_key(&id)
                || self.script_runs.streams.contains_key(&id),
        })
    }

    /// 小工具 is off and scripts of an imported configuration wait for the user to turn it on
    /// (see `ScriptSpec::held`): nothing else may turn it on.
    pub(super) fn held_scripts_wait(&self) -> bool {
        !self.state.config.settings.tools.enabled && !self.state.config.held_scripts().is_empty()
    }

    /// Switches 小工具 on in the settings when it is off (a new tool fence would have no
    /// window otherwise).
    pub(super) fn ensure_tool_on(&mut self, tool: FenceTool) {
        if tool.enabled(&self.state.config.settings.tools) {
            return;
        }
        let mut settings = self.state.config.settings.clone();
        settings.tools.enabled = true;
        self.apply_settings(settings, "new tool fence");
    }

    /// Whether the desktop has a clock already (there is one at most).
    pub(super) fn has_clock(&self) -> bool {
        self.state
            .fences()
            .iter()
            .any(|f| f.tool == Some(FenceTool::Clock))
    }

    /// A clock fence near (`x`, `y`), unless the desktop has one.
    pub(super) fn new_clock_near(&mut self, x: i32, y: i32) {
        if self.has_clock() {
            tracing::info!("new clock skipped: the desktop has one");
            return;
        }
        self.create_tool_fence(NewTool::Clock, None, None, x, y);
    }

    /// 时钟与日期: the system time, the time zone or the region's time format changed (`why`).
    /// Every clock shows the new time now; it waited for its next tick, up to a minute.
    pub(super) fn refresh_clocks(&self, why: &'static str) {
        self.light_time_changed();
        self.web_events("timechange", serde_json::Value::Null);
        let drawn = self.fences.values().filter(|w| w.clock_changed()).count();
        if drawn > 0 {
            tracing::debug!(clocks = drawn, why, "clocks drawn again");
        }
    }

    /// Adds 新建小工具 to `menu` (the tray's or a fence's), command ids from `base`: a submenu of
    /// the installed plugins and, under a line, 从插件商店添加…. With no plugin installed it is
    /// one row, 新建小工具…, that does what 从插件商店添加… does.
    pub(super) fn add_new_tool(&self, menu: &PopupMenu, base: u32) {
        let plugins = self.tool_menu_plugins();
        if plugins.is_empty() {
            let name = pecofence_core::i18n::text("新建小工具…");
            menu.item(base, name, false, false);
        } else {
            let sub = PopupMenu::new();
            for (i, (name, _)) in plugins.iter().enumerate() {
                sub.item(base + 1 + i as u32, name, false, false);
            }
            let store = pecofence_core::i18n::text("从插件商店添加…");
            sub.separator().item(base, store, false, false);
            menu.submenu(pecofence_core::i18n::text("新建小工具"), sub);
        }
        menu.icon(super::menus::glyph::CODE);
    }

    /// The installed plugins 新建小工具 offers (a taken-down one left out), by their name.
    fn tool_menu_plugins(&self) -> Vec<(String, String)> {
        let installed = self.plugins.installed.iter();
        let installed = installed.filter(|(_, p)| p.usable() && !p.has_no_fence());
        let mut list: Vec<_> = installed
            .map(|(id, _)| (self.plugin_name(id), id.clone()))
            .collect();
        list.sort();
        list.truncate(TOOL_MENU_ENTRIES as usize - 1);
        list
    }

    /// The entry of `add_new_tool`, for a fence near (`x`, `y`): 设置 › 小工具's plugin list, or
    /// a fence of an installed plugin.
    pub(super) fn new_tool_command(&mut self, index: u32, x: i32, y: i32) {
        match index {
            0 => self.open_settings_page("tools", Some("plugins")),
            i => {
                let id = self.tool_menu_plugins().into_iter().nth(i as usize - 1);
                tracing::info!(index, id = ?id.as_ref().map(|p| &p.1), "新建小工具: a plugin fence");
                if let Some((_, id)) = id {
                    self.new_plugin_fence(&id, x, y);
                }
            }
        }
    }

    /// Pushes what each window's shown fence needs of its tool (note text, clock seconds),
    /// after the tool settings changed.
    pub(super) fn refresh_tool_views(&mut self) {
        let hosts: Vec<FenceId> = self.fences.keys().copied().collect();
        for host in hosts {
            self.push_tool_view(host);
        }
    }

    /// After an event of fence `fence`'s tool (a run began or ended, new rows, another script):
    /// its window takes the tool view again when it shows that fence. The tool of a hidden tab
    /// pushes nothing: a hidden script that prints every second made the window build and
    /// compare the view of the tab shown each time. Its rows are shown when its tab is.
    pub(super) fn push_tool_view_of(&self, fence: FenceId) {
        let host = self.state.host_of(fence);
        if (self.fences.get(&host)).is_some_and(|w| w.active_fence() == fence) {
            self.push_tool_view(host);
        }
    }

    /// What the fence `host`'s window shows has of a tool: a note's text, a clock, a script's
    /// or plugin's rows, a web plugin's page; none of them for a fence of icons. Called after
    /// `set_tabs` whenever the window may show another fence.
    pub(super) fn push_tool_view(&self, host: FenceId) {
        let Some(w) = self.fences.get(&host) else {
            return;
        };
        let shown = w.active_fence();
        let tool = self.state.fence(shown).and_then(|f| f.tool);
        // 小工具 switched off: the tool keeps its tab and says so in one line. Nothing of it
        // runs (`run_due_scripts`, `sync_streams`, `web_plugin_of`) and nothing of it shows.
        let off = tool.is_some_and(|t| !t.enabled(&self.state.config.settings.tools));
        // A tool is drawn in place of the icons: those of the tab shown before leave the
        // view (after `set_tabs`, whose content swap draws them once more on their way out).
        if tool.is_some() && w.item_count() > 0 {
            w.set_items(Vec::new());
        }
        // The window shows another fence than at the last push: the rows of the one before
        // go first, and their scroll offset, hover and held slider with them (new rows of
        // the same fence keep those).
        let was = (self.script_runs.tool_shown.borrow_mut()).insert(host, shown);
        if was != Some(shown) {
            tracing::debug!(%host, fence = %shown, ?tool, off, "tool view: the window shows another fence than at the last push, rows of the one before are cleared first (tool: None for a fence of icons; off: 小工具 is switched off)");
            w.set_script(None);
        }
        // The pages the window keeps for its web tabs: those that may no longer run go.
        self.drop_ended_web_pages(w);
        let note = self.state.note_text(shown).filter(|_| !off);
        w.set_note(note.map(str::to_string));
        let seconds = self.state.config.settings.tools.clock_seconds;
        w.set_clock((tool == Some(FenceTool::Clock) && !off).then_some(seconds));
        let web = (tool == Some(FenceTool::Script))
            .then(|| self.web_plugin_of(shown))
            .flatten();
        match web {
            Some(plugin) => {
                w.set_plugin_drop(self.plugin_takes_drops(shown));
                self.push_web_view(w, host, shown, &plugin.id)
            }
            None => {
                // No page to close here: the window parked the page of the tab shown before
                // (`set_tabs`), and the page of a fence that is no web plugin any more went
                // above.
                w.set_plugin_drop(self.plugin_takes_drops(shown).filter(|_| !off));
                // A plugin that cannot run says so in its fence: a fence that took the
                // height of the plugin's one row grows to show the message (said before the
                // view is set, which draws it).
                let blocked = (self.state.config.scripts.get(&shown))
                    .and_then(|spec| super::plugins::plugin_id(&spec.path))
                    .is_some_and(|id| self.plugin_blocked_text(id).is_some());
                w.grow_to_rows(blocked && !off);
                let rows = match tool {
                    Some(_) if off => Some(ScriptView {
                        rows: ScriptRowView::plain(pecofence_core::i18n::text(
                            "小工具已关闭。在“设置 › 小工具”里可以重新打开。",
                        )),
                        ..ScriptView::default()
                    }),
                    Some(FenceTool::Script) => Some(self.script_view(shown)),
                    _ => None,
                };
                w.set_script(rows);
            }
        }
    }

    /// 脚本栅栏: what fence `id` shows: the last output (or what went wrong) and a footer with
    /// the script's name and when it last ran.
    fn script_view(&self, id: FenceId) -> ScriptView {
        use pecofence_core::i18n;
        let Some(spec) = self
            .state
            .config
            .scripts
            .get(&id)
            .filter(|s| !s.path.is_empty())
        else {
            return ScriptView {
                keys: false,
                dblclick: false,
                rows: ScriptRowView::plain(i18n::text(
                    "还没有选择脚本。右键这个栅栏，选“选择脚本…”。",
                )),
                footer: String::new(),
                footer_short: String::new(),
                quiet: false,
                caption: None,
                run: 0,
                old_sizes: false,
            };
        };
        let plugin = super::plugins::plugin_id(&spec.path);
        let name = match plugin {
            Some(id) => self.plugin_name(id),
            None => std::path::Path::new(&spec.path)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| spec.path.clone()),
        };
        // A plugin that is not installed (an import, a restore) or was taken down says so.
        if let Some(text) = plugin.and_then(|id| self.plugin_blocked_text(id)) {
            return ScriptView {
                keys: false,
                dblclick: false,
                rows: ScriptRowView::plain(&text),
                footer: name,
                footer_short: String::new(),
                quiet: false,
                caption: None,
                run: 0,
                old_sizes: false,
            };
        }
        if let Some(view) = plugin.and_then(|_| self.light_view(id)) {
            return view;
        }
        // A run started by the interval says so only once it has taken a while.
        let running = self.script_runs.running.contains_key(&id)
            && self
                .script_runs
                .quiet
                .get(&id)
                .is_none_or(|begun| begun.elapsed() >= QUIET_RUN);
        let Some((outcome, at)) = self.script_runs.last.get(&id) else {
            // The first run: the body says that it runs, where the rows will be.
            return ScriptView {
                keys: false,
                dblclick: false,
                rows: Vec::new(),
                footer: name,
                footer_short: String::new(),
                quiet: true,
                caption: None,
                run: 0,
                old_sizes: false,
            };
        };
        let when = pecofence_platform::fileinfo::format_local_time(*at);
        // The body holds the output, or what went wrong; the footer names the script and says
        // when it ran.
        let (text, status) = match outcome {
            Outcome::Done(text) => (text.clone(), Some(i18n::format("{0} 更新", &[when]))),
            Outcome::Failed { code, text, .. } => (
                text.clone(),
                Some(i18n::format(
                    "{0} 运行出错（退出代码 {1}）",
                    &[
                        when,
                        code.map_or_else(|| "?".to_string(), |c| c.to_string()),
                    ],
                )),
            ),
            Outcome::TimedOut => (
                i18n::format("{0} 超过 10 秒没有结束，已停止", &[when]),
                None,
            ),
            Outcome::Missing => (i18n::text("找不到这个文件").to_string(), None),
            Outcome::Unsupported => (
                i18n::text("不能运行这种文件（支持 .ps1、.py、.cmd、.bat、.js、.exe）").to_string(),
                None,
            ),
            Outcome::NotStarted(_) => (
                i18n::text("无法启动，检查是否装了运行它的程序（如 Python）").to_string(),
                None,
            ),
        };
        // The status alone, for a fence too narrow for the script's name before it.
        let (status, short) = match (running, status) {
            (true, _) => (
                i18n::format("{0} · 正在运行…", &[name]),
                i18n::text("正在运行…").to_string(),
            ),
            (false, Some(status)) => (format!("{name} · {status}"), status),
            (false, None) => (name, String::new()),
        };
        let hide_footer = matches!(outcome, Outcome::Done(_))
            && (self.script_runs.wants.get(&id)).is_some_and(|w| w.no_footer);
        // Only a finished run's output is read as rows with actions; an error shows as text.
        let rows = match outcome {
            Outcome::Done(_) => self.script_rows(id).unwrap_or_default(),
            // What went wrong first, then what the script printed until it failed.
            Outcome::Failed { error, .. } => {
                ScriptRowView::failed(pecofence_core::script_output::error_line(error), &text)
            }
            _ => ScriptRowView::plain(&text),
        };
        ScriptView {
            keys: false,
            dblclick: false,
            rows,
            footer: if hide_footer { String::new() } else { status },
            footer_short: if hide_footer { String::new() } else { short },
            quiet: false,
            caption: None,
            run: 0,
            old_sizes: false,
        }
    }

    /// The rows of what script fence `id`'s script printed, with the text typed in one of its
    /// boxes since. None: it has printed nothing yet, or its last run failed.
    pub(super) fn script_rows(&self, id: FenceId) -> Option<Vec<ScriptRowView>> {
        let Some((Outcome::Done(text), _)) = self.script_runs.last.get(&id) else {
            return None;
        };
        let mut rows = ScriptRowView::from_output(text);
        for (action, typed) in self.script_runs.typed.get(&id).into_iter().flatten() {
            ScriptRowView::set_typed(&mut rows, action, typed);
        }
        Some(rows)
    }

    /// Runs every script fence whose interval has passed (and those never run yet). Called by
    /// the minute housekeeping, and at once after a change that wants a fresh result.
    pub(super) fn run_due_scripts(&mut self) {
        self.sync_streams();
        if !self.state.config.settings.tools.enabled {
            return;
        }
        let now = Instant::now();
        let due: Vec<FenceId> = self
            .state
            .fences()
            .iter()
            .filter(|f| f.tool == Some(FenceTool::Script))
            .map(|f| f.id)
            .filter(|id| !self.script_runs.running.contains_key(id))
            .filter(|id| !self.script_runs.streams.contains_key(id))
            .filter(|id| !self.light_runs(*id))
            .filter(|id| self.script_runs.due.get(id).is_none_or(|&at| at <= now))
            .collect();
        for id in due {
            // Not the first run: its footer has a time to go on showing.
            if self.script_runs.last.contains_key(&id) {
                self.script_runs.quiet.insert(id, now);
                window::set_timer(
                    self.control.hwnd(),
                    TIMER_SCRIPT_QUIET,
                    QUIET_RUN.as_millis() as u32 + 20,
                );
            }
            self.start_script(id);
        }
    }

    /// `TIMER_SCRIPT_QUIET`: the runs started by the interval that are still going after
    /// [`QUIET_RUN`] say 「正在运行…」 in their footer now.
    pub(super) fn show_long_script_runs(&mut self) {
        let late: Vec<FenceId> = self
            .script_runs
            .quiet
            .iter()
            .filter(|(_, begun)| begun.elapsed() >= QUIET_RUN)
            .map(|(id, _)| *id)
            .collect();
        for id in &late {
            self.script_runs.quiet.remove(id);
            if self.script_runs.running.contains_key(id) {
                tracing::debug!(%id, "script fence: the run takes long, the footer says it is running");
                self.push_tool_view_of(*id);
            }
        }
        if !self.script_runs.quiet.is_empty() {
            window::set_timer(self.control.hwnd(), TIMER_SCRIPT_QUIET, 200);
        }
    }

    /// Starts fence `id`'s script on a worker thread; the result comes back through
    /// `WM_APP_SCRIPT_DONE` ([`Self::drain_scripts`]).
    pub(super) fn start_script(&mut self, id: FenceId) {
        self.start_script_with(id, None);
    }

    /// Runs fence `id`'s script, telling it `action` (a clicked row's `action=`). A run still
    /// going keeps the click for when it ends; a streaming script gets the action on its input.
    pub(super) fn start_script_with(&mut self, id: FenceId, action: Option<String>) {
        if self.script_runs.ending.is_some() {
            return;
        }
        let Some(spec) = self.state.config.scripts.get(&id).cloned() else {
            return;
        };
        if spec.path.is_empty() || !self.state.config.settings.tools.enabled {
            return;
        }
        if self.web_plugin_of(id).is_some() {
            return;
        }
        if spec.held {
            // From an imported configuration and not allowed yet, whatever the switch says.
            tracing::debug!(%id, "script fence not started: held since the import");
            return;
        }
        let path = self.script_file(&spec.path);
        if let Some(plugin) = super::plugins::plugin_id(&spec.path) {
            if path.is_file() {
                self.start_light(id, plugin, &path);
            } else {
                tracing::debug!(%id, "script fence not started: its plugin is not installed or was taken down");
            }
            return self.push_tool_view_of(id);
        }
        if crate::scripts::is_streamable(&path) {
            self.start_stream(id, &spec, action);
            return;
        }
        if self.script_runs.running.contains_key(&id) {
            // A click while the script runs waits its turn; refreshes in a row count once.
            let queue = self.script_runs.pending.entry(id).or_default();
            if (action.is_some() || queue.back() != Some(&None)) && queue.len() < 32 {
                queue.push_back(action);
            }
            return;
        }
        let interval = std::time::Duration::from_secs(u64::from(spec.interval_minutes.max(1)) * 60);
        // Due again a little before the full interval: the minute housekeeping that checks is
        // coalesced by up to five seconds.
        self.script_runs.due.insert(
            id,
            Instant::now() + interval.saturating_sub(std::time::Duration::from_secs(10)),
        );
        self.script_runs.running.insert(id, spec.path.clone());
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        tracing::info!(
            %id,
            ext,
            interval_min = spec.interval_minutes,
            action = action.is_some(),
            "script fence run started"
        );
        self.script_runs
            .wants
            .insert(id, crate::scripts::wants(&path));
        let env = self.script_env(id, action.unwrap_or_default());
        let tx = self.script_runs.tx.clone();
        let control = self.control.hwnd().0 as isize;
        let started = std::thread::Builder::new()
            .name("pecofence-script".into())
            .spawn(move || {
                let begun = Instant::now();
                let outcome = crate::scripts::run(&path, &env);
                let _ = tx.send(ScriptMsg::Ran {
                    id,
                    outcome,
                    at: pecofence_core::now_unix(),
                    ms: begun.elapsed().as_millis(),
                });
                window::post_message(
                    HWND(control as *mut core::ffi::c_void),
                    crate::commands::WM_APP_SCRIPT_DONE,
                    0,
                    0,
                );
            });
        if let Err(e) = started {
            tracing::warn!(%id, error = %e, "script thread failed");
            self.script_runs.running.remove(&id);
        }
        self.push_tool_view_of(id);
    }

    /// A streaming script for fence `id`: started when it is not running; a running one gets
    /// `action` as a line on its input.
    fn start_stream(&mut self, id: FenceId, spec: &ScriptSpec, action: Option<String>) {
        let running = self
            .script_runs
            .streams
            .get(&id)
            .is_some_and(|(p, _, _)| *p == spec.path);
        if !running {
            let wants = crate::scripts::wants(&self.script_file(&spec.path));
            self.script_runs.wants.insert(id, wants);
            let start = self.script_runs.next_stream;
            self.script_runs.next_stream += 1;
            let env = self.script_env(id, String::new());
            self.script_runs.told_size.insert(id, env.size);
            let tx = self.script_runs.tx.clone();
            let control = self.control.hwnd().0 as isize;
            let started =
                crate::scripts::Stream::start(&self.script_file(&spec.path), &env, move |event| {
                    let _ = tx.send(ScriptMsg::Stream {
                        id,
                        start,
                        event,
                        at: pecofence_core::now_unix(),
                    });
                    window::post_message(
                        HWND(control as *mut core::ffi::c_void),
                        crate::commands::WM_APP_SCRIPT_DONE,
                        0,
                        0,
                    );
                });
            match started {
                Ok(stream) => {
                    tracing::info!(%id, start, ?wants, theme = env.theme, size = ?env.size, "script fence stream started");
                    self.script_runs
                        .streams
                        .insert(id, (spec.path.clone(), start, stream));
                }
                Err(outcome) => {
                    tracing::warn!(%id, outcome = outcome.kind(), "script fence stream did not start");
                    self.script_runs
                        .last
                        .insert(id, (outcome, pecofence_core::now_unix()));
                    self.script_runs.due.insert(
                        id,
                        Instant::now()
                            + std::time::Duration::from_secs(
                                u64::from(spec.interval_minutes.max(1)) * 60,
                            ),
                    );
                }
            }
            self.push_tool_view_of(id);
        }
        if let Some(action) = action
            && let Some((_, _, stream)) = self.script_runs.streams.get_mut(&id)
        {
            let sent = stream.send(&action);
            tracing::info!(%id, sent, "script fence stream got an action");
        }
    }

    /// Script fence `fence` draws light text now, or dark: a streaming script that asked for it
    /// hears `{"type":"theme","value":"dark"}` or `"light"`, as a plugin's `pf.theme` follows.
    pub(super) fn script_ink_changed(&mut self, fence: FenceId, light_text: bool) {
        if (self.script_runs.wants.get(&fence)).is_some_and(|w| w.theme) {
            let value = pecofence_core::plugins::theme(light_text);
            self.tell_script(
                fence,
                serde_json::json!({ "type": "theme", "value": value }),
            );
        }
    }

    /// Tells each streaming script that asked for it how large its content is, where that
    /// changed since it was told last (a plugin's `resize`: `sync_light`).
    pub(super) fn sync_script_sizes(&mut self) {
        let asked = |id: &FenceId| self.script_runs.wants.get(id).is_some_and(|w| w.size);
        let fences: Vec<FenceId> = (self.script_runs.streams.keys().copied())
            .filter(asked)
            .collect();
        for fence in fences {
            // Rolled up or behind another tab, the content has no size to tell.
            let (_, (width, height), true) = self.light_shown(fence) else {
                continue;
            };
            let size = (width.round() as u32, height.round() as u32);
            if self.script_runs.told_size.insert(fence, size) != Some(size) {
                self.tell_script(
                    fence,
                    serde_json::json!({ "type": "size", "width": size.0, "height": size.1 }),
                );
            }
        }
    }

    /// The text box `action` of script fence `fence` was given `text`: it shows there at once and
    /// goes to the script.
    pub(super) fn script_text_typed(&mut self, fence: FenceId, action: String, text: String) {
        let sent = pecofence_core::script_output::typed_action(&action, &text);
        let typed = self.script_runs.typed.entry(fence).or_default();
        typed.retain(|(a, _)| *a != action);
        typed.push((action, text));
        self.push_tool_view(self.state.host_of(fence));
        self.start_script_with(fence, Some(sent));
    }

    /// New output of fence `fence`'s script shows from now on: it stands for what was typed,
    /// but for a text that waits for its own run (typed while the script was running).
    fn drop_typed(&mut self, fence: FenceId) {
        let waits = self.script_runs.pending.get(&fence);
        if let Some(typed) = self.script_runs.typed.get_mut(&fence) {
            typed.retain(|(action, text)| {
                let sent = pecofence_core::script_output::typed_action(action, text);
                waits.is_some_and(|q| q.iter().flatten().any(|a| *a == sent))
            });
        }
    }

    /// A notice for fence `fence`'s streaming script, a line on its standard input.
    fn tell_script(&mut self, fence: FenceId, notice: serde_json::Value) {
        if let Some((_, _, stream)) = self.script_runs.streams.get_mut(&fence) {
            let sent = stream.send(&notice.to_string());
            tracing::debug!(%fence, %notice, sent, "script fence stream is told of its fence");
        }
    }

    /// At start: removes the data folders (`scripts-data\<fence id>`) of script fences that are
    /// gone, with what their scripts kept there, and the plugin fences' files
    /// (`drop_files_of_deleted_fences`). A fence a layout or a snapshot still has keeps its folder. Nothing goes when
    /// the configuration is a new one or came from a backup: the fences it lacks may come back.
    pub(super) fn remove_left_script_data(&self) {
        let s = &self.state;
        if s.first_run
            || s.recovered_from.is_some()
            || !s.load_failures.is_empty()
            || s.locked_config.is_some()
        {
            return;
        }
        self.drop_files_of_deleted_fences();
        let Some(dir) = s
            .config_path_on_disk()
            .parent()
            .map(|d| d.join("scripts-data"))
        else {
            return;
        };
        let keep: std::collections::HashSet<String> = (s.config.scripts.keys())
            .chain(s.config.snapshots.iter().flat_map(|x| x.scripts.keys()))
            .map(|id| id.to_string())
            .collect();
        for folder in crate::scripts::left_data_folders(&dir, &keep) {
            let removed = std::fs::remove_dir_all(&folder);
            tracing::info!(folder = ?folder.file_name(), ok = removed.is_ok(), "script data folder of a deleted fence removed");
        }
    }

    /// What a run of fence `id`'s script is told (environment variables).
    fn script_env(&self, id: FenceId, action: String) -> crate::scripts::RunEnv {
        // A plugin's fence runs no script (`start_script_with`): its data is under plugins-data.
        let data_dir = (self.state.config_path_on_disk().parent())
            .map(|d| d.join("scripts-data").join(id.to_string()))
            .unwrap_or_default();
        if let Err(e) = std::fs::create_dir_all(&data_dir) {
            tracing::warn!(%id, error = %e, "script data folder not made");
        }
        // A script that hears of the theme is told what its fence draws from the start: light
        // text also in the light theme over a dark wallpaper.
        let window = self.window_for(id);
        let asked = (self.script_runs.wants.get(&id)).is_some_and(|w| w.theme);
        let dark = (window.filter(|_| asked)).map_or(self.theme_mode == ThemeMode::Dark, |w| {
            w.draws_light_text(self.theme_mode)
        });
        let (width, height) = window.map_or((0.0, 0.0), |w| w.content_dips());
        crate::scripts::RunEnv {
            action,
            data_dir,
            theme: pecofence_core::plugins::theme(dark),
            fence: id.to_string(),
            size: (width.round() as u32, height.round() as u32),
            language: pecofence_core::i18n::language().tag(),
        }
    }

    /// The quit begins: the scripts that keep running get their input closed, and `main` waits
    /// for them when everything else is done ([`EndingScripts::wait`]). Asked again, it does
    /// nothing.
    pub(super) fn ask_scripts_to_end(&mut self) {
        if self.script_runs.ending.is_some() {
            return;
        }
        let streams = (self.script_runs.streams.drain())
            .map(|(_, (_, _, mut stream))| {
                stream.close_input();
                stream
            })
            .collect();
        self.script_runs.ending = Some(EndingScripts {
            asked: Instant::now(),
            streams,
        });
    }

    /// Ends the streaming scripts whose fence went, lost its script or had the tool switched
    /// off.
    pub(super) fn sync_streams(&mut self) {
        let on = self.state.config.settings.tools.enabled;
        let keep: Vec<(FenceId, bool)> = self
            .script_runs
            .streams
            .iter()
            .map(|(id, (path, _, _))| {
                let current = self
                    .state
                    .fence(*id)
                    .is_some_and(|f| f.tool == Some(FenceTool::Script))
                    && self
                        .state
                        .config
                        .scripts
                        .get(id)
                        .is_some_and(|s| s.path == *path);
                (*id, on && current)
            })
            .collect();
        for (id, keep) in keep {
            if !keep {
                self.script_runs.streams.remove(&id);
                tracing::info!(%id, tool_on = on, "script fence stream ended by PecoFence");
            }
        }
        // A plugin whose fence went, shows something else now or had the tool switched off.
        let gone: Vec<FenceId> = (self.light.running.keys())
            .filter(|id| {
                let f = self.state.fence(**id);
                let spec = self.state.config.scripts.get(id);
                !on || f.is_none_or(|f| f.tool != Some(FenceTool::Script))
                    || spec.is_none_or(|s| super::plugins::plugin_id(&s.path).is_none())
            })
            .copied()
            .collect();
        for id in gone {
            tracing::info!(%id, tool_on = on, "plugin fence stopped by PecoFence");
            self.stop_light(id);
        }
    }

    /// New output of script fence `id` is the fence's output from now on, unless its rows wait
    /// for their pictures (`hold_rows`).
    fn take_script_outcome(&mut self, id: FenceId, outcome: Outcome, at: i64) {
        if let Some(RowsContent::Script(outcome, at)) =
            self.hold_rows(id, RowsContent::Script(outcome, at))
        {
            self.script_runs.last.insert(id, (outcome, at));
        }
    }

    /// New rows for fence `fence`: they come back to be shown now, or are kept aside while a
    /// worker thread of the fence's window decodes their bigger pictures
    /// (`FenceWindow::prepare_script_pictures`). Until `rows_ready` the fence's rows are the
    /// ones on screen in every respect: what a click, a key or a tick on a row does is looked
    /// up in them, and the command line reads them. The rows and their pictures then take
    /// their place in one step and one draw. Decoded in the draw, a photo of 1 MB kept the UI
    /// thread 11 to 17 ms and one of 20 MB 104 to 192 ms on a test box.
    ///
    /// Rows that come while earlier ones wait (a script that keeps printing, faster than its
    /// pictures are decoded) wait behind them: the earlier rows are shown when their pictures
    /// are there, then the newest that came meanwhile have their turn. Every screen that is
    /// shown has its pictures, the last one printed is always shown, and what was overtaken
    /// in between is not. Taking the place of the rows that waited, as it was first built,
    /// showed nothing while such a script printed: of seven screens 120 ms apart, each with a
    /// photo that takes 200 ms, one came on screen, 1.3 s after the first was printed.
    ///
    /// Rows wait only while the fence is the one its window shows. A window has one wait at a
    /// time: with two tool tabs in it, the rows of the second took the place of the first's
    /// wait, whose pictures were never reported, and the first stopped updating. The rows of a
    /// hidden tab are taken at once; their pictures are decoded in the draw when the tab is
    /// shown.
    pub(super) fn hold_rows(
        &mut self,
        fence: FenceId,
        content: RowsContent,
    ) -> Option<RowsContent> {
        if let Some(waiting) = self.script_runs.rows_waiting.get_mut(&fence) {
            if waiting.next.replace(content).is_some() {
                waiting.overtaken += 1;
            }
            tracing::debug!(%fence, serial = waiting.serial, overtaken = waiting.overtaken, "script fence: new rows came while earlier rows wait for their pictures; they wait behind them (overtaken: rows between the two that are not shown)");
            return None;
        }
        let (serial, window) = {
            let rows = match &content {
                RowsContent::Script(Outcome::Done(text), _) => {
                    std::borrow::Cow::Owned(ScriptRowView::from_output(text))
                }
                RowsContent::Script(..) => std::borrow::Cow::Owned(Vec::new()),
                RowsContent::Plugin(_, rows, ..) => std::borrow::Cow::Borrowed(&rows[..]),
            };
            let window = (self.window_for(fence)).filter(|w| w.active_fence() == fence);
            (
                window.and_then(|w| w.prepare_script_pictures(fence, &rows)),
                window.map_or(0, |w| w.hwnd().0 as isize),
            )
        };
        let Some(serial) = serial else {
            return Some(content);
        };
        tracing::debug!(%fence, serial, "script fence: the new rows are kept aside until their pictures are decoded; the rows on screen and what a click on them does stay");
        let waiting = RowsWaiting {
            since: Instant::now(),
            serial,
            window,
            content,
            next: None,
            overtaken: 0,
        };
        self.script_runs.rows_waiting.insert(fence, waiting);
        None
    }

    /// `Command::ScriptPicturesReady`: the pictures of the rows kept aside for fence `fence`
    /// are decoded. The rows take their place, with what a click on them does, and are drawn
    /// with their pictures.
    pub(super) fn rows_ready(&mut self, fence: FenceId, serial: u32) {
        let Some(waiting) = self.script_runs.rows_waiting.remove(&fence) else {
            return tracing::debug!(%fence, serial, "script fence pictures ready: no rows wait for them any more");
        };
        if waiting.serial != serial {
            tracing::debug!(%fence, serial, waits_for = waiting.serial, "script fence pictures ready: the rows that wait have another number");
            self.script_runs.rows_waiting.insert(fence, waiting);
            return;
        }
        self.show_rows(fence, waiting, "their pictures are decoded");
    }

    /// The rows kept aside for fence `fence` take their place, with what a click on them does,
    /// and are drawn (not when the fence's script or plugin went meanwhile). The newest rows
    /// that came behind them have their turn: shown at once, or kept aside for their pictures.
    fn show_rows(&mut self, fence: FenceId, waiting: RowsWaiting, why: &'static str) {
        let (serial, waited_ms) = (waiting.serial, waiting.since.elapsed().as_millis() as u64);
        let shows = self.take_rows(fence, waiting.content);
        tracing::debug!(%fence, serial, waited_ms, shows, why, behind = waiting.next.is_some(), overtaken = waiting.overtaken, "script fence: the rows kept aside take their place; rows and pictures are shown together (shows: false, the fence's script or plugin went meanwhile; behind: newer rows have their turn now)");
        let next = waiting.next.and_then(|next| self.hold_rows(fence, next));
        let shows_next = next.is_some_and(|next| self.take_rows(fence, next));
        if shows || shows_next {
            pecofence_render::stack::quiet_draws(|| self.push_tool_view_of(fence));
        }
    }

    /// `content` is what fence `fence` shows from now on. False: the fence's script or plugin
    /// went since the rows came.
    fn take_rows(&mut self, fence: FenceId, content: RowsContent) -> bool {
        match content {
            RowsContent::Script(outcome, at) => {
                let there = self.state.config.scripts.contains_key(&fence);
                if there {
                    // A name popup over a box inside a line of boxes (in a Peek, for a screen
                    // reader): it closes when the new output has no such box at its place.
                    let popup = crate::rename::active_target();
                    if let (Some(RenameTarget::PluginLine(f, _)), Outcome::Done(text)) =
                        (popup, &outcome)
                        && f == fence
                    {
                        self.plugin_line_gone(fence, &ScriptRowView::from_output(text));
                    }
                    self.drop_typed(fence);
                    self.script_runs.last.insert(fence, (outcome, at));
                }
                there
            }
            RowsContent::Plugin(number, rows, menu, caption) => {
                self.show_plugin_view(fence, number, rows, menu, caption)
            }
        }
    }

    /// After fence windows were made or closed, or a window shows another tab: rows kept
    /// aside for a window that is gone, or that shows another fence now, would wait for good
    /// (its worker's word goes with it, or with the next wait of that window). They are
    /// shown now, in the fence's window of today, their pictures decoded in the draw.
    pub(super) fn show_rows_without_window(&mut self) {
        let waits = &self.script_runs.rows_waiting;
        let gone: Vec<FenceId> = (waits.iter())
            .filter(|(fence, w)| {
                let window = (self.window_for(**fence)).filter(|f| f.active_fence() == **fence);
                window.map(|f| f.hwnd().0 as isize) != Some(w.window)
            })
            .map(|(fence, _)| *fence)
            .collect();
        for fence in gone {
            if let Some(waiting) = self.script_runs.rows_waiting.remove(&fence) {
                self.show_rows(
                    fence,
                    waiting,
                    "the window that decoded their pictures is gone or shows another tab",
                );
            }
        }
    }

    /// Takes the finished script runs and the streaming scripts' blocks and shows them.
    pub(super) fn drain_scripts(&mut self) {
        let mut shown: Vec<FenceId> = Vec::new();
        while let Ok(msg) = self.script_runs.rx.try_recv() {
            match msg {
                ScriptMsg::Ran {
                    id,
                    outcome,
                    at,
                    ms,
                } => {
                    let ran = self.script_runs.running.remove(&id);
                    self.script_runs.quiet.remove(&id);
                    let current = self.state.config.scripts.get(&id).map(|s| s.path.as_str());
                    if ran.as_deref() != current {
                        // The fence was given another script (or went) while this one ran: its
                        // result is not the fence's, run the new script instead.
                        tracing::info!(%id, outcome = outcome.kind(), "script fence result of the old script dropped");
                        self.script_runs.pending.remove(&id);
                        if current.is_some() {
                            self.script_runs.due.remove(&id);
                            self.start_script(id);
                        }
                        continue;
                    }
                    let (lines, code) = match &outcome {
                        Outcome::Done(t) => (t.lines().count(), Some(0)),
                        Outcome::Failed { code, text, .. } => (text.lines().count(), *code),
                        _ => (0, None),
                    };
                    tracing::info!(%id, outcome = outcome.kind(), ms, lines, code, "script fence run ended");
                    if let Outcome::Failed { error, .. } = &outcome {
                        tracing::debug!(
                            %id,
                            error_lines = error.lines().count(),
                            shown = !pecofence_core::script_output::error_line(error).is_empty(),
                            "script fence: a failed run shows its error line above its output"
                        );
                    }
                    self.take_script_outcome(id, outcome, at);
                    shown.push(id);
                    let next = self
                        .script_runs
                        .pending
                        .get_mut(&id)
                        .and_then(|q| q.pop_front());
                    if let Some(action) = next {
                        tracing::info!(%id, action = action.is_some(), "script fence: a click made during the run runs now");
                        self.start_script_with(id, action);
                    }
                }
                ScriptMsg::Stream {
                    id,
                    start,
                    event,
                    at,
                } => {
                    if self
                        .script_runs
                        .streams
                        .get(&id)
                        .is_none_or(|(_, s, _)| *s != start)
                    {
                        continue;
                    }
                    match event {
                        crate::scripts::StreamEvent::Block(text) => {
                            self.take_script_outcome(id, Outcome::Done(text), at);
                        }
                        crate::scripts::StreamEvent::Ended(outcome) => {
                            tracing::info!(%id, outcome = outcome.kind(), "script fence stream ended");
                            self.script_runs.streams.remove(&id);
                            let minutes = self
                                .state
                                .config
                                .scripts
                                .get(&id)
                                .map_or(30, |s| s.interval_minutes.max(1));
                            // Started again at the next interval.
                            self.script_runs.due.insert(
                                id,
                                Instant::now()
                                    + std::time::Duration::from_secs(u64::from(minutes) * 60),
                            );
                            self.take_script_outcome(id, outcome, at);
                        }
                    }
                    shown.push(id);
                }
                ScriptMsg::Refresh(id) => self.refresh_script(id),
            }
        }
        shown.sort();
        shown.dedup();
        // New output of a script is content refreshing itself: it does not hold back the
        // memory housekeeping that waits for PecoFence to go unused.
        pecofence_render::stack::quiet_draws(|| {
            for id in shown {
                self.push_tool_view_of(id);
            }
        });
    }

    /// A click on `target` of script fence `fence` (a row, a cell of a row of cells, a text box):
    /// what its parameters ask for. A slider's `fraction` (0 to 1) is added to its
    /// action; `dragging` clicks (a slider held and moved) go to a script that keeps running
    /// only.
    pub(super) fn script_row_clicked(
        &mut self,
        fence: FenceId,
        target: ScriptTarget,
        fraction: Option<f32>,
        dragging: bool,
        double: bool,
    ) {
        let (index, cell) = (target.row, target.cell);
        use pecofence_core::script_output::{
            RowAction, ScriptLine, TargetKind, click_allowed, parse,
        };
        let Some((Outcome::Done(text), at)) = self.script_runs.last.get(&fence).cloned() else {
            return;
        };
        // The line of the output the row came from, and its first cell there.
        let rows = ScriptRowView::from_output(&text);
        let Some((line, first)) = rows.get(index).map(|r| r.source) else {
            return;
        };
        let mut row = match parse(&text).into_iter().nth(line) {
            Some(ScriptLine::Row(row)) => row,
            Some(ScriptLine::Cells(cells)) => match cells.into_iter().nth(first + cell) {
                Some(row) => row,
                None => return,
            },
            _ => return,
        };
        if row.input.is_some() {
            // (The double-click's second click falls into the open box.)
            if !double && !dragging {
                self.open_plugin_line(fence, target);
            }
            return;
        }
        if double {
            // The second click of a double-click runs the row's `dblaction=` and nothing else.
            let Some(action) = row.dbl_action.take() else {
                return;
            };
            row.action = Some(RowAction::Script(action));
            row.refresh = false;
            row.todo = None;
        }
        if !row.clickable() || (dragging && !self.script_runs.streams.contains_key(&fence)) {
            return;
        }
        let script = self
            .state
            .config
            .scripts
            .get(&fence)
            .map(|s| self.script_file(&s.path));
        // A plugin's rows start programs only when its installed plugin.json says so too.
        let plugin_may_run = self
            .state
            .config
            .scripts
            .get(&fence)
            .and_then(|s| super::plugins::plugin_id(&s.path))
            .is_none_or(|id| self.plugin_may_run(id));
        let dir = script
            .as_deref()
            .and_then(|s| s.parent().map(|d| d.to_path_buf()));
        // What `href=` / `open=` name, as a path: a relative one is taken from the script's
        // folder.
        let opens = match &row.action {
            Some(RowAction::Href(target) | RowAction::Open(target)) => {
                let mut path = std::path::PathBuf::from(target);
                if path.is_relative()
                    && !target.contains(':')
                    && let Some(d) = &dir
                {
                    path = d.join(path);
                }
                Some((target.clone(), path))
            }
            _ => None,
        };
        let kind = match &row.action {
            Some(RowAction::Href(_)) => "href",
            Some(RowAction::Open(_)) => "open",
            Some(RowAction::Run { .. }) => "run",
            Some(RowAction::Copy(_)) => "copy",
            Some(RowAction::Script(_)) => "action",
            None => "refresh",
        };
        if dragging {
            tracing::debug!(%fence, index, cell, ?fraction, "script slider dragged");
        } else {
            tracing::info!(%fence, index, cell, what = kind, refresh = row.refresh, "script row clicked");
        }
        // A row starts a program only when the script's header allows it: what a script prints
        // can be text from the network that reads as parameters. A cell of a row of cells and a
        // `dblaction=` are rows of their own here and go through the same check.
        if let Some(action) = &row.action {
            let allows =
                plugin_may_run && script.as_deref().is_some_and(crate::scripts::allows_run);
            let target = match &opens {
                Some((target, path)) if !allows => crate::scripts::target_kind(target, path),
                _ => TargetKind::Other,
            };
            let allowed = click_allowed(action, target, allows);
            tracing::debug!(%fence, key = kind, ?target, allows, allowed, "script row: may the click do this");
            if !allowed {
                let script = script
                    .as_deref()
                    .and_then(|s| s.file_name())
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                tracing::info!(%fence, script, key = kind, "script row refused: the script's header does not allow starting programs");
                if let Some(w) = self.window_for(fence) {
                    w.show_script_row_refused(index, cell);
                }
                return;
            }
        }
        let owner = self.window_for(fence).map(|w| w.hwnd());
        let mut refresh = row.refresh;
        match row.action {
            Some(RowAction::Href(_)) | Some(RowAction::Open(_)) => {
                if let Some((_, path)) = opens {
                    super::items::open_detached(path, owner, "script row", move |opened| {
                        if let Err(e) = opened {
                            tracing::warn!(%fence, what = kind, error = %e, "script row: open failed");
                        }
                    });
                }
            }
            Some(RowAction::Run { program, args }) => {
                match crate::scripts::run_program(&program, &args, dir.as_deref()) {
                    Ok(mut child) if refresh => {
                        // The script runs again once the program has done its work.
                        refresh = false;
                        let tx = self.script_runs.tx.clone();
                        let control = self.control.hwnd().0 as isize;
                        let _ = std::thread::Builder::new()
                            .name("pecofence-script-run".into())
                            .spawn(move || {
                                let begun = Instant::now();
                                while begun.elapsed() < std::time::Duration::from_secs(60) {
                                    if !matches!(child.try_wait(), Ok(None)) {
                                        break;
                                    }
                                    std::thread::sleep(std::time::Duration::from_millis(100));
                                }
                                let _ = tx.send(ScriptMsg::Refresh(fence));
                                window::post_message(
                                    HWND(control as *mut core::ffi::c_void),
                                    crate::commands::WM_APP_SCRIPT_DONE,
                                    0,
                                    0,
                                );
                            });
                    }
                    Ok(_) => {}
                    // A program that asks for administrator rights (Task Manager) starts only
                    // through the shell, which shows Windows' prompt.
                    Err(e) if e.raw_os_error() == Some(740) && args.is_empty() => {
                        super::items::open_detached(
                            program,
                            owner,
                            "script row program",
                            move |started| {
                                tracing::info!(%fence, ok = started.is_ok(), "script row: program started through the shell (administrator)");
                            },
                        );
                    }
                    Err(e) => {
                        tracing::warn!(%fence, error = %e, "script row: program did not start")
                    }
                }
            }
            Some(RowAction::Copy(text)) => {
                let copied = pecofence_platform::clipboard::set_text(self.control.hwnd(), &text);
                tracing::info!(%fence, copied, "script row: text copied");
                if let Some(w) = self.window_for(fence) {
                    w.show_script_copy_result(index, cell, copied);
                }
            }
            Some(RowAction::Script(action)) => {
                // A slider hands its position over after the action: `seek:0.3700`.
                let action = match (row.slider, fraction) {
                    (Some(_), Some(f)) => format!("{action}:{f:.4}"),
                    _ => action,
                };
                // A to-do ticks at once; the script's next output has the final say.
                if row.todo.is_some()
                    && let Some(flipped) = pecofence_core::note::toggle(&text, line)
                {
                    self.script_runs
                        .last
                        .insert(fence, (Outcome::Done(flipped), at));
                    self.push_tool_view_of(fence);
                }
                self.start_script_with(fence, Some(action));
                return;
            }
            None => {}
        }
        if refresh {
            self.refresh_script(fence);
        }
    }

    /// 脚本栅栏: asks for a script (unless `path` is given), then makes a script fence for it
    /// near (`x`, `y`) and runs it.
    pub(super) fn new_script_near(&mut self, x: i32, y: i32, path: Option<std::path::PathBuf>) {
        let path = match path {
            Some(p) => p,
            None => {
                let owner = self.settings.as_ref().map(|h| h.hwnd());
                match pecofence_platform::filedialog::open_script(
                    owner,
                    pecofence_core::i18n::text("选择脚本"),
                ) {
                    Ok(Some(p)) => p,
                    Ok(None) => return,
                    Err(e) => {
                        tracing::warn!(error = %e, "script picker failed");
                        return;
                    }
                }
            }
        };
        let script = NewTool::Script(path.to_string_lossy().to_string());
        self.create_tool_fence(script, None, None, x, y);
    }

    /// Fence menu: another script for fence `id` (runs it at once).
    pub(super) fn pick_script_for(&mut self, id: FenceId) {
        let owner = self.window_for(id).map(|w| w.hwnd());
        let Ok(Some(path)) = pecofence_platform::filedialog::open_script(
            owner,
            pecofence_core::i18n::text("选择脚本"),
        ) else {
            return;
        };
        self.set_script_path(id, &path.to_string_lossy());
    }

    /// Script fence `id` runs `path` from now on (at once); false when it already did or `id`
    /// is no script fence.
    pub(super) fn set_script_path(&mut self, id: FenceId, path: &str) -> bool {
        if self
            .state
            .fence(id)
            .is_none_or(|f| f.tool != Some(FenceTool::Script))
        {
            return false;
        }
        let spec = self
            .state
            .config
            .scripts
            .entry(id)
            .or_insert_with(|| ScriptSpec::new(""));
        if spec.path == path {
            return false;
        }
        spec.path = path.to_string();
        // A script the user chose himself is his own. What the fence's plugin before was given
        // (its secrets, launcher items, folders, shortcuts) is none of the next one's.
        spec.held = false;
        spec.settings.retain(|k, _| !k.starts_with("__"));
        tracing::info!(%id, "script fence script changed");
        self.state.mark_dirty();
        self.schedule_save();
        self.script_runs.last.remove(&id);
        self.script_runs.rows_waiting.remove(&id);
        self.script_runs.due.remove(&id);
        // The page of a web plugin the fence ran before goes with it, also the one its window
        // keeps while the fence is a hidden tab.
        if let Some(w) = self.window_for(id) {
            w.drop_web(id);
        }
        self.start_script(id);
        self.push_tool_view_of(id);
        true
    }

    /// 立即运行, `refresh=true` and `fence refresh`: runs fence `id`'s script now (after the
    /// run still going); a streaming script starts again.
    /// Ends fence `id`'s streaming script (a plugin is updated, taken down or uninstalled).
    pub(super) fn stop_script(&mut self, id: FenceId) {
        self.stop_light(id);
        if self.script_runs.streams.remove(&id).is_some() {
            tracing::info!(%id, "script fence stream stopped");
        }
    }

    /// Fence `id` runs a plugin from now on (升级为插件): its script's runs are forgotten.
    pub(super) fn forget_script(&mut self, id: FenceId) {
        self.stop_script(id);
        self.script_runs.last.remove(&id);
        self.script_runs.rows_waiting.remove(&id);
        self.script_runs.due.remove(&id);
        self.script_runs.typed.remove(&id);
        self.script_runs.wants.remove(&id);
        self.script_runs.told_size.remove(&id);
    }

    pub(super) fn refresh_script(&mut self, id: FenceId) {
        if self.web_plugin_of(id).is_some() {
            tracing::info!(%id, "web plugin restarted");
            self.stop_light(id);
            self.restart_web_page(id);
            return;
        }
        if self.script_runs.streams.remove(&id).is_some() {
            tracing::info!(%id, "script fence stream restarted");
        }
        self.script_runs.due.remove(&id);
        self.start_script_with(id, None);
    }

    /// Fence menu 编辑脚本: the script in Notepad (its own editor may run it instead).
    pub(super) fn edit_script(&mut self, id: FenceId) {
        let Some(spec) = self
            .state
            .config
            .scripts
            .get(&id)
            .filter(|s| !s.path.is_empty())
        else {
            return;
        };
        let started = std::process::Command::new("notepad.exe")
            .arg(self.script_file(&spec.path))
            .spawn();
        tracing::info!(%id, ok = started.is_ok(), "script fence: script opened in Notepad");
    }

    /// Fence menu: Explorer on the script's folder with the script selected.
    pub(super) fn open_script_folder(&mut self, id: FenceId) {
        use std::os::windows::process::CommandExt;
        let Some(spec) = self
            .state
            .config
            .scripts
            .get(&id)
            .filter(|s| !s.path.is_empty())
        else {
            return;
        };
        // The path goes in between quotes. No file's path holds a quote, but one in an edited
        // or imported configuration can: it would end the argument early and hand Explorer the
        // rest as arguments of its own.
        let path = self.script_file(&spec.path).to_string_lossy().to_string();
        if path.contains('"') {
            tracing::info!(%id, "script fence: its folder not opened, the path holds a quote");
            return;
        }
        let _ = std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{path}\""))
            .spawn();
    }

    /// Fence menu: run fence `id`'s script every `minutes`.
    pub(super) fn set_script_interval(&mut self, id: FenceId, minutes: u32) {
        let Some(spec) = self.state.config.scripts.get_mut(&id) else {
            return;
        };
        let minutes = minutes.clamp(1, 1440);
        if spec.interval_minutes == minutes {
            return;
        }
        spec.interval_minutes = minutes;
        tracing::info!(%id, minutes, "script fence interval set");
        self.state.mark_dirty();
        self.schedule_save();
        // The next run counts from now.
        self.script_runs.due.insert(
            id,
            Instant::now() + std::time::Duration::from_secs(u64::from(minutes) * 60),
        );
    }

    /// A note fence near (`x`, `y`), its editor open. Switches the notes tool on first if it
    /// was off (the fence would have no window otherwise).
    pub(super) fn new_note_near(&mut self, x: i32, y: i32) {
        if let Some(id) = self.create_tool_fence(NewTool::Note(String::new()), None, None, x, y) {
            self.edit_note(id, None);
        }
    }

    /// Opens the editor of note `fence`, the caret at `caret` (a place in its text, UTF-16
    /// units) or after the last line.
    pub(super) fn edit_note(&mut self, fence: FenceId, caret: Option<usize>) {
        let Some(text) = self.state.note_text(fence).map(str::to_string) else {
            tracing::info!(%fence, "note editor not opened: no such note");
            return;
        };
        // 「编辑便签」 or 「添加待办」 from the menu of a tab that is not shown: its tab is shown
        // first, as the editor draws nothing itself (it opened unseen over the other tab).
        let host = self.state.host_of(fence);
        if self.state.active_tab_of(host) != fence {
            tracing::info!(%fence, %host, "note editor: the note is a hidden tab, its tab is shown first");
            self.switch_tab(host, fence);
        }
        // A rolled-up note (「编辑便签」 or 「添加待办」 from its title's menu) opens first: the
        // editor draws nothing itself, the fence shows the text, and a rolled one shows none.
        if self.window_for(fence).is_some_and(|w| w.rests_rolled()) {
            tracing::info!(%fence, "note editor: the rolled-up fence opens first");
            self.set_roll(fence, false);
        }
        let Some(w) = self.window_for(fence) else {
            tracing::info!(%fence, "note editor not opened: the note has no window");
            return;
        };
        let rect = w.content_screen_rect();
        let dpi = monitors::dpi_for_window(w.hwnd());
        let text_size = self.state.fence(fence).map_or(1, text_size_index);
        let font_dip = pecofence_render::fence_chrome::TOOL_TEXT_SIZES[usize::from(text_size)];
        tracing::info!(
            %fence,
            rect = ?(rect.left, rect.top, rect.right, rect.bottom),
            dpi,
            text_size,
            font_dip,
            chars = text.chars().count(),
            ?caret,
            "note editor opened"
        );
        crate::note_edit::open(
            rect,
            dpi,
            fence,
            &text,
            self.queue.clone(),
            self.theme_mode,
            font_dip,
            caret,
        );
    }

    /// 「添加待办」 in a note's menu: its editor opens with an empty to-do after the last
    /// line, the caret in it (feedback #141).
    pub(super) fn add_note_todo(&mut self, fence: FenceId) {
        self.edit_note(fence, None);
        crate::note_edit::add_todo(fence);
    }

    /// The editor of note `fence` holds `text` with this selection now: its window draws
    /// them, and the editor's control follows the caret drawn there (the input method's
    /// window appears at it).
    pub(super) fn note_edit_state(
        &self,
        fence: FenceId,
        text: String,
        anchor: usize,
        active: usize,
    ) {
        if crate::note_edit::open_for() != Some(fence) {
            // The editor closed while this was queued: its text is on the way as the note's.
            return;
        }
        let Some(w) = self.window_for(fence).filter(|w| w.active_fence() == fence) else {
            return;
        };
        w.set_note_edit(Some(crate::fence_window::NoteEditView {
            text,
            anchor,
            active,
            caret_on: true,
        }));
        if let Some((x, top, _)) = w.note_caret_screen() {
            crate::note_edit::place_caret(fence, x, top);
        }
    }

    /// Quitting: the text of a note editor still open goes into the note now (its commit through
    /// the command queue would come too late).
    pub(super) fn commit_open_note(&mut self) {
        if let Some((fence, text)) = crate::note_edit::take_open() {
            tracing::info!(%fence, "note editor open at quit: text kept");
            self.note_edited(fence, &text);
        }
    }

    /// A click on a to-do's check box.
    pub(super) fn toggle_note_line(&mut self, fence: FenceId, line: usize) {
        // While the note is edited the tick goes into the editor's text (Ctrl+Z takes it
        // back); the note gets it when the editor closes.
        if crate::note_edit::open_for() == Some(fence) {
            crate::note_edit::toggle_line(fence, line);
            return;
        }
        // Outside the editor the tick is a step for Ctrl+Z in the fence, as a dragged
        // to-do is.
        let before = self.state.note_text(fence).map(str::to_string);
        if self.state.toggle_note_line(fence, line) {
            if let (Some(before), Some(after)) = (before, self.state.note_text(fence)) {
                self.note_line_for_undo(fence, before, after.to_string(), "note to-do ticked");
            }
            self.push_note(fence);
            self.schedule_save();
        }
    }

    /// A to-do was dragged to another line of its note: one saved change, as a tick is,
    /// and one step for Ctrl+Z in the fence.
    pub(super) fn move_note_line(&mut self, fence: FenceId, from: usize, to: usize) {
        let before = self.state.note_text(fence).map(str::to_string);
        if self.state.move_note_line(fence, from, to) {
            if let (Some(before), Some(after)) = (before, self.state.note_text(fence)) {
                self.note_line_for_undo(fence, before, after.to_string(), "note line moved");
            }
            self.push_note(fence);
            self.schedule_save();
        }
    }

    /// A click on a web address in a note: it opens in the default browser. Only what
    /// `note::links` finds there is opened, an `http://` or `https://` address, as a script
    /// fence's `href=` row opens without its header line: a note starts no program and opens
    /// no file.
    pub(super) fn open_note_link(&mut self, fence: FenceId, line: usize, start: usize) {
        use pecofence_core::note::{self, NoteLine};
        let address = self.state.note_text(fence).and_then(|text| {
            let shown = match *note::lines(text).get(line)? {
                NoteLine::Todo { text, .. } | NoteLine::Text(text) => text,
            };
            let wide: Vec<u16> = shown.encode_utf16().collect();
            let (from, to) = note::links(shown).into_iter().find(|l| l.0 == start)?;
            Some(String::from_utf16_lossy(&wide[from..to]))
        });
        let Some(address) = address.filter(|a| pecofence_core::script_output::is_web_address(a))
        else {
            tracing::info!(%fence, line, start, "note link not opened: no web address there");
            return;
        };
        let owner = self.window_for(fence).map(|w| w.hwnd());
        // The address itself stays out of the log: it is the user's.
        let (chars, https) = (
            address.len(),
            address.to_ascii_lowercase().starts_with("https://"),
        );
        super::items::open_detached(address, owner, "note link", move |opened| {
            tracing::info!(
                %fence,
                line,
                chars,
                https,
                ok = opened.is_ok(),
                "note link opened in the browser"
            );
        });
    }

    /// The editor closed: its text replaces the note's (line breaks stored as `\n`).
    pub(super) fn note_edited(&mut self, fence: FenceId, text: &str) {
        crate::note_edit::take_committed(fence);
        let text = text.replace("\r\n", "\n");
        if self.state.set_note_text(fence, &text) {
            self.schedule_save();
        }
        self.push_note(fence);
        // 设置 › 小工具's uninstall question names the notes with text: it gets the new count.
        if self.settings.is_some() {
            self.push_settings_state();
        }
        // The window draws the stored note again, which has the editor's text by now. Only
        // while it still shows that note: after a switch to another note of the window, the
        // editor's picture there is the next note's.
        if let Some(w) = self.window_for(fence).filter(|w| w.active_fence() == fence) {
            w.set_note_edit(None);
        }
        // 升级为插件 waits while a note is being edited.
        if self.state.note_text(fence).is_some() {
            self.migrate_tools(false);
        }
    }

    /// Shows note `fence`'s current text in its window.
    pub(super) fn push_note(&self, fence: FenceId) {
        if let Some(w) = self.window_for(fence)
            && w.active_fence() == fence
        {
            w.set_note(self.state.note_text(fence).map(str::to_string));
        }
    }
}
