//! Application state: config + layout selection + desktop item catalog + rule routing.

use pecofence_core::config_store::SaveError;
use pecofence_core::geometry::{self, PxRect, WorkArea};
use pecofence_core::rules::{Cond, Decision, RuleSet, Target, Template, Unmatched};
use pecofence_core::{
    AssignedBy, Config, ConfigSaver, ConfigStore, Fence, FenceId, FenceKind, FenceTool,
    HorizontalAnchor, IconKey, Item, ItemId, ItemKey, ItemRef, ItemSourceSpec, Layout, LoadOutcome,
    MonitorIdentity, Origin, SortMode,
};
use pecofence_platform::RECT;
use pecofence_platform::shell::{self, DesktopEntry, EntryOrigin};
use pecofence_render::fence_chrome::DOCK_STRIP_H;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// A window rect as the geometry of `pecofence_core` takes it.
pub fn px_rect(r: &RECT) -> PxRect {
    PxRect {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

/// The names the shell shows for the files of some folders: per folder, by lowercase file name.
pub type DisplayNames = HashMap<PathBuf, HashMap<String, String>>;

/// The shell's listing of each folder (`State::display_name_folders`), for a thread that may
/// wait: a COM apartment is the caller's.
pub fn list_display_names(folders: Vec<PathBuf>) -> DisplayNames {
    folders
        .into_iter()
        .map(|dir| {
            let names = shell::display_names_in(&dir);
            (dir, names)
        })
        .collect()
}

/// How long the record of a deleted desktop item the user placed is kept, so the item goes back
/// to its fence and spot when it returns (a restore from the Recycle Bin, a re-download).
const ORPHAN_GC_SECS: i64 = 7 * 24 * 3600;
/// At most this many such records are kept; the oldest go first.
const MAX_ORPHANS: usize = 200;
/// Records younger than this do not count for `MAX_ORPHANS`: what was deleted in one go comes
/// back to its fences with Ctrl+Z however many files it was (300 icons dragged onto the
/// Recycle Bin and undone left 100 of them loose on the desktop).
const ORPHAN_UNDO_SECS: i64 = 600;
/// A desktop file this young that is renamed gets its first real name: 新建 makes
/// 「新建文件夹」 and then asks for one (GitHub #404).
const FIRST_NAME_SECS: i64 = 300;
/// Desktop items routed in one sync pass that get a log line each (`AppState::log_route`).
const ROUTE_LOG_MAX: usize = 20;

pub struct AppState {
    pub config: Config,
    store: ConfigStore,
    /// Writes `store`'s files on its own thread (see [`Self::save_if_dirty`]).
    saver: ConfigSaver,
    pub layout: usize,
    /// The configuration has changes that were not handed to `saver`, or whose save failed.
    dirty: bool,
    /// A save failed on the saver thread and the tray has not been asked to say so yet
    /// ([`Self::take_save_failure`]).
    save_failed: bool,
    catalog: HashMap<ItemKey, ItemId>,
    /// Runtime-only items of folder portals (never persisted; rebuilt from the folder).
    portal_items: HashMap<ItemId, Item>,
    /// Portal fence → its current item ids.
    portal_members: HashMap<FenceId, Vec<ItemId>>,
    /// Fence showing a folder → subfolder it has navigated into (absent = the folder itself).
    portal_cwd: HashMap<FenceId, PathBuf>,
    /// Regular fence → a folder double-clicked in it (a desktop folder or a folder shortcut's
    /// target), shown in place of its icons until the fence goes up from it. Runtime only.
    opened_folders: HashMap<FenceId, OpenedFolder>,
    /// Portals whose folder could not be found at the last read.
    portal_missing: HashSet<FenceId>,
    /// Fences that wait for the listing of a folder on a share, and since when (`show_folder`).
    portal_waiting: HashMap<FenceId, std::time::Instant>,
    /// Fences whose view or sort order just changed with the folder they show
    /// (`follow_folder_view`), until their window has taken it (`take_folder_view_changed`).
    folder_view_changed: HashSet<FenceId>,
    /// Plugin fences whose view holds a note (`input: note`): their text is a note's, kept in
    /// `Config::notes`, and they are edited and ticked as note fences are.
    pub note_inputs: HashSet<FenceId>,
    /// The real path of config.json, kept ([`Self::config_path_on_disk`]).
    on_disk: std::cell::RefCell<OnDisk>,
    /// When the youngest `.tmp` the rules skipped as too new has lasted `TMP_SETTLE_SECS`
    /// (Unix seconds), or a download may have its mark (`waits_for_mark`): the App syncs the
    /// desktop again then (`take_tmp_settle_at`).
    tmp_settle_at: std::cell::Cell<Option<i64>>,
    /// Young desktop files the rules placed without Windows' mark of a download, while a rule
    /// asks for it: a browser writes the mark a moment after the file has its name
    /// (`mark_came`).
    mark_awaited: std::cell::RefCell<HashSet<ItemKey>>,
    /// Fences that new desktop files of these paths go to at once, whatever the rules say: the
    /// files a paste or a drop is bringing (`set_routes_for_new`).
    routes_for_new: HashMap<ItemKey, FenceId>,
    /// Items renamed into a name condition or given another extension by another program.
    /// The next desktop sync asks the rules about them, as about a returned file.
    refile: HashSet<ItemId>,
    /// Items renamed since the last desktop sync, without those given another extension by
    /// another program: they move only where a rule asks for the new name, and that sync asks
    /// the rules about a new file's first name too (`is_first_name`).
    renamed: HashSet<ItemId>,
    /// The names Explorer shows for the desktop's files, per folder, as a thread listed them
    /// for the next sync (`set_names_read`): that sync asks the shell for no folder's names.
    names_read: Option<HashMap<PathBuf, HashMap<String, String>>>,
    /// The desktop files the last sync put into fences that already showed icons, with the
    /// fence each went to (`take_arrived`).
    arrived: Vec<(FenceId, ItemId)>,
    pub work_areas: Vec<WorkArea>,
    /// Fences with no spot saved on the current monitors (see [`Self::ensure_layout`]): they
    /// sit where their spot elsewhere puts them until the App moves them out of the others' way.
    pub unplaced: Vec<FenceId>,
    /// The last change of monitors, for the log's line per fence: the fences that kept their
    /// spot because their monitor is as it was, and those that took the spot these monitors
    /// saved but give way to the first ones where they overlap (they are in `unplaced` too).
    pub stayed: Vec<FenceId>,
    pub gives_way: Vec<FenceId>,
    pub first_run: bool,
    pub recovered_from: Option<PathBuf>,
    /// Where an unreadable `config.json` was moved at load (see `ConfigStore::load_reporting`).
    pub unreadable_moved_to: Option<PathBuf>,
    /// The saved files that could not be used at load, and why.
    pub load_failures: Vec<(
        &'static str,
        PathBuf,
        pecofence_core::config_store::ReadError,
    )>,
    /// The current Windows virtual desktop's key (`None`: Windows names none, there is one
    /// desktop). The App keeps it current while it follows the switches (`vdesktops.rs`).
    pub current_desktop: Option<String>,
    /// A config file another program held open at load (see `ConfigStore::load_waiting`):
    /// what shows came from a file further down the line or is the defaults, and no save may
    /// replace or rotate the files until this one is read (`load_after_lock`). Also set, for
    /// the whole run, when no configuration folder was found (`folder_from`).
    pub locked_config: Option<PathBuf>,
    /// No save goes to the saver thread now: another thread is copying an earlier layout's
    /// files into the configuration folder (`found_layout.rs`), and a save beside it would put
    /// this first start's daily backup back among them.
    pub saves_held: bool,
    /// How the configuration folder was found.
    pub folder_from: FolderFrom,
}

/// Summary of a desktop sync pass.
#[derive(Debug, Default)]
pub struct SyncReport {
    pub added: usize,
    pub removed: usize,
    pub updated: usize,
    /// Of the items new or in no fence: sent to a fence by a rule, by the default target (the
    /// 「桌面」 fence), or left in none (a rule skips it, a fresh `.tmp`).
    pub by_rule: usize,
    pub by_default: usize,
    pub unrouted: usize,
    /// Desktop folders that could not be read this pass (their items keep their records).
    pub unread: usize,
}

/// What [`AppState::apply_rules_all`] did: how many icons moved, and where they were, grouped
/// by the fence each went to (`AppState::put_items_back` takes one group).
#[derive(Debug, Default)]
pub struct Refiled {
    pub moved: usize,
    pub places: Vec<(FenceId, Vec<(FenceId, pecofence_core::ItemRef)>)>,
}

/// One move the rule engine would make (see [`AppState::plan_rules`]).
#[derive(Clone, Debug, PartialEq)]
pub struct PlannedRuleMove {
    pub item: ItemId,
    /// The fence the item is in now (`None`: not a member of any fence yet).
    pub from: Option<FenceId>,
    pub to: FenceId,
    pub by: AssignedBy,
}

impl SyncReport {
    pub fn changed(&self) -> bool {
        self.added + self.removed + self.updated > 0
    }

    /// Counts where routing sent an item (see the fields).
    fn note_route(&mut self, target: Option<&(FenceId, AssignedBy)>) {
        match target {
            Some((_, AssignedBy::Rule(_))) => self.by_rule += 1,
            Some(_) => self.by_default += 1,
            None => self.unrouted += 1,
        }
    }
}

/// How the configuration folder was found (`folder_from` in the start log).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderFrom {
    /// `--portable`: the folder next to the program.
    Portable,
    /// The environment variable `APPDATA`.
    Env,
    /// Windows named the roaming application data folder: no `APPDATA` in the environment.
    KnownFolder,
    /// Neither: default fences show and nothing is read or saved in this run.
    None,
}

impl FolderFrom {
    pub fn as_str(self) -> &'static str {
        match self {
            FolderFrom::Portable => "portable",
            FolderFrom::Env => "env",
            FolderFrom::KnownFolder => "known folder",
            FolderFrom::None => "none",
        }
    }
}

/// The configuration "folder" of a run that found none. No file or folder of this name can be
/// made (Windows refuses `<` and `>` in names), so nothing is ever read from or written to it:
/// a folder that disk clean-up empties, as the temporary folder 0.5.5 and before took here,
/// would lose the fences later without a word.
const NO_CONFIG_DIR: &str = r"<no configuration folder>\PecoFence";

fn portable_config_dir() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    exe.parent()
        .map(|p| p.join("config"))
        .unwrap_or_else(|| PathBuf::from("config"))
}

/// The marker file beside the program that makes a copy portable without `--portable`: an
/// empty file named `.portable` (as Windows Terminal reads one) or `Portable` (as ShareX).
/// The ZIP does not ship one: the user makes it.
pub fn portable_marker() -> Option<&'static str> {
    let exe = std::env::current_exe().ok()?;
    portable_marker_in(exe.parent()?)
}

fn portable_marker_in(folder: &std::path::Path) -> Option<&'static str> {
    [".portable", "Portable"]
        .into_iter()
        .find(|name| folder.join(name).is_file())
}

/// The configuration folder and how it was found: next to the program for `--portable`, else
/// `PecoFence` in the roaming application data folder `roaming` gives
/// (`shell::roaming_app_data`). Its error (no `APPDATA` in the environment, and Windows named
/// no folder) is logged here and gives [`NO_CONFIG_DIR`].
fn config_dir_from<E: std::fmt::Display>(
    portable: bool,
    roaming: impl FnOnce() -> std::result::Result<(PathBuf, shell::AppDataFrom), E>,
) -> (PathBuf, FolderFrom) {
    if portable {
        return (portable_config_dir(), FolderFrom::Portable);
    }
    match roaming() {
        Ok((base, shell::AppDataFrom::Env)) => (base.join("PecoFence"), FolderFrom::Env),
        Ok((base, shell::AppDataFrom::KnownFolder)) => {
            (base.join("PecoFence"), FolderFrom::KnownFolder)
        }
        Err(error) => {
            tracing::error!(
                %error,
                "no configuration folder: APPDATA is not in the environment and Windows named no roaming application data folder (SHGetKnownFolderPath failed); default fences show and nothing is saved in this run"
            );
            (PathBuf::from(NO_CONFIG_DIR), FolderFrom::None)
        }
    }
}

fn config_dir(portable: bool) -> (PathBuf, FolderFrom) {
    config_dir_from(portable, || {
        // A test instance stands in for a PC where the variable is missing and Windows names
        // no folder either.
        #[cfg(debug_assertions)]
        if pecofence_core::brand::var("PECOFENCE_TEST_NO_CONFIG_FOLDER").is_ok() {
            return Err(pecofence_platform::Error::from_hresult(
                windows_core::HRESULT(0x8007_0002_u32 as i32),
            ));
        }
        shell::roaming_app_data()
    })
}

/// True for a folder on a share (`\\server\share`, a mapped network drive). Its server may send
/// no change notices at all (a scanner's or a NAS's share), and asking for it can keep the
/// caller waiting until the network gives up.
pub fn on_share(dir: &Path) -> bool {
    matches!(shell::drive_kind(dir), "network" | "unc")
}

/// A folder's path for comparing folders: lower case, no separator at its end. The folder a
/// file of a share's root is in comes out of `Path::parent` as `\\server\share\` (the share's
/// root directory), and a fence that shows that folder has it as `\\server\share`: compared as
/// they are spelled, the two were never the same folder, so a fence on the root of a share took
/// no change its watch reported and showed a new file only at the pass that lists every share
/// once a minute (15 and 61 s measured; within a second in a subfolder of the same share).
pub fn folder_key(dir: &Path) -> String {
    dir.to_string_lossy().trim_end_matches('\\').to_lowercase()
}

/// `path` as the file system spells it (real casing, symlinks and junctions resolved), without
/// the `\\?\` prefix canonicalize adds. A network share or a mapped drive comes back as
/// `\\?\UNC\server\share\…`, which must turn into `\\server\share\…`, not a relative path.
/// `path` itself when it cannot be resolved.
pub fn canonical_path(path: PathBuf) -> PathBuf {
    resolved_path(&path).unwrap_or(path)
}

/// [`canonical_path`]'s answer; None when the file system cannot resolve `path`.
fn resolved_path(path: &Path) -> Option<PathBuf> {
    let real = std::fs::canonicalize(path).ok()?;
    let s = real.to_string_lossy();
    Some(match s.strip_prefix(r"\\?\UNC\") {
        Some(unc) => PathBuf::from(format!(r"\\{unc}")),
        None => PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(&s)),
    })
}

/// How long `AppState::config_path_on_disk` leaves the file system alone after it asked in
/// vain (no config.json yet: a first start before its first save).
const ON_DISK_RETRY: std::time::Duration = std::time::Duration::from_secs(1);

/// What `AppState::config_path_on_disk` keeps.
#[derive(Default)]
struct OnDisk {
    /// The real path, once the file system gave it.
    real: Option<PathBuf>,
    /// When it was last asked in vain.
    in_vain: Option<std::time::Instant>,
    /// How many times the file system was asked.
    asks: u32,
}

/// Whether `path` really lives in the Store package's private copy of %APPDATA% (see
/// `AppState::config_path_on_disk`).
pub(crate) fn in_package_folder(path: &Path) -> bool {
    std::fs::canonicalize(path).is_ok_and(|real| real.to_string_lossy().contains(r"\Packages\"))
}

/// A save that took this long gets a line in the log: the disk kept it waiting (a large file
/// copy, a scan).
const SLOW_SAVE: std::time::Duration = std::time::Duration::from_secs(1);

/// The control window, told when a save fails on the saver thread; 0 until
/// [`wake_on_save_failure`] names it.
static SAVE_FAILED_WAKE: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// From now on a save that fails posts `WM_APP_SAVE_FAILED` to `control`, so the App takes
/// the failure right away; until then it takes it with its next save.
pub fn wake_on_save_failure(control: pecofence_platform::HWND) {
    SAVE_FAILED_WAKE.store(control.0 as isize, std::sync::atomic::Ordering::Relaxed);
}

/// The App asked to hear of the next save that is in its file (`tell_next_write`).
static WRITTEN_WANTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The next save that reaches config.json posts `WM_APP_SAVE_WRITTEN` to the control window,
/// once, from the saver thread, whichever change asked for that save.
pub fn tell_next_write() {
    WRITTEN_WANTED.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Posts `message` to the control window, when `wake_on_save_failure` has named it.
fn tell_control(message: u32) {
    let control = SAVE_FAILED_WAKE.load(std::sync::atomic::Ordering::Relaxed);
    if control != 0 {
        pecofence_platform::window::post_message(
            pecofence_platform::HWND(control as *mut core::ffi::c_void),
            message,
            0,
            0,
        );
    }
}

/// The saver thread for `store`'s files. It logs how every write ended.
fn saver_for(store: &ConfigStore) -> ConfigSaver {
    let files = store.clone();
    let done = move |took: std::time::Duration, result: &Result<(), SaveError>| {
        // Debug builds: `PECOFENCE_TEST_SLOW_SAVE_MS` keeps every save that much longer on the
        // saver thread, as a busy disk does: whoever waits for the files waits for it too.
        #[cfg(debug_assertions)]
        if let Some(ms) = std::env::var("PECOFENCE_TEST_SLOW_SAVE_MS")
            .ok()
            .and_then(|v| v.parse().ok())
        {
            std::thread::sleep(std::time::Duration::from_millis(ms));
        }
        // config.json holds every change (a missed backup copy is no failed save), and the
        // App waits to hear of that.
        if result
            .as_ref()
            .map_or_else(|e| e.config_written(), |()| true)
            && WRITTEN_WANTED.swap(false, std::sync::atomic::Ordering::Relaxed)
        {
            tell_control(crate::commands::WM_APP_SAVE_WRITTEN);
        }
        let ms = crate::share_log::millis(took);
        let primary = files.primary_path();
        match result {
            Ok(()) if took >= SLOW_SAVE => {
                tracing::info!(ms, "config saved; the disk kept the save waiting")
            }
            Ok(()) => {
                // Once per run: the rename into place was refused (feedback #186).
                if let Some(code) = pecofence_core::config_store::take_in_place_note() {
                    tracing::info!(
                        rename_error = code,
                        config_in_package = in_package_folder(&primary),
                        place = shell::path_place(&primary),
                        "config saved in place: Windows refused the rename of the temp file here"
                    );
                }
                tracing::debug!(ms, path = %primary.display(), "config saved")
            }
            // config.json holds every change: no "cannot save" notice for the backup copy.
            Err(e) if e.config_written() => tracing::warn!(
                error = %e.error,
                ms,
                "config saved; the daily backup copy could not be written"
            ),
            // Where config.json and its temp file really are: one inside the Store
            // package's copy of %APPDATA% and one outside would explain a refused rename.
            Err(e) => {
                tracing::error!(
                    what = e.step,
                    error = %e.error,
                    ms,
                    config_in_package = in_package_folder(&primary),
                    temp_in_package = in_package_folder(&files.tmp_path()),
                    place = shell::path_place(&primary),
                    "config save failed"
                );
                tell_control(crate::commands::WM_APP_SAVE_FAILED);
            }
        }
    };
    ConfigSaver::new(store.clone(), Box::new(done))
}

impl AppState {
    pub fn load(work_areas: Vec<WorkArea>, portable: bool) -> Self {
        let (directory, folder_from) = config_dir(portable);
        let store = if portable || folder_from == FolderFrom::None {
            ConfigStore::new(&directory)
        } else {
            ConfigStore::with_legacy(
                &directory,
                directory.with_file_name(pecofence_core::brand::LEGACY_DATA_DIR),
            )
        };
        if store.dir() != directory {
            tracing::info!(path = %store.dir().display(), "reusing pre-rename configuration");
        }
        // Without a configuration folder the run takes the way of a configuration another
        // program holds open: defaults stand in, and nothing is saved.
        #[cfg_attr(not(debug_assertions), allow(unused_mut))]
        let (outcome, mut report) = if folder_from == FolderFrom::None {
            let report = pecofence_core::config_store::LoadReport {
                locked: Some(store.primary_path()),
                ..Default::default()
            };
            (LoadOutcome::Fresh(Config::default()), report)
        } else {
            store.load_reporting()
        };
        // A test instance stands in for a PC where Windows refuses the saved files (os error
        // 409 needs the Store edition on a second drive).
        #[cfg(debug_assertions)]
        if let Ok(code) = pecofence_core::brand::var("PECOFENCE_TEST_READ_ERROR")
            && let Ok(code) = code.parse()
        {
            let error = std::io::Error::from_raw_os_error(code);
            let error = pecofence_core::config_store::ReadError::Io(error);
            report
                .failures
                .push(("config.json", store.primary_path(), error));
        }
        if !report.waited.is_zero() {
            tracing::info!(
                waited_ms = report.waited.as_millis() as u64,
                still_locked = report.locked.is_some(),
                "config files held open by another program at load; waited"
            );
        }
        // Defaults standing in for files another program holds open are no first start.
        let (config, first_run, recovered_from) = match outcome {
            LoadOutcome::Primary(c) => (c, false, None),
            LoadOutcome::Recovered(c, from) => (c, false, Some(from)),
            LoadOutcome::Fresh(c) => (c, report.locked.is_none(), None),
        };
        // A first start shows the icons as large as the Windows desktop had them (feedback
        // #368, #325): 默认图标大小, which the first fences and 「桌面」 take, starts at the size
        // File Explorer saved for the desktop. A configuration that exists keeps its own.
        let mut config = config;
        if first_run {
            let windows = pecofence_platform::shell_icons::windows_desktop_icon_size();
            let size = windows.map_or(
                config.settings.icon_size,
                pecofence_core::model::icon_size_nearest,
            );
            tracing::info!(
                windows = ?windows,
                size,
                "first start: the default icon size follows the Windows desktop"
            );
            config.settings.icon_size = size;
        }
        // 菜单样式 at this start: the default (no file, or a file from before the setting), 紧凑
        // once for the Windows 11 look that 0.5.4 saved as its default, or what the file says.
        tracing::info!(
            style = ?config.settings.menu_style,
            source = ?report.menu_style,
            saved_by = config.saved_by.as_deref().unwrap_or("none"),
            "menu style at start"
        );
        pecofence_core::i18n::set_language(
            config
                .settings
                .language
                .resolve(pecofence_platform::locale::ui_language()),
        );
        // Before any fence is placed: a snapping gap wider than 16 counts as "at the screen
        // edge" for a fence as tall as the screen (`geometry::set_edge_gap_max`).
        pecofence_core::geometry::set_edge_gap_max(config.settings.snapping.gap_px);
        let mut state = Self {
            config,
            saver: saver_for(&store),
            store,
            layout: 0,
            dirty: false,
            save_failed: false,
            catalog: HashMap::new(),
            portal_items: HashMap::new(),
            portal_members: HashMap::new(),
            portal_cwd: HashMap::new(),
            opened_folders: HashMap::new(),
            portal_missing: HashSet::new(),
            portal_waiting: HashMap::new(),
            folder_view_changed: HashSet::new(),
            note_inputs: HashSet::new(),
            on_disk: Default::default(),
            tmp_settle_at: std::cell::Cell::new(None),
            mark_awaited: Default::default(),
            routes_for_new: HashMap::new(),
            refile: HashSet::new(),
            renamed: HashSet::new(),
            names_read: None,
            arrived: Vec::new(),
            work_areas,
            unplaced: Vec::new(),
            stayed: Vec::new(),
            gives_way: Vec::new(),
            first_run,
            recovered_from,
            unreadable_moved_to: report.moved_to,
            load_failures: report.failures,
            current_desktop: None,
            locked_config: report.locked,
            saves_held: false,
            folder_from,
        };
        // Setup's 「发送使用统计」 box was unticked on a first installation: the configuration may
        // not exist yet then, so Setup left `usage.off` (`ApplyUsageStatsTask` in
        // `packaging/inno/pecofence.iss`). The statistics are off from this start on. While
        // another program holds the configuration files open nothing is saved, so the file
        // stays for the next start.
        if !portable
            && let Some(marker) = crate::log_dir().map(|dir| dir.join("usage.off"))
            && marker.exists()
        {
            state.config.settings.usage_stats = false;
            state.dirty = true;
            let removed = state.locked_config.is_none() && std::fs::remove_file(&marker).is_ok();
            tracing::info!(removed, "usage statistics switched off: unticked in setup");
        }
        // A newer version saved this file: what it keeps that this one does not know (the text
        // of a newer kind of fence, say) goes at this version's first save. A copy stays in the
        // backups for when the newer version comes back (docs/UPGRADING.md).
        if let Some(by) = state.config.saved_by.clone()
            && pecofence_core::config_store::newer_version(&by, env!("CARGO_PKG_VERSION"))
            && state.recovered_from.is_none()
            && state.locked_config.is_none()
        {
            match state.store.keep_copy(&by) {
                Ok(path) => {
                    tracing::info!(saved_by = %by, copy = %path.display(), "config from a newer version kept as a backup")
                }
                Err(error) => {
                    tracing::warn!(saved_by = %by, %error, "config from a newer version not copied")
                }
            }
        }
        state.rebuild_catalog();
        state.show_own_views();
        if state.config.drop_duplicates() {
            tracing::warn!("duplicate fences or memberships in the configuration dropped");
            state.dirty = true;
        }
        if pecofence_core::config_store::clamp_sizes(&mut state.config) {
            tracing::warn!("fence sizes out of range in the configuration clamped");
            state.dirty = true;
        }
        if pecofence_core::config_store::repair_unc_portals(&mut state.config) {
            tracing::info!("network portal paths saved by 0.2.1 repaired");
            state.dirty = true;
        }
        state.ensure_layout();
        state.normalize_tabs();
        state
    }

    pub fn config_path(&self) -> PathBuf {
        self.store.primary_path()
    }

    /// While this file exists, item menus leave out Windows' part (`feedback.rs`).
    pub fn windows_menu_marker(&self) -> PathBuf {
        self.store.dir().join("windows-menu-off.marker")
    }

    /// The folder custom themes are read from (see `pecofence_render::CustomTheme`).
    pub fn themes_dir(&self) -> PathBuf {
        self.store.dir().join("themes")
    }

    /// `config_path` where Explorer can find it. The Store package's writes under %APPDATA%
    /// land in its `LocalCache\Roaming`, so only this process sees the file at the %APPDATA%
    /// path; the final path of the opened file names the real one.
    ///
    /// The file system is asked until it gives the path, at most once a second, and never
    /// after: the folder is chosen before the configuration is read and stays for the run.
    /// The App wants this path at every picture a plugin fence sends, and each ask opens the
    /// file: one open took 628 ms on the thread of the windows (the release test of 0.5.6;
    /// every version before asked each time). [`Self::forget_config_on_disk`] drops the
    /// answer where the folder's files are replaced.
    pub fn config_path_on_disk(&self) -> PathBuf {
        let path = self.config_path();
        let mut kept = self.on_disk.borrow_mut();
        if let Some(real) = &kept.real {
            return real.clone();
        }
        if kept.in_vain.is_some_and(|at| at.elapsed() < ON_DISK_RETRY) {
            return path;
        }
        kept.real = resolved_path(&path);
        kept.in_vain = kept.real.is_none().then(std::time::Instant::now);
        kept.asks += 1;
        tracing::debug!(
            resolved = kept.real.is_some(),
            asks = kept.asks,
            "config path on disk: the file system was asked"
        );
        kept.real.clone().unwrap_or(path)
    }

    /// The next [`Self::config_path_on_disk`] asks the file system again: an earlier layout's
    /// files were brought into the folder (the card 「找到了你之前的布局」, and the Store
    /// edition's own layout at its start).
    pub fn forget_config_on_disk(&self) {
        let asks = self.on_disk.borrow().asks;
        *self.on_disk.borrow_mut() = OnDisk {
            asks,
            ..Default::default()
        };
    }

    /// Where the configuration lives, as a fixed name for the log and feedback: the portable
    /// folder next to the program, %APPDATA% (under the old OpenFence name when that is
    /// reused), the Store package's private copy of %APPDATA%, or nowhere in this run.
    pub fn storage_kind(&self) -> &'static str {
        let dir = self.store.dir();
        if self.folder_from == FolderFrom::None {
            return "none";
        }
        if dir == portable_config_dir() {
            return "portable";
        }
        // A Store edition's first start has no folder yet: with no real %APPDATA%\PecoFence its
        // files go to the package's copy (the first start said "appdata" there).
        let in_package = in_package_folder(&self.store.primary_path())
            || in_package_folder(dir)
            || (!dir.exists() && pecofence_platform::process::is_packaged());
        let old_name = dir
            .file_name()
            .is_some_and(|n| n == std::ffi::OsStr::new(pecofence_core::brand::LEGACY_DATA_DIR));
        match (in_package, old_name) {
            (false, false) => "appdata",
            (false, true) => "appdata, old folder name",
            (true, false) => "store package",
            (true, true) => "store package, old folder name",
        }
    }

    pub fn backup_files(&self) -> Vec<PathBuf> {
        let mut v = self.store.list_backups();
        v.sort();
        v.reverse();
        v
    }

    /// While `locked_config` is set: loads the files again, without waiting, once that file
    /// opens. `None` while it (or another file in line) is still held open.
    pub fn load_after_lock(
        &mut self,
    ) -> Option<(LoadOutcome, pecofence_core::config_store::LoadReport)> {
        let path = self.locked_config.as_ref()?;
        if ConfigStore::is_locked(path) {
            return None;
        }
        let (outcome, report) = self.store.load_waiting(std::time::Duration::ZERO);
        if report.locked.is_some() {
            self.locked_config = report.locked;
            return None;
        }
        self.locked_config = None;
        // What showed meanwhile was never saved: the files' own snapshots, notes and scripts
        // replace it whole (`replace_config` would keep them beside the file's).
        self.config.snapshots.clear();
        self.config.notes.clear();
        self.config.scripts.clear();
        Some((outcome, report))
    }

    /// Replaces the whole configuration (import / backup restore) and re-derives the runtime
    /// state. Fence windows must be resynced by the caller. (Snapshot restore goes through
    /// `restore_snapshot`, which only swaps layouts.)
    pub fn replace_config(&mut self, mut config: Config) {
        // Keep the current item table when the file has none for this desktop (a snapshot
        // only carries layouts); memberships reference item ids either way.
        if config.items.is_empty() {
            config.items = std::mem::take(&mut self.config.items);
        } else {
            // The snapshots kept below (the "…前" undo snapshot among them) name icons by the
            // ids of the current table: the file's items take those ids, and the records of
            // files the file does not know stay, or restoring such a snapshot would show
            // its fences without their icons.
            self.keep_item_ids(&mut config);
        }
        // Snapshots are local history, including the "…前" undo snapshot the caller just took:
        // never let an import / backup file wipe them. The file's own (by id) fill the free
        // slots, newest first; the list stays oldest first.
        let mut snaps = std::mem::take(&mut self.config.snapshots);
        let mut incoming: Vec<_> = std::mem::take(&mut config.snapshots)
            .into_iter()
            .filter(|s| !snaps.iter().any(|x| x.id == s.id))
            .collect();
        incoming.sort_by_key(|s| std::cmp::Reverse(s.ts));
        incoming.truncate(pecofence_core::MAX_SNAPSHOTS.saturating_sub(snaps.len()));
        snaps.extend(incoming);
        snaps.sort_by_key(|s| s.ts);
        while snaps.len() > pecofence_core::MAX_SNAPSHOTS {
            snaps.remove(0);
        }
        config.snapshots = snaps;
        // Note texts and scripts belong to fences the kept snapshots may hold: keep the current
        // ones the file has none for (`prune_notes` drops what no layout or snapshot needs).
        for (id, text) in std::mem::take(&mut self.config.notes) {
            config.notes.entry(id).or_insert(text);
        }
        for (id, spec) in std::mem::take(&mut self.config.scripts) {
            config.scripts.entry(id).or_insert(spec);
        }
        // An export leaves the search history out: the files opened most from the search box
        // on this PC stay ranked first.
        if config.search_history.is_empty() {
            config.search_history = std::mem::take(&mut self.config.search_history);
        }
        config.drop_duplicates();
        pecofence_core::config_store::clamp_sizes(&mut config);
        pecofence_core::config_store::repair_unc_portals(&mut config);
        self.config = config;
        self.rebuild_catalog();
        self.layout = 0;
        self.ensure_layout();
        self.normalize_tabs();
        self.portal_cwd.clear();
        self.opened_folders.clear();
        self.show_own_views();
        self.dirty = true;
    }

    /// For a configuration about to replace this one: its items take the ids this PC has for
    /// the same files (a file from another PC names them under its own Desktop folder), and
    /// the records of files it does not know move into its table.
    fn keep_item_ids(&mut self, config: &mut Config) {
        let prefix = |path: &Option<String>| {
            path.as_deref()
                .and_then(|p| ItemKey::from_path(p).as_path().map(dir_prefix))
        };
        let (theirs, ours) = (
            prefix(&config.settings.desktop_path),
            prefix(&self.config.settings.desktop_path),
        );
        // The key this PC has for a file of the incoming configuration.
        let here = |key: &ItemKey| match (key.as_path(), &theirs, &ours) {
            (Some(path), Some(theirs), Some(ours)) if theirs != ours => {
                path.strip_prefix(theirs.as_str()).map_or_else(
                    || key.clone(),
                    |rest| ItemKey::Path(format!("{ours}{rest}")),
                )
            }
            _ => key.clone(),
        };
        let keys: HashSet<ItemKey> = config.items.values().map(|it| here(&it.key)).collect();
        let map: HashMap<ItemId, ItemId> = config
            .items
            .iter()
            .filter_map(|(id, item)| {
                let local = *self.catalog.get(&here(&item.key))?;
                (local != *id && !config.items.contains_key(&local)).then_some((*id, local))
            })
            .collect();
        config.rename_items(&map);
        let mut kept = 0usize;
        for (id, item) in std::mem::take(&mut self.config.items) {
            if !keys.contains(&item.key) && !config.items.contains_key(&id) {
                config.items.insert(id, item);
                kept += 1;
            }
        }
        tracing::debug!(
            renamed = map.len(),
            kept,
            "item ids of this PC kept in the incoming configuration"
        );
    }

    // ---- snapshots ---------------------------------------------------------------------------

    pub fn save_snapshot(&mut self, name: &str) -> uuid::Uuid {
        let name = name.trim();
        let name = if name.is_empty() {
            // The first 「快照 N」 from the count on that no snapshot has: after a delete the
            // count alone gave two snapshots the same name.
            (self.config.snapshots.len() + 1..)
                .map(|n| pecofence_core::i18n::format("快照 {0}", &[n.to_string()]))
                .find(|name| !self.config.snapshots.iter().any(|s| s.name == *name))
                .unwrap_or_default()
        } else {
            name.to_string()
        };
        self.remember_folder_views();
        let snap = pecofence_core::Snapshot {
            id: uuid::Uuid::new_v4(),
            name,
            ts: pecofence_core::now_unix(),
            layouts: self.config.layouts.clone(),
            notes: Default::default(),
            scripts: Default::default(),
        };
        let id = snap.id;
        self.config.snapshots.push(snap);
        while self.config.snapshots.len() > pecofence_core::MAX_SNAPSHOTS {
            self.config.snapshots.remove(0);
        }
        self.dirty = true;
        id
    }

    /// Keeps the layouts of `other`, the configuration of another copy on this PC, as a
    /// snapshot: its items take the ids this configuration has for the same files.
    pub fn keep_as_snapshot(&mut self, mut other: Config, name: &str) {
        let known = |(id, item): (&ItemId, &Item)| Some((*id, *self.catalog.get(&item.key)?));
        let map: HashMap<ItemId, ItemId> = other.items.iter().filter_map(known).collect();
        other.rename_items(&map);
        let id = self.save_snapshot(name);
        if let Some(snapshot) = self.config.snapshots.iter_mut().find(|s| s.id == id) {
            snapshot.layouts = other.layouts;
            (snapshot.notes, snapshot.scripts) = (other.notes, other.scripts);
        }
    }

    /// Restores a snapshot's layouts (settings, rules and items stay as they are) after saving
    /// a `backup_name` snapshot of the current ones. The target is looked up first, so the
    /// backup's eviction at `MAX_SNAPSHOTS` can never remove it. Returns the backup's id, or
    /// None (and saves nothing) when `id` is unknown.
    pub fn restore_snapshot_with_backup(
        &mut self,
        id: uuid::Uuid,
        backup_name: &str,
    ) -> Option<uuid::Uuid> {
        let snap = self.config.snapshots.iter().find(|s| s.id == id).cloned()?;
        let backup = self.save_snapshot(backup_name);
        // A snapshot that brings texts back puts the current ones into the backup.
        if !snap.notes.is_empty() || !snap.scripts.is_empty() {
            self.keep_tool_data_in(backup);
        }
        self.apply_snapshot(snap);
        Some(backup)
    }

    /// Snapshot `id` keeps the current note texts and scripts: it is the undo snapshot of an
    /// import or a backup restore, which replace them.
    pub fn keep_tool_data_in(&mut self, id: uuid::Uuid) {
        let (notes, scripts) = (self.config.notes.clone(), self.config.scripts.clone());
        if let Some(s) = self.config.snapshots.iter_mut().find(|s| s.id == id) {
            s.notes = notes;
            s.scripts = scripts;
            self.dirty = true;
        }
    }

    /// A snapshot's layouts, and the note texts and scripts it kept (an undo snapshot).
    fn apply_snapshot(&mut self, snap: pecofence_core::Snapshot) {
        self.apply_snapshot_layouts(snap.layouts);
        self.config.notes.extend(snap.notes);
        self.config.scripts.extend(snap.scripts);
    }

    /// Restores a snapshot's layouts without taking a backup first. False when `id` is unknown.
    pub fn restore_snapshot(&mut self, id: uuid::Uuid) -> bool {
        let Some(snap) = self.config.snapshots.iter().find(|s| s.id == id).cloned() else {
            return false;
        };
        self.apply_snapshot(snap);
        true
    }

    /// The fences a restore of snapshot `id` would show on the current monitors, as
    /// [`Self::restore_snapshot`] leaves them (`pecofence-cli snapshot restore --dry-run`). This
    /// state stays as it is: the restore runs on a copy of the layouts. None when `id` is unknown.
    pub fn snapshot_preview(&self, id: uuid::Uuid) -> Option<Vec<Fence>> {
        let snap = self.config.snapshots.iter().find(|s| s.id == id)?;
        let mut scratch = AppState {
            config: Config {
                settings: self.config.settings.clone(),
                ..Config::default()
            },
            // Never saved: the scratch state is dropped at the end of this call.
            store: ConfigStore::new(PathBuf::new()),
            saver: saver_for(&ConfigStore::new(PathBuf::new())),
            layout: 0,
            dirty: false,
            save_failed: false,
            catalog: HashMap::new(),
            portal_items: HashMap::new(),
            portal_members: HashMap::new(),
            portal_cwd: HashMap::new(),
            opened_folders: HashMap::new(),
            portal_missing: HashSet::new(),
            portal_waiting: HashMap::new(),
            folder_view_changed: HashSet::new(),
            note_inputs: HashSet::new(),
            on_disk: Default::default(),
            tmp_settle_at: std::cell::Cell::new(None),
            mark_awaited: Default::default(),
            routes_for_new: HashMap::new(),
            refile: HashSet::new(),
            renamed: HashSet::new(),
            names_read: None,
            arrived: Vec::new(),
            work_areas: self.work_areas.clone(),
            unplaced: Vec::new(),
            stayed: Vec::new(),
            gives_way: Vec::new(),
            first_run: false,
            recovered_from: None,
            unreadable_moved_to: None,
            load_failures: Vec::new(),
            current_desktop: None,
            locked_config: None,
            saves_held: false,
            folder_from: self.folder_from,
        };
        scratch.apply_snapshot_layouts(snap.layouts.clone());
        let layout = scratch.layout;
        Some(std::mem::take(&mut scratch.config.layouts[layout].fences))
    }

    fn apply_snapshot_layouts(&mut self, layouts: Vec<pecofence_core::Layout>) {
        self.config.layouts = layouts;
        self.layout = 0;
        self.ensure_layout();
        self.normalize_tabs();
        self.portal_cwd.clear();
        self.opened_folders.clear();
        self.show_own_views();
        self.dirty = true;
    }

    pub fn delete_snapshot(&mut self, id: uuid::Uuid) -> bool {
        let before = self.config.snapshots.len();
        self.config.snapshots.retain(|s| s.id != id);
        let removed = self.config.snapshots.len() != before;
        if removed {
            self.dirty = true;
        }
        removed
    }

    /// Fences "swap screen contents": every fence on monitor `a` moves to `b` and vice versa,
    /// keeping its anchored edge gaps (a right-anchored fence stays 16 DIP from the right edge
    /// of the other monitor, whatever its width).
    pub fn swap_monitors(&mut self, a: &str, b: &str) -> usize {
        if a == b {
            return 0;
        }
        let layout = self.layout;
        let areas = self.work_areas.clone();
        let mut n = 0;
        for f in &mut self.config.layouts[layout].fences {
            let to = if f.geometry.monitor == a {
                b
            } else if f.geometry.monitor == b {
                a
            } else {
                continue;
            };
            // Map onto the other work area first (denormalize keeps the anchored gaps against
            // the *stored* work_w/work_h), then store the geometry re-normalised there so x/y
            // and work_w/work_h stay consistent — a fence hosted as a tab has no window to do
            // this through FenceBoundsChanged.
            match areas.iter().find(|w| w.device_path == to) {
                Some(w) => {
                    let px = geometry::denormalize(&f.geometry, w);
                    f.geometry = geometry::normalize(px, w);
                }
                None => f.geometry.monitor = to.to_string(),
            }
            n += 1;
        }
        if n > 0 {
            self.dirty = true;
        }
        n
    }

    /// Desktop folder moved (OneDrive redirect, another drive): re-point every item record
    /// under the old path to the new one so fence memberships survive. Returns how many.
    pub fn migrate_desktop_path(&mut self, new_desktop: &Path) -> usize {
        let new_s = new_desktop.to_string_lossy().to_string();
        let old = match &self.config.settings.desktop_path {
            Some(o) => o.clone(),
            None => {
                self.config.settings.desktop_path = Some(new_s);
                self.dirty = true;
                return 0;
            }
        };
        let old_key = ItemKey::from_path(&old);
        let new_key = ItemKey::from_path(&new_s);
        if old_key == new_key {
            return 0;
        }
        let Some(old_prefix) = old_key.as_path().map(dir_prefix) else {
            return 0;
        };
        let Some(new_prefix) = new_key.as_path().map(dir_prefix) else {
            return 0;
        };
        let mut n = 0;
        for item in self.config.items.values_mut() {
            if let Some(path) = item.key.as_path()
                && let Some(rest) = path.strip_prefix(old_prefix.as_str())
            {
                let rest = rest.to_string();
                let moved = format!("{new_prefix}{rest}");
                item.key = ItemKey::Path(moved.clone());
                // The next desktop sync brings the new spelling.
                item.path = None;
                if let IconKey::ByContent { path, .. } = &mut item.icon_key {
                    *path = moved;
                }
                n += 1;
            }
        }
        self.config.settings.desktop_path = Some(new_s);
        self.rebuild_catalog();
        self.dirty = true;
        n
    }

    fn rebuild_catalog(&mut self) {
        self.catalog = self
            .config
            .items
            .iter()
            .map(|(id, it)| (it.key.clone(), *id))
            .collect();
    }

    /// Selects the layout for the current monitors, creating it on first use (the wizard
    /// default on the very first), and shows the fences there as the layout shown last has
    /// them: every monitor set shows the same fences, a layout keeps where they sit. Fences
    /// with no spot on these monitors yet are left in [`Self::unplaced`].
    pub fn ensure_layout(&mut self) {
        let found = self.config.layout_for(&self.work_areas);
        let target = match &found {
            Some(m) => {
                self.update_monitors(m);
                m.index
            }
            None => {
                let fences = if self.config.layouts.is_empty() {
                    self.default_fences()
                } else {
                    Vec::new()
                };
                let fingerprint = self.work_areas.iter().map(MonitorIdentity::of).collect();
                self.config.layouts.push(Layout {
                    fingerprint,
                    fences,
                    shown: 0,
                });
                self.dirty = true;
                self.config.layouts.len() - 1
            }
        };
        let source = self.config.last_shown().unwrap_or_else(|| {
            // Files from 0.1.3 and earlier kept separate fences per monitor set: the layout of
            // these monitors (or the first) takes in the others'.
            let base = if found.is_some() { target } else { 0 };
            if self.config.layouts.len() > 1 {
                self.config.merge_layout_fences(base);
            }
            base
        });
        // A new set takes the spots a layout made for the same monitor at the same resolution and
        // scale (back at 100 % after a 150 % one: not the squeezed 150 % spots).
        if found.is_none() && source != target {
            let seeded = self.config.seed_layout(source, target, &self.work_areas);
            let mut from: Vec<usize> = seeded.iter().map(|(_, i)| *i).collect();
            from.sort_unstable();
            from.dedup();
            tracing::info!(
                layout = target,
                from_layout = source,
                seeded = seeded.len(),
                seeded_from = ?from,
                "new monitor set: spots taken from layouts with the same monitor, resolution and scale"
            );
        }
        self.stayed.clear();
        self.gives_way.clear();
        let mut unplaced = if source == target {
            // Import / snapshot restore run this twice before the App settles them: keep the
            // fences the first pass found no spot for.
            std::mem::take(&mut self.unplaced)
        } else {
            let carried = self.config.carry_fences(source, target, &self.work_areas);
            let mut unplaced = carried.unplaced;
            // A screen that is as it was has been arranged anew since these monitors were shown
            // last: the spots they saved for the other fences were found around its fences as
            // they stood then. One that lies on a fence that stayed gives way now (a locked one
            // keeps its spot; 像桌面一样排列 lies under the others anyway).
            // (允许栅栏重叠: it keeps the spot it saved, on that fence.)
            if carried.rearranged && !self.config.settings.snapping.allow_overlap {
                let fences = &self.config.layouts[target].fences;
                let alone = |f: &&Fence| f.tab_host.is_none() && !f.desktop_layout;
                let stayed = |f: &&Fence| carried.stayed.contains(&f.id);
                let kept: Vec<PxRect> = (fences.iter().filter(alone).filter(stayed))
                    .map(|f| self.fence_px_rect(f))
                    .collect();
                let on_one = |f: &&Fence| {
                    let r = self.fence_px_rect(f);
                    let on = |k: &PxRect| {
                        r.left < k.right && k.left < r.right && r.top < k.bottom && k.top < r.bottom
                    };
                    !f.locked && !stayed(f) && !unplaced.contains(&f.id) && kept.iter().any(on)
                };
                self.gives_way = (fences.iter().filter(alone).filter(on_one))
                    .map(|f| f.id)
                    .collect();
            }
            tracing::info!(
                layout = target,
                from_layout = source,
                stayed = carried.stayed.len(),
                rearranged = carried.rearranged,
                give_way = self.gives_way.len(),
                "fences on a monitor that is as it was keep their spots"
            );
            self.stayed = carried.stayed;
            // Fences snapped together go to the new work area as one piece: placed one by
            // one, each by its own anchor, a column or a pair comes apart.
            let gap = self.config.settings.snapping.gap_px.clamp(0, 64) as f32;
            let kept = pecofence_core::geometry::keep_groups_together(
                &mut self.config.layouts[target].fences,
                &unplaced,
                &self.work_areas,
                gap,
            );
            tracing::debug!(
                layout = target,
                from_layout = source,
                without_spot = unplaced.len(),
                kept,
                "fences without a spot here: snapped groups carried as one piece"
            );
            unplaced.extend(&self.gives_way);
            unplaced
        };
        // A spot on a monitor that is not connected is no spot (older versions cloned a whole
        // layout onto a new monitor set).
        for f in &self.config.layouts[target].fences {
            let connected = self
                .work_areas
                .iter()
                .any(|w| w.device_path == f.geometry.monitor);
            if !connected && f.tab_host.is_none() && !unplaced.contains(&f.id) {
                unplaced.push(f.id);
            }
        }
        self.unplaced = unplaced;
        if self.config.mark_shown(target) || source != target {
            self.dirty = true;
        }
        self.layout = target;
        self.ensure_inbox();
    }

    /// A configuration whose fences include no 「桌面」 fence (a file edited by hand, as
    /// `config check` warns): the files no rule matches would be in no fence and show nowhere.
    /// It gets one, as a new configuration has it: arranged like the desktop, its own rect in
    /// the bottom right corner of the first monitor.
    fn ensure_inbox(&mut self) {
        if self.fences().iter().any(|f| f.kind == FenceKind::Inbox) {
            return;
        }
        let Some(work) = self.work_areas.first().cloned() else {
            return;
        };
        let gap = self.config.settings.snapping.gap_px.clamp(0, 64);
        let (w, h) = ((240.0 * work.scale()) as i32, (200.0 * work.scale()) as i32);
        let geo = geometry::normalize(
            PxRect {
                left: work.right - gap - w,
                top: work.bottom - gap - h,
                right: work.right - gap,
                bottom: work.bottom - gap,
            },
            &work,
        );
        let mut inbox = Fence::new(pecofence_core::i18n::text("桌面"), FenceKind::Inbox, geo);
        inbox.view.icon_size = self.config.settings.icon_size;
        inbox.desktop_layout = true;
        inbox.free_placement = true;
        tracing::warn!(fence = %inbox.id, "the configuration had no desktop fence: one added");
        let layout = self.layout;
        self.config.layouts[layout].fences.push(inbox);
        self.dirty = true;
    }

    /// The matched layout takes the connected monitors as they are: one found under another id
    /// (another port, or a file that saved GDI names) takes the new id there and in its fences'
    /// geometry, and a layout saved without resolutions takes the current ones.
    fn update_monitors(&mut self, found: &pecofence_core::LayoutMatch) {
        let layout = &mut self.config.layouts[found.index];
        for (saved, &j) in layout.fingerprint.iter_mut().zip(&found.pairs) {
            let now = MonitorIdentity::of(&self.work_areas[j]);
            let differs = saved.device_path != now.device_path
                || saved.gdi_name != now.gdi_name
                || saved.screen_px != now.screen_px
                || saved.dpi != now.dpi;
            if differs {
                *saved = now;
                self.dirty = true;
            }
        }
        let renamed = &found.renamed;
        if renamed.is_empty() {
            return;
        }
        for f in &mut layout.fences {
            if let Some((_, new)) = renamed.iter().find(|(old, _)| *old == f.geometry.monitor) {
                f.geometry.monitor = new.clone();
            }
        }
        tracing::info!(?renamed, "monitors found under another id");
    }

    /// Stardock-style first-run layout: right column 程序 / 文件夹 / 文件与文档 / 桌面(inbox).
    fn default_fences(&mut self) -> Vec<Fence> {
        let work = self.work_areas.first().cloned().unwrap_or(WorkArea {
            device_path: "primary".into(),
            gdi_name: String::new(),
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
            dpi: 96,
            mon_left: 0,
            mon_top: 0,
            mon_right: 1920,
            mon_bottom: 1040,
        });
        let ww = work.width_dip();
        let wh = work.height_dip();
        // Exactly three icon columns at the default icon size, so the column snap applied by
        // sync_fence_windows is a no-op and the right edge stays `gap` inside the work area.
        let icon = self.config.settings.icon_size;
        let col_w = crate::layout::GridMetrics::for_icon_size(
            icon,
            pecofence_core::FenceView::default().label_lines,
        )
        .width_for_columns(3);
        // The snapping gap (`snapping.gapPx`, clamped as `app::settings::snap_gap_dip` does):
        // the first-run fences stand as far apart as fences the user snaps together later.
        let gap = self.config.settings.snapping.gap_px.clamp(0, 64) as f32;
        let x = ww - gap - col_w;
        let heights = [240.0f32, 200.0, 240.0];
        let titles = [
            pecofence_core::i18n::text("程序"),
            pecofence_core::i18n::text("文件夹"),
            pecofence_core::i18n::text("文件与文档"),
        ];
        let mut y = gap;
        let mut fences = Vec::new();
        let mut ids = Vec::new();
        for (title, h) in titles.iter().zip(heights) {
            let h = h.min((wh - gap * 2.0) / 4.0).max(120.0);
            let geo = geometry::normalize(
                PxRect {
                    left: work.left + (x * work.scale()) as i32,
                    top: work.top + (y * work.scale()) as i32,
                    right: work.left + ((x + col_w) * work.scale()) as i32,
                    bottom: work.top + ((y + h) * work.scale()) as i32,
                },
                &work,
            );
            let mut f = Fence::new(title, FenceKind::Virtual, geo);
            f.view.icon_size = icon;
            ids.push(f.id);
            fences.push(f);
            y += h + gap;
        }
        let inbox_h = (wh - gap - y).max(160.0);
        let inbox_geo = geometry::normalize(
            PxRect {
                left: work.left + (x * work.scale()) as i32,
                top: work.top + (y * work.scale()) as i32,
                right: work.left + ((x + col_w) * work.scale()) as i32,
                bottom: work.top + ((y + inbox_h) * work.scale()) as i32,
            },
            &work,
        );
        let mut inbox = Fence::new(
            pecofence_core::i18n::text("桌面"),
            FenceKind::Inbox,
            inbox_geo,
        );
        inbox.view.icon_size = icon;
        // New configurations show the unsorted icons like the Windows desktop's (像桌面一样排列),
        // and as on a new Windows desktop (自动排列图标 off, 将图标与网格对齐 on) they stay where
        // they are dropped (自由摆放); a configuration saved before an option existed reads it
        // as off.
        inbox.desktop_layout = true;
        inbox.free_placement = true;
        fences.push(inbox);
        self.config.rules = RuleSet::default_presets(ids[0], ids[1], ids[2]);
        fences
    }

    pub fn fences(&self) -> &[Fence] {
        &self.config.layouts[self.layout].fences
    }

    fn layout_ref(&self) -> &Layout {
        &self.config.layouts[self.layout]
    }

    /// 允许栅栏重叠 (`snapping.allowOverlap`).
    pub fn overlap_allowed(&self) -> bool {
        self.config.settings.snapping.allow_overlap
    }

    /// 允许栅栏重叠: `order` is how the fence windows lie now, lowest first, hover raises taken
    /// out (`DesktopAnchor::lasting_order`); each fence gets its place, so that a start puts
    /// them back (`Fence::z`). Nothing with the switch off. Returns whether a place changed.
    pub fn note_window_order(&mut self, order: &[FenceId]) -> bool {
        if !self.overlap_allowed() {
            return false;
        }
        let mut changed = false;
        for f in &mut self.config.layouts[self.layout].fences {
            let z = order
                .iter()
                .position(|id| *id == f.id)
                .map(|i| i as u32 + 1);
            if z.is_some() && f.z != z {
                f.z = z;
                changed = true;
            }
        }
        self.dirty |= changed;
        changed
    }

    /// 允许栅栏重叠: the fences with a window from the lowest to the one on top, by the places
    /// noted (`Fence::z`); one without a place lies above the others, in the order of the list.
    /// None with the switch off: the windows keep the order they were made in.
    pub fn window_order(&self) -> Option<Vec<FenceId>> {
        if !self.overlap_allowed() {
            return None;
        }
        let mut hosts: Vec<&Fence> = (self.fences().iter())
            .filter(|f| f.tab_host.is_none())
            .collect();
        hosts.sort_by_key(|f| f.z.unwrap_or(u32::MAX));
        Some(hosts.iter().map(|f| f.id).collect())
    }

    // ---- tabbed fences ----------------------------------------------------------------------

    /// The window (host fence) a fence is shown in.
    pub fn host_of(&self, id: FenceId) -> FenceId {
        self.layout_ref().host_of(id)
    }

    /// Fences that own a window (not hosted as tabs), in layout order.
    pub fn host_fences(&self) -> Vec<Fence> {
        self.fences()
            .iter()
            .filter(|f| f.tab_host.is_none())
            .cloned()
            .collect()
    }

    pub fn tabs_of(&self, host: FenceId) -> Vec<FenceId> {
        self.layout_ref().tabs_of(host)
    }

    pub fn active_tab_of(&self, host: FenceId) -> FenceId {
        self.layout_ref().active_tab_of(host)
    }

    /// Repairs tab links (call after load / layout switch / delete). Returns true if changed.
    pub fn normalize_tabs(&mut self) -> bool {
        let layout = self.layout;
        let changed = self.config.layouts[layout].normalize_tabs();
        if changed {
            self.dirty = true;
        }
        changed
    }

    /// Makes `fence` a tab of `host`'s window (and moves any tabs `fence` hosted along). No-op
    /// when the two are the same window already.
    pub fn attach_tab(&mut self, fence: FenceId, host: FenceId) -> bool {
        let host = self.host_of(host);
        // Every kind of fence joins and hosts tabs, a tool fence (小工具) like the others
        // (feedback #331, #247): only a fence that is not in the layout is refused.
        if fence == host || self.fence(fence).is_none() || self.fence(host).is_none() {
            return false;
        }
        let layout = self.layout;
        for f in &mut self.config.layouts[layout].fences {
            if f.id == fence {
                f.tab_host = Some(host);
                f.active_tab = None;
            } else if f.tab_host == Some(fence) {
                f.tab_host = Some(host);
            }
        }
        if let Some(h) = self.fence_mut(host) {
            h.active_tab = Some(fence);
        }
        self.normalize_tabs();
        self.dirty = true;
        tracing::info!(%fence, %host, tabs = self.tabs_of(host).len(), "tab attached");
        // The window's virtual desktops apply to every tab in it; a window that holds the inbox
        // shows on every desktop (new desktop items land in the inbox).
        let host_desktops = self
            .fence(host)
            .map(|h| h.virtual_desktops.clone())
            .unwrap_or_default();
        let holds_inbox = self.window_holds_inbox(host);
        let desktops = if holds_inbox {
            Vec::new()
        } else {
            host_desktops.clone()
        };
        let differ = self
            .tabs_of(host)
            .iter()
            .filter_map(|t| self.fence(*t))
            .any(|f| f.virtual_desktops != desktops);
        if differ {
            tracing::info!(
                %host,
                window = ?host_desktops,
                holds_inbox,
                to = ?desktops,
                "the tabs take their window's virtual desktops"
            );
            self.set_virtual_desktops(host, desktops);
        }
        true
    }

    /// Whether the window `fence` is shown in holds the inbox (as its host or as a tab): such a
    /// window shows on every virtual desktop.
    pub fn window_holds_inbox(&self, fence: FenceId) -> bool {
        self.tabs_of(self.host_of(fence))
            .iter()
            .filter_map(|t| self.fence(*t))
            .any(|f| f.kind == FenceKind::Inbox)
    }

    pub fn detach_tab(&mut self, fence: FenceId) -> Option<pecofence_core::TabDetach> {
        let change = self.config.layouts[self.layout].detach_tab(fence)?;
        self.dirty = true;
        tracing::info!(%fence, "tab detached");
        Some(change)
    }

    pub fn cancel_tab_detach(&mut self, change: &pecofence_core::TabDetach) -> bool {
        let restored = self.config.layouts[self.layout].cancel_tab_detach(change);
        self.dirty |= restored;
        restored
    }

    /// Places `tab` at strip index `to` in `host`'s window (drag along the strip / 左移 右移).
    pub fn reorder_tab(&mut self, host: FenceId, tab: FenceId, to: usize) -> bool {
        let host = self.host_of(host);
        let layout = self.layout;
        let changed = self.config.layouts[layout].reorder_tab(host, tab, to);
        if changed {
            self.dirty = true;
        }
        changed
    }

    pub fn set_active_tab(&mut self, host: FenceId, tab: FenceId) {
        let host = self.host_of(host);
        let value = (tab != host).then_some(tab);
        if let Some(h) = self.fence_mut(host)
            && h.active_tab != value
        {
            h.active_tab = value;
            self.dirty = true;
        }
    }

    pub fn fence(&self, id: FenceId) -> Option<&Fence> {
        self.fences().iter().find(|f| f.id == id)
    }

    pub fn fence_mut(&mut self, id: FenceId) -> Option<&mut Fence> {
        let layout = self.layout;
        self.config.fence_mut(layout, id)
    }

    pub fn inbox_id(&self) -> Option<FenceId> {
        self.fences()
            .iter()
            .find(|f| f.kind == FenceKind::Inbox)
            .map(|f| f.id)
    }

    /// The loose areas, 「桌面」 first: it and the fences made for the loose icons of the other
    /// monitors. None while 「桌面」 is not arranged like the desktop.
    pub fn loose_areas(&self) -> Vec<FenceId> {
        let mut areas: Vec<&Fence> = (self.fences().iter())
            .filter(|f| f.is_loose_area() && f.desktop_layout)
            .collect();
        areas.sort_by_key(|f| f.kind != FenceKind::Inbox);
        match areas.first() {
            Some(first) if first.kind == FenceKind::Inbox => areas.iter().map(|f| f.id).collect(),
            _ => Vec::new(),
        }
    }

    /// The fences kept without a window: 为空时自动隐藏 is on and they show no items (a
    /// portal only at its root folder and a regular fence not while it shows a folder opened in
    /// it, so opening an empty folder keeps it), and the inbox while 显示 Windows 桌面图标时隐藏
    /// “桌面”栅栏 is on and the Windows icons show. A group of tabs goes while every tab of it
    /// is empty and has the option, and is back with the first icon of any of them (feedback
    /// #377); a tab never leaves the strip. Beside the Windows icons only a window of its own
    /// hides. A tool fence (小工具) that is switched off has no window either; as a tab it
    /// counts like an empty tab with the option: the window stays while another tab of it has
    /// something to show (the icons of its neighbours stay reachable), and the tool's tab says
    /// that 小工具 is off (`App::push_tool_view`).
    pub fn hidden_fences(&self) -> Vec<FenceId> {
        let settings = &self.config.settings;
        // 像桌面一样排列 draws the loose icons where Windows shows its own: with the Windows
        // icons shown they would be there twice, so 「桌面」 goes as with the option below.
        let for_windows_icons = !settings.hide_real_icons;
        let areas = self.loose_areas();
        let empty = |f: &Fence| {
            f.hide_when_empty
                && f.tool.is_none()
                && !self.can_go_up(f.id)
                && self.unsorted_held_items_of(f).next().is_none()
        };
        // A tool that is switched off shows nothing.
        let tool_off = |f: &Fence| f.tool.is_some_and(|t| !t.enabled(&settings.tools));
        self.fences()
            .iter()
            .filter(|f| {
                let tabs = self.tabs_of(f.id);
                let nothing_to_show =
                    (tabs.iter()).all(|t| self.fence(*t).is_some_and(|t| empty(t) || tool_off(t)));
                let beside_windows_icons = for_windows_icons
                    && (areas.contains(&f.id)
                        || (f.kind == FenceKind::Inbox && settings.hide_inbox_when_icons_shown));
                f.tab_host.is_none()
                    && (nothing_to_show || (beside_windows_icons && tabs.len() <= 1))
            })
            .map(|f| f.id)
            .collect()
    }

    /// Whether the fence picker of 设置 › 栅栏 marks `f` as hidden while empty: 为空时自动隐藏
    /// keeps its window away now. `hidden` is `hidden_fences()`, which names a group of tabs
    /// by its host alone: every tab of a hidden group is marked.
    pub fn hidden_while_empty(&self, f: &Fence, hidden: &[FenceId]) -> bool {
        f.hide_when_empty && hidden.contains(&f.tab_host.unwrap_or(f.id))
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Icons `host`'s window can switch to without waiting: the items of its tabs other than
    /// `shown` (the window reports those itself), each with that tab's icon edge in pixels on
    /// a monitor of `dpi`. Orphaned records show nowhere, so their icons are not wanted.
    pub fn tab_icons(&self, host: FenceId, shown: FenceId, dpi: u32) -> Vec<(&IconKey, u32)> {
        self.tabs_of(host)
            .into_iter()
            .filter(|&tab| tab != shown)
            .filter_map(|tab| self.fence(tab))
            .flat_map(|f| {
                let px = crate::layout::icon_px(f.view.layout, f.view.icon_size, dpi);
                self.items_of(f)
                    .into_iter()
                    .map(move |item| (&item.icon_key, px))
            })
            .collect()
    }

    /// Hands the configuration to the saver thread when it has unsaved changes, and returns
    /// without waiting for the disk: that thread writes the files and logs the result
    /// (`saver_for`). A save that fails there comes back through [`Self::take_save_failure`].
    pub fn save_if_dirty(&mut self) {
        if !self.dirty {
            return;
        }
        if self.saves_held {
            tracing::debug!("config save held: an earlier layout's files are being copied in");
            return;
        }
        if let Some(locked) = &self.locked_config {
            // Saving would rotate the user's files away while they cannot be read.
            tracing::debug!(path = %locked.display(), folder_from = self.folder_from.as_str(), "config save held: a config file is locked by another program, or there is no configuration folder");
            return;
        }
        let pruned = self.config.prune_notes();
        if pruned > 0 {
            tracing::info!(pruned, "note texts without a fence dropped");
        }
        self.remember_folder_views();
        self.config.saved_by = Some(env!("CARGO_PKG_VERSION").to_string());
        self.saver.save(self.config.clone());
        self.dirty = false;
        tracing::debug!("config handed to the saver thread");
    }

    /// [`Self::save_if_dirty`], then waits until the files are written: for a quit, the end
    /// of the session, and commands whose caller reads the files next. True when the files
    /// hold the configuration as it is now. `by` names the caller in the log.
    pub fn save_and_wait(&mut self, by: &'static str) -> bool {
        // A save that failed earlier is tried again here.
        self.note_save_failure();
        self.save_if_dirty();
        let started = std::time::Instant::now();
        self.saver.wait();
        let waited = started.elapsed();
        if waited >= SLOW_SAVE {
            let ms = crate::share_log::millis(waited);
            tracing::info!(by, ms, "waited for the config save");
        }
        self.note_save_failure();
        if !self.dirty {
            // The files hold everything: a failure before this save needs no notice now.
            self.save_failed = false;
        }
        !self.dirty
    }

    /// For a command whose caller reads the files next and has a thread of its own to wait on
    /// (the command line's connection): hands the configuration to the saver thread, as
    /// [`Self::save_if_dirty`] does, and returns the handle to wait for the files with. `None`
    /// when nothing could be handed over (a config file is locked): not saved.
    pub fn save_for_caller(&mut self) -> Option<pecofence_core::config_store::SaveWaiter> {
        // A save that failed earlier is tried again here.
        self.note_save_failure();
        self.save_if_dirty();
        (!self.dirty).then(|| self.saver.waiter())
    }

    /// Takes a failed save from the saver thread: its changes count as unsaved again, so
    /// the next save writes them, and the failure waits for [`Self::take_save_failure`].
    fn note_save_failure(&mut self) {
        if self.saver.take_failed() {
            self.dirty = true;
            self.save_failed = true;
        }
    }

    /// Whether a save failed on the saver thread since the last call (the tray then says
    /// so). The changes it held are unsaved again.
    pub fn take_save_failure(&mut self) -> bool {
        self.note_save_failure();
        std::mem::take(&mut self.save_failed)
    }

    /// Waits until the configurations handed to the saver thread are written, for the
    /// control window when a menu or dialog holds the App at the end of the session.
    pub fn save_waiter(&self) -> pecofence_core::config_store::SaveWaiter {
        self.saver.waiter()
    }

    // ---- desktop items ---------------------------------------------------------------------

    /// Rules only run automatically while "新项目出现在桌面时自动归类" is on; otherwise new
    /// items go to the inbox until the user applies the rules by hand.
    /// Also returns the facts the rules saw (`None`: the rules did not run).
    fn route_decision(
        &self,
        entry: &DesktopEntry,
    ) -> (Decision, Option<pecofence_core::ItemFacts>) {
        // The Recycle Bin and friends are not files: they always live in the inbox ("桌面").
        if entry.origin == EntryOrigin::Namespace {
            return (Decision::Default(Target::Inbox), None);
        }
        if self.config.rules.keep_updated {
            let facts = self.facts_for(entry);
            if self.may_be_marked(entry) && !facts.from_web {
                let key = ItemKey::from_path(&entry.path.to_string_lossy());
                self.mark_awaited.borrow_mut().insert(key);
            }
            // A shortcut with no bytes yet: the shell creates the file a moment before it
            // writes the link (Send To › 桌面快捷方式, feedback #125), and the rules would see
            // no target. It is routed once written (the write is the next folder event), or
            // once it has lasted as long as a `.tmp`.
            let unwritten = Self::unwritten_shortcut(&facts);
            let decision = if unwritten {
                Decision::Skip
            } else {
                self.config.rules.evaluate(&facts)
            };
            if decision == Decision::Skip
                && (unwritten || facts.file_name.to_lowercase().ends_with(".tmp"))
                && let Some(age) = facts.age_secs
                && age < pecofence_core::rules::TMP_SETTLE_SECS
            {
                let at = pecofence_core::now_unix()
                    + (pecofence_core::rules::TMP_SETTLE_SECS - age) as i64;
                self.sync_again_at(at);
            }
            (decision, Some(facts))
        } else {
            (Decision::Default(Target::Inbox), None)
        }
    }

    /// One line per desktop item the rules just placed or left out: the facts they saw (type,
    /// whether a shortcut's target could be read), which rule matched and where the item went,
    /// so a report of an icon in the wrong fence can be read from the log. A big batch (the
    /// first run, an unpacked archive) logs only its first [`ROUTE_LOG_MAX`] items.
    fn log_route(
        &self,
        reason: &'static str,
        facts: Option<&pecofence_core::ItemFacts>,
        decision: Decision,
        target: Option<&(FenceId, AssignedBy)>,
        logged: &mut usize,
    ) {
        if *logged >= ROUTE_LOG_MAX {
            return;
        }
        *logged += 1;
        let outcome = match (decision, facts) {
            (_, None) => "rules off",
            (Decision::Skip, Some(f)) if Self::unwritten_shortcut(f) => "shortcut not written yet",
            (Decision::Skip, _) => "left out",
            (Decision::Route { .. }, _) => "rule matched",
            (Decision::Default(_), _) => "no rule matched",
        };
        let rule_index = match decision {
            Decision::Route { rule, .. } => {
                self.config.rules.list.iter().position(|r| r.id == rule)
            }
            _ => None,
        };
        let what = facts
            .and_then(pecofence_core::rules::classify)
            .map_or("other", pecofence_core::rules::category_name);
        let lnk = facts.is_some_and(|f| f.file_name.to_lowercase().ends_with(".lnk"));
        tracing::info!(
            reason,
            outcome,
            what,
            ?rule_index,
            rules = self.config.rules.list.len(),
            lnk,
            lnk_target_read = lnk && facts.is_some_and(|f| f.shortcut_target.is_some()),
            folder = facts.is_some_and(|f| f.is_folder),
            size = facts.map_or(0, |f| f.size_bytes),
            age_s = ?facts.and_then(|f| f.age_secs),
            from_web = facts.is_some_and(|f| f.from_web),
            placed = target.is_some(),
            inbox = target.is_some_and(|(f, _)| Some(*f) == self.inbox_id()),
            "desktop item routed"
        );
    }

    /// The fences the files of a running paste or drop go to (the App's pending routes), named
    /// before a sync: a new desktop file among them is put into its fence by that sync itself.
    /// It was first filed by the rules (into 「桌面」, mostly) and moved from there right after.
    /// The keys of the desktop files and folders PecoFence has a record of: what the start's
    /// read of the desktop (`sync::StartRead`) need not read targets or names for.
    pub fn known_keys(&self) -> HashSet<ItemKey> {
        self.catalog.keys().cloned().collect()
    }

    pub fn set_routes_for_new(&mut self, routes: HashMap<ItemKey, FenceId>) {
        self.routes_for_new = routes;
    }

    /// The names of the desktop's files that came with a listing made off the UI thread
    /// (`App::on_fs_batch`), for the sync that follows; None: that sync asks the shell itself.
    pub fn set_names_read(&mut self, names: Option<HashMap<PathBuf, HashMap<String, String>>>) {
        self.names_read = names;
    }

    /// `id` if it is a fence that can hold routed desktop items. A folder portal never shows
    /// `fence.items` (its content comes from the folder), so routing into one would make the
    /// item vanish from every fence.
    pub fn routable_fence(&self, id: FenceId) -> Option<FenceId> {
        self.fence(id).filter(|f| f.holds_items()).map(|f| f.id)
    }

    fn target_fence(&self, decision: Decision) -> Option<(FenceId, AssignedBy)> {
        let inbox = self.inbox_id();
        match decision {
            Decision::Skip => None,
            Decision::Route { target, rule } => {
                let fence = match target {
                    Target::Inbox => inbox?,
                    Target::Fence(id) if self.routable_fence(id).is_some() => id,
                    Target::Fence(_) => inbox?,
                };
                Some((fence, AssignedBy::Rule(rule)))
            }
            Decision::Default(target) => {
                let fence = match target {
                    Target::Inbox => inbox?,
                    Target::Fence(id) if self.routable_fence(id).is_some() => id,
                    Target::Fence(_) => inbox?,
                };
                Some((fence, AssignedBy::Migration))
            }
        }
    }

    fn facts_for(&self, entry: &DesktopEntry) -> pecofence_core::ItemFacts {
        let last_opened = self
            .catalog
            .get(&ItemKey::from_path(&entry.path.to_string_lossy()))
            .and_then(|id| self.config.items.get(id))
            .and_then(|it| it.last_opened);
        let mut facts = Self::facts_at(entry, last_opened, pecofence_core::now_unix());
        facts.from_web = self.may_be_marked(entry) && shell::marked_as_download(&entry.path);
        facts
    }

    /// A rule asks for downloaded files and `entry` can be one: no folder, and no copy.
    fn may_be_marked(&self, entry: &DesktopEntry) -> bool {
        self.config.rules.asks_from_web()
            && !entry.is_folder
            && pecofence_core::rules::written_here(entry.created, entry.mtime)
    }

    /// The desktop is synced again at `at` (Unix seconds), or sooner if that was asked for.
    fn sync_again_at(&self, at: i64) {
        let soonest = self.tmp_settle_at.get().map_or(at, |t| t.min(at));
        self.tmp_settle_at.set(Some(soonest));
    }

    /// A download that just got its name (a file in no fence until now) and has no mark yet, while
    /// a rule asks for it: Edge wrote the mark 0.1 to 0.5 s after the name. It is left out of this
    /// pass, once, so that its icon does not show in another fence first.
    fn waits_for_mark(&self, key: &ItemKey, entry: &DesktopEntry) -> bool {
        let now = pecofence_core::now_unix();
        let age = Self::age_secs(entry.created, entry.mtime, now);
        let waits = self.config.rules.keep_updated
            && age.is_some_and(|s| s < pecofence_core::rules::TMP_SETTLE_SECS)
            && !pecofence_core::rules::is_temporary(&entry.file_name, age)
            && self.may_be_marked(entry)
            && !shell::marked_as_download(&entry.path)
            && self.mark_awaited.borrow_mut().insert(key.clone());
        if waits {
            tracing::debug!("a download has its name and not its mark yet: the rules wait for it");
            self.sync_again_at(now + 1);
        }
        waits
    }

    /// The file `key`, which the rules placed as one without Windows' mark of a download, has
    /// it now. It is looked at again at each sync until its last write is a minute old.
    fn mark_came(&self, key: &ItemKey, entry: &DesktopEntry) -> bool {
        let mut awaited = self.mark_awaited.borrow_mut();
        if !awaited.contains(key) {
            return false;
        }
        let came = self.may_be_marked(entry) && shell::marked_as_download(&entry.path);
        let age = Self::age_secs(entry.created, entry.mtime, pecofence_core::now_unix());
        if came || age.is_none_or(|s| s >= pecofence_core::rules::TMP_SETTLE_SECS) {
            awaited.remove(key);
        }
        came
    }

    /// Whole days between `now` and the later of last write and last open; `None` when the
    /// file reports no time at all.
    fn idle_days(mtime: i64, last_opened: Option<i64>, now: i64) -> Option<u32> {
        let last = mtime.max(last_opened.unwrap_or(0));
        (last > 0).then_some(((now - last).max(0) / 86_400) as u32)
    }

    fn facts_at(
        entry: &DesktopEntry,
        last_opened: Option<i64>,
        now: i64,
    ) -> pecofence_core::ItemFacts {
        let mut facts = Self::plain_facts(entry, last_opened, now);
        let lower = entry.file_name.to_lowercase();
        // What a target is kept for: the time and the size (`lnk_targets::Stamp`).
        let stamp = (entry.mtime, entry.size);
        if lower.ends_with(".lnk") {
            // The target read off the UI thread when there is one (the App keeps a new
            // shortcut out of its syncs until then, `hold_unread_shortcuts`, and the start
            // reads them on a thread, `sync::StartRead`); read here after an operation of our
            // own and for a shortcut that waited too long, once.
            let path = entry.path.to_string_lossy();
            let known = crate::app::lnk_targets::known(&path, Some(stamp));
            facts.shortcut_target = known.unwrap_or_else(|| {
                let started = std::time::Instant::now();
                crate::app::lnk_targets::test_slow_target();
                let target = shell::shortcut_target(&entry.path);
                let ms = started.elapsed().as_secs_f32() * 1000.0;
                if ms >= 20.0 {
                    tracing::debug!(
                        ms,
                        found = target.is_some(),
                        "a shortcut's target took long to read on the UI thread"
                    );
                }
                crate::app::lnk_targets::keep(&path, stamp, target.clone());
                target
            });
            facts.shortcut_target_ext = facts
                .shortcut_target
                .as_deref()
                .map(pecofence_core::rules::target_ext);
        } else if lower.ends_with(".url") {
            // As a .lnk: read off the UI thread when the file was held back for it or came
            // with the start's read of the desktop, here otherwise.
            let path = entry.path.to_string_lossy();
            let known = crate::app::lnk_targets::known(&path, Some(stamp));
            facts.shortcut_target = known.unwrap_or_else(|| {
                crate::app::lnk_targets::test_slow_target();
                let target = shell::url_shortcut_target(&entry.path);
                crate::app::lnk_targets::keep(&path, stamp, target.clone());
                target
            });
            facts.shortcut_target_ext = Some(".url".into());
        }
        facts
    }

    /// [`Self::facts_at`] without reading shortcut targets (a COM round trip per shortcut):
    /// enough for every condition but the shortcut target and the program type.
    pub(crate) fn plain_facts(
        entry: &DesktopEntry,
        last_opened: Option<i64>,
        now: i64,
    ) -> pecofence_core::ItemFacts {
        pecofence_core::ItemFacts {
            file_name: entry.file_name.clone(),
            is_folder: entry.is_folder,
            size_bytes: entry.size,
            shortcut_target: None,
            shortcut_target_ext: None,
            created_minutes_local: pecofence_platform::fileinfo::local_time_parts(entry.created)
                .map(|(m, _)| m),
            created_weekday: pecofence_platform::fileinfo::local_time_parts(entry.created)
                .map(|(_, d)| d),
            origin: match entry.origin {
                EntryOrigin::UserDesktop => Origin::UserDesktop,
                EntryOrigin::PublicDesktop => Origin::PublicDesktop,
                EntryOrigin::Namespace => Origin::Namespace,
            },
            is_hidden: false,
            is_system: false,
            from_web: false,
            idle_days: Self::idle_days(entry.mtime, last_opened, now),
            age_secs: Self::age_secs(entry.created, entry.mtime, now),
        }
    }

    /// A `.lnk` of 0 bytes that appeared less than [`TMP_SETTLE_SECS`] ago: still being written.
    ///
    /// [`TMP_SETTLE_SECS`]: pecofence_core::rules::TMP_SETTLE_SECS
    fn unwritten_shortcut(facts: &pecofence_core::ItemFacts) -> bool {
        !facts.is_folder
            && facts.size_bytes == 0
            && facts.file_name.to_lowercase().ends_with(".lnk")
            && facts
                .age_secs
                .is_some_and(|s| s < pecofence_core::rules::TMP_SETTLE_SECS)
    }

    /// Seconds since the later of creation and last write; `None` when the file reports no
    /// time at all.
    fn age_secs(created: i64, mtime: i64, now: i64) -> Option<u64> {
        let last = created.max(mtime);
        (last > 0).then(|| (now - last).max(0) as u64)
    }

    /// When a `.tmp` skipped as too new will have lasted long enough to be routed (Unix
    /// seconds), once; see `tmp_settle_at`.
    pub fn take_tmp_settle_at(&self) -> Option<i64> {
        self.tmp_settle_at.take()
    }

    /// The desktop files the last sync put into fences that already showed icons, once: their
    /// fences scroll to show them (`FenceWindow::reveal_arrived`).
    pub fn take_arrived(&mut self) -> Vec<(FenceId, ItemId)> {
        std::mem::take(&mut self.arrived)
    }

    /// Reconciles the item table with the current desktop contents. New items are routed by the
    /// rule set; missing items are marked orphaned (membership kept) and garbage-collected
    /// after seven days.
    pub fn sync_desktop(&mut self, entries: &[DesktopEntry]) -> SyncReport {
        self.sync_desktop_partly_read(entries, &[])
    }

    /// [`Self::sync_desktop`] with a listing that could not read the `unread` desktop folders
    /// in full: their items missing from it are not orphaned.
    pub fn sync_desktop_partly_read(
        &mut self,
        entries: &[DesktopEntry],
        unread: &[EntryOrigin],
    ) -> SyncReport {
        let mut report = SyncReport::default();
        let now = pecofence_core::now_unix();
        let mut seen: HashSet<ItemId> = HashSet::new();
        // One pass over the fences instead of a search per entry (quadratic on a crowded
        // desktop).
        let in_fence: HashSet<ItemId> = self
            .fences()
            .iter()
            .flat_map(|f| f.items.iter().map(|r| r.item_id))
            .collect();
        // Fences that showed icons before this pass: what lands in one of them now goes after
        // its icons (`place_last`). Into an empty fence (the first run) the icons come by name.
        let shown: HashSet<FenceId> = self
            .fences()
            .iter()
            .filter(|f| self.own_item_count(f) > 0)
            .map(|f| f.id)
            .collect();
        let mut arrived: Vec<(FenceId, ItemId)> = Vec::new();
        // Items routed this pass that got a log line (see `log_route`).
        let mut logged = 0usize;
        // Naming new entries one at a time costs several ms each on a OneDrive desktop: a batch
        // of them (first run, an unpacked archive) is named per folder in one go, as
        // `refresh_portal` does.
        let mut new_dirs: Vec<&Path> = Vec::new();
        let mut new_count = 0usize;
        for entry in entries {
            if entry.origin == EntryOrigin::Namespace
                || self
                    .catalog
                    .contains_key(&ItemKey::from_path(&entry.path.to_string_lossy()))
            {
                continue;
            }
            new_count += 1;
            if let Some(d) = entry.path.parent()
                && !new_dirs.contains(&d)
            {
                new_dirs.push(d);
            }
        }
        // Where the time of a pass with new items goes (logged at its end): their names, and
        // what the rules read to place them (a shortcut's target).
        let names_started = std::time::Instant::now();
        let mut route_time = std::time::Duration::ZERO;
        let listed: HashMap<PathBuf, HashMap<String, String>> = match self.names_read.take() {
            // Listed off the UI thread, with the folders.
            Some(read) => read,
            None if new_count > 2 => new_dirs
                .iter()
                .map(|d| (d.to_path_buf(), shell::display_names_in(d)))
                .collect(),
            None => HashMap::new(),
        };
        let names_time = names_started.elapsed();

        for entry in entries {
            let key = ItemKey::from_path(&entry.path.to_string_lossy());
            let (icon_key, _) = crate::icons::icon_key_for_entry(
                &entry.path,
                entry.is_folder,
                entry.mtime,
                entry.attributes,
            );
            if let Some(&id) = self.catalog.get(&key) {
                seen.insert(id);
                let mut returned = false;
                if let Some(item) = self.config.items.get_mut(&id) {
                    let mut changed = false;
                    if item.orphaned_since.is_some() {
                        item.orphaned_since = None;
                        changed = true;
                        returned = true;
                    }
                    if item.mtime != entry.mtime || item.icon_key != icon_key {
                        item.mtime = entry.mtime;
                        item.icon_key = icon_key;
                        changed = true;
                    }
                    if item.size != entry.size {
                        item.size = entry.size;
                        changed = true;
                    }
                    // What a cloud folder says of the file (`shell::cloud_mark`) changes here.
                    if item.attrs != entry.attributes {
                        item.attrs = entry.attributes;
                        changed = true;
                    }
                    // A deleted file's record is reused by a folder of the same name (or the
                    // other way round) while it is still catalogued.
                    if item.is_folder != entry.is_folder {
                        item.is_folder = entry.is_folder;
                        changed = true;
                    }
                    // The key ignores case: a case-only rename (or a file from an older
                    // version) brings the on-disk spelling here.
                    let path = entry.path.to_string_lossy();
                    if item.path.as_deref() != Some(&*path) {
                        item.path = Some(path.into_owned());
                        changed = true;
                    }
                    if changed {
                        report.updated += 1;
                        self.dirty = true;
                    }
                }
                // A file that went and came back, kept for its cell on the freely placed 「桌面」
                // (see the orphans below), where the default or a rule had put it: the rules
                // place it as they place a new file. Where that is the fence it is in, it
                // stands in its cell again.
                // So is a rename that newly matches a name condition or names a new file (#404),
                // or that another program made to a different extension (#330).
                // And a download whose mark came after it was placed (`mark_came`).
                let by_name = self.renamed.remove(&id);
                let asked = self.refile.remove(&id);
                let renamed = self.config.rules.keep_updated
                    && (asked || by_name && self.is_first_name(id, entry.created));
                let marked = self.mark_came(&key, entry);
                if (returned || renamed || marked)
                    && in_fence.contains(&id)
                    && !self.placed_by_user(id)
                {
                    let (decision, facts) = self.route_decision(entry);
                    let from = self.config.fence_of_item(self.layout, id);
                    let target = if renamed
                        && matches!(decision, Decision::Default(_))
                        && (by_name || self.config.rules.unmatched == Unmatched::Stay)
                    {
                        None
                    } else {
                        self.target_fence(decision)
                    };
                    // The decision is logged as a new file's is (what the rules saw, which
                    // rule matched, where the file goes), also when the file keeps its fence:
                    // a shortcut made again under the name of one deleted before left no
                    // line that said why it stood where it stood.
                    self.log_route(
                        if renamed {
                            "renamed file"
                        } else if marked {
                            "file marked as a download"
                        } else {
                            "returned file"
                        },
                        facts.as_ref(),
                        decision,
                        target.as_ref(),
                        &mut logged,
                    );
                    if let Some((fence, by)) = target
                        && from != Some(fence)
                        && self.config.assign(self.layout, id, fence, by).is_some()
                    {
                        tracing::info!(%fence, renamed, marked, "a returned desktop file is placed by the rules again");
                        report.updated += 1;
                        self.dirty = true;
                        if shown.contains(&fence) {
                            arrived.push((fence, id));
                        }
                    } else {
                        tracing::debug!(fence = ?from, "a returned desktop file keeps its fence and place");
                    }
                }
                // An item that exists but is in no fence (e.g. its fence was deleted, or a .tmp
                // skipped while fresh) → route. Counted, so the caller refreshes the windows.
                if !in_fence.contains(&id) && !self.waits_for_mark(&key, entry) {
                    let (decision, facts) = self.route_decision(entry);
                    let target = self.target_fence(decision);
                    report.note_route(target.as_ref());
                    // Logged once it lands: an Office lock file stays left out sync after sync.
                    if target.is_some() {
                        self.log_route(
                            "in no fence",
                            facts.as_ref(),
                            decision,
                            target.as_ref(),
                            &mut logged,
                        );
                    }
                    if let Some((fence, by)) = target
                        && self.config.assign(self.layout, id, fence, by).is_some()
                    {
                        report.updated += 1;
                        self.dirty = true;
                        if shown.contains(&fence) {
                            arrived.push((fence, id));
                        }
                    }
                }
                continue;
            }
            // New item.
            let display_name = entry
                .path
                .parent()
                .and_then(|d| listed.get(d))
                .and_then(|names| names.get(&entry.file_name.to_lowercase()))
                .cloned()
                .or_else(|| shell::display_name(&entry.path))
                .unwrap_or_else(|| plain_name(entry));
            let item = Item {
                id: uuid::Uuid::new_v4(),
                key: key.clone(),
                origin: match entry.origin {
                    EntryOrigin::UserDesktop => Origin::UserDesktop,
                    EntryOrigin::PublicDesktop => Origin::PublicDesktop,
                    EntryOrigin::Namespace => Origin::Namespace,
                },
                display_name,
                file_id: None,
                mtime: entry.mtime,
                is_folder: entry.is_folder,
                attrs: entry.attributes,
                icon_key,
                orphaned_since: None,
                size: entry.size,
                open_count: 0,
                last_opened: None,
                path: Some(entry.path.to_string_lossy().into_owned()),
            };
            let id = item.id;
            self.config.items.insert(id, item);
            // A file a paste or a drop is bringing goes to the fence it was pasted or
            // dropped into, and the rules are not asked.
            let named = (self.routes_for_new.get(&key).copied())
                .and_then(|fence| self.routable_fence(fence));
            self.catalog.insert(key, id);
            seen.insert(id);
            let target = match named {
                Some(fence) => {
                    if logged < ROUTE_LOG_MAX {
                        logged += 1;
                        tracing::info!(%fence, "new desktop file goes straight to the fence its paste or drop named");
                    }
                    Some((fence, AssignedBy::User))
                }
                None => {
                    let route_started = std::time::Instant::now();
                    let (decision, facts) = self.route_decision(entry);
                    route_time += route_started.elapsed();
                    let target = self.target_fence(decision);
                    if entry.origin != EntryOrigin::Namespace {
                        self.log_route(
                            "new item",
                            facts.as_ref(),
                            decision,
                            target.as_ref(),
                            &mut logged,
                        );
                    }
                    target
                }
            };
            report.note_route(target.as_ref());
            if let Some((fence, by)) = target {
                self.config.assign(self.layout, id, fence, by);
                if shown.contains(&fence) {
                    arrived.push((fence, id));
                }
            }
            report.added += 1;
            self.dirty = true;
        }
        report.unread = unread.len();
        if new_count > 0 {
            tracing::debug!(
                new = new_count,
                names_ms = names_time.as_secs_f32() * 1000.0,
                rules_ms = route_time.as_secs_f32() * 1000.0,
                "desktop sync: time for the new items' names and for what the rules read"
            );
        }
        self.place_last(&arrived);
        self.arrived = arrived;

        // Orphans.
        let unread: Vec<Origin> = unread
            .iter()
            .map(|o| match o {
                EntryOrigin::UserDesktop => Origin::UserDesktop,
                EntryOrigin::PublicDesktop => Origin::PublicDesktop,
                EntryOrigin::Namespace => Origin::Namespace,
            })
            .collect();
        // A deleted item keeps its record only where the user moved it into a fence: an item a
        // rule or the default placed gets the same place from them when it returns, so its
        // record would only grow the file. A manual position says nothing here: 手动 order
        // writes one for every icon of the fence when new ones arrive.
        let placed_by_user: HashSet<ItemId> = self
            .config
            .layouts
            .iter()
            .flat_map(|l| &l.fences)
            .flat_map(|f| &f.items)
            .filter(|r| r.assigned_by == AssignedBy::User)
            .map(|r| r.item_id)
            .collect();
        // 自由摆放: an icon's cell on the desktop is its place as the user sees it, whether he
        // dropped it there or left it where it came. A file that goes and comes back (Delete
        // then Ctrl+Z, a restore from the Recycle Bin, a program that saves by deleting the
        // file and writing it again, the Recycle Bin while Windows shows its own icons)
        // returns to that cell, so its record stays like a hand-placed one's.
        let free_cells: HashSet<ItemId> = self
            .config
            .layouts
            .iter()
            .flat_map(|l| &l.fences)
            .filter(|f| f.desktop_layout && f.free_placement)
            .flat_map(|f| {
                f.desktop_cells
                    .keys()
                    .copied()
                    .filter(|id| f.contains_item(*id))
            })
            .collect();
        let (mut placed, mut aged) = (0usize, 0usize);
        let mut to_remove = Vec::new();
        let mut kept: Vec<(i64, ItemId)> = Vec::new();
        for (id, item) in self.config.items.iter_mut() {
            if seen.contains(id) || unread.contains(&item.origin) {
                continue;
            }
            let since = match item.orphaned_since {
                Some(since) => since,
                None => {
                    item.orphaned_since = Some(now);
                    report.removed += 1;
                    self.dirty = true;
                    now
                }
            };
            if !placed_by_user.contains(id) && !free_cells.contains(id) {
                placed += 1;
                to_remove.push(*id);
            } else if now - since > ORPHAN_GC_SECS {
                aged += 1;
                to_remove.push(*id);
            } else {
                kept.push((since, *id));
            }
        }
        // The limit is for records that pile up over days; the last minutes' are all kept.
        let recent = kept
            .iter()
            .filter(|(since, _)| now - since <= ORPHAN_UNDO_SECS)
            .count();
        let over = (kept.len() - recent).saturating_sub(MAX_ORPHANS);
        if over > 0 {
            kept.sort();
            to_remove.extend(kept.drain(..over).map(|(_, id)| id));
        }
        if !to_remove.is_empty() {
            tracing::info!(
                placed_by_rules = placed,
                older_than_7_days = aged,
                over_limit = over,
                kept = kept.len(),
                kept_recent = recent,
                "records of deleted desktop items dropped"
            );
        }
        for id in to_remove {
            self.remove_item_record(id);
        }
        report
    }

    /// 手动 order: icons that just arrived in a fence that already showed icons go after them,
    /// as new files do on the Windows desktop; the icons there keep the order they are shown
    /// in (a fence never arranged by hand shows them by name: that order is written down
    /// now). Sorted fences and folders shown in a fence ignore it.
    fn place_last(&mut self, arrived: &[(FenceId, ItemId)]) {
        let mut fences: Vec<FenceId> = arrived.iter().map(|(f, _)| *f).collect();
        fences.sort();
        fences.dedup();
        for fence in fences {
            let items: Vec<ItemId> = arrived
                .iter()
                .filter(|(f, _)| *f == fence)
                .map(|(_, i)| *i)
                .collect();
            let Some(f) = self.fence(fence) else {
                continue;
            };
            if f.view.sort != SortMode::Manual || self.portal_path(fence).is_some() {
                continue;
            }
            let moved = self.reorder_items(fence, &items, usize::MAX);
            tracing::info!(%fence, items = items.len(), moved, "new icons placed after the others (manual order)");
        }
    }

    /// Removes a desktop item's record from the table, the catalog and the fences.
    fn remove_item_record(&mut self, id: ItemId) {
        if let Some(item) = self.config.items.remove(&id) {
            self.catalog.remove(&item.key);
        }
        for f in &mut self.config.layouts[self.layout].fences {
            f.items.retain(|r| r.item_id != id);
        }
        self.dirty = true;
    }

    /// Before the user renames an item to `path`: a file of that name deleted less than seven
    /// days ago still has its (orphaned) record, which would take the renamed file for the old
    /// one at the next sync and move it into the old file's fence. Drop that record.
    pub fn forget_orphan_at(&mut self, path: &Path) {
        let key = ItemKey::from_path(&path.to_string_lossy());
        if let Some(&id) = self.catalog.get(&key)
            && self
                .config
                .items
                .get(&id)
                .is_some_and(|it| it.orphaned_since.is_some())
        {
            self.remove_item_record(id);
        }
    }

    /// Live workspace entries, including the current contents of folder portals.
    /// The same file mirrored by several fences is counted once.
    pub fn workspace_item_count(&self) -> usize {
        self.config
            .items
            .values()
            .chain(self.portal_items.values())
            .filter(|item| item.orphaned_since.is_none())
            .map(|item| &item.key)
            .collect::<HashSet<_>>()
            .len()
    }

    /// Items of `fence` with their refs, as stored (orphans hidden), before any sort: what its
    /// window shows, or with `held` what it holds (a regular fence showing a folder opened in it
    /// still holds its own icons).
    fn fence_members<'s, 'f>(
        &'s self,
        fence: &'f Fence,
        held: bool,
    ) -> Vec<(Option<&'f ItemRef>, &'s Item)> {
        let folder = if held {
            self.portal_root(fence.id)
        } else {
            self.folder_root(fence.id)
        };
        // A smart fence's search results live with the portal items (paths, rebuilt each run).
        if folder.is_some() || fence.smart.is_some() {
            self.portal_members
                .get(&fence.id)
                .map(|ids| {
                    ids.iter()
                        .filter_map(|i| self.portal_items.get(i).map(|it| (None, it)))
                        .collect()
                })
                .unwrap_or_default()
        } else {
            self.own_members(fence).collect()
        }
    }

    /// The desktop items assigned to `fence` (orphans hidden), whatever it shows right now.
    fn own_members<'s, 'f>(
        &'s self,
        fence: &'f Fence,
    ) -> impl Iterator<Item = (Option<&'f ItemRef>, &'s Item)> {
        fence
            .items
            .iter()
            .filter_map(|r| self.config.items.get(&r.item_id).map(|it| (Some(r), it)))
            .filter(|(_, it)| it.orphaned_since.is_none())
    }

    /// How many desktop items are assigned to `fence`: what deleting it sends back to the inbox
    /// (a fence showing a folder keeps its own icons meanwhile).
    pub fn own_item_count(&self, fence: &Fence) -> usize {
        self.own_members(fence).count()
    }

    /// The items [`Self::own_item_count`] counts.
    pub fn own_item_ids(&self, fence: &Fence) -> Vec<ItemId> {
        self.own_members(fence).map(|(_, it)| it.id).collect()
    }

    /// What `fence` holds, in no particular order (orphans hidden): a portal's folder, any other
    /// fence's own icons, also while it shows a folder opened in it. The CLI's view, for callers
    /// that only need the set, without the sort `held_items_of` pays for.
    pub fn unsorted_held_items_of<'s>(&'s self, fence: &Fence) -> impl Iterator<Item = &'s Item> {
        self.fence_members(fence, true)
            .into_iter()
            .map(|(_, it)| it)
    }

    /// Items of `fence` in display order (orphans hidden), as its window shows them.
    pub fn items_of(&self, fence: &Fence) -> Vec<&Item> {
        self.sorted_members(fence, false)
    }

    /// [`Self::items_of`] in no particular order, for callers that count or test the items:
    /// the order costs a sort of the whole fence.
    pub fn unsorted_items_of<'s>(&'s self, fence: &Fence) -> impl Iterator<Item = &'s Item> {
        self.fence_members(fence, false)
            .into_iter()
            .map(|(_, it)| it)
    }

    /// [`Self::unsorted_held_items_of`] in display order.
    pub fn held_items_of(&self, fence: &Fence) -> Vec<&Item> {
        self.sorted_members(fence, true)
    }

    /// Smart fences show search results, which have no persistent manual order.
    pub fn keeps_manual_order(&self, fence: &Fence) -> bool {
        fence.smart.is_none()
    }

    /// Smart fences fall back to Name if a saved or requested sort is Manual.
    pub fn shown_sort(&self, fence: &Fence) -> SortMode {
        if fence.view.sort == SortMode::Manual && !self.keeps_manual_order(fence) {
            SortMode::Name
        } else {
            fence.view.sort
        }
    }

    fn sorted_members(&self, fence: &Fence, held: bool) -> Vec<&Item> {
        let mut items = self.fence_members(fence, held);
        // The fence's own icons, held while it shows a folder opened in it, are in its own order.
        let sort = if held && self.portal_root(fence.id).is_none() && fence.smart.is_none() {
            fence.view.sort
        } else {
            self.shown_sort(fence)
        };
        let folder = if sort == SortMode::Manual && (!held || self.portal_root(fence.id).is_some())
        {
            self.portal_path(fence.id)
        } else {
            None
        };
        match (sort, folder) {
            (SortMode::Manual, Some(dir)) => {
                let ranks: HashMap<&str, usize> = fence
                    .folder_orders
                    .get(&folder_key(&dir))
                    .into_iter()
                    .flatten()
                    .enumerate()
                    .map(|(i, name)| (name.as_str(), i))
                    .collect();
                items.sort_by_cached_key(|(_, it)| {
                    let rank = it
                        .path()
                        .and_then(|path| folder_item_name(Path::new(path)))
                        .and_then(|name| ranks.get(name.as_str()).copied());
                    (rank.unwrap_or(usize::MAX), NaturalKey::of(&it.display_name))
                });
            }
            (SortMode::Manual, None) => items.sort_by_cached_key(|(r, it)| {
                (
                    r.and_then(|r| r.manual_index).unwrap_or(u32::MAX),
                    it.display_name.to_lowercase(),
                )
            }),
            (SortMode::Name, _) => {
                items.sort_by_cached_key(|(_, it)| NaturalKey::of(&it.display_name));
            }
            (SortMode::Type, _) => items.sort_by(|a, b| {
                let ka = (
                    !a.1.is_folder,
                    ext_of_key(&a.1.key),
                    a.1.display_name.to_lowercase(),
                );
                let kb = (
                    !b.1.is_folder,
                    ext_of_key(&b.1.key),
                    b.1.display_name.to_lowercase(),
                );
                ka.cmp(&kb)
            }),
            (SortMode::Date, _) => items.sort_by_key(|(_, it)| std::cmp::Reverse(it.mtime)),
            (SortMode::Size, _) => items.sort_by(|a, b| {
                // Folders first (Explorer), then largest first, ties by name.
                (!a.1.is_folder, std::cmp::Reverse(a.1.size))
                    .cmp(&(!b.1.is_folder, std::cmp::Reverse(b.1.size)))
                    .then_with(|| natural_cmp(&a.1.display_name, &b.1.display_name))
            }),
            (SortMode::OpenCount, _) => items.sort_by(|a, b| {
                std::cmp::Reverse(a.1.open_count)
                    .cmp(&std::cmp::Reverse(b.1.open_count))
                    .then_with(|| natural_cmp(&a.1.display_name, &b.1.display_name))
            }),
        }
        if sort != SortMode::Manual {
            // Explorer keeps the Recycle Bin and friends ahead of files whatever the order.
            items.sort_by_key(|(_, it)| !it.is_namespace());
        }
        if fence.view.reverse {
            items.reverse();
        }
        // After the reverse, so folders stay on top in either direction, under the Recycle Bin
        // and the other system items. Date groups keep their order: a folder moved out of its
        // section would break the headers.
        if fence.view.folders_first && sort != SortMode::Manual && !fence.view.group_by_date {
            items.sort_by_key(|(_, it)| (!it.is_namespace(), !it.is_folder));
        }
        items.into_iter().map(|(_, it)| it).collect()
    }

    /// Counts a launch (desktop items only; portal items are rebuilt from the folder).
    pub fn note_opened(&mut self, id: ItemId) {
        if let Some(it) = self.config.items.get_mut(&id) {
            it.open_count = it.open_count.saturating_add(1);
            it.last_opened = Some(pecofence_core::now_unix());
            self.dirty = true;
        }
    }

    pub fn item(&self, id: ItemId) -> Option<&Item> {
        self.config
            .items
            .get(&id)
            .or_else(|| self.portal_items.get(&id))
    }

    /// True for items that live in a folder portal rather than on the desktop.
    pub fn is_portal_item(&self, id: ItemId) -> bool {
        self.portal_items.contains_key(&id)
    }

    /// The folder a portal fence currently shows (its root, or the subfolder navigated into).
    /// Also the folder a fence shows after a folder was opened in it ([`Self::open_folder`]).
    pub fn portal_path(&self, id: FenceId) -> Option<PathBuf> {
        let root = self.folder_root(id)?;
        Some(self.portal_cwd.get(&id).cloned().unwrap_or(root))
    }

    /// The folder a fence navigates from: a folder opened in it, else a portal's root.
    /// Navigation never goes above it.
    pub fn folder_root(&self, id: FenceId) -> Option<PathBuf> {
        self.opened_folders
            .get(&id)
            .map(|s| s.root.clone())
            .or_else(|| self.portal_root(id))
    }

    /// The folder a portal was created for.
    pub fn portal_root(&self, id: FenceId) -> Option<PathBuf> {
        let f = self.fence(id)?;
        match (&f.kind, &f.source) {
            (FenceKind::FolderPortal, ItemSourceSpec::Folder { path, .. }) => {
                Some(PathBuf::from(path))
            }
            _ => None,
        }
    }

    /// True when the portal shows a subfolder of its root (an "up" is possible).
    pub fn portal_navigated(&self, id: FenceId) -> bool {
        self.portal_cwd.contains_key(&id)
    }

    /// True when the fence can go up: a portal inside a subfolder, or a regular fence showing a
    /// folder opened in it (up from there brings its own icons back).
    pub fn can_go_up(&self, id: FenceId) -> bool {
        self.portal_navigated(id) || self.opened_folders.contains_key(&id)
    }

    /// True when the portal's folder could not be found at the last read.
    pub fn portal_missing(&self, id: FenceId) -> bool {
        self.portal_missing.contains(&id)
    }

    /// The folder `id` shows away from its own folder or icons, as the key its view and sort
    /// order are remembered under; None at its own.
    fn folder_view_key(&self, id: FenceId) -> Option<String> {
        if !self.can_go_up(id) {
            return None;
        }
        self.portal_path(id)
            .map(|p| p.to_string_lossy().to_lowercase())
    }

    /// `id` showed `before` (`folder_view_key`) and may show another folder now: the view and
    /// sort order of the folder left are remembered and those of the folder shown now come
    /// back, as File Explorer keeps them per folder (feedback #131). Call before the folder
    /// is read, which sorts its items.
    fn follow_folder_view(&mut self, id: FenceId, before: Option<String>) {
        let now = self.folder_view_key(id);
        if now == before {
            return;
        }
        let Some(f) = self.fence_mut(id) else {
            return;
        };
        let changed = f.show_folder_view(before.as_deref(), now.as_deref());
        tracing::debug!(
            %id,
            own_before = before.is_none(),
            own_now = now.is_none(),
            remembered = f.folder_views.len(),
            changed,
            layout = ?f.view.layout,
            sort = ?f.view.sort,
            "folder view: the fence shows another folder"
        );
        if changed {
            self.folder_view_changed.insert(id);
        }
        self.dirty = true;
    }

    /// Whether `id`'s view or sort order changed with the folder it shows since the last call.
    pub fn take_folder_view_changed(&mut self, id: FenceId) -> bool {
        self.folder_view_changed.remove(&id)
    }

    /// Saves the current folder's view even if the user quits without navigating out of it.
    fn remember_folder_views(&mut self) {
        let shown: Vec<_> = self
            .fences()
            .iter()
            .filter_map(|f| self.folder_view_key(f.id).map(|path| (f.id, path)))
            .collect();
        for (id, path) in shown {
            if let Some(f) = self.fence_mut(id) {
                f.show_folder_view(Some(&path), Some(&path));
            }
        }
    }

    /// Every fence shows its own folder or icons (a start, an import, a snapshot): a fence
    /// that was saved while it showed another folder takes its own view and order again.
    fn show_own_views(&mut self) {
        for layout in &mut self.config.layouts {
            for f in &mut layout.fences {
                if f.show_own_view() {
                    tracing::debug!(id = %f.id, "folder view: saved inside a folder, own view again");
                }
            }
        }
    }

    /// Navigates a portal into `dir` (must be inside its root). Returns false if refused.
    pub fn portal_enter(&mut self, id: FenceId, dir: &Path) -> bool {
        let Some(root) = self.folder_root(id) else {
            return false;
        };
        // A folder on a share is not asked for here: its listing finds one that is gone.
        let share = on_share(dir);
        if !share && !dir.is_dir() {
            return false;
        }
        let root_key = ItemKey::from_path(&root.to_string_lossy());
        let dir_key = ItemKey::from_path(&dir.to_string_lossy());
        let (Some(rk), Some(dk)) = (root_key.as_path(), dir_key.as_path()) else {
            return false;
        };
        let shown = self.folder_view_key(id);
        if dk == rk {
            self.portal_cwd.remove(&id);
        } else if dk.starts_with(&dir_prefix(rk)) {
            let real = (!share).then(|| folder_path_with_real_case(dir));
            self.portal_cwd
                .insert(id, real.unwrap_or_else(|| dir.to_path_buf()));
        } else {
            return false;
        }
        self.follow_folder_view(id, shown);
        self.show_folder(id);
        true
    }

    /// Shows the folder `id` now points at. A folder on a share is not read here (its server
    /// may not answer: every fence waited 73 s in a test): the fence is left without icons and
    /// waits for the listing its caller asks for on a thread (`App::list_awaited_share`).
    fn show_folder(&mut self, id: FenceId) {
        if self.portal_path(id).is_some_and(|dir| on_share(&dir)) {
            self.evict_portal_members(id);
            self.portal_missing.remove(&id);
            self.portal_waiting.insert(id, std::time::Instant::now());
        } else {
            self.refresh_portal(id);
        }
    }

    /// Since when `id` waits for the listing of a folder on a share; None once it has one.
    pub fn portal_waiting_since(&self, id: FenceId) -> Option<std::time::Instant> {
        self.portal_waiting.get(&id).copied()
    }

    /// Makes regular fence `id` show `dir` (a desktop folder or a folder shortcut's target) in
    /// place of its icons; a folder opened from another opened folder replaces it. Returns false
    /// if refused (an unknown fence, a folder portal, a tool fence, or a folder that is gone).
    pub fn open_folder(&mut self, id: FenceId, dir: &Path) -> bool {
        if self.fence(id).is_none_or(|f| !f.holds_items()) || !dir.is_dir() {
            return false;
        }
        let shown = self.folder_view_key(id);
        self.portal_cwd.remove(&id);
        let root = folder_path_with_real_case(dir);
        // A drive's root has no name of its own: Explorer titles it "Local Disk (C:)".
        let title = root
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .or_else(|| shell::normal_display_name(&root))
            .unwrap_or_else(|| root.to_string_lossy().to_string());
        // A folder opened from another opened folder keeps the icon that opened the first one.
        let opened_by = self.opened_folders.get(&id).and_then(|o| o.opened_by);
        self.opened_folders.insert(
            id,
            OpenedFolder {
                root,
                title,
                opened_by,
            },
        );
        self.follow_folder_view(id, shown);
        self.refresh_portal(id);
        true
    }

    /// Notes the fence's own icon that opened the folder regular fence `id` shows (a desktop
    /// folder or a folder shortcut), so up selects it again.
    pub fn set_opened_by(&mut self, id: FenceId, item: ItemId) {
        if let Some(o) = self.opened_folders.get_mut(&id) {
            o.opened_by = Some(item);
        }
    }

    /// What one level up selects, as in Explorer: the subfolder just left, or the fence's own
    /// icon that opened the folder when up brings its icons back.
    pub fn up_selection(&self, id: FenceId) -> Option<ItemId> {
        match self.portal_cwd.get(&id) {
            Some(cur) => Some(portal_item_id(&cur.to_string_lossy())),
            None => self.opened_folders.get(&id).and_then(|o| o.opened_by),
        }
    }

    /// Leaves the folder opened in regular fence `id`: it shows its own icons again. False when
    /// it shows none.
    fn leave_opened_folder(&mut self, id: FenceId) -> bool {
        let shown = self.folder_view_key(id);
        if self.opened_folders.remove(&id).is_none() {
            return false;
        }
        self.follow_folder_view(id, shown);
        self.portal_missing.remove(&id);
        self.evict_portal_members(id);
        true
    }

    /// One folder up (never above the root). From a folder opened in a regular fence, back to
    /// its own icons. Returns false when there is nowhere to go.
    pub fn portal_up(&mut self, id: FenceId) -> bool {
        let Some(cur) = self.portal_cwd.get(&id).cloned() else {
            return self.leave_opened_folder(id);
        };
        match cur.parent() {
            Some(parent) => self.portal_enter(id, parent),
            None => {
                let shown = self.folder_view_key(id);
                self.portal_cwd.remove(&id);
                self.follow_folder_view(id, shown);
                self.show_folder(id);
                true
            }
        }
    }

    /// Back to the root folder: a portal's own, or the folder opened in a regular fence.
    pub fn portal_home(&mut self, id: FenceId) -> bool {
        let shown = self.folder_view_key(id);
        if self.portal_cwd.remove(&id).is_some() {
            self.follow_folder_view(id, shown);
            self.show_folder(id);
            true
        } else {
            false
        }
    }

    /// The portal (if any) whose current folder contains this runtime item: the first in layout
    /// order when two portals show the same folder.
    pub fn portal_of_item(&self, item: ItemId) -> Option<FenceId> {
        self.fences().iter().map(|f| f.id).find(|f| {
            self.portal_members
                .get(f)
                .is_some_and(|ids| ids.contains(&item))
        })
    }

    /// Sets one field of a fence and marks the config dirty when the value changed.
    fn set_fence_field<T: PartialEq>(
        &mut self,
        id: FenceId,
        field: impl FnOnce(&mut Fence) -> &mut T,
        value: T,
    ) {
        if let Some(f) = self.fence_mut(id) {
            let slot = field(f);
            if *slot != value {
                *slot = value;
                self.dirty = true;
            }
        }
    }

    pub fn set_portal_navigate(&mut self, id: FenceId, on: bool) {
        self.set_fence_field(id, |f| &mut f.portal_navigate, on);
    }

    pub fn set_open_folders_inside(&mut self, id: FenceId, on: bool) {
        self.set_fence_field(id, |f| &mut f.open_folders_inside, on);
    }

    pub fn set_hide_title_icon(&mut self, id: FenceId, on: bool) {
        self.set_fence_field(id, |f| &mut f.hide_title_icon, on);
    }

    /// Title shown for a fence: one showing a subfolder, or a folder opened in it, shows that
    /// folder's name.
    pub fn display_title(&self, f: &Fence) -> String {
        if let Some(name) = self.portal_cwd.get(&f.id).and_then(|cwd| cwd.file_name()) {
            return name.to_string_lossy().to_string();
        }
        match self.opened_folders.get(&f.id) {
            Some(opened) => opened.title.clone(),
            None => f.title.clone(),
        }
    }

    /// Creates a folder-portal fence (plan §12 "文件夹门户", pulled into the MVP on request): a
    /// fence whose items are the folder's entries. Files are never moved.
    pub fn new_portal_fence(&mut self, folder: &Path, rect: RECT) -> Option<FenceId> {
        // The shell asks a share's server for the folder's name: its file name serves there.
        let shell_name = (!on_share(folder)).then(|| shell::display_name(folder));
        let title = shell_name.flatten().unwrap_or_else(|| {
            folder
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| folder.to_string_lossy().to_string())
        });
        let id = self.new_fence(&title, rect)?;
        if let Some(f) = self.fence_mut(id) {
            f.kind = FenceKind::FolderPortal;
            f.source = ItemSourceSpec::Folder {
                path: folder.to_string_lossy().to_string(),
                recursive: false,
                filter: None,
            };
            // A folder has no order of its own by hand.
            if f.view.sort == SortMode::Manual {
                f.view.sort = SortMode::Name;
            }
        }
        self.show_folder(id);
        Some(id)
    }

    /// Forgets portal `id`'s runtime items. Ids are path hashes, so another portal showing the
    /// same folder (navigated into it, or rooted inside the first) shares them: only items no
    /// other portal references leave `portal_items`. Returns the old items for diffing.
    fn evict_portal_members(&mut self, id: FenceId) -> Vec<Item> {
        let old_ids = self.portal_members.remove(&id).unwrap_or_default();
        let shared: HashSet<ItemId> = self.portal_members.values().flatten().copied().collect();
        let mut old = Vec::with_capacity(old_ids.len());
        for i in &old_ids {
            let item = if shared.contains(i) {
                self.portal_items.get(i).cloned()
            } else {
                self.portal_items.remove(i)
            };
            old.extend(item);
        }
        old
    }

    /// Re-reads a portal's folder. Returns true when the items changed (set, order or content:
    /// a case-only rename or a size/mtime change must redraw a Details view too).
    pub fn refresh_portal(&mut self, id: FenceId) -> bool {
        if self.portal_cwd.get(&id).is_some_and(|cwd| !cwd.is_dir()) {
            self.portal_back_to_root(id);
        }
        let Some(dir) = self.portal_path(id) else {
            return false;
        };
        let started = std::time::Instant::now();
        let entries = shell::enumerate_folder(&dir);
        // A folder that is gone lists as empty; the fence must say which of the two it is. Only
        // an empty listing asks (one more round trip on an unreachable share otherwise).
        let missing = entries.is_empty() && !dir.is_dir();
        self.set_portal_listing(id, &dir, entries, missing, None, started)
    }

    /// The subfolder `id` shows is gone: the fence shows the folder it navigates from again.
    /// False when it shows no subfolder. The caller reads that folder next.
    pub fn portal_back_to_root(&mut self, id: FenceId) -> bool {
        let Some(cwd) = self.portal_cwd.get(&id) else {
            return false;
        };
        tracing::info!(%id, folder = %cwd.display(), "portal subfolder vanished; back to root");
        let shown = self.folder_view_key(id);
        self.portal_cwd.remove(&id);
        self.follow_folder_view(id, shown);
        true
    }

    /// Shows `entries` as what `dir`, the folder portal `id` shows, holds (`missing`: the
    /// folder is gone). The listing is made by [`Self::refresh_portal`], or away from the UI
    /// thread for a folder on a share (`App::read_share_portal`); `started`: when it began.
    /// Returns true when the items changed.
    pub fn set_portal_listing(
        &mut self,
        id: FenceId,
        dir: &Path,
        entries: Vec<DesktopEntry>,
        missing: bool,
        names: Option<HashMap<String, String>>,
        started: std::time::Instant,
    ) -> bool {
        self.portal_waiting.remove(&id);
        let was_missing = self.portal_missing.contains(&id);
        let old_items = self.evict_portal_members(id);
        let known = KnownNames::of(&old_items);
        if missing {
            self.portal_missing.insert(id);
        } else {
            self.portal_missing.remove(&id);
        }
        let unnamed = entries.iter().filter(|e| known.get(e).is_none()).count();
        // A first read (startup, a subfolder entered) names the whole folder in one go. A
        // listing made on a thread (a folder on a share) brings its `names`, and an entry
        // without one shows its file name: the shell would ask the server again, from here.
        let off_thread = names.is_some();
        let listed = match names {
            Some(names) => names,
            None if unnamed > 2 => shell::display_names_in(dir),
            None => HashMap::new(),
        };
        let mut ids = Vec::new();
        let mut new_items = Vec::new();
        for entry in entries {
            // A name that was just read with the listing comes before one kept from an
            // earlier read. A folder that gets its desktop.ini name a moment after it was
            // made (a copy brings the folder, then the file, then the folder's attribute)
            // keeps its path and time through the last step: listed in between, it showed
            // under its plain name from then on. A fence on a share lists at every change
            // its watch reports and brings the names each time.
            let name = (listed.get(&entry.file_name.to_lowercase()).cloned())
                .or_else(|| known.get(&entry))
                .or_else(|| off_thread.then(|| plain_name(&entry)));
            let item = runtime_item(entry, name);
            new_items.push(item.clone());
            ids.push(item.id);
            self.portal_items.insert(item.id, item);
        }
        let changed = old_items != new_items || missing != was_missing;
        let ms = crate::share_log::millis(started.elapsed());
        if changed {
            tracing::info!(%id, folder = %dir.display(), place = shell::path_place(dir), count = ids.len(), ms, "portal refreshed");
        } else {
            tracing::debug!(%id, count = ids.len(), ms, "portal re-read, unchanged");
        }
        self.portal_members.insert(id, ids);
        changed
    }

    /// The search of smart fence `id` (智能栅栏); None for any other fence.
    pub fn smart_spec(&self, id: FenceId) -> Option<&pecofence_core::smart::SmartSpec> {
        self.fence(id)?.smart.as_ref()
    }

    /// Creates a smart fence showing the results of `spec`, newest first. The results come
    /// later ([`Self::set_smart_results`]).
    pub fn new_smart_fence(
        &mut self,
        title: &str,
        rect: RECT,
        spec: pecofence_core::smart::SmartSpec,
    ) -> Option<FenceId> {
        let id = self.new_fence(title, rect)?;
        if let Some(f) = self.fence_mut(id) {
            tracing::info!(%id, template = ?spec.template, folders = ?spec.folders, matching = spec.matching.as_str(), subfolders = spec.subfolders, conditions = spec.all_of.len(), within_days = ?spec.within_days, everything = ?spec.everything, limit = spec.limit, "smart fence created");
            f.smart = Some(spec);
            // Newest first is a part of the search, whatever order new fences take.
            f.view.sort = SortMode::Date;
            f.view.reverse = false;
        }
        Some(id)
    }

    /// Replaces smart fence `id`'s results, each with its display name (named on the worker
    /// that found them, see [`Self::smart_known_names`]). Returns true when they changed (set,
    /// order or content), so the window must redraw.
    pub fn set_smart_results(&mut self, id: FenceId, entries: Vec<(DesktopEntry, String)>) -> bool {
        if self.smart_spec(id).is_none() {
            return false;
        }
        let old_items = self.evict_portal_members(id);
        let mut ids = Vec::with_capacity(entries.len());
        let mut new_items = Vec::with_capacity(entries.len());
        for (entry, name) in entries {
            let item = runtime_item(entry, Some(name));
            if ids.contains(&item.id) {
                continue;
            }
            new_items.push(item.clone());
            ids.push(item.id);
            self.portal_items.insert(item.id, item);
        }
        self.portal_members.insert(id, ids);
        old_items != new_items
    }

    /// The display names smart fence `id` shows now, for the worker naming its next results:
    /// an unchanged file keeps its name without asking the shell again.
    pub(crate) fn smart_known_names(&self, id: FenceId) -> KnownNames {
        KnownNames(
            self.portal_members
                .get(&id)
                .into_iter()
                .flatten()
                .filter_map(|i| self.portal_items.get(i))
                .map(|it| ((it.key.clone(), it.mtime), it.display_name.clone()))
                .collect(),
        )
    }

    /// Re-reads the folders fences show that `here` says yes to (startup, a watch that ended);
    /// the others keep what they show (the caller has them read elsewhere: a folder on a
    /// share, on a thread of its own). Returns the fences that changed.
    pub fn refresh_portals_where(&mut self, here: impl Fn(&Path) -> bool) -> Vec<FenceId> {
        let portals: Vec<FenceId> = self
            .fences()
            .iter()
            .filter(|f| self.folder_root(f.id).is_some())
            .map(|f| f.id)
            .collect();
        // Drop runtime state for portals that no longer exist in the current layout (import /
        // snapshot restore / layout switch): their item ids are path hashes and would otherwise
        // collide with a new portal on the same folder in portal_of_item.
        let stale: Vec<FenceId> = self
            .portal_members
            .keys()
            .filter(|id| !portals.contains(id) && self.smart_spec(**id).is_none())
            .copied()
            .collect();
        for id in stale {
            self.evict_portal_members(id);
            self.portal_cwd.remove(&id);
            self.portal_missing.remove(&id);
        }
        portals
            .into_iter()
            .filter(|id| {
                self.portal_path(*id).is_some_and(|dir| here(&dir)) && self.refresh_portal(*id)
            })
            .collect()
    }

    pub fn item_by_path(&self, path: &Path) -> Option<ItemId> {
        self.catalog
            .get(&ItemKey::from_path(&path.to_string_lossy()))
            .copied()
    }

    /// The item at `path` if its file is on the desktop right now (a deleted file's record,
    /// kept for a while, does not count).
    pub fn live_item_by_path(&self, path: &Path) -> Option<ItemId> {
        let id = self.item_by_path(path)?;
        self.config
            .items
            .get(&id)
            .is_some_and(|it| it.orphaned_since.is_none())
            .then_some(id)
    }

    /// Whether the user put the item into the fence it is in (on this monitor setup).
    fn placed_by_user(&self, id: ItemId) -> bool {
        self.config.layouts[self.layout]
            .fences
            .iter()
            .flat_map(|f| &f.items)
            .any(|r| r.item_id == id && r.assigned_by == AssignedBy::User)
    }

    /// The shell is asked again for the name of every desktop item (one listing per folder) and
    /// the ones that changed are taken. A name is otherwise asked once, when its
    /// file first shows: after Explorer's 「文件扩展名」 was switched, the icons already there
    /// kept their old spelling beside new files in the new one, across restarts too.
    ///
    /// The listing is the shell's and can wait for a disk or a server (a desktop folder in
    /// OneDrive or on a share): [`Self::display_name_folders`] says which folders to list,
    /// a thread lists them ([`list_display_names`]) and [`Self::take_display_names`] takes
    /// what it found.
    pub fn display_name_folders(&self) -> Vec<PathBuf> {
        let mut folders: Vec<PathBuf> = Vec::new();
        for item in self.config.items.values() {
            if item.is_namespace() {
                continue;
            }
            if let Some(dir) = item.path.as_deref().and_then(|p| Path::new(p).parent())
                && !folders.iter().any(|f| f == dir)
            {
                folders.push(dir.to_path_buf());
            }
        }
        folders
    }

    /// Takes the names of [`list_display_names`] that differ from the ones kept; returns how
    /// many.
    pub fn take_display_names(&mut self, listed: &DisplayNames) -> usize {
        let mut changed = 0;
        for item in self.config.items.values_mut() {
            if item.is_namespace() {
                continue;
            }
            let Some(path) = item.path.as_deref().map(Path::new) else {
                continue;
            };
            let (Some(dir), Some(file)) = (path.parent(), path.file_name()) else {
                continue;
            };
            if let Some(name) = listed
                .get(dir)
                .and_then(|names| names.get(&file.to_string_lossy().to_lowercase()))
                && *name != item.display_name
            {
                item.display_name = name.clone();
                changed += 1;
            }
        }
        if changed > 0 {
            self.dirty = true;
        }
        changed
    }

    /// Re-keys an item after a rename, keeping its identity and placement until sync.
    pub fn rename_item(&mut self, old: &Path, new: &Path) -> bool {
        let old_key = ItemKey::from_path(&old.to_string_lossy());
        let new_key = ItemKey::from_path(&new.to_string_lossy());
        // Safe-save (Word, Excel): the document is renamed to a temporary name and a fresh copy
        // is renamed over its name. The item already on the new key (the document's) is kept;
        // the sync finds the file again. AutoCAD does the same with `.bak` as the temporary
        // name (abcd.dwg → abcd.bak, then sav*.tmp → abcd.dwg).
        let to_temp = new
            .file_name()
            .is_some_and(|n| saves_as_temporary(&n.to_string_lossy()));
        if to_temp || (new_key != old_key && self.catalog.contains_key(&new_key)) {
            return false;
        }
        let Some(id) = self.catalog.remove(&old_key) else {
            return false;
        };
        let Some(item) = self.config.items.get_mut(&id) else {
            return false;
        };
        let is_folder = std::fs::metadata(new)
            .map(|m| m.is_dir())
            .unwrap_or(item.is_folder);
        item.key = new_key.clone();
        item.path = Some(new.to_string_lossy().into_owned());
        item.is_folder = is_folder;
        item.display_name = shell::display_name(new).unwrap_or_else(|| {
            let file_name = new.file_name().unwrap_or_default().to_string_lossy();
            plain_file_name(&file_name, is_folder)
        });
        let (icon_key, _) = crate::icons::icon_key_for(new, is_folder, item.mtime);
        item.icon_key = icon_key;
        item.orphaned_since = None;
        self.catalog.insert(new_key, id);
        // Desktop New first gives a folder its temporary name. Our own name box takes the
        // rename before the watcher sees it, so check both paths here (GitHub #404).
        if self.config.rules.keep_updated {
            self.renamed.insert(id);
            if self.new_name_match(old, new) {
                self.refile.insert(id);
            }
        }
        self.dirty = true;
        true
    }

    fn new_name_match(&self, old: &Path, new: &Path) -> bool {
        use pecofence_core::rules::{ItemFacts, cond_matches};
        let facts = |path: &Path| ItemFacts {
            file_name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            ..Default::default()
        };
        let (old, new) = (facts(old), facts(new));
        self.config.rules.list.iter().any(|rule| {
            rule.enabled
                && rule.all_of.iter().any(|c| {
                    matches!(c, Cond::Name { .. } | Cond::ExactName(_) | Cond::Glob(_))
                        && cond_matches(c, &new)
                        && !cond_matches(c, &old)
                })
        })
    }

    /// Has the rename of `id` given a new file, made at `created`, its first real name
    /// ([`FIRST_NAME_SECS`])? Every rule is asked about that one, not the name conditions alone:
    /// a text document made as 「新建文本文档.txt」 and named `list.csv` goes where a new
    /// `list.csv` goes. A file that a rule took by its name (a screenshot) has what that rule
    /// wants.
    fn is_first_name(&self, id: ItemId, created: i64) -> bool {
        let age = pecofence_core::now_unix() - created;
        created > 0 && (0..=FIRST_NAME_SECS).contains(&age) && !self.placed_by_name(id)
    }

    /// Did a rule that looks at names put `id` where it is?
    fn placed_by_name(&self, id: ItemId) -> bool {
        let refs = self.config.layouts[self.layout].fences.iter();
        let by = refs.flat_map(|f| &f.items).find(|r| r.item_id == id);
        let Some(AssignedBy::Rule(rule)) = by.map(|r| &r.assigned_by) else {
            return false;
        };
        let rule = self.config.rules.list.iter().find(|r| r.id == *rule);
        rule.is_some_and(|r| {
            (r.all_of.iter())
                .any(|c| matches!(c, Cond::Name { .. } | Cond::ExactName(_) | Cond::Glob(_)))
        })
    }

    /// A rename seen on disk, which `rename_item` took, gave the file another extension: a
    /// download that is done, under a temporary name PecoFence does not know (GitHub #330), a
    /// `.tmp` that had lasted its minute, a file renamed in File Explorer. The sync that follows
    /// asks the rules about it again. An item the user put into its fence stays there, and a
    /// rename of PecoFence's own (the name box, the command line) does not come here.
    pub fn refile_after_rename(&mut self, old: &Path, new: &Path) {
        let ext = |p: &Path| {
            pecofence_core::rules::ext_of(&p.file_name().unwrap_or_default().to_string_lossy())
        };
        if ext(old) != ext(new)
            && let Some(id) = self.item_by_path(new)
        {
            self.refile.insert(id);
            self.renamed.remove(&id);
        }
    }

    /// The folder that moving items into fence `to` puts their files in: what a folder portal
    /// shows. `None` for any other fence, also while it shows a folder opened in it: moving
    /// icons there (「移出栅栏」, a drop on the bare desktop, a 新建 or drop that lands later,
    /// `item move`) only changes membership, so no desktop file goes into that folder unseen.
    pub fn move_target_folder(&self, to: FenceId) -> Option<PathBuf> {
        self.portal_root(to)?;
        self.portal_path(to)
    }

    pub fn move_items(&mut self, items: &[ItemId], to: FenceId) -> usize {
        // Portal fences show a folder, not desktop membership: nothing can be moved into them,
        // and their (runtime) items cannot be moved out.
        if self.move_target_folder(to).is_some() {
            return 0;
        }
        // A tool fence (便签) shows its tool and a smart fence its search, never desktop items:
        // an item moved there would vanish from every fence.
        if let Some(f) = self.fence(to).filter(|f| !f.holds_items()) {
            let kind = if f.smart.is_some() { "smart" } else { "tool" };
            tracing::info!(fence = %to, kind, items = items.len(), "move into a fence that holds no items refused");
            return 0;
        }
        // A fence that shows icons takes the moved ones after them (手动 order).
        let shown = self.fence(to).is_some_and(|f| self.own_item_count(f) > 0);
        let mut n = 0;
        let mut arrived = Vec::new();
        for &id in items {
            if !self.config.items.contains_key(&id) {
                continue;
            }
            if self
                .config
                .assign(self.layout, id, to, AssignedBy::User)
                .is_some()
            {
                n += 1;
                if shown {
                    arrived.push((to, id));
                }
            }
        }
        if n > 0 {
            self.dirty = true;
        }
        self.place_last(&arrived);
        n
    }

    /// Places `items` before display index `index` of `fence`, in their current relative order.
    pub fn reorder_items(&mut self, fence: FenceId, items: &[ItemId], index: usize) -> bool {
        self.reorder_visible_items(fence, items, index, |_| true)
    }

    /// Reorders visible icons at a visible drop index. Hidden icons keep their slots.
    pub fn reorder_visible_items(
        &mut self,
        fence: FenceId,
        items: &[ItemId],
        index: usize,
        visible: impl Fn(&Item) -> bool,
    ) -> bool {
        let Some(f) = self.fence(fence) else {
            return false;
        };
        if self.shown_sort(f) != SortMode::Manual {
            return false;
        }
        let reverse = f.view.reverse;
        let displayed = self.items_of(f);
        let slots: Vec<_> = displayed
            .iter()
            .enumerate()
            .filter_map(|(i, item)| visible(item).then_some(i))
            .collect();
        let before: Vec<_> = slots.iter().map(|&i| displayed[i].id).collect();
        let moved: Vec<_> = before
            .iter()
            .copied()
            .filter(|id| items.contains(id))
            .collect();
        if moved.is_empty() {
            return false;
        }
        let index = index.min(before.len());
        let at = index
            - before[..index]
                .iter()
                .filter(|id| items.contains(id))
                .count();
        let mut reordered: Vec<_> = before
            .iter()
            .copied()
            .filter(|id| !items.contains(id))
            .collect();
        reordered.splice(at..at, moved);
        if reordered == before {
            return false;
        }
        let mut order: Vec<_> = displayed.iter().map(|item| item.id).collect();
        for (i, id) in slots.into_iter().zip(reordered) {
            order[i] = id;
        }
        if reverse {
            // Manual positions are stored in forward order; the view reverses them on display.
            order.reverse();
        }
        if let Some(dir) = self.portal_path(fence) {
            let names = order
                .iter()
                .filter_map(|id| self.portal_items.get(id)?.path())
                .filter_map(|path| folder_item_name(Path::new(path)))
                .collect();
            return self.set_portal_order(fence, folder_key(&dir), names);
        }
        let Some(fm) = self.fence_mut(fence) else {
            return false;
        };
        for (i, id) in order.iter().enumerate() {
            if let Some(r) = fm.items.iter_mut().find(|r| r.item_id == *id) {
                r.manual_index = Some(i as u32);
            }
        }
        self.dirty = true;
        true
    }

    /// The folder's forward order before a drag, including files still in their default slots.
    pub fn portal_order(&self, fence: FenceId) -> Option<(String, Vec<String>)> {
        let folder = folder_key(&self.portal_path(fence)?);
        let f = self.fence(fence)?;
        let mut order = f.folder_orders.get(&folder).cloned().unwrap_or_default();
        let ranked: HashSet<_> = order.iter().cloned().collect();
        let mut shown = self.items_of(f);
        if f.view.reverse {
            shown.reverse();
        }
        order.extend(
            shown
                .iter()
                .filter_map(|item| folder_item_name(Path::new(item.path()?)))
                .filter(|name| !ranked.contains(name)),
        );
        Some((folder, order))
    }

    pub fn set_portal_order(&mut self, fence: FenceId, folder: String, order: Vec<String>) -> bool {
        let Some(f) = self.fence_mut(fence) else {
            return false;
        };
        let changed = if order.is_empty() {
            f.folder_orders.remove(&folder).is_some()
        } else if f.folder_orders.get(&folder) != Some(&order) {
            f.folder_orders.insert(folder, order);
            true
        } else {
            false
        };
        self.dirty |= changed;
        changed
    }

    /// Carries saved folder views and manual ranks across a rename. Shown folders that moved
    /// are added to `refresh` so their items and watcher can be read from the new path.
    pub fn rename_portal_item(
        &mut self,
        rename: &FolderRename,
        refresh: &mut Vec<PathBuf>,
    ) -> bool {
        let mut changed = false;
        for f in self
            .config
            .layouts
            .iter_mut()
            .flat_map(|layout| &mut layout.fences)
        {
            if let Some(order) = f.folder_orders.get_mut(&rename.parent) {
                changed |= rename.rekey_order(&rename.parent, order);
            }
            let orders: Vec<_> = f
                .folder_orders
                .keys()
                .filter_map(|key| Some((key.clone(), rename.rekey_folder(key)?)))
                .collect();
            let views: Vec<_> = f
                .folder_views
                .iter()
                .filter_map(|view| Some((view.path.clone(), rename.rekey_folder(&view.path)?)))
                .collect();
            changed |= !orders.is_empty() || !views.is_empty();
            for (old, new) in orders {
                if let Some(order) = f.folder_orders.remove(&old) {
                    f.folder_orders.insert(new, order);
                }
            }
            for (old, new) in views {
                f.folder_views.retain(|view| view.path != new);
                if let Some(view) = f.folder_views.iter_mut().find(|view| view.path == old) {
                    view.path = new;
                }
            }
        }
        let moved: Vec<_> = self
            .portal_cwd
            .iter()
            .filter(|(id, _)| {
                self.portal_root(**id)
                    .is_none_or(|root| rename.rekey_path(&root).is_none())
            })
            .filter_map(|(&id, path)| Some((id, rename.rekey_path(path)?)))
            .collect();
        changed |= !moved.is_empty();
        for (id, path) in moved {
            self.portal_cwd.insert(id, path.clone());
            refresh.push(path);
        }
        for (id, opened) in &mut self.opened_folders {
            if let Some(path) = rename.rekey_path(&opened.root) {
                changed = true;
                opened.title = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                opened.root = path;
                if !self.portal_cwd.contains_key(id) {
                    refresh.push(opened.root.clone());
                }
            }
        }
        self.dirty |= changed;
        changed
    }

    /// The 手动 place of every icon of `fence` as saved now, for putting a reorder back
    /// ([`Self::restore_manual_places`]).
    pub fn manual_places(&self, fence: FenceId) -> Vec<(ItemId, Option<u32>)> {
        self.fence(fence)
            .map(|f| {
                f.items
                    .iter()
                    .map(|r| (r.item_id, r.manual_index))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Gives the icons of `fence` the 手动 places [`Self::manual_places`] noted; icons that
    /// have left the fence since are skipped, icons that came since keep theirs. True when a
    /// place changed.
    pub fn restore_manual_places(
        &mut self,
        fence: FenceId,
        places: &[(ItemId, Option<u32>)],
    ) -> bool {
        let Some(f) = self.fence_mut(fence) else {
            return false;
        };
        let mut changed = false;
        for (id, index) in places {
            if let Some(r) = f.items.iter_mut().find(|r| r.item_id == *id)
                && r.manual_index != *index
            {
                r.manual_index = *index;
                changed = true;
            }
        }
        self.dirty |= changed;
        changed
    }

    /// 「立即应用」: re-runs the rules over every item. Icons the user put into a fence stay;
    /// those on the desktop (「桌面」) are sorted, also the ones dragged there. Returns where the
    /// moved icons were, so the step can be undone.
    pub fn apply_rules_all(&mut self, entries: &[DesktopEntry]) -> Refiled {
        let plan = self.plan_rules(entries, false);
        let mut refiled = Refiled::default();
        for m in plan {
            let before = self.item_places(&[m.item]);
            if self
                .config
                .assign(self.layout, m.item, m.to, m.by)
                .is_none()
            {
                continue;
            }
            refiled.moved += 1;
            match refiled.places.iter_mut().find(|(to, _)| *to == m.to) {
                Some((_, places)) => places.extend(before),
                None => refiled.places.push((m.to, before)),
            }
        }
        if refiled.moved > 0 {
            self.dirty = true;
        }
        tracing::info!(
            moved = refiled.moved,
            items = entries.len(),
            rules = self.config.rules.list.len(),
            "rules applied"
        );
        refiled
    }

    /// The hourly sweep for clock-dependent rules: only an item whose winning rule has an
    /// idle-days condition moves, so a later-added type rule still waits for "立即应用".
    pub fn apply_idle_rules(&mut self, entries: &[DesktopEntry]) -> usize {
        self.apply_rules_filtered(entries, true)
    }

    fn apply_rules_filtered(&mut self, entries: &[DesktopEntry], idle_only: bool) -> usize {
        let plan = self.plan_rules(entries, idle_only);
        let mut moved = 0;
        for m in plan {
            if self
                .config
                .assign(self.layout, m.item, m.to, m.by)
                .is_some()
            {
                moved += 1;
            }
        }
        if moved > 0 {
            self.dirty = true;
        }
        moved
    }

    /// What [`apply_rules_all`](Self::apply_rules_all) would do, without doing it: one entry per
    /// item that is not pinned by a manual placement and whose rule target differs from the
    /// fence it is in now (`idle_only`: see [`apply_idle_rules`](Self::apply_idle_rules)). With
    /// [`Unmatched::Stay`] an item in a fence that no rule matches stays there.
    ///
    /// A placement in 「桌面」 pins only for the hourly sweep: 「立即应用」 sorts everything on the
    /// desktop, including icons dragged out of a fence onto it to be sorted again. Dropping one
    /// there still runs no rule at once (feedback #49).
    pub fn plan_rules(&self, entries: &[DesktopEntry], idle_only: bool) -> Vec<PlannedRuleMove> {
        let inbox = self.inbox_id();
        let mut plan = Vec::new();
        for entry in entries {
            if entry.origin == EntryOrigin::Namespace {
                continue;
            }
            let key = ItemKey::from_path(&entry.path.to_string_lossy());
            let Some(&id) = self.catalog.get(&key) else {
                continue;
            };
            let current = self.fences().iter().find(|f| f.contains_item(id));
            if let Some(f) = current
                && (idle_only || Some(f.id) != inbox)
                && f.items
                    .iter()
                    .any(|r| r.item_id == id && r.assigned_by == AssignedBy::User)
            {
                continue;
            }
            let decision = self.config.rules.evaluate(&self.facts_for(entry));
            if idle_only {
                let by_idle_rule = match decision {
                    Decision::Route { rule, .. } => self
                        .config
                        .rules
                        .list
                        .iter()
                        .any(|r| r.id == rule && Self::has_idle_cond(r)),
                    _ => false,
                };
                if !by_idle_rule {
                    continue;
                }
            }
            if current.is_some()
                && matches!(decision, Decision::Default(_))
                && self.config.rules.unmatched == Unmatched::Stay
            {
                continue;
            }
            let Some((to, by)) = self.target_fence(decision) else {
                continue;
            };
            let from = current.map(|f| f.id);
            if from == Some(to) {
                continue;
            }
            plan.push(PlannedRuleMove {
                item: id,
                from,
                to,
                by,
            });
        }
        plan
    }

    // ---- fences -----------------------------------------------------------------------------

    /// Records fence `id` at window rect `rect`. Rolled up, `rect` is its title row and the
    /// saved rect is `expanded_h_px` tall: hanging below the row, or standing on it when
    /// `row_bottom`. `choose` (a 向上展开 fence rolled up at rest) picks that end the way an
    /// expansion picks its side, on the work area alone (`clearance::expand_side`): the saved rect
    /// stays on the screen around the row, so a restart puts the row back where it was. Where
    /// the fence fits on neither side, the saved rect is cut to the room there and `expanded_h`
    /// keeps the full height. Returns the end it saved (`Fence::bottom_anchored`).
    pub fn set_fence_bounds(
        &mut self,
        id: FenceId,
        rect: RECT,
        rolled: bool,
        expanded_h_px: i32,
        row_bottom: bool,
        choose: bool,
    ) -> bool {
        let full = expanded_h_px.max(1);
        let area_at = |x: i32, y: i32| {
            self.work_areas
                .iter()
                .find(|w| x >= w.left && x < w.right && y >= w.top && y < w.bottom)
                .or(self.work_areas.first())
                .cloned()
        };
        let (mut bottom_anchored, mut h) = (row_bottom, full);
        if rolled
            && choose
            && let Some(w) = area_at((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2)
        {
            let (up, shown) = crate::layout::clearance::expand_side(
                full,
                rect.bottom - w.top,
                w.bottom - rect.top,
            );
            bottom_anchored = up;
            h = shown.max(1);
        }
        let (top, bottom) = match (rolled, bottom_anchored) {
            (true, false) => (rect.top, rect.top + h),
            (true, true) => (rect.bottom - h, rect.bottom),
            (false, _) => (rect.top, rect.bottom),
        };
        let mut px = PxRect {
            left: rect.left,
            top,
            right: rect.right,
            bottom,
        };
        let docked = self.fence(id).is_some_and(|f| f.dock.is_some());
        let (cx, cy) = px.center();
        // (The rect of a docked fence begins at its strip and may end below the screen.)
        let Some(work) = area_at(cx, if docked { px.top + 1 } else { cy }) else {
            return bottom_anchored;
        };
        let dock_y = (px.top - work.top) as f32 / work.scale();
        if docked {
            let h = px.height();
            px.top = px.top.min(work.bottom - h).max(work.top);
            px.bottom = px.top + h;
        }
        let mut geo = geometry::normalize(px, &work);
        geo.anchor = geo.anchor.held_at(self.fence_side(id, px));
        // The saved rect is kept inside the work area, so a window recorded outside it reads
        // back at another place: where a restart or `fence move` puts it (#262: a rolled title
        // row that landed under the taskbar while its saved rect looked right).
        let kept = geometry::denormalize(&geo, &work);
        let off = (kept.left - px.left)
            .abs()
            .max((kept.top - px.top).abs())
            .max((kept.right - px.right).abs())
            .max((kept.bottom - px.bottom).abs());
        let expanded_h = if rolled {
            full as f32 / work.scale()
        } else {
            geo.h
        };
        if let Some(f) = self.fence_mut(id)
            && (f.geometry != geo
                || f.rolled_up != rolled
                || f.bottom_anchored != bottom_anchored
                || (f.expanded_h - expanded_h).abs() > 0.5
                || docked && (f.dock_y - dock_y).abs() > 0.25)
        {
            f.dock_y = if docked { dock_y } else { 0.0 };
            f.expanded_h = expanded_h;
            f.geometry = geo;
            f.rolled_up = rolled;
            f.bottom_anchored = bottom_anchored;
            self.dirty = true;
            if off > 1 {
                tracing::info!(
                    %id,
                    rolled,
                    bottom_anchored,
                    window = ?(rect.left, rect.top, rect.right, rect.bottom),
                    recorded = ?(px.left, px.top, px.right, px.bottom),
                    kept = ?(kept.left, kept.top, kept.right, kept.bottom),
                    work = ?(work.left, work.top, work.right, work.bottom),
                    "fence recorded outside its work area: the saved rect is kept inside it"
                );
            }
        }
        bottom_anchored
    }

    /// The side of the work area fence `id` is held at when `px` is its (expanded) rect: the
    /// saved one while the fence keeps its place across, else the side `px` is nearest to. A
    /// rolled-up row as wide as its title keeps the side it was let go at (`hold_fence_at`),
    /// where its open rect alone can name another one: picked anew at every save, the row stood
    /// elsewhere after the next roll-up or start.
    pub fn fence_side(&self, id: FenceId, px: PxRect) -> HorizontalAnchor {
        let (cx, cy) = px.center();
        let Some(work) = self
            .work_areas
            .iter()
            .find(|w| cx >= w.left && cx < w.right && cy >= w.top && cy < w.bottom)
            .or(self.work_areas.first())
        else {
            return HorizontalAnchor::default();
        };
        let geo = geometry::normalize(px, work);
        let near = |a: f32, b: f32| (a - b).abs() < 0.5;
        self.fence(id)
            .map(|f| &f.geometry)
            .filter(|g| {
                g.monitor == geo.monitor
                    && near(g.work_w, geo.work_w)
                    && near(g.x, geo.x)
                    && near(g.w, geo.w)
            })
            .map_or(geo.anchor, |g| g.anchor)
            .horizontal()
    }

    /// Holds fence `id` at `side` of its work area, whatever its place alone would pick.
    pub fn hold_fence_at(&mut self, id: FenceId, side: HorizontalAnchor) {
        if let Some(f) = self.fence_mut(id)
            && f.geometry.anchor.horizontal() != side
        {
            f.geometry.anchor = f.geometry.anchor.held_at(side);
            self.dirty = true;
        }
    }

    /// Height (device px) fence `fence` opens to: its saved rect's, or rolled up the full
    /// expanded height, which a saved rect cut to the room around its title row keeps.
    pub fn fence_expanded_px(&self, fence: &Fence) -> i32 {
        let h = self.fence_px_rect(fence).height();
        if !fence.rolled_up {
            return h;
        }
        let scale = geometry::resolve_work_area(&fence.geometry, &self.work_areas)
            .map_or(1.0, |w| w.scale());
        ((fence.expanded_h * scale).round() as i32).max(h)
    }

    /// Physical rectangle for a fence on the current monitors (expanded height).
    pub fn fence_px_rect(&self, fence: &Fence) -> PxRect {
        let work = geometry::resolve_work_area(&fence.geometry, &self.work_areas)
            .cloned()
            .unwrap_or(WorkArea {
                device_path: String::new(),
                gdi_name: String::new(),
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1040,
                dpi: 96,
                mon_left: 0,
                mon_top: 0,
                mon_right: 1920,
                mon_bottom: 1040,
            });
        let mut r = geometry::denormalize(&fence.geometry, &work);
        // A docked fence lies on its edge, also at the place another set of monitors saved
        // for it while it was not docked; its top is that of its strip (`fence_window/dock.rs`).
        if let Some(side) = fence.dock {
            let (w, h) = (r.width(), r.height());
            let right = side == pecofence_core::HorizontalAnchor::Right;
            r.left = if right { work.right - w } else { work.left };
            r.right = r.left + w;
            let y = (fence.dock_y * work.scale()).round() as i32;
            let last = (*DOCK_STRIP_H.start() * work.scale()).ceil() as i32;
            r.top = (work.top + y).min(work.bottom - last).max(work.top);
            r.bottom = r.top + h;
        }
        r
    }

    pub fn rename_fence(&mut self, id: FenceId, title: &str) {
        if let Some(f) = self.fence_mut(id)
            && f.title != title
        {
            f.title = title.to_string();
            self.dirty = true;
        }
    }

    pub fn set_icon_size(&mut self, id: FenceId, size: u32) {
        self.set_fence_field(id, |f| &mut f.view.icon_size, size);
    }

    pub fn set_auto_height(&mut self, id: FenceId, on: bool) {
        self.set_fence_field(id, |f| &mut f.view.auto_height, on);
    }

    /// The catalogued item for a desktop path, if known.
    pub fn item_id_for_path(&self, path: &Path) -> Option<ItemId> {
        self.catalog
            .get(&ItemKey::from_path(&path.to_string_lossy()))
            .copied()
    }

    pub fn set_reverse(&mut self, id: FenceId, on: bool) {
        if let Some(f) = self.fence_mut(id)
            && f.view.reverse != on
        {
            f.view.reverse = on;
            self.sort_free_cells(id);
            self.dirty = true;
        }
    }

    /// Folders first. Turning it on sorts a manually ordered fence by name and ends Group by
    /// date, where it would have no effect.
    pub fn set_folders_first(&mut self, id: FenceId, on: bool) {
        let Some(f) = self.fence_mut(id) else {
            return;
        };
        let mut changed = false;
        if f.view.folders_first != on {
            f.view.folders_first = on;
            changed = true;
        }
        if on && f.view.sort == SortMode::Manual {
            f.view.sort = SortMode::Name;
            changed = true;
        }
        if on && f.view.group_by_date {
            f.view.group_by_date = false;
            changed = true;
        }
        if changed {
            self.sort_free_cells(id);
            self.dirty = true;
        }
    }

    pub fn set_locked(&mut self, id: FenceId, on: bool) {
        self.set_fence_field(id, |f| &mut f.locked, on);
    }

    pub fn set_exclude_from_quick_hide(&mut self, id: FenceId, on: bool) {
        self.set_fence_field(id, |f| &mut f.exclude_from_quick_hide, on);
    }

    pub fn set_desktop_layout(&mut self, id: FenceId, on: bool) {
        self.set_fence_field(id, |f| &mut f.desktop_layout, on);
    }

    /// Whether the window of `fence` (its host's, for a tab) shows on the current virtual
    /// desktop.
    pub fn on_current_desktop(&self, fence: FenceId) -> bool {
        self.fence(self.host_of(fence)).is_none_or(|f| {
            f.shows_on_desktop(
                self.current_desktop.as_deref(),
                &self.config.virtual_desktops,
            )
        })
    }

    /// 在哪个虚拟桌面显示, for the window of `id`: its host and every tab of it (empty: every
    /// desktop), so a tab split out later keeps the window's choice.
    pub fn set_virtual_desktops(&mut self, id: FenceId, desktops: Vec<String>) {
        for tab in self.tabs_of(self.host_of(id)) {
            if let Some(f) = self.fence_mut(tab)
                && f.virtual_desktops != desktops
            {
                f.virtual_desktops = desktops.clone();
                self.dirty = true;
            }
        }
    }

    /// 自由摆放 for the 「桌面」 fence arranged like the desktop. The icon cells stay saved
    /// while it is off, so switching it on again puts the icons back where they were.
    pub fn set_free_placement(&mut self, id: FenceId, on: bool) {
        self.set_fence_field(id, |f| &mut f.free_placement, on);
    }

    /// 自由摆放: the grid cells `cells` of the fence's icons on this monitor setup, merged into
    /// the saved ones. Cells of items PecoFence no longer knows go. True when something changed.
    pub fn set_desktop_cells(&mut self, id: FenceId, cells: &[(ItemId, [u16; 2])]) -> bool {
        let known: HashSet<ItemId> = self.config.items.keys().copied().collect();
        let Some(f) = self.fence_mut(id) else {
            return false;
        };
        let before = f.desktop_cells.clone();
        for (item, cell) in cells {
            f.desktop_cells.insert(*item, *cell);
        }
        f.desktop_cells.retain(|item, _| known.contains(item));
        let changed = f.desktop_cells != before;
        self.dirty |= changed;
        changed
    }

    /// 自由摆放: cells the window gave icons when it placed them from the saved cells `from`.
    /// Left out when the saved cells changed since (a drop, a switch to the cells of other
    /// monitors): the window places the icons again from the new ones. True when saved.
    pub fn place_desktop_cells(
        &mut self,
        id: FenceId,
        from: &std::collections::BTreeMap<ItemId, [u16; 2]>,
        cells: &[(ItemId, [u16; 2])],
    ) -> bool {
        if self.fence(id).is_none_or(|f| f.desktop_cells != *from) {
            tracing::info!(
                fence = %id,
                cells = cells.len(),
                "free placement: cells placed from older saved cells left out"
            );
            return false;
        }
        self.set_desktop_cells(id, cells)
    }

    pub fn set_hide_when_empty(&mut self, id: FenceId, on: bool) {
        self.set_fence_field(id, |f| &mut f.hide_when_empty, on);
    }

    pub fn set_expand_upward(&mut self, id: FenceId, on: bool) {
        self.set_fence_field(id, |f| &mut f.expand_upward, on);
    }

    /// Docked, 悬停展开时显示在窗口前面 is on until it is switched off: a window that covers the
    /// edge covers the strip too. No longer docked, the fence is as others are, without it.
    pub fn set_dock(&mut self, id: FenceId, side: Option<pecofence_core::HorizontalAnchor>) {
        if let Some(f) = self.fence_mut(id)
            && f.dock.is_some() != side.is_some()
        {
            f.raise_on_hover = side.is_some();
            // Its strip begins where the fence did.
            f.dock_y = side.map_or(0.0, |_| f.geometry.y);
        }
        self.set_fence_field(id, |f| &mut f.dock, side);
    }

    pub fn set_keep_rolled_above_windows(&mut self, id: FenceId, on: bool) {
        self.set_fence_field(id, |f| &mut f.keep_rolled_above_windows, on);
    }

    pub fn set_raise_on_hover(&mut self, id: FenceId, on: bool) {
        self.set_fence_field(id, |f| &mut f.raise_on_hover, on);
    }

    /// Changes a fence's appearance override; one left at every default is dropped (None =
    /// follow the global settings).
    fn edit_appearance(
        &mut self,
        id: FenceId,
        edit: impl FnOnce(&mut pecofence_core::AppearanceOverride),
    ) {
        if let Some(f) = self.fence_mut(id) {
            let mut next = f.appearance.clone().unwrap_or_default();
            edit(&mut next);
            let next = (next != pecofence_core::AppearanceOverride::default()).then_some(next);
            if f.appearance != next {
                f.appearance = next;
                self.dirty = true;
            }
        }
    }

    /// Per-fence appearance override (None = follow the global settings).
    pub fn set_appearance(
        &mut self,
        id: FenceId,
        backdrop: Option<pecofence_core::Backdrop>,
        opacity: Option<f32>,
    ) {
        self.edit_appearance(id, |a| {
            a.backdrop = backdrop;
            a.opacity = opacity;
        });
    }

    /// Per-fence colour wash / title colour / title size (None fields = theme defaults).
    pub fn set_style(
        &mut self,
        id: FenceId,
        tint_rgb: Option<[u8; 3]>,
        title_rgb: Option<[u8; 3]>,
        title_size: Option<pecofence_core::TitleSize>,
    ) {
        self.edit_appearance(id, |a| {
            a.tint_rgb = tint_rgb;
            a.title_rgb = title_rgb;
            a.title_size = title_size;
        });
    }

    /// 文字大小 of a note or script fence (None = normal).
    pub fn set_text_size(&mut self, id: FenceId, size: Option<pecofence_core::TitleSize>) {
        self.edit_appearance(id, |a| a.text_size = size);
    }

    /// Per-fence title on hover (None = follow `rollUp.titleOnHover`); `hidden`: 「不显示」, the
    /// title row never shows.
    pub fn set_title_on_hover(&mut self, id: FenceId, on: Option<bool>, hidden: bool) {
        self.edit_appearance(id, |a| {
            a.title_on_hover = on;
            a.title_hidden = hidden;
        });
    }

    /// 鼠标移入时保持透明 of a fully transparent fence.
    pub fn set_transparent_on_hover(&mut self, id: FenceId, on: bool) {
        self.edit_appearance(id, |a| a.transparent_on_hover = on);
    }

    /// The tint washes only the title row.
    pub fn set_tint_title_only(&mut self, id: FenceId, on: bool) {
        self.edit_appearance(id, |a| a.tint_title_only = on);
    }

    /// The fence's bar in a tab strip (None = its tint).
    pub fn set_tab_color(&mut self, id: FenceId, rgb: Option<[u8; 3]>) {
        self.edit_appearance(id, |a| a.tab_rgb = rgb);
    }

    pub fn set_spacing(&mut self, id: FenceId, spacing: i32) {
        self.set_fence_field(id, |f| &mut f.view.spacing, spacing);
    }

    pub fn set_icon_align(&mut self, id: FenceId, align: pecofence_core::IconAlign) {
        self.set_fence_field(id, |f| &mut f.view.icon_align, align);
    }

    pub fn set_columns_visible(&mut self, id: FenceId, visible: [bool; 3]) {
        let next = (visible != [true; 3]).then_some(visible);
        if let Some(f) = self.fence_mut(id)
            && f.view.columns_visible != next
        {
            f.view.columns_visible = next;
            self.dirty = true;
        }
    }

    pub fn set_column_widths(&mut self, id: FenceId, widths: [f32; 3]) {
        let next = (widths != crate::layout::DetailColumns::DEFAULT_WIDTHS).then_some(widths);
        if let Some(f) = self.fence_mut(id)
            && f.view.column_widths != next
        {
            f.view.column_widths = next;
            self.dirty = true;
        }
    }

    pub fn set_layout(&mut self, id: FenceId, layout: pecofence_core::ViewLayout) {
        self.set_fence_field(id, |f| &mut f.view.layout, layout);
    }

    /// Any order but by date ends Group by date (sections only make sense in date order), and
    /// manual order ends Folders first.
    pub fn set_sort(&mut self, id: FenceId, sort: SortMode) {
        // A folder's first 手动 starts from the order on screen, so nothing jumps at the
        // choice. By name needs no list: files without a place are shown by name.
        if sort == SortMode::Manual
            && let Some((folder, shown)) = self.portal_order(id)
            && let Some(f) = self.fence(id)
            && !f.folder_orders.contains_key(&folder)
            && (!matches!(self.shown_sort(f), SortMode::Manual | SortMode::Name)
                || f.view.folders_first)
        {
            self.set_portal_order(id, folder, shown);
        }
        let Some(f) = self.fence_mut(id) else {
            return;
        };
        let mut changed = false;
        if f.view.sort != sort {
            f.view.sort = sort;
            changed = true;
        }
        if sort != SortMode::Date && f.view.group_by_date {
            f.view.group_by_date = false;
            changed = true;
        }
        if sort == SortMode::Manual && f.view.folders_first {
            f.view.folders_first = false;
            changed = true;
        }
        if changed {
            self.sort_free_cells(id);
            self.dirty = true;
        }
    }

    /// 自由摆放: sorting the fence's own icons lines them up again from the top-left, as
    /// Explorer's 排序方式 does on a desktop without 自动排列图标.
    fn sort_free_cells(&mut self, id: FenceId) {
        if self.portal_path(id).is_none()
            && let Some(f) = self.fence_mut(id)
            && f.free_placement
            && !f.desktop_cells.is_empty()
        {
            tracing::info!(fence = %f.id, cells = f.desktop_cells.len(), "free placement: sort lines the icons up again");
            f.desktop_cells.clear();
        }
    }

    /// 自由摆放: the icons of fence `id` line up again from the top left in its order, as after
    /// a new sort order: for the order that is ticked, chosen again in 排序方式. True when
    /// there were cells to clear.
    pub fn line_up_free_cells(&mut self, id: FenceId) -> bool {
        let cells = |s: &Self| s.fence(id).map_or(0, |f| f.desktop_cells.len());
        let before = cells(self);
        self.sort_free_cells(id);
        let cleared = cells(self) < before;
        self.dirty |= cleared;
        cleared
    }

    /// Group by date; turning it on also sorts by date and ends Folders first.
    pub fn set_group_by_date(&mut self, id: FenceId, on: bool) {
        let Some(f) = self.fence_mut(id) else {
            return;
        };
        let mut changed = false;
        if f.view.group_by_date != on {
            f.view.group_by_date = on;
            changed = true;
        }
        if on && f.view.folders_first {
            f.view.folders_first = false;
            changed = true;
        }
        if on && f.view.sort != SortMode::Date {
            f.view.sort = SortMode::Date;
            changed = true;
        }
        if changed {
            self.sort_free_cells(id);
            self.dirty = true;
        }
    }

    /// The layout holds `MAX_FENCES` already: `new_fence` refuses, since a save would fail.
    pub fn fence_limit_reached(&self) -> bool {
        self.fences().len() >= pecofence_core::config_store::MAX_FENCES
    }

    /// None when there is no monitor to place it on or [`Self::fence_limit_reached`].
    pub fn new_fence(&mut self, title: &str, rect: RECT) -> Option<FenceId> {
        if self.fence_limit_reached() {
            return None;
        }
        let px = PxRect {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        };
        let (cx, cy) = px.center();
        let work = self
            .work_areas
            .iter()
            .find(|w| cx >= w.left && cx < w.right && cy >= w.top && cy < w.bottom)
            .or(self.work_areas.first())
            .cloned()?;
        let geo = geometry::normalize(px, &work);
        let mut fence = Fence::new(title, FenceKind::Virtual, geo);
        // 新栅栏也用这些设置: the look and layout kept for new fences.
        fence.view = self.config.settings.new_fence_view();
        fence.appearance = (self.config.settings.new_fences.as_ref()).map(|n| n.appearance.clone());
        // 每个虚拟桌面各用一套栅栏: it shows on the desktop it is made on.
        if self.config.settings.per_desktop_fences
            && let Some(desktop) = &self.current_desktop
        {
            fence.virtual_desktops = vec![desktop.clone()];
        }
        let id = fence.id;
        let desktops = fence.virtual_desktops.clone();
        self.config.layouts[self.layout].fences.push(fence);
        self.dirty = true;
        tracing::info!(
            %id,
            rect = ?(rect.left, rect.top, rect.right, rect.bottom),
            fences = self.fences().len(),
            ?desktops,
            "fence created"
        );
        Some(id)
    }

    /// 便签与待办: a note fence at `rect` showing `text`. None as for [`Self::new_fence`].
    pub fn new_note(&mut self, title: &str, rect: RECT, text: &str) -> Option<FenceId> {
        let id = self.new_tool_fence(title, rect, FenceTool::Note)?;
        self.config.notes.insert(id, text.to_string());
        tracing::info!(%id, chars = text.chars().count(), "note created");
        Some(id)
    }

    /// A fence at `rect` that shows `tool` (小工具). None as for [`Self::new_fence`].
    pub fn new_tool_fence(&mut self, title: &str, rect: RECT, tool: FenceTool) -> Option<FenceId> {
        let id = self.new_fence(title, rect)?;
        if let Some(f) = self.fence_mut(id) {
            f.tool = Some(tool);
            f.view.auto_height = false;
        }
        tracing::info!(%id, ?tool, "tool fence created");
        Some(id)
    }

    /// The text of note fence `id` (empty for a note without text yet); None for any other.
    pub fn note_text(&self, id: FenceId) -> Option<&str> {
        self.fence(id)
            .filter(|f| f.tool == Some(FenceTool::Note) || self.note_inputs.contains(&id))
            .map(|_| self.config.notes.get(&id).map_or("", String::as_str))
    }

    /// Replaces note `id`'s text; false when it is no note or the text is the same.
    pub fn set_note_text(&mut self, id: FenceId, text: &str) -> bool {
        if self.note_text(id).is_none_or(|old| old == text) {
            return false;
        }
        self.config.notes.insert(id, text.to_string());
        self.dirty = true;
        tracing::info!(%id, chars = text.chars().count(), "note text saved");
        true
    }

    /// Ticks or unticks the to-do on line `line` of note `id`; false when that line is none.
    pub fn toggle_note_line(&mut self, id: FenceId, line: usize) -> bool {
        let Some(text) = self.note_text(id) else {
            return false;
        };
        match pecofence_core::note::toggle(text, line) {
            Some(new) => {
                self.config.notes.insert(id, new);
                self.dirty = true;
                tracing::info!(%id, line, "note to-do toggled");
                true
            }
            None => {
                tracing::info!(%id, line, "note toggle ignored: no to-do on that line");
                false
            }
        }
    }

    /// Moves line `from` of note `id` to line `to`; false when the text has no such lines.
    pub fn move_note_line(&mut self, id: FenceId, from: usize, to: usize) -> bool {
        let moved = self
            .note_text(id)
            .and_then(|text| pecofence_core::note::move_lines(text, from, 1, to));
        tracing::info!(%id, from, to, moved = moved.is_some(), "note line moved");
        match moved {
            Some(new) => {
                self.config.notes.insert(id, new);
                self.dirty = true;
                true
            }
            None => false,
        }
    }

    /// "快速添加": a fence for `template` at `rect` plus its rules, inserted ahead of the
    /// existing rules so they win over the broader first-run presets (an installer is also a
    /// program). `Err(existing)` when the template was added before; `existing` is the fence
    /// its rule still points to, if any.
    pub fn add_template(
        &mut self,
        template: Template,
        rect: RECT,
    ) -> Result<FenceId, Option<FenceId>> {
        let key = template.key();
        if let Some(rule) = self
            .config
            .rules
            .list
            .iter()
            .find(|r| r.template.as_deref() == Some(key))
        {
            let existing = match rule.target {
                Target::Fence(id) => self.routable_fence(id),
                Target::Inbox => self.inbox_id(),
            };
            return Err(existing);
        }
        let id = self.new_fence(&template.title(), rect).ok_or(None)?;
        let rules = template.rules(id);
        // Idle-days rules must stay ahead of the type-only ones ("待清理" before "安装包"),
        // otherwise a plain type rule claims every installer first and the idle rule never fires.
        // So must the one for downloaded files, whatever their type.
        let web = |r: &pecofence_core::rules::Rule| r.all_of.contains(&Cond::FromWeb);
        let adds_web = rules.iter().any(web);
        let at = if rules.iter().any(Self::has_idle_cond) {
            0
        } else {
            self.config
                .rules
                .list
                .iter()
                .take_while(|r| Self::has_idle_cond(r) || (!adds_web && web(r)))
                .count()
        };
        self.config.rules.list.splice(at..at, rules);
        self.dirty = true;
        Ok(id)
    }

    fn has_idle_cond(rule: &pecofence_core::rules::Rule) -> bool {
        rule.all_of
            .iter()
            .any(|c| matches!(c, Cond::IdleDays { .. }))
    }

    /// Every live layout containing a fence for this registration, excluding historical snapshots.
    pub fn local_plugin_fences(&self, id: &str) -> Vec<(usize, FenceId)> {
        let path = format!("plugin:{id}");
        let mut found = Vec::new();
        for (layout, entries) in self.config.layouts.iter().enumerate() {
            for fence in &entries.fences {
                if fence.tool == Some(pecofence_core::FenceTool::Script)
                    && self
                        .config
                        .scripts
                        .get(&fence.id)
                        .is_some_and(|s| s.path == path)
                {
                    found.push((layout, fence.id));
                }
            }
        }
        found
    }

    /// Deletes a fence; its items go back to the inbox. The inbox itself cannot be deleted.
    pub fn delete_fence(&mut self, id: FenceId) -> bool {
        self.delete_fence_keeping(id).is_some()
    }

    /// [`Self::delete_fence`], returning what [`Self::undelete_fence`] needs to put it back.
    pub fn delete_fence_keeping(&mut self, id: FenceId) -> Option<DeletedFence> {
        self.delete_fence_in_layout(self.layout, id)
    }

    pub fn delete_fence_in_layout(&mut self, layout: usize, id: FenceId) -> Option<DeletedFence> {
        let target = &mut self.config.layouts[layout];
        let inbox = target
            .fences
            .iter()
            .find(|f| f.kind == FenceKind::Inbox)?
            .id;
        if inbox == id {
            return None;
        }
        // Out of its tab group first: a deleted host hands its place to the next tab, which
        // keeps the others (they would otherwise all open on the host's rect).
        let index = target.fences.iter().position(|f| f.id == id)?;
        let tabs = target.detach_tab(id);
        let removed = target.fences.remove(index);
        tracing::info!(
            %id,
            items = removed.items.len(),
            portal = removed.kind == FenceKind::FolderPortal,
            "fence deleted"
        );
        if layout == self.layout {
            self.portal_cwd.remove(&id);
            self.opened_folders.remove(&id);
            self.portal_missing.remove(&id);
            self.evict_portal_members(id);
        }
        let ids: Vec<ItemId> = removed.items.iter().map(|r| r.item_id).collect();
        for item in ids {
            self.config
                .assign(layout, item, inbox, AssignedBy::Migration);
        }
        let rules: Vec<(usize, pecofence_core::rules::Rule)> = self
            .config
            .rules
            .list
            .iter()
            .enumerate()
            .filter(|(_, r)| r.target == Target::Fence(id))
            .map(|(i, r)| (i, r.clone()))
            .collect();
        self.config
            .rules
            .list
            .retain(|r| r.target != Target::Fence(id));
        // Its tabs (if it hosted any) become windows again; a deleted tab leaves its host.
        self.config.layouts[layout].normalize_tabs();
        self.dirty = true;
        Some(DeletedFence {
            note: self.config.notes.get(&id).cloned(),
            script: self.config.scripts.get(&id).cloned(),
            fence: removed,
            index,
            tabs,
            rules,
        })
    }

    /// Puts a fence [`Self::delete_fence_keeping`] deleted back: at its place in the list,
    /// in its tab group, with its rules, note text or script, and the icons the deletion sent
    /// to the inbox (one moved elsewhere since stays there). False when it exists again.
    pub fn undelete_fence(&mut self, d: DeletedFence) -> bool {
        let id = d.fence.id;
        if self.fence(id).is_some() {
            return false;
        }
        let inbox = self.inbox_id();
        let layout = self.layout;
        let mut fence = d.fence;
        // Deleted while it showed another folder: it comes back at its own, in its own view.
        fence.show_own_view();
        let in_inbox = |state: &Self, item: ItemId| {
            state.config.items.contains_key(&item)
                && state.config.fence_of_item(layout, item) == inbox
        };
        fence.items.retain(|r| in_inbox(self, r.item_id));
        let back: HashSet<ItemId> = fence.items.iter().map(|r| r.item_id).collect();
        for f in &mut self.config.layouts[layout].fences {
            f.items.retain(|r| !back.contains(&r.item_id));
        }
        let fences = &mut self.config.layouts[layout].fences;
        fences.insert(d.index.min(fences.len()), fence);
        let regrouped = d
            .tabs
            .as_ref()
            .is_some_and(|change| self.cancel_tab_detach(change));
        let list = &mut self.config.rules.list;
        let mut rules = 0;
        for (i, rule) in d.rules {
            if !list.iter().any(|r| r.id == rule.id) {
                list.insert(i.min(list.len()), rule);
                rules += 1;
            }
        }
        if let Some(text) = d.note {
            self.config.notes.entry(id).or_insert(text);
        }
        if let Some(spec) = d.script {
            self.config.scripts.entry(id).or_insert(spec);
        }
        self.normalize_tabs();
        self.dirty = true;
        tracing::info!(
            %id,
            items = back.len(),
            rules,
            tab_group = d.tabs.is_some(),
            regrouped,
            "deleted fence put back"
        );
        true
    }

    /// Where each of `items` is now in the current layout: its fence and its entry there (for
    /// putting it back, [`Self::put_items_back`]). Items in no fence are left out.
    pub fn item_places(&self, items: &[ItemId]) -> Vec<(FenceId, pecofence_core::ItemRef)> {
        self.fences()
            .iter()
            .flat_map(|f| {
                f.items
                    .iter()
                    .filter(|r| items.contains(&r.item_id))
                    .map(|r| (f.id, r.clone()))
            })
            .collect()
    }

    /// Moves items back to the places [`Self::item_places`] noted, each only while it is still
    /// in `moved_to` (the user may have moved it on). Returns how many went back.
    pub fn put_items_back(
        &mut self,
        places: &[(FenceId, pecofence_core::ItemRef)],
        moved_to: FenceId,
    ) -> usize {
        let layout = self.layout;
        let mut back = 0;
        for (from, r) in places {
            if self.config.fence_of_item(layout, r.item_id) != Some(moved_to)
                || self.routable_fence(*from).is_none()
            {
                continue;
            }
            for f in &mut self.config.layouts[layout].fences {
                f.items.retain(|x| x.item_id != r.item_id);
            }
            if let Some(f) = self.fence_mut(*from) {
                f.items.push(r.clone());
                back += 1;
            }
        }
        if back > 0 {
            self.dirty = true;
        }
        back
    }
}

/// Everything [`AppState::undelete_fence`] needs to put a deleted fence back.
#[derive(Clone, Debug)]
pub struct DeletedFence {
    pub fence: Fence,
    /// Its place in the layout's fence list.
    index: usize,
    /// It was in a tab group (or hosted one): how the group was.
    tabs: Option<pecofence_core::TabDetach>,
    /// The rules that pointed at it, with their places in the list.
    rules: Vec<(usize, pecofence_core::rules::Rule)>,
    note: Option<String>,
    script: Option<pecofence_core::ScriptSpec>,
}

fn ext_of_key(key: &ItemKey) -> String {
    key.as_path()
        .and_then(|p| p.rsplit_once('.').map(|(_, e)| e.to_string()))
        .unwrap_or_default()
}

/// Case-insensitive natural ordering (digits compared numerically), like Explorer.
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    natural_cmp_lowered(&a.to_lowercase(), &b.to_lowercase())
}

/// A name as [`natural_cmp`] orders it, made lower case once. A sort compares every name a
/// dozen times, and `natural_cmp` makes two new strings for each comparison: a folder of
/// 8000 files paid for about 200,000 of them at every listing.
pub struct NaturalKey(String);

impl NaturalKey {
    pub fn of(name: &str) -> Self {
        Self(name.to_lowercase())
    }
}

impl Ord for NaturalKey {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        natural_cmp_lowered(&self.0, &other.0)
    }
}

impl PartialOrd for NaturalKey {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

// Equal as the order has them ("a1" and "a01"), so the three agree.
impl PartialEq for NaturalKey {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for NaturalKey {}

/// [`natural_cmp`] of two names that are lower case already.
fn natural_cmp_lowered(a: &str, b: &str) -> std::cmp::Ordering {
    let mut ai = a.chars().peekable();
    let mut bi = b.chars().peekable();
    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, _) => return std::cmp::Ordering::Less,
            (_, None) => return std::cmp::Ordering::Greater,
            (Some(ca), Some(cb)) if ca.is_ascii_digit() && cb.is_ascii_digit() => {
                let mut na = 0u64;
                while let Some(c) = ai.peek().copied().filter(|c| c.is_ascii_digit()) {
                    na = na.saturating_mul(10).saturating_add(c as u64 - '0' as u64);
                    ai.next();
                }
                let mut nb = 0u64;
                while let Some(c) = bi.peek().copied().filter(|c| c.is_ascii_digit()) {
                    nb = nb.saturating_mul(10).saturating_add(c as u64 - '0' as u64);
                    bi.next();
                }
                if na != nb {
                    return na.cmp(&nb);
                }
            }
            (Some(ca), Some(cb)) => {
                if ca != cb {
                    return ca.cmp(&cb);
                }
                ai.next();
                bi.next();
            }
        }
    }
}

/// `key` with exactly one trailing separator, for "is inside" prefix tests. Drive roots from
/// `ItemKey::from_path` already end in a backslash (`d:\`); deeper paths do not.
fn dir_prefix(key: &str) -> String {
    if key.ends_with('\\') {
        key.to_string()
    } else {
        format!("{key}\\")
    }
}

/// Restore the displayed component from its directory entry. Do not canonicalize:
/// resolving a junction could replace the portal's navigable path with an outside target.
fn folder_path_with_real_case(path: &Path) -> PathBuf {
    let actual = (|| {
        let name = path.file_name()?.to_string_lossy().to_lowercase();
        std::fs::read_dir(path.parent()?)
            .ok()?
            .filter_map(Result::ok)
            .find(|entry| entry.file_name().to_string_lossy().to_lowercase() == name)
            .map(|entry| entry.path())
    })();
    actual.unwrap_or_else(|| path.to_path_buf())
}

/// A folder opened in a regular fence ([`AppState::open_folder`]).
struct OpenedFolder {
    /// The folder opened: navigation never goes above it.
    root: PathBuf,
    /// The fence's title meanwhile: the folder's name, or a drive's display name.
    title: String,
    /// The fence's own icon that opened it, selected again when up brings the icons back.
    opened_by: Option<ItemId>,
}

/// Display names of runtime items that survive a re-read: asking the shell costs several ms per
/// item on a OneDrive folder, and an unchanged file (same path, same mtime) has the same name.
pub(crate) struct KnownNames(HashMap<(ItemKey, i64), String>);

impl KnownNames {
    fn of(old: &[Item]) -> Self {
        Self(
            old.iter()
                .map(|it| ((it.key.clone(), it.mtime), it.display_name.clone()))
                .collect(),
        )
    }

    pub(crate) fn get(&self, entry: &DesktopEntry) -> Option<String> {
        self.0
            .get(&(
                ItemKey::from_path(&entry.path.to_string_lossy()),
                entry.mtime,
            ))
            // ItemKey ignores case. A case-only rename leaves that key and mtime unchanged, but
            // the old display spelling must not be reused.
            .filter(|name| entry.file_name.starts_with(name.as_str()))
            .cloned()
    }
}

/// The name a folder entry shows: the shell's (no extension, a localized folder's own name),
/// else the file name without its extension. Asks the shell (COM).
pub(crate) fn entry_display_name(entry: &DesktopEntry) -> String {
    shell::display_name(&entry.path).unwrap_or_else(|| plain_name(entry))
}

/// A folder entry's file name, a file's without its extension.
fn plain_name(entry: &DesktopEntry) -> String {
    plain_file_name(&entry.file_name, entry.is_folder)
}

/// The name shown for a file or folder the shell gave no name for: a folder's whole name, a
/// file's without its extension. A name that ends in a dot or a space has no extension, and
/// Explorer shows it whole. The shell cannot be asked for such a path (it reads `notes...` as
/// `notes`), and `Path::file_stem` took the last dot for the start of an empty extension: the
/// file showed as `notes..` when it arrived alone or was renamed, and as `notes...` when it
/// was listed with its folder.
fn plain_file_name(file_name: &str, is_folder: bool) -> String {
    if is_folder || file_name.ends_with(['.', ' ']) {
        return file_name.to_string();
    }
    Path::new(file_name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| file_name.to_string())
}

/// The runtime item of a folder portal's entry or a smart fence's result; `display_name` when
/// already known, else the shell's name for it.
fn runtime_item(entry: DesktopEntry, display_name: Option<String>) -> Item {
    let path_str = entry.path.to_string_lossy().to_string();
    let (icon_key, _) = crate::icons::icon_key_for_entry(
        &entry.path,
        entry.is_folder,
        entry.mtime,
        entry.attributes,
    );
    let display_name = display_name.unwrap_or_else(|| entry_display_name(&entry));
    Item {
        id: portal_item_id(&path_str),
        key: ItemKey::from_path(&path_str),
        origin: Origin::Namespace,
        display_name,
        file_id: None,
        mtime: entry.mtime,
        is_folder: entry.is_folder,
        attrs: entry.attributes,
        icon_key,
        orphaned_since: None,
        size: entry.size,
        open_count: 0,
        last_opened: None,
        path: Some(path_str),
    }
}

fn saves_as_temporary(name: &str) -> bool {
    pecofence_core::rules::is_temporary(name, None) || pecofence_core::rules::ext_of(name) == ".bak"
}

/// One same-directory rename, applied to saved ranks, folder paths and pending undo steps.
pub struct FolderRename<'a> {
    parent: String,
    from_name: String,
    to_name: String,
    from_key: String,
    to: &'a Path,
    replacing_from_temporary: bool,
}

impl<'a> FolderRename<'a> {
    pub fn new(from: &Path, to: &'a Path, watched: bool, is_folder: bool) -> Option<Self> {
        let parent = folder_key(from.parent()?);
        let from_name = folder_item_name(from)?;
        let to_name = folder_item_name(to)?;
        if from_name == to_name || parent != folder_key(to.parent()?) {
            return None;
        }
        // A safe-save leaves the document's name reserved while a new copy takes its place.
        if watched && !is_folder && saves_as_temporary(&to_name) {
            return None;
        }
        let replacing_from_temporary = watched && !is_folder && saves_as_temporary(&from_name);
        Some(Self {
            parent,
            from_name,
            to_name,
            from_key: folder_key(from),
            to,
            replacing_from_temporary,
        })
    }

    pub fn rekey_order(&self, folder: &str, order: &mut Vec<String>) -> bool {
        if folder != self.parent || !order.contains(&self.from_name) {
            return false;
        }
        if self.replacing_from_temporary && order.contains(&self.to_name) {
            return false;
        }
        order.retain(|name| name != &self.to_name);
        if let Some(name) = order.iter_mut().find(|name| **name == self.from_name) {
            name.clone_from(&self.to_name);
        }
        true
    }

    pub fn rekey_folder(&self, key: &str) -> Option<String> {
        let suffix = Path::new(key).strip_prefix(&self.from_key).ok()?;
        Some(folder_key(&self.to.join(suffix)))
    }

    pub fn rekey_path(&self, path: &Path) -> Option<PathBuf> {
        let key = folder_key(path);
        Path::new(&key).strip_prefix(&self.from_key).ok()?;
        let suffix = path.iter().skip(Path::new(&self.from_key).iter().count());
        let mut renamed = self.to.to_path_buf();
        renamed.extend(suffix);
        Some(renamed)
    }
}

fn folder_item_name(path: &Path) -> Option<String> {
    Some(path.file_name()?.to_string_lossy().to_lowercase())
}

/// Stable id for a portal item derived from its (case-folded) path, so selections and pending
/// icon lookups survive a folder refresh.
pub(crate) fn portal_item_id(path: &str) -> ItemId {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let key = path.to_lowercase().replace('/', "\\");
    let mut h1 = DefaultHasher::new();
    key.hash(&mut h1);
    let mut h2 = DefaultHasher::new();
    (&key, 0x5eedu16).hash(&mut h2);
    uuid::Uuid::from_u128(((h1.finish() as u128) << 64) | h2.finish() as u128)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pecofence_core::Anchor;
    use pecofence_core::geometry::WorkArea;

    /// The key a name sort caches gives the order `natural_cmp` gives, name for name.
    #[test]
    fn a_sort_by_the_cached_key_is_the_natural_order() {
        let names = [
            "周报 0012.txt",
            "周报 12.TXT",
            "周报 2.txt",
            "周报 2",
            "Budget 10.csv",
            "budget 9.csv",
            "BUDGET 09.csv",
            "IMG_0100.png",
            "img_99.png",
            "9 lives.md",
            "10 things.md",
            "a",
            "A",
            "",
            "项目计划书 最终版 已确认.docx",
            "项目计划书 最终版.docx",
            "99999999999999999999999 a",
            "99999999999999999999998 b",
        ];
        for a in names {
            for b in names {
                assert_eq!(
                    NaturalKey::of(a).cmp(&NaturalKey::of(b)),
                    natural_cmp(a, b),
                    "{a:?} against {b:?}"
                );
            }
        }
        let mut by_key = names.to_vec();
        by_key.sort_by_cached_key(|n| NaturalKey::of(n));
        let mut by_cmp = names.to_vec();
        by_cmp.sort_by(|a, b| natural_cmp(a, b));
        // Names the order holds equal ("a" and "A") stay as they came in both.
        assert_eq!(by_key, by_cmp);
    }

    /// The real path of config.json is asked of the file system until it is there, at most
    /// once a second, and never after (`config_path_on_disk`): a plugin fence's every picture
    /// wants it, and each ask opened the file on the thread of the windows until 0.5.6.
    #[test]
    fn the_config_path_on_disk_is_asked_once() {
        let asks = |state: &AppState| state.on_disk.borrow().asks;
        let mut state = test_state();
        let asked = state.config_path();
        // No file yet: the path as asked, and no second look within the second.
        assert_eq!(state.config_path_on_disk(), asked);
        assert_eq!(state.config_path_on_disk(), asked);
        assert_eq!(asks(&state), 1);
        state.mark_dirty();
        assert!(state.save_and_wait("config path on disk"));
        // The file is there and the second is over (here: the answer is dropped).
        state.forget_config_on_disk();
        let real = state.config_path_on_disk();
        assert!(real.is_file(), "{}", real.display());
        assert_eq!(asks(&state), 2);
        // Twenty pictures of a plugin fence later the file system was not asked again, even
        // with the file gone.
        std::fs::remove_file(&real).unwrap();
        for _ in 0..20 {
            assert_eq!(state.config_path_on_disk(), real);
        }
        assert_eq!(asks(&state), 2);
        // An earlier layout's files came into the folder: asked again.
        state.forget_config_on_disk();
        assert_eq!(state.config_path_on_disk(), asked);
        assert_eq!(asks(&state), 3);
    }

    fn monitor(id: &str, left: i32, w: i32, h: i32, dpi: u32) -> WorkArea {
        WorkArea {
            device_path: id.into(),
            gdi_name: String::new(),
            left,
            top: 0,
            right: left + w,
            bottom: h,
            dpi,
            mon_left: left,
            mon_top: 0,
            mon_right: left + w,
            mon_bottom: h + 60,
        }
    }

    fn test_state() -> AppState {
        state_on(vec![monitor("test", 0, 1920, 1040, 96)])
    }

    fn state_on(work_areas: Vec<WorkArea>) -> AppState {
        // One folder per test: tests saving at the same time shared config.json.tmp before.
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "pecofence-state-test-{}-{}-{}",
            std::process::id(),
            pecofence_core::now_unix(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let mut state = AppState {
            config: Config::default(),
            saver: saver_for(&ConfigStore::new(&dir)),
            store: ConfigStore::new(dir),
            layout: 0,
            dirty: false,
            save_failed: false,
            catalog: HashMap::new(),
            portal_items: HashMap::new(),
            portal_members: HashMap::new(),
            portal_cwd: HashMap::new(),
            opened_folders: HashMap::new(),
            portal_missing: HashSet::new(),
            portal_waiting: HashMap::new(),
            folder_view_changed: HashSet::new(),
            note_inputs: HashSet::new(),
            on_disk: Default::default(),
            tmp_settle_at: std::cell::Cell::new(None),
            mark_awaited: Default::default(),
            routes_for_new: HashMap::new(),
            refile: HashSet::new(),
            renamed: HashSet::new(),
            names_read: None,
            arrived: Vec::new(),
            work_areas,
            unplaced: Vec::new(),
            stayed: Vec::new(),
            gives_way: Vec::new(),
            first_run: true,
            recovered_from: None,
            unreadable_moved_to: None,
            load_failures: Vec::new(),
            current_desktop: None,
            locked_config: None,
            saves_held: false,
            folder_from: FolderFrom::Env,
        };
        state.ensure_layout();
        state
    }

    fn rect(left: i32, top: i32, w: i32, h: i32) -> RECT {
        RECT {
            left,
            top,
            right: left + w,
            bottom: top + h,
        }
    }

    /// The first-run column stands the snapping gap from the screen's top and right edges and
    /// its fences that gap apart: the gap fences snapped together later keep.
    #[test]
    fn the_first_run_fences_stand_a_snapping_gap_apart() {
        let state = test_state();
        let gap = state.config.settings.snapping.gap_px;
        assert_eq!(gap, 8);
        let rects: Vec<PxRect> = state.fences()[..3]
            .iter()
            .map(|f| state.fence_px_rect(f))
            .collect();
        assert_eq!(rects[0].top, gap);
        assert_eq!(rects[0].right, 1920 - gap);
        for pair in rects.windows(2) {
            assert_eq!(pair[1].top - pair[0].bottom, gap);
            assert_eq!(pair[1].left, pair[0].left);
        }
    }

    #[test]
    fn removing_a_local_plugin_cleans_each_layout_and_preserves_snapshots() {
        use pecofence_core::ScriptSpec;
        let mut state = test_state();
        let shared = state.new_fence("Clock", rect(20, 20, 200, 200)).unwrap();
        let other = state.new_fence("Other", rect(250, 20, 200, 200)).unwrap();
        for id in [shared, other] {
            state.fence_mut(id).unwrap().tool = Some(pecofence_core::FenceTool::Script);
        }
        state
            .config
            .scripts
            .insert(shared, ScriptSpec::new("plugin:clock"));
        state
            .config
            .scripts
            .insert(other, ScriptSpec::new("plugin:other"));
        let mut second = state.config.layouts[state.layout].clone();
        let mut extra = second
            .fences
            .iter()
            .find(|f| f.id == shared)
            .unwrap()
            .clone();
        extra.id = uuid::Uuid::new_v4();
        state
            .config
            .scripts
            .insert(extra.id, ScriptSpec::new("plugin:clock"));
        second.fences.push(extra);
        state.config.layouts.push(second);
        state.save_snapshot("before removal");
        let targets = state.local_plugin_fences("clock");
        assert_eq!(targets.len(), 3);
        for (layout, fence) in targets {
            assert!(state.delete_fence_in_layout(layout, fence).is_some());
        }
        state.config.prune_notes();
        assert!(state.local_plugin_fences("clock").is_empty());
        assert_eq!(state.local_plugin_fences("other").len(), 2);
        assert!(state.save_and_wait("local plugin removal regression"));
        let saved: Config =
            serde_json::from_slice(&std::fs::read(state.config_path_on_disk()).unwrap()).unwrap();
        assert!(
            saved
                .layouts
                .iter()
                .all(|layout| layout.fences.iter().all(|f| f.id != shared)
                    && layout.fences.iter().any(|f| f.id == other))
        );
        assert!(
            state.config.snapshots[0]
                .layouts
                .iter()
                .all(|l| l.fences.iter().any(|f| f.id == shared))
        );
    }

    #[test]
    fn no_save_is_handed_over_while_saves_are_held() {
        let mut state = test_state();
        state.mark_dirty();
        state.saves_held = true;
        state.save_if_dirty();
        assert!(state.is_dirty(), "held");
        assert!(
            state.save_for_caller().is_none(),
            "nothing handed over: nothing to wait for"
        );
        assert!(matches!(
            state.store.load(),
            pecofence_core::LoadOutcome::Fresh(_)
        ));
        state.saves_held = false;
        assert!(state.save_and_wait("test"));
        assert!(!state.is_dirty());
    }

    #[test]
    fn save_and_wait_returns_once_the_files_are_written() {
        let mut state = test_state();
        state.mark_dirty();
        assert!(state.save_and_wait("test"));
        assert!(!state.is_dirty());
        assert!(matches!(
            state.store.load(),
            pecofence_core::LoadOutcome::Primary(_)
        ));
        assert!(!state.store.tmp_path().exists());
        // Nothing left to save.
        assert!(state.save_and_wait("test"));
    }

    #[test]
    fn a_save_that_failed_on_the_saver_thread_leaves_the_changes_unsaved() {
        let mut state = test_state();
        // A file where the config folder should be: the save fails at "create folder".
        let dir = state.store.dir().to_path_buf();
        std::fs::write(&dir, b"in the way").unwrap();
        state.mark_dirty();
        state.save_if_dirty();
        assert!(!state.is_dirty(), "handed over");
        state.saver.wait();
        assert!(state.take_save_failure());
        assert!(state.is_dirty(), "unsaved again");
        assert!(!state.take_save_failure(), "told once");
        // Tried again and waited for: it fails again, and the notice still gets to know.
        assert!(!state.save_and_wait("test"));
        assert!(state.is_dirty());
        assert!(state.take_save_failure());
        // A failure followed by a waited save that works: nothing is lost, nothing to tell.
        state.mark_dirty();
        state.save_if_dirty();
        state.saver.wait();
        std::fs::remove_file(&dir).unwrap();
        assert!(state.save_and_wait("test"));
        assert!(!state.is_dirty());
        assert!(!state.take_save_failure());
        assert!(matches!(
            state.store.load(),
            pecofence_core::LoadOutcome::Primary(_)
        ));
    }

    #[test]
    fn a_snapshot_preview_shows_what_a_restore_would_and_changes_nothing() {
        let mut state = test_state();
        let id = state.save_snapshot("before");
        // After the snapshot one fence moves and another one goes.
        let layout = state.layout;
        state.config.layouts[layout].fences[0].geometry.x += 200.0;
        let gone = state.config.layouts[layout].fences.remove(1);
        let config = serde_json::to_value(&state.config).unwrap();
        let preview = state.snapshot_preview(id).unwrap();
        assert_eq!(serde_json::to_value(&state.config).unwrap(), config);
        assert!(preview.contains(&gone));
        assert!(state.snapshot_preview(uuid::Uuid::new_v4()).is_none());
        assert!(state.restore_snapshot(id));
        assert_eq!(preview, state.fences());
    }

    /// What `place_from_state` hands each window after a restore (`restore_geometry`): the
    /// snapshot's roll state and the height the fence opens to, whatever the fences did since.
    #[test]
    fn a_restored_fence_takes_the_snapshot_s_roll_state_and_height() {
        let mut state = test_state();
        let (a, b) = (state.fences()[0].id, state.fences()[1].id);
        let at = |state: &AppState, id: FenceId| {
            let r = state.fence_px_rect(state.fence(id).unwrap());
            (r.left, r.top, r.right - r.left)
        };
        let row = |(x, y, w): (i32, i32, i32)| rect(x, y, w, 40);
        // Before the snapshot b is rolled up, opening to 300 px.
        state.set_fence_bounds(b, row(at(&state, b)), true, 300, false, false);
        let a_h = state.fence_expanded_px(state.fence(a).unwrap());
        let id = state.save_snapshot("before");
        // After it a rolls up and b opens to 260 px.
        state.set_fence_bounds(a, row(at(&state, a)), true, a_h, false, false);
        let (x, y, w) = at(&state, b);
        state.set_fence_bounds(b, rect(x, y, w, 260), false, 260, false, false);
        assert!(state.restore_snapshot(id));
        let (fa, fb) = (state.fence(a).unwrap(), state.fence(b).unwrap());
        assert!(!fa.rolled_up);
        assert_eq!(state.fence_expanded_px(fa), a_h);
        assert!(fb.rolled_up);
        assert_eq!(state.fence_expanded_px(fb), 300);
    }

    /// A snapshot saved without a name: 「快照 N」 by the count, or the next number when a
    /// delete left that name in use.
    #[test]
    fn unnamed_snapshots_get_names_of_their_own() {
        let mut state = test_state();
        let name = |state: &AppState, id: uuid::Uuid| {
            let snaps = &state.config.snapshots;
            snaps.iter().find(|s| s.id == id).unwrap().name.clone()
        };
        let first = state.save_snapshot("");
        let second = state.save_snapshot("  ");
        assert_ne!(name(&state, first), name(&state, second));
        state.delete_snapshot(first);
        let third = state.save_snapshot("");
        assert_ne!(name(&state, third), name(&state, second));
        let named = state.save_snapshot(" mine ");
        assert_eq!(name(&state, named), "mine");
    }

    #[test]
    fn an_imported_file_never_pushes_local_snapshots_out() {
        let snap = |name: String, ts: i64| pecofence_core::Snapshot {
            id: uuid::Uuid::new_v4(),
            name,
            ts,
            layouts: Vec::new(),
            notes: Default::default(),
            scripts: Default::default(),
        };
        let mut state = test_state();
        state.config.snapshots = vec![snap("home".into(), 1), snap("work".into(), 2)];
        let local: Vec<uuid::Uuid> = state.config.snapshots.iter().map(|s| s.id).collect();
        let mut file = state.config.clone();
        file.snapshots = (0..pecofence_core::MAX_SNAPSHOTS)
            .map(|i| snap(format!("file {i}"), 100 + i as i64))
            .collect();
        let newest = file.snapshots.last().unwrap().id;
        state.replace_config(file);
        let kept = &state.config.snapshots;
        assert_eq!(kept.len(), pecofence_core::MAX_SNAPSHOTS);
        assert!(local.iter().all(|id| kept.iter().any(|s| s.id == *id)));
        assert!(kept.iter().any(|s| s.id == newest));
        assert!(kept.windows(2).all(|w| w[0].ts <= w[1].ts));
    }

    /// An import saved at another resolution: relayout_from_state runs ensure_layout again,
    /// and the fences with no spot here must still be moved apart after that.
    #[test]
    fn an_imported_layout_keeps_its_fences_to_place() {
        let id = "GSM7787#5&2C948443&0&UID24832";
        let mut state = state_on(vec![monitor(id, 0, 3840, 2064, 192)]);
        let mut file = state.config.clone();
        file.layouts[0].fingerprint[0].screen_px = [1920, 1080];
        file.layouts[0].fingerprint[0].dpi = 96;
        state.replace_config(file);
        let n = state.fences().len();
        assert!(n > 0);
        assert_eq!(state.unplaced.len(), n);
        state.ensure_layout();
        assert_eq!(state.unplaced.len(), n);
    }

    #[test]
    fn an_imported_file_shows_a_fence_listed_twice_once() {
        let mut state = test_state();
        let mut file = state.config.clone();
        let mut copy = file.layouts[0].fences[0].clone();
        copy.title = "Dup".into();
        file.layouts[0].fences.push(copy);
        let fences = file.layouts[0].fences.len();
        state.replace_config(file);
        assert_eq!(state.fences().len(), fences - 1);
        assert!(state.fences().iter().all(|f| f.title != "Dup"));
    }

    /// A file without a 「桌面」 fence (edited by hand) gets one, as `config check` says: the
    /// files no rule matches land in it instead of in no fence.
    #[test]
    fn a_configuration_without_a_desktop_fence_gets_one() {
        let mut state = test_state();
        let mut file = state.config.clone();
        file.layouts[0]
            .fences
            .retain(|f| f.kind != FenceKind::Inbox);
        let fences = file.layouts[0].fences.len();
        state.replace_config(file);
        assert_eq!(state.fences().len(), fences + 1);
        let inbox = state.inbox_id().expect("a desktop fence");
        let report = state.sync_desktop(&[desktop_entry("unknown.xyz")]);
        assert_eq!(report.added, 1);
        assert_eq!(state.fence(inbox).unwrap().items.len(), 1);
        // Once is enough.
        state.ensure_layout();
        assert_eq!(state.fences().len(), fences + 1);
    }

    /// The 「导入配置前」 snapshot names icons by id: the items of an imported file take this
    /// PC's ids for the same files, also when the file names them under another PC's Desktop
    /// folder, and a file the import does not know keeps its record.
    #[test]
    fn an_import_keeps_the_item_ids_the_snapshots_from_before_name() {
        let mut state = test_state();
        state.config.settings.desktop_path = Some("C:/Users/Me/Desktop".into());
        state.sync_desktop(&[desktop_entry("a.txt"), desktop_entry("b.txt")]);
        let id_of = |s: &AppState, name: &str| {
            s.item_by_path(Path::new(&format!("C:/Users/Me/Desktop/{name}")))
                .unwrap()
        };
        let (a, b) = (id_of(&state, "a.txt"), id_of(&state, "b.txt"));
        // The file: another PC's export. It knows a.txt under its own Desktop folder and id,
        // and has no b.txt.
        let mut file = state.config.clone();
        file.settings.desktop_path = Some("C:/Users/Other/Desktop".into());
        let other = uuid::Uuid::new_v4();
        let mut item = file.items.remove(&a).unwrap();
        file.items.remove(&b);
        item.id = other;
        item.key = ItemKey::from_path("C:/Users/Other/Desktop/a.txt");
        item.path = None;
        file.items.insert(other, item);
        for f in &mut file.layouts[0].fences {
            f.items.retain(|r| r.item_id != b);
            for r in f.items.iter_mut().filter(|r| r.item_id == a) {
                r.item_id = other;
            }
        }
        let before = state.save_snapshot("before");
        state.replace_config(file);
        state.migrate_desktop_path(Path::new("C:/Users/Me/Desktop"));
        assert_eq!(id_of(&state, "a.txt"), a);
        assert_eq!(id_of(&state, "b.txt"), b);
        assert!(state.restore_snapshot(before));
        let shown: Vec<ItemId> = state
            .fences()
            .iter()
            .flat_map(|f| f.items.iter().map(|r| r.item_id))
            .collect();
        assert!(shown.contains(&a) && shown.contains(&b), "{shown:?}");
        assert!(state.item(a).is_some() && state.item(b).is_some());
    }

    /// Issue #24: unplugging the big monitor, working on the laptop, plugging it back in.
    #[test]
    fn every_monitor_set_shows_the_same_fences_at_its_own_spots() {
        let big = monitor("GSM7787#5&2C948443&0&UID24832", 0, 3840, 2088, 144);
        let laptop = monitor("BOE0A1B#4&1A&0&UID1", -1920, 1920, 1020, 120);
        let mut state = state_on(vec![big.clone(), laptop.clone()]);
        let docked: Vec<Fence> = state.fences().to_vec();
        let first = docked[0].id;
        assert!(state.unplaced.is_empty());
        let ids = |s: &AppState| s.fences().iter().map(|f| f.id).collect::<Vec<_>>();

        state.work_areas = vec![laptop.clone()];
        state.ensure_layout();
        assert_eq!(state.layout, 1);
        // The same fences; all were on the big monitor, so none has a spot here yet.
        assert_eq!(ids(&state), docked.iter().map(|f| f.id).collect::<Vec<_>>());
        assert_eq!(state.unplaced.len(), docked.len());
        state.set_fence_bounds(first, rect(-1900, 20, 300, 200), false, 200, false, false);
        state.rename_fence(first, "Laptop title");
        let made = state
            .new_fence("Made on the laptop", rect(-1500, 600, 300, 200))
            .unwrap();

        state.work_areas = vec![laptop.clone(), big.clone()];
        state.ensure_layout();
        assert_eq!(state.layout, 0);
        // Back at the docked spots, plus the new fence, which stays where it was made: the laptop's screen is as it was.
        let f = state.fence(first).unwrap();
        assert_eq!(f.title, "Laptop title");
        assert_eq!(f.geometry, docked[0].geometry);
        assert_eq!(state.stayed, vec![made]);
        // The docked fences are on the big monitor: none lies on the new one.
        assert!(state.unplaced.is_empty() && state.gives_way.is_empty());
        assert_eq!(
            state.fence(made).unwrap().geometry.monitor,
            laptop.device_path
        );
        assert!(state.delete_fence(made));

        state.work_areas = vec![laptop.clone()];
        state.ensure_layout();
        assert!(state.fence(made).is_none());
        assert_eq!(
            state.fence(first).unwrap().geometry.monitor,
            laptop.device_path
        );
        assert!(!state.unplaced.contains(&first));
    }

    /// Feedback #319: what is arranged on the notebook's screen while the external monitor is
    /// connected stays when the monitor goes, and when it is back.
    #[test]
    fn a_screen_that_is_as_it_was_keeps_what_was_arranged_on_it() {
        let laptop = monitor("BOE0A1B#4&1A&0&UID1", 0, 1920, 1020, 120);
        let big = monitor("GSM7787#5&2C948443&0&UID24832", 1920, 1920, 1032, 96);
        let mut state = state_on(vec![laptop.clone()]);
        let first = state.fences()[0].id;
        let alone = state.fence(first).unwrap().geometry.clone();
        state.work_areas = vec![laptop.clone(), big.clone()];
        state.ensure_layout();
        assert_eq!(state.fence(first).unwrap().geometry, alone);
        // With the monitor: a fence moved and rolled on the laptop, one made on the monitor.
        state.unplaced.clear();
        state.set_fence_bounds(first, rect(700, 300, 300, 40), true, 200, false, false);
        let moved = state.fence(first).unwrap().geometry.clone();
        let away = state
            .new_fence("On the monitor", rect(2000, 100, 300, 200))
            .unwrap();

        state.work_areas = vec![laptop.clone()];
        state.ensure_layout();
        let f = state.fence(first).unwrap();
        assert_eq!((&f.geometry, f.rolled_up), (&moved, true));
        assert!(state.stayed.contains(&first) && state.unplaced.contains(&away));
        // The App moves the monitor's fence to a free spot on the laptop and records it there.
        state.unplaced.clear();
        state.set_fence_bounds(away, rect(1200, 500, 300, 200), false, 200, false, false);
        let parked = state.fence(away).unwrap().geometry.clone();

        state.work_areas = vec![laptop.clone(), big.clone()];
        state.ensure_layout();
        let f = state.fence(first).unwrap();
        assert_eq!((&f.geometry, f.rolled_up), (&moved, true));
        assert_eq!(state.fence(away).unwrap().geometry.monitor, big.device_path);
        // Nothing was arranged anew while the monitor was away: no fence gives way.
        assert!(state.gives_way.is_empty() && state.unplaced.is_empty());

        state.work_areas = vec![laptop];
        state.ensure_layout();
        assert_eq!(state.fence(away).unwrap().geometry, parked);
        assert!(state.unplaced.is_empty());
    }

    /// Files from 0.1.3 kept separate fences per monitor set: the first start merges them.
    #[test]
    fn old_per_set_fences_are_merged_once() {
        let mut state = state_on(vec![monitor(r"\\.\DISPLAY1", 0, 2560, 1392, 96)]);
        let mut other = state.config.layouts[0].clone();
        let own = Fence::new(
            "Only on the laptop",
            FenceKind::Virtual,
            other.fences[0].geometry.clone(),
        );
        other.fences.push(own.clone());
        other.fingerprint[0].device_path = r"\\.\DISPLAY2".into();
        state.config.layouts.push(other);
        // As 0.1.3 saved them: no "shown last" stamp, no resolutions.
        for l in &mut state.config.layouts {
            l.shown = 0;
            l.fingerprint[0].screen_px = [0, 0];
        }
        state.ensure_layout();
        assert_eq!(state.layout, 0);
        assert!(state.fence(own.id).is_some());
        // Merged once: a fence deleted now stays deleted on the other set.
        assert!(state.delete_fence(own.id));
        state.work_areas = vec![monitor(r"\\.\DISPLAY2", 0, 1920, 1020, 96)];
        state.ensure_layout();
        assert_eq!(state.layout, 1);
        assert!(state.fence(own.id).is_none());
    }

    /// Rolled up, a fence saves its expanded rect below the title row, or above it when the
    /// title row is at its bottom. A 向上展开 fence at rest picks the end that keeps the rect on
    /// the screen around the row (above first), cut to the room where it fits neither way.
    #[test]
    fn rolled_bounds_stay_on_the_screen_around_the_title_row() {
        let mut state = test_state(); // work area 0..1040
        let id = state.fences()[0].id;
        let saved = |s: &AppState| {
            let f = s.fence(id).unwrap();
            let px = s.fence_px_rect(f);
            (px.top, px.bottom, f.bottom_anchored, s.fence_expanded_px(f))
        };
        // Title row at 600..632, 300 px expanded.
        assert!(!state.set_fence_bounds(id, rect(20, 600, 300, 32), true, 300, false, false));
        assert_eq!(saved(&state), (600, 900, false, 300));
        state.set_expand_upward(id, true);
        assert!(state.set_fence_bounds(id, rect(20, 600, 300, 32), true, 300, false, true));
        assert_eq!(saved(&state), (332, 632, true, 300));
        // A row near the top: the fence fits below it only.
        assert!(!state.set_fence_bounds(id, rect(20, 30, 300, 32), true, 300, true, true));
        assert_eq!(saved(&state), (30, 330, false, 300));
        // 800 px fits on neither side of a row at 500: the larger room below, the full height
        // kept for when it opens.
        assert!(!state.set_fence_bounds(id, rect(20, 500, 300, 32), true, 800, false, true));
        assert_eq!(saved(&state), (500, 1040, false, 800));
        // Expanded, the window is the rect either way, with the end it opened from.
        assert!(state.set_fence_bounds(id, rect(20, 100, 300, 300), false, 300, true, false));
        assert_eq!(saved(&state), (100, 400, true, 300));
        // 向上展开 switched off and on for an open fence: the rect stays, the end changes, and
        // the fence stays open.
        assert!(!state.set_fence_bounds(id, rect(20, 100, 300, 300), false, 300, false, false));
        assert_eq!(saved(&state), (100, 400, false, 300));
        assert!(!state.fence(id).unwrap().rolled_up);
        assert!(state.set_fence_bounds(id, rect(20, 100, 300, 300), false, 300, true, false));
        assert_eq!(saved(&state), (100, 400, true, 300));
        assert!(!state.fence(id).unwrap().rolled_up);
    }

    /// A row as wide as its title that was let go at the right of the screen opens to the left; the
    /// open rect of a wide fence alone lies in the middle, where a row keeps its left edge. The
    /// side it was let go at stays while the fence keeps its place across (opened, sized up and
    /// down, saved again) and is picked anew once it moves.
    #[test]
    fn a_fence_keeps_the_side_it_was_let_go_at() {
        let mut state = test_state(); // work area 1920 x 1040
        let id = state.fences()[0].id;
        let anchor = |s: &AppState| s.fence(id).unwrap().geometry.anchor;
        let set = |s: &mut AppState, x: i32, h: i32, rolled: bool| {
            s.set_fence_bounds(id, rect(x, 100, 1500, h), rolled, h, false, false);
        };
        set(&mut state, 188, 300, true);
        assert_eq!(anchor(&state), Anchor::HCenterTop);
        state.hold_fence_at(id, HorizontalAnchor::Left);
        assert_eq!(anchor(&state), Anchor::HCenterTop);
        state.hold_fence_at(id, HorizontalAnchor::Right);
        assert_eq!(anchor(&state), Anchor::RightTop);
        set(&mut state, 188, 300, false);
        set(&mut state, 188, 420, false);
        set(&mut state, 188, 420, true);
        assert_eq!(anchor(&state), Anchor::RightTop);
        assert_eq!(
            state.fence_side(id, px_rect(&rect(188, 100, 1500, 36))),
            HorizontalAnchor::Right
        );
        set(&mut state, 230, 420, true);
        assert_eq!(anchor(&state), Anchor::HCenterTop);
    }

    /// A docked fence lies flush with its edge wherever its saved rect was: also at a place it
    /// had on these monitors before it was docked on others. Its width and height stay.
    #[test]
    fn a_docked_fence_lies_on_its_edge() {
        use pecofence_core::HorizontalAnchor;
        let mut state = test_state(); // work area 0..1920 x 0..1040
        let id = state.fences()[0].id;
        state.set_fence_bounds(id, rect(500, 100, 300, 200), false, 200, false, false);
        let at = |s: &AppState| {
            let r = s.fence_px_rect(s.fence(id).unwrap());
            (r.left, r.top, r.right, r.bottom)
        };
        state.set_dock(id, Some(HorizontalAnchor::Left));
        assert_eq!(at(&state), (0, 100, 300, 300));
        state.set_dock(id, Some(HorizontalAnchor::Right));
        assert_eq!(at(&state), (1620, 100, 1920, 300));
        // 向上展开 waits while the fence is docked, and the choice is kept.
        state.set_expand_upward(id, true);
        assert!(!state.fence(id).unwrap().opens_upward());
        state.set_dock(id, None);
        assert!(state.fence(id).unwrap().opens_upward());
        assert_eq!(at(&state), (500, 100, 800, 300));
    }

    /// The same monitor at 4K / 200 % and at 1080p / 100 %: each keeps its own spots.
    #[test]
    fn each_resolution_keeps_its_own_spots() {
        let id = "GSM7787#5&2C948443&0&UID24832";
        let mut state = state_on(vec![monitor(id, 0, 3840, 2064, 192)]);
        let at_4k = state.fences().to_vec();
        let first = at_4k[0].id;
        state.work_areas = vec![monitor(id, 0, 1920, 1032, 96)];
        state.ensure_layout();
        assert_eq!((state.layout, state.config.layouts.len()), (1, 2));
        assert_eq!(state.unplaced.len(), at_4k.len());
        state.set_fence_bounds(first, rect(20, 20, 300, 200), false, 200, false, false);

        state.work_areas = vec![monitor(id, 0, 3840, 2064, 192)];
        state.ensure_layout();
        assert_eq!(state.layout, 0);
        assert!(state.unplaced.is_empty());
        assert_eq!(state.fence(first).unwrap().geometry, at_4k[0].geometry);

        state.work_areas = vec![monitor(id, 0, 1920, 1032, 96)];
        state.ensure_layout();
        assert_eq!(state.layout, 1);
        let g = &state.fence(first).unwrap().geometry;
        assert_eq!((g.x, g.y), (20.0, 20.0));
    }

    #[test]
    fn a_monitor_on_another_port_keeps_its_layout() {
        let mut state = state_on(vec![monitor(
            "GSM7787#5&2C948443&0&UID24832",
            0,
            2560,
            1392,
            96,
        )]);
        let before = state.fences()[0].geometry.clone();
        let moved = "GSM7787#7&257C0199&0&UID16640";
        state.work_areas = vec![monitor(moved, 0, 2560, 1392, 96)];
        state.ensure_layout();
        assert_eq!((state.layout, state.config.layouts.len()), (0, 1));
        assert!(state.unplaced.is_empty());
        let after = &state.fences()[0].geometry;
        assert_eq!(after.monitor, moved);
        assert_eq!((after.x, after.y), (before.x, before.y));
        assert_eq!(state.config.layouts[0].fingerprint[0].device_path, moved);
    }

    #[test]
    fn gui_fence_creation_never_makes_the_config_unsavable() {
        // The GUI paths (marquee, menu, templates, tabs, portals) all go through new_fence.
        let mut state = test_state();
        let rect = RECT {
            left: 100,
            top: 100,
            right: 340,
            bottom: 300,
        };
        let mut created = 0;
        for i in 0..80 {
            if state.new_fence(&format!("F{i}"), rect).is_some() {
                created += 1;
            }
        }
        assert!(created > 0);
        assert!(state.fences().len() <= pecofence_core::config_store::MAX_FENCES);
        state
            .store
            .save(&state.config)
            .expect("config must stay savable");
    }

    #[test]
    fn many_desktop_items_never_make_the_config_unsavable() {
        let mut state = test_state();
        let inbox = state.inbox_id().unwrap();
        for i in 0..5200 {
            add_item(&mut state, inbox, &format!("file{i}"));
        }
        state
            .store
            .save(&state.config)
            .expect("config must stay savable");
        assert!(matches!(
            state.store.load(),
            pecofence_core::LoadOutcome::Primary(_)
        ));
    }

    /// 自由摆放 follows a new Windows desktop (自动排列图标 off, 将图标与网格对齐 on): a new
    /// configuration has it on, one saved before the option existed reads it as off.
    #[test]
    fn a_new_configuration_places_loose_icons_freely() {
        let state = test_state();
        let inbox = state.fence(state.inbox_id().unwrap()).unwrap();
        assert!(inbox.desktop_layout && inbox.free_placement);
        let mut saved = serde_json::to_value(inbox).unwrap();
        saved.as_object_mut().unwrap().remove("freePlacement");
        let read: pecofence_core::Fence = serde_json::from_value(saved).unwrap();
        assert!(read.desktop_layout && !read.free_placement);
    }

    /// 自由摆放: the window's cells are saved only while the cells it placed the icons from
    /// are still the saved ones, so a pass made before a drop cannot undo the drop; a new sort
    /// order lines the icons up again.
    #[test]
    fn free_cells_from_an_earlier_pass_do_not_undo_a_drop() {
        let mut state = test_state();
        let inbox = state.inbox_id().unwrap();
        state.set_free_placement(inbox, true);
        let (a, b) = (
            add_item(&mut state, inbox, "a"),
            add_item(&mut state, inbox, "b"),
        );
        // The window gave both new icons a cell.
        let none = std::collections::BTreeMap::new();
        assert!(state.place_desktop_cells(inbox, &none, &[(a, [0, 0]), (b, [0, 1])]));
        let placed = state.fence(inbox).unwrap().desktop_cells.clone();
        // A drop moves A, then a report of a pass from before the drop arrives.
        state.set_desktop_cells(inbox, &[(a, [5, 3])]);
        assert!(!state.place_desktop_cells(inbox, &placed, &[(a, [0, 2])]));
        let cells = &state.fence(inbox).unwrap().desktop_cells;
        assert_eq!(cells.get(&a), Some(&[5, 3]));
        assert_eq!(cells.get(&b), Some(&[0, 1]));
        // An item PecoFence no longer knows loses its cell.
        state.config.items.remove(&b);
        state.set_desktop_cells(inbox, &[]);
        assert!(!state.fence(inbox).unwrap().desktop_cells.contains_key(&b));
        assert_ne!(state.fence(inbox).unwrap().view.sort, SortMode::Size);
        state.set_sort(inbox, SortMode::Size);
        assert!(state.fence(inbox).unwrap().desktop_cells.is_empty());
        // The same order chosen again changes no order and clears nothing by itself; the
        // menu's rows ask for the line-up (GitHub #331).
        state.set_desktop_cells(inbox, &[(a, [7, 2])]);
        state.set_sort(inbox, SortMode::Size);
        assert_eq!(
            state.fence(inbox).unwrap().desktop_cells.get(&a),
            Some(&[7, 2])
        );
        assert!(state.line_up_free_cells(inbox));
        assert!(state.fence(inbox).unwrap().desktop_cells.is_empty());
        assert!(!state.line_up_free_cells(inbox));
        // Without 自由摆放 there is nothing to line up.
        state.set_desktop_cells(inbox, &[(a, [7, 2])]);
        state.set_free_placement(inbox, false);
        assert!(!state.line_up_free_cells(inbox));
        assert_eq!(
            state.fence(inbox).unwrap().desktop_cells.get(&a),
            Some(&[7, 2])
        );
    }

    fn add_item(state: &mut AppState, fence: FenceId, name: &str) -> ItemId {
        let item = Item {
            id: uuid::Uuid::new_v4(),
            key: ItemKey::from_path(&format!("C:/Users/Me/Desktop/{name}.txt")),
            origin: Origin::UserDesktop,
            display_name: name.to_string(),
            file_id: None,
            mtime: 1,
            is_folder: false,
            attrs: 0,
            icon_key: IconKey::ByExt(".txt".into()),
            orphaned_since: None,
            size: 0,
            open_count: 0,
            last_opened: None,
            path: None,
        };
        let id = item.id;
        state.catalog.insert(item.key.clone(), id);
        state.config.items.insert(id, item);
        state.config.assign(0, id, fence, AssignedBy::User);
        id
    }

    fn names(state: &AppState, fence: FenceId) -> Vec<String> {
        let f = state.fence(fence).unwrap();
        state
            .items_of(f)
            .iter()
            .map(|i| i.display_name.clone())
            .collect()
    }

    #[test]
    fn host_detach_through_app_state_keeps_content_and_can_restore() {
        let mut state = test_state();
        let (a, b, c) = (
            state.fences()[0].id,
            state.fences()[1].id,
            state.fences()[2].id,
        );
        add_item(&mut state, a, "first");
        add_item(&mut state, b, "second");
        add_item(&mut state, c, "third");
        state.attach_tab(b, a);
        state.attach_tab(c, a);
        let before = state.fences().to_vec();
        assert!(state.fence(a).unwrap().tab_host.is_none());
        state.dirty = false;
        let change = state
            .detach_tab(a)
            .expect("the host must be detachable too");
        assert!(state.dirty);
        assert_eq!(change.remaining_host, b);
        assert_eq!(state.host_of(a), a);
        assert_eq!(state.host_of(c), b);
        assert_eq!(state.active_tab_of(b), c);
        assert_eq!(names(&state, a), vec!["first"]);
        assert_eq!(names(&state, b), vec!["second"]);
        assert_eq!(names(&state, c), vec!["third"]);
        state.dirty = false;
        assert!(state.cancel_tab_detach(&change));
        assert!(state.dirty);
        assert_eq!(state.fences(), before.as_slice());
    }

    /// A window keeps the icons of its other tabs at each tab's own size on its DPI; the tab
    /// it shows reports its items itself, and orphaned records are not shown anywhere.
    #[test]
    fn tab_icons_cover_the_other_tabs_at_their_own_size() {
        let mut state = test_state();
        let (a, b, c) = (
            state.fences()[0].id,
            state.fences()[1].id,
            state.fences()[2].id,
        );
        let d = state
            .new_fence("Elsewhere", rect(600, 600, 300, 200))
            .unwrap();
        let keyed = |state: &mut AppState, fence, name: &str| {
            let id = add_item(state, fence, name);
            let key = IconKey::ByContent {
                path: format!("c:/pics/{name}.jpg"),
                mtime: 1,
            };
            state.config.items.get_mut(&id).unwrap().icon_key = key.clone();
            (id, key)
        };
        keyed(&mut state, a, "shown");
        let (_, big) = keyed(&mut state, b, "big");
        let (_, row) = keyed(&mut state, c, "row");
        let (gone, _) = keyed(&mut state, c, "gone");
        keyed(&mut state, d, "elsewhere");
        state.config.items.get_mut(&gone).unwrap().orphaned_since = Some(1);
        state.fence_mut(b).unwrap().view.icon_size = 96;
        state.fence_mut(c).unwrap().view.layout = pecofence_core::ViewLayout::Details;
        state.attach_tab(b, a);
        state.attach_tab(c, a);
        let mut got = state.tab_icons(a, a, 144);
        got.sort_by_key(|(_, px)| *px);
        assert_eq!(got, vec![(&row, 30), (&big, 144)]);
        // Showing another tab: the host's items join, at the host's own size.
        let got = state.tab_icons(a, b, 96);
        assert_eq!(got.len(), 2);
        assert!(got.iter().all(|(k, _)| *k != &big));
    }

    #[test]
    fn workspace_count_includes_portals_deduplicates_paths_and_excludes_orphans() {
        let mut state = test_state();
        let fence = state.fences()[0].id;
        let desktop = add_item(&mut state, fence, "desktop");
        let orphan = add_item(&mut state, fence, "gone");
        state.config.items.get_mut(&orphan).unwrap().orphaned_since = Some(1);
        let mut mirrored = state.config.items[&desktop].clone();
        mirrored.id = uuid::Uuid::new_v4();
        state.portal_items.insert(mirrored.id, mirrored.clone());
        let mut portal_only = mirrored;
        portal_only.id = uuid::Uuid::new_v4();
        portal_only.key = ItemKey::from_path("C:/Projects/portal-only.txt");
        let portal_id = portal_only.id;
        state.portal_items.insert(portal_id, portal_only);
        assert_eq!(state.workspace_item_count(), 2);
        state.portal_items.remove(&portal_id);
        assert_eq!(state.workspace_item_count(), 1);
    }

    #[test]
    fn portal_navigation_preserves_folder_case_from_folded_item_keys() {
        let root = std::env::temp_dir().join(format!("pecofence-portal-{}", uuid::Uuid::new_v4()));
        let nested = root.join("Nested Target").join("日本語 Folder");
        std::fs::create_dir_all(&nested).unwrap();
        let mut state = test_state();
        let fence = state.new_portal_fence(&root, RECT::default()).unwrap();
        let root_title = state.fence(fence).unwrap().title.clone();
        let folded = PathBuf::from(nested.to_string_lossy().to_lowercase());
        assert!(state.portal_enter(fence, &folded));
        assert_eq!(
            state.display_title(state.fence(fence).unwrap()),
            "日本語 Folder"
        );
        assert!(state.portal_up(fence));
        assert_eq!(
            state.display_title(state.fence(fence).unwrap()),
            "Nested Target"
        );
        assert!(state.portal_up(fence));
        assert_eq!(state.display_title(state.fence(fence).unwrap()), root_title);
        assert!(!state.portal_up(fence));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn regular_fence_shows_an_opened_folder_and_gets_its_icons_back() {
        let root = std::env::temp_dir().join(format!("pecofence-browse-{}", uuid::Uuid::new_v4()));
        let nested = root.join("Nested");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(root.join("a.txt"), b"").unwrap();
        let mut state = test_state();
        let fence = state.fences()[0].id;
        let own = add_item(&mut state, fence, "own");
        let shown = |state: &AppState| -> Vec<ItemId> {
            let f = state.fence(fence).unwrap();
            state.items_of(f).iter().map(|it| it.id).collect()
        };
        assert!(!state.can_go_up(fence));
        assert_eq!(shown(&state), [own]);

        assert!(state.open_folder(fence, &root));
        assert_eq!(state.portal_path(fence).as_deref(), Some(root.as_path()));
        assert!(state.can_go_up(fence));
        assert!(!state.portal_navigated(fence));
        assert_eq!(shown(&state).len(), 2);
        assert!(!shown(&state).contains(&own));
        assert_eq!(state.own_item_count(state.fence(fence).unwrap()), 1);
        // The CLI still sees the fence's own icons.
        let held: Vec<ItemId> = state
            .held_items_of(state.fence(fence).unwrap())
            .iter()
            .map(|it| it.id)
            .collect();
        assert_eq!(held, [own]);

        state.set_opened_by(fence, own);
        assert!(state.portal_enter(fence, &nested));
        assert!(state.portal_navigated(fence));
        // Up selects the subfolder just left, then the icon that opened the folder.
        assert_eq!(
            state.up_selection(fence),
            Some(portal_item_id(&nested.to_string_lossy()))
        );
        assert!(state.portal_up(fence));
        assert_eq!(state.portal_path(fence).as_deref(), Some(root.as_path()));
        assert_eq!(state.up_selection(fence), Some(own));
        // At the opened folder, up leaves it: the fence's own icons are back.
        assert!(state.portal_up(fence));
        assert!(!state.can_go_up(fence));
        assert!(state.portal_path(fence).is_none());
        assert_eq!(shown(&state), [own]);
        assert!(!state.portal_up(fence));
        std::fs::remove_dir_all(root).unwrap();
    }

    /// 允许栅栏重叠: how the windows lie is noted and read only while the switch is on. A
    /// fence without a place (a new one) lies above the placed ones; noting the same order
    /// again changes nothing, so a press on the top fence costs no save.
    #[test]
    fn the_window_order_is_noted_and_read_only_with_allow_overlap() {
        let mut state = test_state();
        let mut make = |title: &str| state.new_fence(title, RECT::default()).unwrap();
        let (a, b, c) = (make("A"), make("B"), make("C"));
        let places = |s: &AppState| [a, b, c].map(|id| s.fence(id).unwrap().z);
        let own = |s: &AppState| -> Vec<FenceId> {
            let order = s.window_order().unwrap();
            order
                .into_iter()
                .filter(|id| [a, b, c].contains(id))
                .collect()
        };
        // Off: nothing is written and no order is given.
        assert!(!state.note_window_order(&[c, a, b]));
        assert_eq!(places(&state), [None, None, None]);
        assert_eq!(state.window_order(), None);
        state.config.settings.snapping.allow_overlap = true;
        // Nothing noted yet: the order of the list.
        assert_eq!(own(&state), [a, b, c]);
        // C lowest, then A; B is not named (its window is new): above them.
        assert!(state.note_window_order(&[c, a]));
        assert_eq!(places(&state), [Some(2), None, Some(1)]);
        assert_eq!(own(&state), [c, a, b]);
        assert!(!state.note_window_order(&[c, a]));
        assert!(state.note_window_order(&[a, b, c]));
        assert_eq!(own(&state), [a, b, c]);
    }

    #[test]
    fn a_folder_opened_in_a_manual_fence_defaults_to_name_and_can_be_reordered() {
        let root = std::env::temp_dir().join(format!("pecofence-browse-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        for name in ["file10.txt", "b.txt", "file2.txt"] {
            std::fs::write(root.join(name), b"").unwrap();
        }
        let mut state = test_state();
        let fence = state.fences()[0].id;
        add_item(&mut state, fence, "own");
        let shown = |state: &AppState| -> Vec<String> {
            let f = state.fence(fence).unwrap();
            (state.items_of(f).iter())
                .map(|it| it.display_name.trim_end_matches(".txt").to_string())
                .collect()
        };
        let f = state.fence(fence).unwrap();
        assert_eq!(f.view.sort, SortMode::Manual);
        assert_eq!(state.shown_sort(f), SortMode::Manual);
        assert!(state.keeps_manual_order(f));

        assert!(state.open_folder(fence, &root));
        let f = state.fence(fence).unwrap();
        assert_eq!(state.shown_sort(f), SortMode::Name);
        assert!(state.keeps_manual_order(f));
        assert_eq!(shown(&state), ["b", "file2", "file10"]);
        state.set_sort(fence, SortMode::Manual);
        let file10 = state.items_of(state.fence(fence).unwrap())[2].id;
        assert!(state.reorder_items(fence, &[file10], 0));
        assert_eq!(shown(&state), ["file10", "b", "file2"]);

        std::fs::write(root.join("a.txt"), b"").unwrap();
        assert!(state.refresh_portal(fence));
        assert_eq!(shown(&state), ["file10", "b", "file2", "a"]);
        assert!(state.portal_up(fence));
        assert_eq!(shown(&state), ["own"]);
        assert!(state.open_folder(fence, &root));
        assert_eq!(shown(&state), ["file10", "b", "file2", "a"]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn manual_folder_order_is_saved_while_the_folder_is_still_open() {
        let root = std::env::temp_dir().join(format!("pecofence-browse-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        for name in ["a.txt", "b.txt"] {
            std::fs::write(root.join(name), b"").unwrap();
        }
        let mut state = test_state();
        let fence = state.fences()[0].id;
        assert!(state.open_folder(fence, &root));
        state.set_sort(fence, SortMode::Manual);
        // Undo of the first drag needs the default positions too, in case a file is renamed.
        assert_eq!(state.portal_order(fence).unwrap().1, ["a.txt", "b.txt"]);
        let b = state.items_of(state.fence(fence).unwrap())[1].id;
        assert!(state.reorder_items(fence, &[b], 0));
        assert!(state.save_and_wait("manual folder order regression"));

        let mut restarted = test_state();
        restarted.config =
            serde_json::from_slice(&std::fs::read(state.config_path()).unwrap()).unwrap();
        restarted.show_own_views();
        assert!(restarted.open_folder(fence, &root));
        let f = restarted.fence(fence).unwrap();
        assert_eq!(restarted.shown_sort(f), SortMode::Manual);
        assert_eq!(restarted.items_of(f)[0].id, b);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A folder's first 手动 starts from the order on screen: chosen in a folder shown by
    /// size, the files stay where they are and a new file comes after them. Chosen in a folder
    /// shown by name it writes no list. Another order and 手动 again: the list is still there.
    #[test]
    fn the_first_manual_order_of_a_folder_is_the_order_on_screen() {
        let root = std::env::temp_dir().join(format!("pecofence-browse-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        for (name, size) in [("a.txt", 1), ("b.txt", 300), ("c.txt", 20)] {
            std::fs::write(root.join(name), vec![0u8; size]).unwrap();
        }
        let mut state = test_state();
        let fence = state.fences()[0].id;
        assert!(state.open_folder(fence, &root));
        let shown = |state: &AppState| -> Vec<String> {
            let f = state.fence(fence).unwrap();
            (state.items_of(f).iter())
                .map(|it| it.display_name.trim_end_matches(".txt").to_string())
                .collect()
        };
        state.set_sort(fence, SortMode::Manual);
        assert_eq!(shown(&state), ["a", "b", "c"]);
        assert!(state.fence(fence).unwrap().folder_orders.is_empty());
        state.set_sort(fence, SortMode::Size);
        assert_eq!(shown(&state), ["b", "c", "a"]);
        state.set_sort(fence, SortMode::Manual);
        assert_eq!(shown(&state), ["b", "c", "a"]);
        std::fs::write(root.join("0.txt"), b"").unwrap();
        assert!(state.refresh_portal(fence));
        assert_eq!(shown(&state), ["b", "c", "a", "0"]);
        state.set_sort(fence, SortMode::Name);
        assert_eq!(shown(&state), ["0", "a", "b", "c"]);
        state.set_sort(fence, SortMode::Manual);
        assert_eq!(shown(&state), ["b", "c", "a", "0"]);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A file that goes and comes back under its name stands where it stood (a save that
    /// deletes the document and writes it again, a share that was away). A drag while it is
    /// gone writes the list anew without its name: it then comes back after the others.
    #[test]
    fn a_file_that_goes_and_comes_back_keeps_its_place() {
        let root = std::env::temp_dir().join(format!("pecofence-browse-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        for name in ["a.txt", "b.txt", "c.txt"] {
            std::fs::write(root.join(name), b"").unwrap();
        }
        let mut state = test_state();
        let fence = state.new_portal_fence(&root, RECT::default()).unwrap();
        let shown = |state: &AppState| -> Vec<String> {
            let f = state.fence(fence).unwrap();
            (state.items_of(f).iter())
                .map(|it| it.display_name.trim_end_matches(".txt").to_string())
                .collect()
        };
        state.set_sort(fence, SortMode::Manual);
        let c = portal_item_id(&root.join("c.txt").to_string_lossy());
        assert!(state.reorder_items(fence, &[c], 0));
        assert_eq!(shown(&state), ["c", "a", "b"]);
        std::fs::remove_file(root.join("c.txt")).unwrap();
        assert!(state.refresh_portal(fence));
        assert_eq!(shown(&state), ["a", "b"]);
        std::fs::write(root.join("c.txt"), b"again").unwrap();
        assert!(state.refresh_portal(fence));
        assert_eq!(shown(&state), ["c", "a", "b"]);
        std::fs::remove_file(root.join("c.txt")).unwrap();
        assert!(state.refresh_portal(fence));
        let b = portal_item_id(&root.join("b.txt").to_string_lossy());
        assert!(state.reorder_items(fence, &[b], 0));
        std::fs::write(root.join("c.txt"), b"again").unwrap();
        assert!(state.refresh_portal(fence));
        assert_eq!(shown(&state), ["b", "a", "c"]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn folder_order_regression_filtered_reorder_leaves_hidden_slots_alone() {
        let mut state = test_state();
        let fence = state.fences()[0].id;
        let a = add_item(&mut state, fence, "a");
        add_item(&mut state, fence, "ax");
        let b = add_item(&mut state, fence, "b");
        let visible = |item: &Item| item.display_name != "ax";
        assert_eq!(names(&state, fence), ["a", "ax", "b"]);
        assert!(!state.reorder_visible_items(fence, &[a], 1, visible));
        assert_eq!(names(&state, fence), ["a", "ax", "b"]);
        assert!(state.reorder_visible_items(fence, &[b], 0, visible));
        assert_eq!(names(&state, fence), ["b", "ax", "a"]);
    }

    #[test]
    fn folder_order_regression_safe_save_keeps_the_documents_rank() {
        let root = Path::new(r"C:\Documents");
        let mut state = test_state();
        let fence = state.fences()[0].id;
        let key = folder_key(root);
        let order = vec!["plan.dwg".into(), "sav.tmp".into(), "other.dwg".into()];
        state.set_portal_order(fence, key.clone(), order.clone());
        assert!(
            FolderRename::new(&root.join("plan.dwg"), &root.join("plan.bak"), true, false)
                .is_none()
        );
        let doc = root.join("plan.dwg");
        let replace = FolderRename::new(&root.join("sav.tmp"), &doc, true, false).unwrap();
        assert!(!state.rename_portal_item(&replace, &mut Vec::new()));
        assert_eq!(state.fence(fence).unwrap().folder_orders[&key], order);
        let backup = root.join("plan.bak");
        let explicit = FolderRename::new(&doc, &backup, false, false).unwrap();
        assert!(state.rename_portal_item(&explicit, &mut Vec::new()));
        assert_eq!(
            state.fence(fence).unwrap().folder_orders[&key][0],
            "plan.bak"
        );
    }

    #[test]
    fn folder_order_regression_subfolder_rename_keeps_views_and_orders() {
        let root = std::env::temp_dir().join(format!("pecofence-browse-{}", uuid::Uuid::new_v4()));
        let old = root.join("Old");
        let new = root.join("New");
        let deep = old.join("Deep");
        let sibling = root.join("Older");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::create_dir_all(&sibling).unwrap();
        for dir in [&old, &deep] {
            for name in ["a.txt", "b.txt"] {
                std::fs::write(dir.join(name), b"").unwrap();
            }
        }
        let mut state = test_state();
        let fence = state.new_portal_fence(&root, RECT::default()).unwrap();
        for dir in [&sibling, &old, &deep] {
            assert!(state.portal_enter(fence, dir));
            state.set_sort(fence, SortMode::Manual);
            let b = portal_item_id(&dir.join("b.txt").to_string_lossy());
            if dir != &sibling {
                assert!(state.reorder_items(fence, &[b], 0));
            }
        }
        std::fs::rename(&old, &new).unwrap();
        let rename = FolderRename::new(&old, &new, true, true).unwrap();
        let mut refresh = Vec::new();
        assert!(state.rename_portal_item(&rename, &mut refresh));
        assert_eq!(refresh, [new.join("Deep")]);
        assert!(state.portal_home(fence));
        for dir in [&new, &new.join("Deep")] {
            assert!(state.portal_enter(fence, dir));
            let f = state.fence(fence).unwrap();
            assert_eq!(state.shown_sort(f), SortMode::Manual);
            assert_eq!(
                state.items_of(f)[0].id,
                portal_item_id(&dir.join("b.txt").to_string_lossy())
            );
        }
        assert!(state.portal_enter(fence, &sibling));
        assert_eq!(state.fence(fence).unwrap().view.sort, SortMode::Manual);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// While the 桌面 fence shows a folder opened in it, 「移出栅栏（放回“桌面”）」, a drop on the
    /// bare desktop, a pending route and `item move` only change membership: the desktop file
    /// is never moved into that folder, and the icon is back in view after going up.
    #[test]
    fn moving_icons_to_a_fence_showing_a_folder_only_changes_membership() {
        let root = std::env::temp_dir().join(format!("pecofence-browse-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let mut state = test_state();
        let inbox = state.inbox_id().unwrap();
        let other = state.fences().iter().find(|f| f.id != inbox).unwrap().id;
        let docs = add_item(&mut state, other, "Docs");
        assert!(state.open_folder(inbox, &root));
        assert!(state.portal_path(inbox).is_some());
        assert!(state.move_target_folder(inbox).is_none());

        assert_eq!(state.move_items(&[docs], inbox), 1);
        assert!(state.fence(inbox).unwrap().contains_item(docs));
        assert!(!state.fence(other).unwrap().contains_item(docs));
        assert!(state.portal_up(inbox));
        let f = state.fence(inbox).unwrap();
        assert!(state.items_of(f).iter().any(|it| it.id == docs));

        // A folder portal is a folder: moving into it is a file move, not a membership change.
        let portal = state.new_portal_fence(&root, RECT::default()).unwrap();
        assert_eq!(state.move_target_folder(portal), state.portal_path(portal));
        assert_eq!(state.move_items(&[docs], portal), 0);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A smart fence shows a search and a tool fence its tool: an icon moved there would show
    /// in no fence, so the move is refused and the icon stays where it was.
    #[test]
    fn nothing_moves_into_a_smart_or_tool_fence() {
        let mut state = test_state();
        let inbox = state.inbox_id().unwrap();
        let docs = add_item(&mut state, inbox, "Docs");
        let spec = pecofence_core::smart::SmartSpec {
            everything: Some("x".into()),
            limit: 10,
            ..Default::default()
        };
        let smart = state
            .new_smart_fence("Smart", RECT::default(), spec)
            .unwrap();
        let note = state
            .new_tool_fence("Note", RECT::default(), FenceTool::Note)
            .unwrap();
        assert!(state.move_target_folder(smart).is_none());
        assert_eq!(state.move_items(&[docs], smart), 0);
        assert_eq!(state.move_items(&[docs], note), 0);
        assert!(state.fence(inbox).unwrap().contains_item(docs));
        assert!(!state.fence(smart).unwrap().contains_item(docs));
        assert!(state.routable_fence(smart).is_none());
    }

    #[test]
    fn an_opened_folder_replaces_the_one_before_and_portals_keep_to_their_own() {
        let base = std::env::temp_dir().join(format!("pecofence-browse-{}", uuid::Uuid::new_v4()));
        let root = base.join("Portal");
        let sub = root.join("Sub");
        let outside = base.join("Outside");
        let other = base.join("Other");
        for dir in [&sub, &outside, &other] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let mut state = test_state();
        let fence = state.fences()[0].id;
        assert!(state.open_folder(fence, &outside));
        // A folder opened from there replaces it; up goes straight back to the fence's icons.
        assert!(state.open_folder(fence, &other));
        assert_eq!(state.portal_path(fence).as_deref(), Some(other.as_path()));
        assert_eq!(state.display_title(state.fence(fence).unwrap()), "Other");
        assert!(!state.portal_home(fence));
        assert!(state.portal_up(fence));
        assert!(state.portal_path(fence).is_none());
        assert!(!state.open_folder(fence, &base.join("missing")));
        assert!(!state.can_go_up(fence));

        // A folder portal shows its own folder and its subfolders only.
        let portal = state.new_portal_fence(&root, RECT::default()).unwrap();
        assert!(state.portal_enter(portal, &sub));
        assert!(!state.portal_enter(portal, &outside));
        assert!(!state.open_folder(portal, &outside));
        assert_eq!(state.portal_path(portal).as_deref(), Some(sub.as_path()));
        assert!(state.portal_home(portal));
        assert_eq!(state.portal_path(portal).as_deref(), Some(root.as_path()));
        assert!(!state.can_go_up(portal));
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn portal_reports_a_missing_folder_and_recovers() {
        let root = std::env::temp_dir().join(format!("pecofence-portal-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let mut state = test_state();
        let fence = state.new_portal_fence(&root, RECT::default()).unwrap();
        assert!(!state.portal_missing(fence));
        // Nothing to list before or after: only the missing flag can make this a change.
        std::fs::remove_dir(&root).unwrap();
        assert!(state.refresh_portal(fence));
        assert!(state.portal_missing(fence));
        std::fs::create_dir_all(&root).unwrap();
        assert!(state.refresh_portal(fence));
        assert!(!state.portal_missing(fence));
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A folder on a share is not asked for by the calls the UI thread makes: its fence waits
    /// for a listing made elsewhere and takes the names that come with it.
    #[test]
    fn a_fence_on_a_share_waits_for_its_listing() {
        // No server of this name: a call that asked it would take seconds to fail.
        let root = PathBuf::from(r"\\pecofence-test-no-server\share\folder");
        let mut state = test_state();
        let started = std::time::Instant::now();
        let fence = state.new_portal_fence(&root, RECT::default()).unwrap();
        assert!(state.portal_enter(fence, &root.join("sub")));
        assert!(state.portal_up(fence));
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        assert!(state.portal_waiting_since(fence).is_some());
        assert!(!state.portal_missing(fence));
        let entry = |name: &str| DesktopEntry {
            path: root.join(name),
            file_name: name.to_string(),
            origin: EntryOrigin::UserDesktop,
            is_folder: false,
            attributes: 0x20,
            mtime: 0,
            size: 1,
            created: 0,
        };
        let entries = vec![entry("a.txt"), entry("b.txt")];
        let names = HashMap::from([("a.txt".to_string(), "Alpha".to_string())]);
        assert!(state.set_portal_listing(fence, &root, entries, false, Some(names), started));
        assert!(state.portal_waiting_since(fence).is_none());
        let shown: Vec<&str> = (state.items_of(state.fence(fence).unwrap()).iter())
            .map(|it| it.display_name.as_str())
            .collect();
        assert_eq!(shown, ["Alpha", "b"]);
    }

    #[test]
    fn reorder_items_places_before_display_index() {
        let mut state = test_state();
        let fence = state.fences()[0].id;
        assert_eq!(state.fence(fence).unwrap().view.sort, SortMode::Manual);
        let a = add_item(&mut state, fence, "a");
        let b = add_item(&mut state, fence, "b");
        let c = add_item(&mut state, fence, "c");
        assert_eq!(names(&state, fence), ["a", "b", "c"]);
        // c before a.
        assert!(state.reorder_items(fence, &[c], 0));
        assert_eq!(names(&state, fence), ["c", "a", "b"]);
        // a,b to the end: already there -> no change.
        assert!(!state.reorder_items(fence, &[a, b], 3));
        assert_eq!(names(&state, fence), ["c", "a", "b"]);
        // Dropping onto its own slot (index right after itself) is a no-op.
        assert!(!state.reorder_items(fence, &[c], 1));
        // b before c.
        assert!(state.reorder_items(fence, &[b], 0));
        assert_eq!(names(&state, fence), ["b", "c", "a"]);
        // Reversed view: display order is reversed, drop index is a display index.
        state.set_reverse(fence, true);
        assert_eq!(names(&state, fence), ["a", "c", "b"]);
        assert!(state.reorder_items(fence, &[b], 0));
        assert_eq!(names(&state, fence), ["b", "a", "c"]);
        // A sorted fence refuses.
        state.set_sort(fence, SortMode::Name);
        assert!(!state.reorder_items(fence, &[a], 0));
    }

    /// Icons of another fence dropped between the icons of a 手动 fence: moved, then placed
    /// before the display index they were let go at (counted before they arrived), in the
    /// order they had; the icons that were there keep their order.
    #[test]
    fn icons_moved_from_another_fence_land_at_the_drop_index() {
        let mut state = test_state();
        let (from, to) = (state.fences()[0].id, state.fences()[1].id);
        assert_eq!(state.fence(to).unwrap().view.sort, SortMode::Manual);
        let a1 = add_item(&mut state, from, "a1");
        let a2 = add_item(&mut state, from, "a2");
        add_item(&mut state, to, "b1");
        add_item(&mut state, to, "b2");
        add_item(&mut state, to, "b3");
        // Without an index they go after the others.
        assert_eq!(state.move_items(&[a1], to), 1);
        assert_eq!(names(&state, to), ["b1", "b2", "b3", "a1"]);
        // Between b1 and b2.
        assert!(state.reorder_items(to, &[a1], 1));
        assert_eq!(names(&state, to), ["b1", "a1", "b2", "b3"]);
        // Two at once, let go before the first icon.
        assert_eq!(state.move_items(&[a1], from), 1);
        assert_eq!(state.move_items(&[a1, a2], to), 2);
        assert!(state.reorder_items(to, &[a1, a2], 0));
        assert_eq!(names(&state, to), ["a1", "a2", "b1", "b2", "b3"]);
        assert!(names(&state, from).is_empty());
    }

    /// Ctrl+Z of a reorder: the places noted before it come back; an icon that left the fence
    /// since is skipped and one that came since stays after the others.
    #[test]
    fn manual_places_put_a_reorder_back() {
        let mut state = test_state();
        let (fence, other) = (state.fences()[0].id, state.fences()[1].id);
        let a = add_item(&mut state, fence, "a");
        add_item(&mut state, fence, "b");
        let c = add_item(&mut state, fence, "c");
        let before = state.manual_places(fence);
        assert!(state.reorder_items(fence, &[c], 0));
        assert_eq!(names(&state, fence), ["c", "a", "b"]);
        assert!(state.restore_manual_places(fence, &before));
        assert_eq!(names(&state, fence), ["a", "b", "c"]);
        // Nothing to put back the second time.
        assert!(!state.restore_manual_places(fence, &before));
        // Reordered, then one icon moved away and a new one arrived.
        assert!(state.reorder_items(fence, &[c], 0));
        assert_eq!(state.move_items(&[a], other), 1);
        add_item(&mut state, fence, "d");
        assert!(state.restore_manual_places(fence, &before));
        assert_eq!(names(&state, fence), ["b", "c", "d"]);
    }

    /// 手动 order (feedback #125): a file that appears while its fence shows icons goes after
    /// them, whatever its name, as on the Windows desktop; the icons shown keep their places.
    /// The first pass into an empty fence (the first run) lists them by name.
    #[test]
    fn new_desktop_files_go_after_the_shown_ones_in_manual_order() {
        let mut state = test_state();
        let mut desk = vec![
            desktop_entry("b.txt"),
            desktop_entry("d.txt"),
            desktop_entry("a.txt"),
        ];
        state.sync_desktop(&desk);
        let a = state
            .item_by_path(Path::new("C:/Users/Me/Desktop/a.txt"))
            .unwrap();
        let fence = state.config.fence_of_item(0, a).unwrap();
        assert_eq!(state.fence(fence).unwrap().view.sort, SortMode::Manual);
        assert_eq!(names(&state, fence), ["a", "b", "d"]);
        desk.push(desktop_entry("c.txt"));
        state.sync_desktop(&desk);
        assert_eq!(names(&state, fence), ["a", "b", "d", "c"]);
        desk.push(desktop_entry("0.txt"));
        desk.push(desktop_entry("e.txt"));
        state.sync_desktop(&desk);
        assert_eq!(names(&state, fence), ["a", "b", "d", "c", "0", "e"]);
        // Sorted by name they follow the names; back to 手动, the order written down returns.
        state.set_sort(fence, SortMode::Name);
        assert_eq!(names(&state, fence), ["0", "a", "b", "c", "d", "e"]);
        state.set_sort(fence, SortMode::Manual);
        assert_eq!(names(&state, fence), ["a", "b", "d", "c", "0", "e"]);
        // Moved in from another fence, an icon goes last too.
        let other = state.fences().iter().find(|f| f.id != fence).unwrap().id;
        let moved = add_item(&mut state, other, "1");
        assert_eq!(state.move_items(&[moved], fence), 1);
        assert_eq!(names(&state, fence), ["a", "b", "d", "c", "0", "e", "1"]);
    }

    #[test]
    fn a_file_in_the_root_of_a_share_is_in_the_folder_a_fence_shows() {
        let shown = Path::new(r"\\Server\Scans");
        let in_root = Path::new(r"\\server\scans\page 1.pdf").parent().unwrap();
        assert_ne!(in_root, shown);
        assert_eq!(folder_key(in_root), folder_key(shown));
        let sub = Path::new(r"\\server\scans\2026\page 1.pdf")
            .parent()
            .unwrap();
        assert_eq!(
            folder_key(sub),
            folder_key(Path::new(r"\\server\scans\2026"))
        );
        assert_ne!(folder_key(sub), folder_key(shown));
        assert_eq!(
            folder_key(Path::new(r"C:\")),
            folder_key(Path::new(r"c:\x.txt").parent().unwrap())
        );
    }

    #[test]
    fn a_name_that_ends_in_dots_or_a_space_is_shown_whole() {
        assert_eq!(plain_file_name("notes...", false), "notes...");
        assert_eq!(plain_file_name("notes.", false), "notes.");
        assert_eq!(plain_file_name("notes ", false), "notes ");
        assert_eq!(plain_file_name("notes.txt", false), "notes");
        assert_eq!(plain_file_name("pack.tar.gz", false), "pack.tar");
        assert_eq!(plain_file_name(".hidden", false), ".hidden");
        assert_eq!(plain_file_name("dir.v2", true), "dir.v2");
    }

    #[test]
    fn folders_first_keeps_folders_on_top_when_sorted() {
        let mut state = test_state();
        let fence = state.fences()[0].id;
        add_item(&mut state, fence, "apple");
        let zoo = add_item(&mut state, fence, "zoo");
        add_item(&mut state, fence, "mango");
        let docs = add_item(&mut state, fence, "docs");
        let bin = add_item(&mut state, fence, "Recycle Bin");
        for id in [zoo, docs] {
            state.config.items.get_mut(&id).unwrap().is_folder = true;
        }
        state.config.items.get_mut(&bin).unwrap().key =
            ItemKey::Path("::{645ff040-5081-101b-9f08-00aa002f954e}".into());
        state.set_sort(fence, SortMode::Name);
        assert_eq!(
            names(&state, fence),
            ["Recycle Bin", "apple", "docs", "mango", "zoo"]
        );
        state.set_folders_first(fence, true);
        assert_eq!(
            names(&state, fence),
            ["Recycle Bin", "docs", "zoo", "apple", "mango"]
        );
        state.set_reverse(fence, true);
        assert_eq!(
            names(&state, fence),
            ["Recycle Bin", "zoo", "docs", "mango", "apple"]
        );
        // Type already puts folders first; reversed, the flag keeps them there.
        state.set_sort(fence, SortMode::Type);
        assert_eq!(
            names(&state, fence),
            ["Recycle Bin", "zoo", "docs", "mango", "apple"]
        );
    }

    #[test]
    fn folders_first_turns_manual_order_and_date_groups_off() {
        let mut state = test_state();
        let fence = state.fences()[0].id;
        let view = |state: &AppState| state.fence(fence).unwrap().view.clone();
        state.set_folders_first(fence, true);
        assert_eq!(view(&state).sort, SortMode::Name);
        state.set_sort(fence, SortMode::Manual);
        assert!(!view(&state).folders_first);
        state.set_group_by_date(fence, true);
        state.set_folders_first(fence, true);
        assert!(!view(&state).group_by_date);
        state.set_group_by_date(fence, true);
        assert!(!view(&state).folders_first);
    }

    fn desktop_entry(name: &str) -> DesktopEntry {
        DesktopEntry {
            path: PathBuf::from(format!("C:/Users/Me/Desktop/{name}")),
            file_name: name.to_string(),
            origin: EntryOrigin::UserDesktop,
            is_folder: false,
            attributes: 0,
            mtime: 1,
            size: 0,
            created: 1,
        }
    }

    /// Feedback #25: `ABC.zip` was opened and listed as `abc.zip`.
    #[test]
    fn items_keep_the_on_disk_spelling_and_match_any_case() {
        let mut state = test_state();
        let fence = state.fences()[0].id;
        // An item saved by an older version has only the folded key, until the sync.
        let old = add_item(&mut state, fence, "readme");
        assert_eq!(
            state.item(old).unwrap().path(),
            Some(r"c:\users\me\desktop\readme.txt")
        );
        state.sync_desktop(&[desktop_entry("README.txt"), desktop_entry("ABC.zip")]);
        assert_eq!(
            state.item(old).unwrap().path(),
            Some("C:/Users/Me/Desktop/README.txt")
        );
        let id = state
            .item_by_path(Path::new(r"c:\users\me\desktop\abc.ZIP"))
            .unwrap();
        assert_eq!(
            state.item(id).unwrap().path(),
            Some("C:/Users/Me/Desktop/ABC.zip")
        );
        // A case-only rename keeps the item and hands out the new spelling.
        let report = state.sync_desktop(&[desktop_entry("README.txt"), desktop_entry("Abc.zip")]);
        assert_eq!((report.added, report.removed, report.updated), (0, 0, 1));
        assert_eq!(
            state.item(id).unwrap().path(),
            Some("C:/Users/Me/Desktop/Abc.zip")
        );
        assert!(state.rename_item(
            Path::new("C:/Users/Me/Desktop/Abc.zip"),
            Path::new("C:/Users/Me/Desktop/aBC.zip")
        ));
        assert_eq!(
            state.item(id).unwrap().path(),
            Some("C:/Users/Me/Desktop/aBC.zip")
        );
    }

    #[test]
    fn safe_save_keeps_the_document_in_its_fence() {
        let desk = |name: &str| PathBuf::from(format!("C:/Users/Me/Desktop/{name}"));
        let mut state = test_state();
        let (inbox, work) = (state.inbox_id().unwrap(), state.fences()[1].id);
        let doc = add_item(&mut state, work, "report");
        // Word: the document goes to ~WRL0001.tmp, the new copy ~WRD0000.tmp takes its name.
        state.rename_item(&desk("report.txt"), &desk("~WRL0001.tmp"));
        state.rename_item(&desk("~WRD0000.tmp"), &desk("report.txt"));
        state.sync_desktop(&[desktop_entry("report.txt")]);
        assert_eq!(state.item_id_for_path(&desk("report.txt")), Some(doc));
        assert_eq!(state.config.fence_of_item(0, doc), Some(work));
        // Excel: a catalogued temporary copy without an extension is renamed over the document.
        let copy = add_item(&mut state, inbox, "6A1B2C3D");
        state.rename_item(&desk("report.txt"), &desk("A1B2C3D4.tmp"));
        state.rename_item(&desk("6A1B2C3D.txt"), &desk("report.txt"));
        state.sync_desktop(&[desktop_entry("report.txt")]);
        assert_eq!(state.item_id_for_path(&desk("report.txt")), Some(doc));
        assert_eq!(state.config.fence_of_item(0, doc), Some(work));
        assert!(state.config.items[&copy].orphaned_since.is_some());
        // The renames in two batches, with a sync between them and the copy catalogued.
        let copy = add_item(&mut state, inbox, "~WRD0001");
        state.rename_item(&desk("report.txt"), &desk("~WRL0002.tmp"));
        state.sync_desktop(&[desktop_entry("~WRD0001.txt")]);
        state.rename_item(&desk("~WRD0001.txt"), &desk("report.txt"));
        state.sync_desktop(&[desktop_entry("report.txt")]);
        assert_eq!(state.item_id_for_path(&desk("report.txt")), Some(doc));
        assert_eq!(state.config.fence_of_item(0, doc), Some(work));
        assert!(state.config.items[&copy].orphaned_since.is_some());
        // A sync that catches the fresh copy mid-save puts it in no fence. Once the file has
        // lasted a minute, the next sync (nothing else changed) puts it in a fence and reports
        // that, so housekeeping refreshes the windows.
        let mut fresh = desktop_entry("~WRD0002.tmp");
        fresh.created = pecofence_core::now_unix();
        state.sync_desktop(&[desktop_entry("report.txt"), fresh.clone()]);
        let tmp = state.item_id_for_path(&desk("~WRD0002.tmp")).unwrap();
        assert!(state.fences().iter().all(|f| !f.contains_item(tmp)));
        fresh.created -= pecofence_core::rules::TMP_SETTLE_SECS as i64;
        let report = state.sync_desktop(&[desktop_entry("report.txt"), fresh]);
        assert!(report.changed(), "a routed .tmp must show up in the report");
        assert_eq!(state.config.fence_of_item(0, tmp), Some(inbox));
        // A .tmp that has been around for a while, or a .bak, shows like any other file.
        state.sync_desktop(&[
            desktop_entry("report.txt"),
            desktop_entry("leftover.tmp"),
            desktop_entry("notes.bak"),
        ]);
        for name in ["leftover.tmp", "notes.bak"] {
            let id = state.item_id_for_path(&desk(name)).unwrap();
            assert!(
                state.config.fence_of_item(0, id).is_some(),
                "{name} shows nowhere"
            );
        }
        // AutoCAD: the drawing is renamed to .bak and the new copy (catalogued by a sync while
        // it was written) is renamed over its name. The drawing keeps its record and fence; the
        // .bak is a file like any other.
        let mut sav = desktop_entry("sav1.tmp");
        sav.created = pecofence_core::now_unix();
        state.sync_desktop(&[desktop_entry("report.txt"), sav]);
        assert!(!state.rename_item(&desk("report.txt"), &desk("report.bak")));
        assert!(!state.rename_item(&desk("sav1.tmp"), &desk("report.txt")));
        state.sync_desktop(&[desktop_entry("report.txt"), desktop_entry("report.bak")]);
        assert_eq!(state.item_id_for_path(&desk("report.txt")), Some(doc));
        assert_eq!(state.config.fence_of_item(0, doc), Some(work));
        let bak = state.item_id_for_path(&desk("report.bak")).unwrap();
        assert_eq!(state.config.fence_of_item(0, bak), Some(inbox));
    }

    /// GitHub #330: a browser downloads under a temporary name and renames the file at the end.
    /// The names and their order are the ones Chrome 159, Edge 158, Yandex Browser 26.11 and
    /// Firefox 162 gave on a test box. The download in flight is in no fence and the rules file
    /// the finished file. Yandex Browser's `Unconfirmed 82135.~` was filed like a finished file
    /// (no rule matched: 「桌面」), and its rename kept it there.
    #[test]
    fn a_finished_download_is_filed_by_the_rules() {
        use pecofence_core::rules::Rule;
        let desk = |name: &str| PathBuf::from(format!("C:/Users/Me/Desktop/{name}"));
        let fresh = |name: &str| {
            let mut e = desktop_entry(name);
            e.created = pecofence_core::now_unix();
            e
        };
        let mut state = test_state();
        let docs = state.fences()[1].id;
        state.config.rules.list = vec![Rule::new(
            "pdf",
            Target::Fence(docs),
            vec![Cond::Ext(vec!["pdf".into()])],
        )];
        let mut there: Vec<DesktopEntry> = Vec::new();
        // Chrome, Edge and Yandex Browser: a `.tmp` for a moment, then the name of the download
        // in flight, then the file's own name.
        for (flight, done) in [
            ("Unconfirmed 352014.crdownload", "chrome.pdf"),
            ("edge.pdf.crdownload", "edge.pdf"),
            ("Unconfirmed 82135.~", "yandex.pdf"),
        ] {
            let tmp = "e97e3856-52c8-41c6-b21e-fc3d53774aba.tmp";
            there.push(fresh(tmp));
            state.sync_desktop(&there);
            assert!(!state.rename_item(&desk(tmp), &desk(flight)));
            *there.last_mut().unwrap() = fresh(flight);
            state.sync_desktop(&there);
            let id = state.item_id_for_path(&desk(flight)).unwrap();
            assert_eq!(state.config.fence_of_item(0, id), None, "{flight}");
            assert!(state.rename_item(&desk(flight), &desk(done)));
            *there.last_mut().unwrap() = fresh(done);
            state.sync_desktop(&there);
            assert_eq!(state.item_id_for_path(&desk(done)), Some(id));
            assert_eq!(state.config.fence_of_item(0, id), Some(docs), "{done}");
        }
        // Firefox: the file's own name is there from the start, empty, beside the `.part`; at
        // the end it is deleted and the `.part` renamed to it. In one batch the name is still
        // catalogued when the rename comes; with a sync between the two the `.part` is filed.
        for (done, sync_between) in [("firefox.pdf", false), ("firefox2.pdf", true)] {
            let part = "1EQrzQAX.pdf.part";
            there.extend([fresh(part), fresh(done)]);
            state.sync_desktop(&there);
            let id = |state: &AppState, name: &str| state.item_id_for_path(&desk(name)).unwrap();
            assert_eq!(state.config.fence_of_item(0, id(&state, part)), None);
            assert_eq!(state.config.fence_of_item(0, id(&state, done)), Some(docs));
            there.truncate(there.len() - 2);
            if sync_between {
                there.push(fresh(part));
                state.sync_desktop(&there);
                there.pop();
            }
            assert_eq!(state.rename_item(&desk(part), &desk(done)), sync_between);
            there.push(fresh(done));
            state.sync_desktop(&there);
            assert_eq!(
                state.config.fence_of_item(0, id(&state, done)),
                Some(docs),
                "{done}"
            );
            assert!(state.item_id_for_path(&desk(part)).is_none());
        }
    }
    /// GitHub #330, the names PecoFence does not know: a download in flight under such a name is
    /// filed like a finished file, and so is a `.tmp` that has lasted its minute. When another
    /// program renames the file to another extension, the rules place it again. A file the user
    /// put into its fence stays. An extension rule alone does not move an item renamed
    /// by PecoFence itself or one whose extension stayed the same.
    #[test]
    fn a_rename_to_another_extension_seen_on_disk_brings_the_rules() {
        use pecofence_core::rules::Rule;
        let desk = |name: &str| PathBuf::from(format!("C:/Users/Me/Desktop/{name}"));
        let mut state = test_state();
        let inbox = state.inbox_id().unwrap();
        let docs = state.new_fence("Docs", rect(20, 20, 200, 200)).unwrap();
        let hand = state.new_fence("Hand", rect(250, 20, 200, 200)).unwrap();
        state.config.rules.list = vec![Rule::new(
            "pdf",
            Target::Fence(docs),
            vec![Cond::Ext(vec!["pdf".into()])],
        )];
        let fence_of = |state: &AppState, name: &str| {
            let id = state.item_id_for_path(&desk(name)).unwrap();
            state.config.fence_of_item(0, id)
        };
        let names = ["a.pdf.fdmdownload", "old.tmp", "mine.txt", "same.txt"];
        let mut there: Vec<DesktopEntry> = names.iter().map(|n| desktop_entry(n)).collect();
        state.sync_desktop(&there);
        for name in names {
            assert_eq!(fence_of(&state, name), Some(inbox), "{name}");
        }
        let mine = state.item_id_for_path(&desk("mine.txt")).unwrap();
        state.move_items(&[mine], hand);
        // The watcher's pass: the renames are taken, then the desktop is synced.
        let renames = [
            ("a.pdf.fdmdownload", "a.pdf"),
            ("old.tmp", "old.pdf"),
            ("mine.txt", "mine.pdf"),
            ("same.txt", "other.txt"),
        ];
        for (i, (old, new)) in renames.into_iter().enumerate() {
            assert!(state.rename_item(&desk(old), &desk(new)));
            state.refile_after_rename(&desk(old), &desk(new));
            there[i] = desktop_entry(new);
        }
        state.sync_desktop(&there);
        assert_eq!(fence_of(&state, "a.pdf"), Some(docs));
        assert_eq!(fence_of(&state, "old.pdf"), Some(docs));
        assert_eq!(fence_of(&state, "mine.pdf"), Some(hand));
        assert_eq!(fence_of(&state, "other.txt"), Some(inbox));
        // PecoFence's own rename takes the item to its new name and does not ask the rules.
        assert!(state.rename_item(&desk("other.txt"), &desk("other.pdf")));
        there[3] = desktop_entry("other.pdf");
        state.sync_desktop(&there);
        assert_eq!(fence_of(&state, "other.pdf"), Some(inbox));
    }

    /// GitHub #404: Desktop New creates the folder before its name box gives it the name
    /// the rule is looking for. A rename seen on disk can keep the extension too.
    #[test]
    fn a_rename_can_start_matching_a_name_rule() {
        use pecofence_core::rules::{Rule, StrOp};
        let mut state = test_state();
        let inbox = state.inbox_id().unwrap();
        let target = state.new_fence("Work", rect(20, 20, 200, 200)).unwrap();
        let hand = state.new_fence("Hand", rect(250, 20, 200, 200)).unwrap();
        state.config.rules.list = vec![Rule::new(
            "AA",
            Target::Fence(target),
            vec![Cond::Name {
                op: StrOp::Contains,
                value: "AA".into(),
            }],
        )];
        let mut there = ["New folder", "note.txt", "mine.txt"].map(desktop_entry);
        there[0].is_folder = true;
        state.sync_desktop(&there);
        let ids = there
            .each_ref()
            .map(|e| state.item_id_for_path(&e.path).unwrap());
        assert_eq!(state.config.fence_of_item(0, ids[0]), Some(inbox));
        state.move_items(&[ids[2]], hand);

        for (i, name) in ["AA project", "AA note.txt", "AA mine.txt"]
            .into_iter()
            .enumerate()
        {
            let mut new = desktop_entry(name);
            new.is_folder = there[i].is_folder;
            assert!(state.rename_item(&there[i].path, &new.path));
            if i != 0 {
                state.refile_after_rename(&there[i].path, &new.path);
            }
            there[i] = new;
        }
        state.dirty = false; // The rename may have been saved before the watcher caught up.
        state.sync_desktop(&there);
        assert!(state.dirty);
        assert_eq!(state.config.fence_of_item(0, ids[0]), Some(target));
        assert_eq!(state.config.fence_of_item(0, ids[1]), Some(target));
        assert_eq!(state.config.fence_of_item(0, ids[2]), Some(hand));
        assert!(state.refile.is_empty());

        // The new name matches the glob but the file is not a PDF. Respect "stay".
        state.config.rules.unmatched = Unmatched::Stay;
        state.config.rules.list.push(Rule::new(
            "BB PDFs",
            Target::Fence(hand),
            vec![Cond::Glob("BB*".into()), Cond::Ext(vec!["pdf".into()])],
        ));
        let other = desktop_entry("BB note.txt");
        assert!(state.rename_item(&there[1].path, &other.path));
        there[1] = other;
        state.sync_desktop(&there);
        assert_eq!(state.config.fence_of_item(0, ids[1]), Some(target));

        // Automatic sorting was turned off between the rename and the next sync.
        let pdf = desktop_entry("BB note.pdf");
        assert!(state.rename_item(&there[1].path, &pdf.path));
        state.refile_after_rename(&there[1].path, &pdf.path);
        there[1] = pdf;
        state.config.rules.unmatched = Unmatched::DefaultTarget;
        state.config.rules.keep_updated = false;
        state.sync_desktop(&there);
        assert_eq!(state.config.fence_of_item(0, ids[1]), Some(target));
        assert!(state.refile.is_empty());
    }

    /// GitHub #404: 新建 makes 「新建文件夹」, which goes where a folder of that name goes, and the
    /// name its user types next has to bring the rules, whether PecoFence's name box or another
    /// program renames it. Such a file is filed by every condition, an older one by its name alone.
    /// One that no rule asks for keeps its fence, as do one the user put there and one a rule
    /// took by its name, and without 「新项目出现在桌面时自动归类」 every file does.
    #[test]
    fn a_new_files_first_name_brings_the_rules() {
        use pecofence_core::rules::Rule;
        let desk = |name: &str| PathBuf::from(format!("C:/Users/Me/Desktop/{name}"));
        let mut state = test_state();
        let inbox = state.inbox_id().unwrap();
        let aa = state.new_fence("AA", rect(20, 20, 200, 200)).unwrap();
        let hand = state.new_fence("Hand", rect(250, 20, 200, 200)).unwrap();
        let named = Cond::Name {
            op: pecofence_core::rules::StrOp::Contains,
            value: "AA".into(),
        };
        let shots = state.new_fence("Shots", rect(480, 20, 200, 200)).unwrap();
        let png = Cond::Ext(vec!["png".into()]);
        state.config.rules.list = vec![
            Rule::new("aa", Target::Fence(aa), vec![named]),
            Rule::new(
                "shots",
                Target::Fence(shots),
                vec![Cond::Glob("Shot*".into())],
            ),
            Rule::new("png", Target::Fence(hand), vec![png]),
            Rule::new(
                "bb pdf",
                Target::Fence(aa),
                vec![Cond::Glob("BB*".into()), Cond::Ext(vec!["pdf".into()])],
            ),
        ];
        let now = pecofence_core::now_unix();
        let made = |name: &str, created: i64| DesktopEntry {
            created,
            ..desktop_entry(name)
        };
        // (name, made when, new name, renamed by PecoFence, the fence it ends in)
        let files = [
            ("new 1", now - 20, "AA 1", true, aa),
            ("new 2", now - 20, "AA 2", false, aa),
            ("new 3", now - 20, "other", true, inbox),
            ("new 4.txt", now - 20, "new 4.png", true, hand),
            ("old", now - 4000, "AA old", false, aa),
            ("old.txt", now - 4000, "old.png", true, inbox),
            ("old 2.png", now - 4000, "BB old.abc", true, hand),
            ("mine", now - 20, "AA mine", true, hand),
            ("Shot 1.png", now - 20, "bug.png", true, shots),
            ("new.png", now - 20, "new.abc", true, hand),
        ];
        state.sync_desktop(&files.map(|f| made(f.0, f.1)));
        let mine = state.item_id_for_path(&desk("mine")).unwrap();
        state.move_items(&[mine], hand);
        for (old, _, new, ours, _) in files {
            assert!(state.rename_item(&desk(old), &desk(new)));
            if !ours {
                state.refile_after_rename(&desk(old), &desk(new));
            }
        }
        state.sync_desktop(&files.map(|f| made(f.2, f.1)));
        let fence_of = |state: &AppState, name: &str| {
            let id = state.item_id_for_path(&desk(name)).unwrap();
            state.config.fence_of_item(0, id)
        };
        for (_, _, new, _, fence) in files {
            assert_eq!(fence_of(&state, new), Some(fence), "{new}");
        }
        // Filed by 「立即应用」 while the rules do not run by themselves: a rename, also to
        // another extension, leaves it there.
        state.config.rules.keep_updated = false;
        for (old, new) in [("AA 1", "BB 1"), ("AA 2", "AA 2.txt")] {
            assert!(state.rename_item(&desk(old), &desk(new)));
            state.refile_after_rename(&desk(old), &desk(new));
        }
        state.sync_desktop(&[made("BB 1", now - 20), made("AA 2.txt", now - 20)]);
        assert_eq!(fence_of(&state, "BB 1"), Some(aa));
        assert_eq!(fence_of(&state, "AA 2.txt"), Some(aa));
    }

    /// The rule for downloaded files: a download waits one pass for its mark, goes by its type
    /// when none comes, and moves when the mark comes later; a copy goes by its type.
    #[test]
    fn a_download_goes_by_its_mark_also_when_the_mark_comes_later() {
        use pecofence_core::rules::Rule;
        let dir = std::env::temp_dir().join(format!("pf-mark-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut state = test_state();
        let web = state.new_fence("Web", rect(20, 20, 200, 200)).unwrap();
        let docs = state.new_fence("Docs", rect(250, 20, 200, 200)).unwrap();
        let pdf = Cond::Ext(vec!["pdf".into()]);
        state.config.rules.list = vec![
            Rule::new("web", Target::Fence(web), vec![Cond::FromWeb]),
            Rule::new("pdf", Target::Fence(docs), vec![pdf]),
        ];
        let now = pecofence_core::now_unix();
        let entry = |name: &str, written: i64| DesktopEntry {
            path: dir.join(name),
            created: now,
            mtime: written,
            ..desktop_entry(name)
        };
        let mark = |name: &str| {
            let stream = format!("{}:Zone.Identifier", dir.join(name).display());
            std::fs::write(stream, pecofence_core::folder_write::MARK_OF_THE_WEB).unwrap();
        };
        let fence_of = |state: &AppState, name: &str| {
            let id = state.item_id_for_path(&dir.join(name)).unwrap();
            state.config.fence_of_item(0, id)
        };
        for name in ["a.pdf", "copy.pdf"] {
            std::fs::write(dir.join(name), "x").unwrap();
        }
        state.sync_desktop(&[entry("a.pdf.crdownload", now)]);
        assert_eq!(fence_of(&state, "a.pdf.crdownload"), None);
        assert!(state.rename_item(&dir.join("a.pdf.crdownload"), &dir.join("a.pdf")));
        let done = [entry("a.pdf", now)];
        state.sync_desktop(&done);
        assert_eq!(fence_of(&state, "a.pdf"), None);
        assert!(state.take_tmp_settle_at().is_some());
        state.sync_desktop(&done);
        assert_eq!(fence_of(&state, "a.pdf"), Some(docs));
        mark("a.pdf");
        mark("copy.pdf");
        state.sync_desktop(&[entry("a.pdf", now), entry("copy.pdf", now - 1000)]);
        assert_eq!(fence_of(&state, "a.pdf"), Some(web));
        assert_eq!(fence_of(&state, "copy.pdf"), Some(docs));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// GitHub #330 also asked that no file is handled twice. A save through a temporary file
    /// (Word: the document goes to ~WRL0001.tmp, the new copy ~WRD0000.tmp takes its name) is
    /// two renames to another extension on disk, and neither brings the rules: the first goes to
    /// a temporary name and the second to a name that has its item, so `rename_item` takes
    /// neither. The document stays where it stands, also where today's rules would file a new
    /// file of its name elsewhere. And a rename that does bring the rules brings them once: the
    /// sync after it uses the note up.
    #[test]
    fn a_save_through_a_temporary_file_brings_no_rules_and_a_rename_brings_them_once() {
        use pecofence_core::rules::Rule;
        let desk = |name: &str| PathBuf::from(format!("C:/Users/Me/Desktop/{name}"));
        let mut state = test_state();
        let inbox = state.inbox_id().unwrap();
        let docs = state.new_fence("Docs", rect(20, 20, 200, 200)).unwrap();
        let later = state.new_fence("Later", rect(250, 20, 200, 200)).unwrap();
        // Both are filed by the default; the rules for their names come afterwards.
        state.config.rules.list.clear();
        let mut there = vec![
            desktop_entry("report.docx"),
            desktop_entry("a.pdf.fdmdownload"),
        ];
        state.sync_desktop(&there);
        let doc = state.item_id_for_path(&desk("report.docx")).unwrap();
        assert_eq!(state.config.fence_of_item(0, doc), Some(inbox));
        let rule = |ext: &str, fence| {
            Rule::new(ext, Target::Fence(fence), vec![Cond::Ext(vec![ext.into()])])
        };
        state.config.rules.list = vec![rule("docx", docs), rule("pdf", docs)];
        // The watcher's pass, as App::fs_changed makes it.
        let seen = |state: &mut AppState, old: &str, new: &str| {
            let taken = state.rename_item(&desk(old), &desk(new));
            if taken {
                state.refile_after_rename(&desk(old), &desk(new));
            }
            taken
        };
        assert!(!seen(&mut state, "report.docx", "~WRL0001.tmp"));
        assert!(!seen(&mut state, "~WRD0000.tmp", "report.docx"));
        assert!(state.refile.is_empty());
        state.sync_desktop(&there);
        assert_eq!(state.item_id_for_path(&desk("report.docx")), Some(doc));
        assert_eq!(state.config.fence_of_item(0, doc), Some(inbox));
        // The finished download: asked once.
        assert!(seen(&mut state, "a.pdf.fdmdownload", "a.pdf"));
        there[1] = desktop_entry("a.pdf");
        state.sync_desktop(&there);
        let pdf = state.item_id_for_path(&desk("a.pdf")).unwrap();
        assert_eq!(state.config.fence_of_item(0, pdf), Some(docs));
        assert!(state.refile.is_empty());
        state.config.rules.list = vec![rule("pdf", later)];
        state.sync_desktop(&there);
        assert_eq!(state.config.fence_of_item(0, pdf), Some(docs));
    }
    /// Feedback #125: Send To › 桌面快捷方式 makes the `.lnk` empty and writes the link a
    /// moment later. A sync in between leaves it in no fence; the sync after the write routes
    /// it, and one still empty is routed like a `.tmp` once it has lasted a minute.
    #[test]
    fn an_empty_new_shortcut_waits_for_its_link() {
        let desk = |name: &str| PathBuf::from(format!("C:/Users/Me/Desktop/{name}"));
        let mut state = test_state();
        let mut lnk = desktop_entry("note - Shortcut.lnk");
        lnk.created = pecofence_core::now_unix();
        state.sync_desktop(&[lnk.clone()]);
        let id = state
            .item_id_for_path(&desk("note - Shortcut.lnk"))
            .unwrap();
        assert_eq!(state.config.fence_of_item(0, id), None);
        assert!(state.take_tmp_settle_at().is_some());
        lnk.size = 1130;
        let report = state.sync_desktop(std::slice::from_ref(&lnk));
        assert!(
            report.changed(),
            "a routed shortcut must show up in the report"
        );
        assert!(state.config.fence_of_item(0, id).is_some());
        let mut empty = desktop_entry("empty.lnk");
        empty.created = pecofence_core::now_unix();
        state.sync_desktop(&[lnk.clone(), empty.clone()]);
        let e = state.item_id_for_path(&desk("empty.lnk")).unwrap();
        assert_eq!(state.config.fence_of_item(0, e), None);
        empty.created -= pecofence_core::rules::TMP_SETTLE_SECS as i64;
        state.sync_desktop(&[lnk, empty]);
        assert!(state.config.fence_of_item(0, e).is_some());
    }

    /// 「立即应用」 sorts the icons on the desktop, also the ones dragged out of a fence to be
    /// sorted again; an icon dragged into another fence stays. The hourly sweep leaves the
    /// dragged ones alone, and the step can be undone icon by icon.
    #[test]
    fn apply_now_sorts_what_was_dragged_to_the_desktop_and_keeps_fence_placements() {
        use pecofence_core::rules::{Rule, TypeCategory};
        let mut state = test_state();
        let (programs, docs) = (state.fences()[0].id, state.fences()[2].id);
        let inbox = state.inbox_id().unwrap();
        let cleanup = state.new_fence("待清理", rect(0, 0, 300, 200)).unwrap();
        let entries: Vec<DesktopEntry> = ["Notepad.lnk", "tool.exe", "backup.zip"]
            .map(desktop_entry)
            .into();
        state.sync_desktop(&entries);
        let id = |state: &AppState, name: &str| {
            state
                .item_id_for_path(Path::new(&format!("C:/Users/Me/Desktop/{name}")))
                .unwrap()
        };
        let fence_of =
            |state: &AppState, name: &str| state.config.fence_of_item(0, id(state, name));
        assert_eq!(fence_of(&state, "Notepad.lnk"), Some(programs));
        // Archives untouched for 30 days go to 待清理 (the entries are from 1970); first in the
        // list, as a new rule is.
        state.config.rules.list.insert(
            0,
            Rule::new(
                "旧压缩包",
                Target::Fence(cleanup),
                vec![
                    Cond::Type(vec![TypeCategory::Archives]),
                    Cond::IdleDays { min: 30 },
                ],
            ),
        );
        // Dragged out onto the desktop, and into the wrong fence on purpose.
        let (lnk, exe, zip) = (
            id(&state, "Notepad.lnk"),
            id(&state, "tool.exe"),
            id(&state, "backup.zip"),
        );
        state.move_items(&[lnk, zip], inbox);
        state.move_items(&[exe], docs);
        assert_eq!(
            state.apply_idle_rules(&entries),
            0,
            "the sweep keeps the desktop's"
        );
        assert_eq!(fence_of(&state, "backup.zip"), Some(inbox));

        let refiled = state.apply_rules_all(&entries);
        assert_eq!(refiled.moved, 2);
        assert_eq!(fence_of(&state, "Notepad.lnk"), Some(programs));
        assert_eq!(fence_of(&state, "backup.zip"), Some(cleanup));
        assert_eq!(
            fence_of(&state, "tool.exe"),
            Some(docs),
            "put there by hand"
        );
        let mut targets: Vec<FenceId> = refiled.places.iter().map(|(to, _)| *to).collect();
        targets.sort();
        let mut want = vec![programs, cleanup];
        want.sort();
        assert_eq!(targets, want);

        // Undo puts each back where it was, still placed by hand.
        for (to, back) in &refiled.places {
            assert_eq!(state.put_items_back(back, *to), 1);
        }
        assert_eq!(fence_of(&state, "Notepad.lnk"), Some(inbox));
        assert_eq!(fence_of(&state, "backup.zip"), Some(inbox));
        assert_eq!(state.apply_idle_rules(&entries), 0);
        assert_eq!(
            state.apply_rules_all(&entries).moved,
            2,
            "and 立即应用 sorts them again"
        );
    }

    /// #69 / #71: the shortcut rule is disabled and type rules plus a final 「普通文件」 rule are
    /// applied. With 「留在当前栅栏」 the programs and shortcuts stay where that rule put them;
    /// with the default they fall back to 「桌面」 as before. A new item still goes to 「桌面」.
    #[test]
    fn unmatched_items_can_stay_in_their_fence_when_the_rules_are_applied() {
        use pecofence_core::rules::{Rule, TypeCategory};
        let mut state = test_state();
        let (programs, folders, docs) = (
            state.fences()[0].id,
            state.fences()[1].id,
            state.fences()[2].id,
        );
        let inbox = state.inbox_id().unwrap();
        let [archives, images, other] =
            ["压缩", "图片", "其它"].map(|t| state.new_fence(t, rect(0, 0, 300, 200)).unwrap());
        let mut folder = desktop_entry("Projects");
        folder.is_folder = true;
        let mut entries: Vec<DesktopEntry> = [
            "Notepad.lnk",
            "tool.exe",
            "site.url",
            "backup.zip",
            "report.docx",
            "table.tsv",
            "photo.png",
            "query.sql",
            "page.html",
            "data.qwe",
        ]
        .map(desktop_entry)
        .into();
        entries.push(folder);
        // The first-run rules put the programs and shortcuts into 程序.
        state.sync_desktop(&entries);
        let id = |state: &AppState, name: &str| {
            state
                .item_id_for_path(Path::new(&format!("C:/Users/Me/Desktop/{name}")))
                .unwrap()
        };
        let fence_of =
            |state: &AppState, name: &str| state.config.fence_of_item(0, id(state, name));
        assert_eq!(fence_of(&state, "Notepad.lnk"), Some(programs));
        assert_eq!(fence_of(&state, "query.sql"), Some(inbox));
        let type_rule = |cat, to| Rule::new("t", Target::Fence(to), vec![Cond::Type(vec![cat])]);
        let rules = &mut state.config.rules;
        rules.list[0].enabled = false;
        rules.list.truncate(1);
        rules.list.extend([
            type_rule(TypeCategory::Archives, archives),
            type_rule(TypeCategory::Folders, folders),
            type_rule(TypeCategory::Documents, docs),
            type_rule(TypeCategory::Images, images),
            Rule::new("其它", Target::Fence(other), vec![Cond::PlainFiles]),
        ]);
        let shortcuts = ["Notepad.lnk", "tool.exe", "site.url"];
        let plan = state.plan_rules(&entries, false);
        for name in shortcuts {
            let m = plan.iter().find(|m| m.item == id(&state, name)).unwrap();
            assert_eq!((m.from, m.to), (Some(programs), inbox), "{name}");
        }
        state.config.rules.unmatched = Unmatched::Stay;
        let plan = state.plan_rules(&entries, false);
        assert!(
            plan.iter()
                .all(|m| shortcuts.iter().all(|n| m.item != id(&state, n)))
        );
        assert_eq!(state.apply_rules_all(&entries).moved, plan.len());
        for (name, fence) in [
            ("Notepad.lnk", programs),
            ("tool.exe", programs),
            ("site.url", programs),
            ("backup.zip", archives),
            ("report.docx", docs),
            ("table.tsv", docs),
            ("photo.png", images),
            ("query.sql", other),
            ("page.html", other),
            ("data.qwe", other),
            ("Projects", folders),
        ] {
            assert_eq!(fence_of(&state, name), Some(fence), "{name}");
        }
        entries.push(desktop_entry("New.lnk"));
        state.sync_desktop(&entries);
        assert_eq!(fence_of(&state, "New.lnk"), Some(inbox));
        assert!(state.plan_rules(&entries, false).is_empty());
    }

    /// b.txt deleted, then a.txt renamed to b.txt within the week: the deleted file's record
    /// must not claim the renamed file and pull it into the old file's fence.
    #[test]
    fn a_rename_over_a_recently_deleted_name_keeps_the_item_in_its_fence() {
        let desk = |name: &str| PathBuf::from(format!("C:/Users/Me/Desktop/{name}"));
        let mut state = test_state();
        let (inbox, work) = (state.inbox_id().unwrap(), state.fences()[1].id);
        let gone = add_item(&mut state, inbox, "b");
        state.config.items.get_mut(&gone).unwrap().orphaned_since = Some(1);
        let kept = add_item(&mut state, work, "a");
        state.forget_orphan_at(&desk("b.txt"));
        assert!(state.rename_item(&desk("a.txt"), &desk("b.txt")));
        state.sync_desktop(&[desktop_entry("b.txt")]);
        assert_eq!(state.item_id_for_path(&desk("b.txt")), Some(kept));
        assert_eq!(state.config.fence_of_item(0, kept), Some(work));
        assert!(!state.config.items.contains_key(&gone));
        assert!(state.fences().iter().all(|f| !f.contains_item(gone)));
        // A live file of that name keeps its record; the rename is refused as before.
        let live = add_item(&mut state, inbox, "c");
        state.forget_orphan_at(&desk("c.txt"));
        assert!(!state.rename_item(&desk("b.txt"), &desk("c.txt")));
        assert_eq!(state.item_id_for_path(&desk("c.txt")), Some(live));
    }

    /// The public desktop could not be read: its files stay, the user's deleted one goes.
    #[test]
    fn a_desktop_folder_that_could_not_be_read_orphans_nothing() {
        let mut state = test_state();
        let mut public = desktop_entry("shared.txt");
        public.path = PathBuf::from("C:/Users/Public/Desktop/shared.txt");
        public.origin = EntryOrigin::PublicDesktop;
        state.sync_desktop(&[desktop_entry("mine.txt"), public.clone()]);
        let shared = state.item_id_for_path(&public.path).unwrap();
        let mine = state
            .item_id_for_path(Path::new("C:/Users/Me/Desktop/mine.txt"))
            .unwrap();
        // Placed by hand, so its record stays while it is gone.
        let other = state.fences()[1].id;
        state.move_items(&[mine], other);
        let report = state.sync_desktop_partly_read(&[], &[EntryOrigin::PublicDesktop]);
        assert_eq!(report.removed, 1);
        assert!(state.config.items[&shared].orphaned_since.is_none());
        assert!(state.config.items[&mine].orphaned_since.is_some());
    }

    /// GitHub #185: what a cloud folder says of a file is in the attributes of the listing, and
    /// a change of them alone (`attrib +P`: always kept) reaches the item, so its icon's mark
    /// follows without a restart.
    #[test]
    fn a_desktop_item_takes_the_changed_attributes_of_its_file() {
        use shell::{ATTR_IN_CLOUD, CloudMark, cloud_mark};
        let mut state = test_state();
        let mut entry = desktop_entry("report.txt");
        entry.attributes = 0x20 | ATTR_IN_CLOUD;
        state.sync_desktop(std::slice::from_ref(&entry));
        let id = state.item_id_for_path(&entry.path).unwrap();
        let mark = |state: &AppState| cloud_mark(state.config.items[&id].attrs, false);
        assert_eq!(mark(&state), Some(CloudMark::Here));
        entry.attributes |= 0x8_0000;
        let report = state.sync_desktop(std::slice::from_ref(&entry));
        assert_eq!((report.added, report.removed, report.updated), (0, 0, 1));
        assert_eq!(mark(&state), Some(CloudMark::Kept));
        assert_eq!(state.sync_desktop(std::slice::from_ref(&entry)).updated, 0);
    }

    #[test]
    fn a_record_reused_by_a_folder_of_the_same_name_becomes_a_folder() {
        let path = PathBuf::from("C:/Users/Me/Desktop/proj");
        let mut state = test_state();
        state.sync_desktop(&[desktop_entry("proj")]);
        let id = state.item_id_for_path(&path).unwrap();
        assert!(!state.config.items[&id].is_folder);
        let other = state.fences()[1].id;
        state.move_items(&[id], other);
        // Deleted, then a folder of that name within the week: the record is reused.
        state.sync_desktop(&[]);
        let mut folder = desktop_entry("proj");
        folder.is_folder = true;
        state.sync_desktop(&[folder]);
        assert_eq!(state.item_id_for_path(&path), Some(id));
        assert!(state.config.items[&id].is_folder);
    }

    /// Review finding 4: a window that holds the inbox shows on every virtual desktop. A bound
    /// fence merged with the inbox loses its binding, and so does a bound window the inbox joins;
    /// other tabs take their window's desktops.
    #[test]
    fn a_window_with_the_inbox_stays_on_every_virtual_desktop() {
        let mut state = test_state();
        let inbox = state.inbox_id().unwrap();
        let others: Vec<FenceId> = state
            .fences()
            .iter()
            .filter(|f| f.id != inbox)
            .map(|f| f.id)
            .collect();
        let (a, b, c) = (others[0], others[1], others[2]);
        let bound = vec!["{D2}".to_string()];
        state.set_virtual_desktops(a, bound.clone());
        assert!(!state.window_holds_inbox(a));
        // A plain fence joining a bound window takes its desktops.
        state.attach_tab(b, a);
        assert_eq!(state.fence(b).unwrap().virtual_desktops, bound);
        // The inbox joining the bound window: every tab shows everywhere.
        state.attach_tab(inbox, a);
        assert!(state.window_holds_inbox(b));
        for id in [a, b, inbox] {
            assert!(state.fence(id).unwrap().virtual_desktops.is_empty(), "{id}");
        }
        // A bound fence merged into the inbox's window: no binding either.
        state.set_virtual_desktops(c, bound.clone());
        assert_eq!(state.fence(c).unwrap().virtual_desktops, bound);
        state.attach_tab(c, inbox);
        assert!(state.fence(c).unwrap().virtual_desktops.is_empty());
    }

    /// 自由摆放: a file with a cell on the freely placed 「桌面」 that goes and comes back (Delete
    /// then Ctrl+Z, a save by delete and create) stands in its cell again, also one the default
    /// put there. It took the first free cell, far from where the user had dropped it.
    #[test]
    fn a_file_that_comes_back_returns_to_its_cell_on_the_freely_placed_desktop() {
        use pecofence_core::rules::Rule;
        let mut state = test_state();
        let inbox = state.inbox_id().unwrap();
        let both = [desktop_entry("loose.xyz"), desktop_entry("other.xyz")];
        let path = PathBuf::from("C:/Users/Me/Desktop/loose.xyz");
        state.sync_desktop(&both);
        let id = state.item_id_for_path(&path).unwrap();
        let stays = state
            .item_id_for_path(&PathBuf::from("C:/Users/Me/Desktop/other.xyz"))
            .unwrap();
        assert_eq!(state.config.fence_of_item(0, id), Some(inbox));
        assert!(!state.placed_by_user(id));
        assert!(state.set_desktop_cells(inbox, &[(id, [6, 3]), (stays, [0, 0])]));
        // Gone: the record and the cell stay.
        state.sync_desktop(&both[1..]);
        assert!(state.config.items[&id].orphaned_since.is_some());
        // Back: the same icon, in the same fence and cell.
        state.sync_desktop(&both);
        assert_eq!(state.item_id_for_path(&path), Some(id));
        assert!(state.config.items[&id].orphaned_since.is_none());
        assert_eq!(state.config.fence_of_item(0, id), Some(inbox));
        let cells = &state.fence(inbox).unwrap().desktop_cells;
        assert_eq!(cells.get(&id), Some(&[6, 3]));
        // Away again, and a rule that takes such files is added meanwhile: back, the rules
        // place it as they place a new file. The file that never left stays on the desktop.
        state.sync_desktop(&both[1..]);
        let other = state.new_fence("其它", rect(0, 0, 300, 200)).unwrap();
        let rule = Rule::new("其它", Target::Fence(other), vec![Cond::PlainFiles]);
        state.config.rules.list.push(rule);
        state.sync_desktop(&both);
        assert_eq!(state.item_id_for_path(&path), Some(id));
        assert_eq!(state.config.fence_of_item(0, id), Some(other));
        assert_eq!(state.config.fence_of_item(0, stays), Some(inbox));
        // Without 自由摆放 the record of a file the default placed goes at once, as before.
        state.set_free_placement(inbox, false);
        state.sync_desktop(&both[..1]);
        assert!(!state.config.items.contains_key(&stays));
    }

    /// More hand-placed files deleted in one go than `MAX_ORPHANS`: every record stays for the
    /// Ctrl+Z that may follow, and the limit takes the oldest once they are no longer recent.
    #[test]
    fn files_deleted_in_one_go_all_keep_their_records_for_an_undo() {
        let mut state = test_state();
        let names: Vec<String> = (0..MAX_ORPHANS + 100)
            .map(|i| format!("g{i}.txt"))
            .collect();
        let entries: Vec<DesktopEntry> = names.iter().map(|n| desktop_entry(n)).collect();
        state.sync_desktop(&entries);
        let ids: Vec<ItemId> = names
            .iter()
            .map(|n| {
                state
                    .item_id_for_path(&PathBuf::from(format!("C:/Users/Me/Desktop/{n}")))
                    .unwrap()
            })
            .collect();
        let routed_to = state.config.fence_of_item(0, ids[0]);
        let other = state
            .fences()
            .iter()
            .find(|f| Some(f.id) != routed_to && f.holds_items())
            .unwrap()
            .id;
        state.move_items(&ids, other);
        // All 300 go to the Recycle Bin at once.
        state.sync_desktop(&[]);
        assert!(ids.iter().all(|id| state.config.items.contains_key(id)));
        // Ctrl+Z: every one is back in the fence it was put in.
        state.sync_desktop(&entries);
        assert!(
            ids.iter()
                .all(|id| state.config.fence_of_item(0, *id) == Some(other))
        );
        // Deleted again and left alone: after the grace time the oldest go.
        state.sync_desktop(&[]);
        let old = pecofence_core::now_unix() - ORPHAN_UNDO_SECS - 60;
        for id in &ids {
            state.config.items.get_mut(id).unwrap().orphaned_since = Some(old);
        }
        state.sync_desktop(&[]);
        let left = ids
            .iter()
            .filter(|id| state.config.items.contains_key(id))
            .count();
        assert_eq!(left, MAX_ORPHANS);
    }

    /// Fence review S13: deleting many files a rule or the default placed must not grow the
    /// configuration; a file the user placed keeps its record (and its fence) for a week, at
    /// most `MAX_ORPHANS` of them, the oldest dropped first.
    #[test]
    fn deleted_items_keep_a_record_only_where_the_user_placed_them() {
        let mut state = test_state();
        let names: Vec<String> = (0..MAX_ORPHANS + 50).map(|i| format!("f{i}.txt")).collect();
        let entries: Vec<DesktopEntry> = names.iter().map(|n| desktop_entry(n)).collect();
        state.sync_desktop(&entries);
        let id_of = |state: &AppState, n: &str| {
            state
                .item_id_for_path(&PathBuf::from(format!("C:/Users/Me/Desktop/{n}")))
                .unwrap()
        };
        let routed_to = state.config.fence_of_item(0, id_of(&state, &names[0]));
        let other = state
            .fences()
            .iter()
            .find(|f| Some(f.id) != routed_to && f.holds_items())
            .unwrap()
            .id;
        // The first ten and the last MAX_ORPHANS go to another fence by hand.
        let by_hand: Vec<ItemId> = names[..10]
            .iter()
            .chain(&names[50..])
            .map(|n| id_of(&state, n))
            .collect();
        state.move_items(&by_hand, other);
        let placed_by_default = id_of(&state, &names[20]);
        // 手动 order writes a position for every icon of a fence when new ones arrive: that is
        // no sign the user placed this one.
        for f in &mut state.config.layouts[0].fences {
            for (i, r) in f.items.iter_mut().enumerate() {
                r.manual_index = Some(i as u32);
            }
        }
        let before = state.config.items.len();
        // All deleted; the hand-placed first ten are the oldest records.
        for (i, id) in by_hand.iter().enumerate() {
            if i < 10 {
                state.config.items.get_mut(id).unwrap().orphaned_since = Some(100);
            }
        }
        let report = state.sync_desktop(&[]);
        assert_eq!(report.removed, before - 10, "newly gone");
        assert!(!state.config.items.contains_key(&placed_by_default));
        assert_eq!(state.config.items.len(), MAX_ORPHANS);
        assert!(
            by_hand[..10]
                .iter()
                .all(|id| !state.config.items.contains_key(id)),
            "over the limit: the oldest go"
        );
        assert!(
            state
                .fences()
                .iter()
                .all(|f| !f.contains_item(placed_by_default))
        );
        // A kept one comes back into the fence it was put in.
        let back = names[60].clone();
        state.sync_desktop(&[desktop_entry(&back)]);
        let id = id_of(&state, &back);
        assert_eq!(id, by_hand[20]);
        assert_eq!(state.config.fence_of_item(0, id), Some(other));
        assert!(state.config.items[&id].orphaned_since.is_none());
        // One the default placed comes back as new, where the default puts it again.
        state.sync_desktop(&[desktop_entry(&back), desktop_entry(&names[20])]);
        let again = id_of(&state, &names[20]);
        assert_ne!(again, placed_by_default);
        assert_eq!(state.config.fence_of_item(0, again), routed_to);
    }

    /// Feedback #283, #285: a fence made for another monitor's loose icons is a loose area
    /// while 「桌面」 is arranged like the desktop, after 「桌面」 in the order; with Windows' own
    /// icons shown it has no window, as 「桌面」.
    #[test]
    fn loose_areas_follow_the_inbox() {
        let mut state = test_state();
        let inbox = state.inbox_id().unwrap();
        let other = state.fences().iter().find(|f| f.id != inbox).unwrap().id;
        let item = add_item(&mut state, other, "loose");
        state.set_desktop_layout(other, true);
        state.set_desktop_layout(inbox, false);
        assert!(state.loose_areas().is_empty(), "「桌面」 is a fence");
        state.set_desktop_layout(inbox, true);
        assert_eq!(state.loose_areas(), vec![inbox, other]);
        // As a tab it is part of another window.
        state.attach_tab(other, inbox);
        assert_eq!(state.loose_areas(), vec![inbox]);
        state.detach_tab(other);
        assert_eq!(state.loose_areas(), vec![inbox, other]);
        state.config.settings.hide_real_icons = false;
        let hidden = state.hidden_fences();
        assert!(hidden.contains(&inbox) && hidden.contains(&other));
        state.config.settings.hide_real_icons = true;
        state.set_hide_when_empty(other, true);
        assert!(!state.hidden_fences().contains(&other), "it holds an icon");
        state.move_items(&[item], inbox);
        assert!(state.hidden_fences().contains(&other));
        assert_eq!(
            state.loose_areas(),
            vec![inbox, other],
            "empty, it is still there"
        );
    }

    /// Issue #39: the inbox cannot be deleted, but 为空时自动隐藏 keeps an empty one out of sight.
    /// Feedback #88: every other fence can hide the same way.
    #[test]
    fn an_empty_fence_hides_only_when_asked_and_on_its_own() {
        let mut state = test_state();
        let inbox = state.inbox_id().unwrap();
        let other = state.fences().iter().find(|f| f.id != inbox).unwrap().id;
        let item = add_item(&mut state, inbox, "new");
        state.set_hide_when_empty(inbox, true);
        assert!(state.hidden_fences().is_empty(), "it still holds an item");
        state.move_items(&[item], other);
        assert_eq!(state.hidden_fences(), vec![inbox]);
        // A deleted file stays catalogued for a while (orphaned) but is not shown.
        let gone = add_item(&mut state, inbox, "gone");
        assert!(state.hidden_fences().is_empty());
        state.config.items.get_mut(&gone).unwrap().orphaned_since = Some(1);
        assert_eq!(state.hidden_fences(), vec![inbox]);
        // As a tab, or with tabs of its own, it is part of a window that stays while a tab
        // holds an icon or has no option. The group's window goes while every tab is empty
        // and has the option (feedback #377).
        state.attach_tab(other, inbox);
        assert!(state.hidden_fences().is_empty());
        state.set_hide_when_empty(other, true);
        assert!(state.hidden_fences().is_empty(), "a tab holds an icon");
        state.config.items.get_mut(&item).unwrap().orphaned_since = Some(1);
        assert_eq!(state.hidden_fences(), vec![inbox], "every tab is empty");
        state.set_hide_when_empty(other, false);
        assert!(state.hidden_fences().is_empty(), "a tab without the option");
        state.config.items.get_mut(&item).unwrap().orphaned_since = None;
        state.detach_tab(other);
        assert_eq!(state.hidden_fences(), vec![inbox]);
        state.set_hide_when_empty(inbox, false);
        assert!(state.hidden_fences().is_empty());
        // Any other fence: gone with its last item, back with the next one.
        state.set_hide_when_empty(other, true);
        assert!(state.hidden_fences().is_empty());
        state.move_items(&[item], inbox);
        assert_eq!(state.hidden_fences(), vec![other]);
        state.move_items(&[item], other);
        assert!(state.hidden_fences().is_empty());
    }

    /// Feedback #376 with #377: the picker's mark goes to every tab of a group hidden while
    /// empty, and to no fence that is hidden for another reason.
    #[test]
    fn every_tab_of_a_group_hidden_while_empty_is_marked() {
        let mut state = test_state();
        let inbox = state.inbox_id().unwrap();
        let other = state.fences().iter().find(|f| f.id != inbox).unwrap().id;
        let marked = |state: &AppState| -> Vec<FenceId> {
            let hidden = state.hidden_fences();
            (state.fences().iter())
                .filter(|f| state.hidden_while_empty(f, &hidden))
                .map(|f| f.id)
                .collect()
        };
        let item = add_item(&mut state, other, "file");
        state.attach_tab(other, inbox);
        state.set_hide_when_empty(inbox, true);
        state.set_hide_when_empty(other, true);
        assert!(marked(&state).is_empty(), "a tab holds an icon");
        state.config.items.get_mut(&item).unwrap().orphaned_since = Some(1);
        assert_eq!(state.hidden_fences(), vec![inbox], "the host alone");
        let mut both = marked(&state);
        both.sort();
        let mut want = vec![inbox, other];
        want.sort();
        assert_eq!(both, want, "the host and its tab");
        // Hidden beside the Windows icons, without the option: no mark.
        state.detach_tab(other);
        state.set_hide_when_empty(inbox, false);
        state.set_hide_when_empty(other, false);
        state.config.settings.hide_inbox_when_icons_shown = true;
        state.config.settings.hide_real_icons = false;
        assert!(state.hidden_fences().contains(&inbox));
        assert!(marked(&state).is_empty());
    }

    /// 新栅栏也用这些设置: every way a fence is made takes the kept look and layout. A folder
    /// fence shows by name where the kept order is by hand, a smart fence stays newest first,
    /// and the fences that exist keep theirs.
    #[test]
    fn every_new_fence_takes_the_look_kept_for_new_fences() {
        let mut state = test_state();
        let make = |state: &mut AppState| {
            let root = std::env::temp_dir();
            let spec = pecofence_core::smart::SmartSpec::default();
            let template = pecofence_core::rules::Template::parse("installers");
            [
                state.new_fence("Plain", RECT::default()).unwrap(),
                state.new_portal_fence(&root, RECT::default()).unwrap(),
                state
                    .new_smart_fence("Smart", RECT::default(), spec)
                    .unwrap(),
                (state.new_tool_fence("Note", RECT::default(), FenceTool::Note)).unwrap(),
                (state.add_template(template.unwrap(), RECT::default())).unwrap(),
            ]
        };
        let source = state.new_fence("Tuned", RECT::default()).unwrap();
        let before = state.new_fence("Before", RECT::default()).unwrap();
        let tuned = state.fence_mut(source).unwrap();
        tuned.view.icon_size = 64;
        tuned.view.spacing = 16;
        tuned.view.reverse = true;
        tuned.appearance = Some(pecofence_core::AppearanceOverride {
            opacity: Some(0.0),
            ..Default::default()
        });
        let tuned = tuned.clone();
        state.config.settings.take_new_fences(&tuned, &tuned);
        for id in make(&mut state) {
            let f = state.fence(id).unwrap();
            assert_eq!((f.view.icon_size, f.view.spacing), (64, 16), "{}", f.title);
            let opacity = f.appearance.as_ref().and_then(|a| a.opacity);
            assert_eq!(opacity, Some(0.0), "{}", f.title);
            assert_eq!(f.view.reverse, f.smart.is_none(), "{}", f.title);
            let sort = match f.kind {
                FenceKind::FolderPortal => SortMode::Name,
                _ if f.smart.is_some() => SortMode::Date,
                _ => SortMode::Manual,
            };
            assert_eq!(f.view.sort, sort, "{}", f.title);
        }
        let old = state.fence(before).unwrap();
        assert_eq!((old.view.icon_size, &old.appearance), (48, &None));
        state.config.settings.drop_new_fences();
        let plain = state.new_fence("Default", RECT::default()).unwrap();
        let plain = state.fence(plain).unwrap();
        assert_eq!(plain.view, pecofence_core::FenceView::default());
        assert_eq!(plain.appearance, None);
    }

    /// Feedback #331, #247: a tool fence (小工具) joins and hosts tabs like every other fence.
    #[test]
    fn a_tool_fence_joins_and_hosts_tabs() {
        let mut state = test_state();
        let tool = |state: &mut AppState, title: &str, kind: FenceTool| {
            state.new_tool_fence(title, RECT::default(), kind).unwrap()
        };
        let plain = state.new_fence("Plain", RECT::default()).unwrap();
        let other = state.new_fence("Other", RECT::default()).unwrap();
        let note = tool(&mut state, "Note", FenceTool::Note);
        let clock = tool(&mut state, "Clock", FenceTool::Clock);
        let script = tool(&mut state, "Script", FenceTool::Script);
        // A tool onto an ordinary fence: it is a tab there, and the one shown.
        assert!(state.attach_tab(note, plain));
        assert_eq!(state.host_of(note), plain);
        assert_eq!(state.active_tab_of(plain), note);
        // An ordinary fence onto a tool: the tool is the host.
        assert!(state.attach_tab(other, clock));
        assert_eq!(state.host_of(other), clock);
        assert_eq!(state.host_of(clock), clock);
        // A tool onto a tool.
        assert!(state.attach_tab(script, clock));
        assert_eq!(state.host_of(script), clock);
        assert_eq!(state.tabs_of(clock).len(), 3);
        // A group onto a tool: its tabs come along, the fence that was dragged is shown.
        assert!(state.attach_tab(plain, clock));
        assert!([plain, note].iter().all(|t| state.host_of(*t) == clock));
        assert_eq!(state.tabs_of(clock).len(), 5);
        assert_eq!(state.active_tab_of(clock), plain);
        assert_eq!(state.fence(note).unwrap().tool, Some(FenceTool::Note));
        // A fence that is not in the layout is still refused.
        assert!(!state.attach_tab(uuid::Uuid::new_v4(), clock));
        assert!(!state.attach_tab(clock, uuid::Uuid::new_v4()));
    }

    /// A tool always shows something: a group with a tool tab stays while its other tabs are
    /// empty and have 为空时自动隐藏, whichever of them is the host.
    #[test]
    fn a_group_with_a_tool_tab_never_hides_while_empty() {
        let mut state = test_state();
        let plain = state.new_fence("Plain", RECT::default()).unwrap();
        let note = (state.new_tool_fence("Note", RECT::default(), FenceTool::Note)).unwrap();
        state.set_hide_when_empty(plain, true);
        state.set_hide_when_empty(note, true);
        assert_eq!(state.hidden_fences(), vec![plain], "alone and empty");
        state.attach_tab(note, plain);
        assert!(state.hidden_fences().is_empty(), "the note is a tab of it");
        state.detach_tab(note);
        state.attach_tab(plain, note);
        assert!(state.hidden_fences().is_empty(), "the note is its host");
    }

    /// 小工具 switched off: a tool fence alone has no window. In a group the window stays while a
    /// tab has something to show, and goes when every tab is a switched-off tool or an empty
    /// fence with 为空时自动隐藏; the group is named by its host.
    #[test]
    fn with_tools_off_a_window_stays_while_a_tab_has_something_to_show() {
        let mut state = test_state();
        let inbox = state.inbox_id().unwrap();
        let plain = state.new_fence("Plain", RECT::default()).unwrap();
        let item = add_item(&mut state, plain, "file");
        let note = (state.new_tool_fence("Note", RECT::default(), FenceTool::Note)).unwrap();
        let clock = (state.new_tool_fence("Clock", RECT::default(), FenceTool::Clock)).unwrap();
        let hidden = |state: &AppState| {
            let mut hidden = state.hidden_fences();
            hidden.sort();
            hidden
        };
        let sorted = |mut ids: Vec<FenceId>| {
            ids.sort();
            ids
        };
        assert!(state.hidden_fences().is_empty(), "小工具 is on");
        state.config.settings.tools.enabled = false;
        assert_eq!(hidden(&state), sorted(vec![note, clock]), "each tool alone");
        // A tool host and an ordinary tab with an icon: the icons stay reachable.
        state.attach_tab(plain, note);
        assert_eq!(state.hidden_fences(), vec![clock]);
        // An empty tab without the option is shown like any empty fence.
        state.move_items(&[item], inbox);
        assert_eq!(state.hidden_fences(), vec![clock]);
        // Empty and with the option beside a switched-off tool: nothing is left to show.
        state.set_hide_when_empty(plain, true);
        let gone = state.hidden_fences();
        assert_eq!(sorted(gone.clone()), sorted(vec![note, clock]));
        assert!(state.hidden_while_empty(state.fence(plain).unwrap(), &gone));
        state.move_items(&[item], plain);
        assert_eq!(state.hidden_fences(), vec![clock], "back with its icon");
        // The same with the ordinary fence as the host.
        state.detach_tab(plain);
        state.attach_tab(note, plain);
        assert_eq!(state.hidden_fences(), vec![clock]);
        // Only tools in a window: it goes, named by its host.
        state.detach_tab(note);
        state.attach_tab(clock, note);
        assert_eq!(state.hidden_fences(), vec![note]);
        state.config.settings.tools.enabled = true;
        assert!(state.hidden_fences().is_empty());
    }

    /// The host leaves a group whose next tab is a tool: the tool becomes the host of the
    /// window (the 自动高度 it takes over does nothing while it is the fence shown).
    #[test]
    fn a_tool_becomes_the_host_when_the_host_leaves() {
        let mut state = test_state();
        // Made in the order of the strip: a strip nobody reordered follows the layout.
        let plain = state.new_fence("Plain", RECT::default()).unwrap();
        let note = (state.new_tool_fence("Note", RECT::default(), FenceTool::Note)).unwrap();
        let other = state.new_fence("Other", RECT::default()).unwrap();
        state.set_auto_height(plain, true);
        state.attach_tab(note, plain);
        state.attach_tab(other, plain);
        assert_eq!(state.tabs_of(plain), vec![plain, note, other]);
        assert!(state.detach_tab(plain).is_some());
        assert_eq!(state.host_of(plain), plain);
        assert_eq!(state.tabs_of(plain), vec![plain]);
        assert_eq!(state.host_of(other), note);
        assert_eq!(state.tabs_of(note), vec![note, other]);
        let host = state.fence(note).unwrap();
        assert_eq!((host.tab_host, host.tool), (None, Some(FenceTool::Note)));
        assert!(state.hidden_fences().is_empty());
    }

    /// Feedback #4 and #21: with the Windows icons shown, the inbox can stay out of sight even
    /// while it holds items; hiding the Windows icons again brings it back.
    #[test]
    fn the_inbox_hides_while_the_windows_icons_show_when_asked() {
        let mut state = test_state();
        let inbox = state.inbox_id().unwrap();
        let other = state.fences().iter().find(|f| f.id != inbox).unwrap().id;
        add_item(&mut state, inbox, "new");
        state.config.settings.hide_inbox_when_icons_shown = true;
        assert!(state.config.settings.hide_real_icons);
        assert!(
            state.hidden_fences().is_empty(),
            "the Windows icons are hidden"
        );
        state.config.settings.hide_real_icons = false;
        assert_eq!(state.hidden_fences(), vec![inbox]);
        // As a tab, or with tabs of its own, it is part of a window that stays.
        state.attach_tab(other, inbox);
        assert!(state.hidden_fences().is_empty());
        state.detach_tab(other);
        assert_eq!(state.hidden_fences(), vec![inbox]);
        state.config.settings.hide_inbox_when_icons_shown = false;
        // 像桌面一样排列 (on in a new configuration) would draw the loose icons where Windows
        // shows its own: 「桌面」 goes too.
        assert!(state.fence(inbox).unwrap().desktop_layout);
        assert_eq!(state.hidden_fences(), vec![inbox]);
        state.set_desktop_layout(inbox, false);
        assert!(state.hidden_fences().is_empty());
        state.config.settings.hide_real_icons = true;
        state.set_desktop_layout(inbox, true);
        assert!(
            state.hidden_fences().is_empty(),
            "the Windows icons are hidden"
        );
    }

    #[test]
    fn dir_prefix_tolerates_drive_roots() {
        assert_eq!(dir_prefix("d:\\"), "d:\\");
        assert_eq!(dir_prefix("d:\\users"), "d:\\users\\");
        assert!("d:\\users".starts_with(&dir_prefix("d:\\")));
        assert!(!"d:\\usersx".starts_with(&dir_prefix("d:\\users")));
    }

    /// Feedback #326: a file beside the program stands for `--portable`.
    #[test]
    fn a_marker_file_beside_the_program_makes_the_copy_portable() {
        let folder = std::env::temp_dir().join(format!("pf-marker-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        assert_eq!(portable_marker_in(&folder), None);
        // A folder of that name is no marker; the file's content does not matter.
        std::fs::create_dir(folder.join("Portable")).unwrap();
        assert_eq!(portable_marker_in(&folder), None);
        std::fs::remove_dir(folder.join("Portable")).unwrap();
        std::fs::write(folder.join("portable"), "").unwrap();
        assert_eq!(portable_marker_in(&folder), Some("Portable"));
        std::fs::write(folder.join(".portable"), "any text").unwrap();
        assert_eq!(portable_marker_in(&folder), Some(".portable"));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// GitHub #301: a start without APPDATA took the temporary folder for the configuration.
    #[test]
    fn the_config_folder_is_the_programs_the_variables_or_the_one_windows_names() {
        type Found = std::result::Result<(PathBuf, shell::AppDataFrom), &'static str>;
        let (dir, from) = config_dir_from(true, || -> Found {
            panic!("the portable edition asks for no application data folder")
        });
        assert_eq!(from, FolderFrom::Portable);
        assert_eq!(dir, portable_config_dir());
        let roaming = PathBuf::from(r"C:\Users\a\AppData\Roaming");
        for (found, want) in [
            (shell::AppDataFrom::Env, FolderFrom::Env),
            (shell::AppDataFrom::KnownFolder, FolderFrom::KnownFolder),
        ] {
            let (dir, from) = config_dir_from(false, || -> Found { Ok((roaming.clone(), found)) });
            assert_eq!(dir, roaming.join("PecoFence"));
            assert_eq!(from, want);
        }
    }

    #[test]
    fn without_any_application_data_folder_nothing_can_be_written_and_temp_is_not_taken() {
        type Found = std::result::Result<(PathBuf, shell::AppDataFrom), &'static str>;
        let (dir, from) = config_dir_from(false, || -> Found { Err("0x80070002") });
        assert_eq!(from, FolderFrom::None);
        assert!(!dir.starts_with(std::env::temp_dir()), "{dir:?}");
        // No folder and no file of that name can be made, from any working directory.
        assert!(std::fs::create_dir_all(&dir).is_err());
        assert!(std::fs::write(dir.join("config.json"), "{}").is_err());
        assert!(!dir.exists() && !Path::new("<no configuration folder>").exists());
        let store = ConfigStore::new(&dir);
        assert!(store.save(&Config::default()).is_err());
        assert!(matches!(store.load(), LoadOutcome::Fresh(_)));
    }
}
