//! 插件 in the app. A plugin is installed in `<config>\plugins\<id>\<version>\`, and
//! `<config>\plugins\<id>\current.txt` names the version in use (writing it is the switch; the
//! version before stays until the next update, to go back to when the new one fails to start).
//! A plugin's fences run `plugin:<id>`, and its data lives in `<config>\plugins-data\<id>\`.
//! The signed index is downloaded when 设置 › 小工具 opens and once a day while a plugin is
//! installed; the last good one is kept in `plugins\index.json`, and its take-downs apply at
//! start, offline too. Downloads run on threads of their own and come back through
//! `drain_plugins`. What is installed is read into `Plugins::installed` at start and after each
//! change, so drawing a plugin fence reads no files.
//! A plugin's picture (the index's `screenshot.png`) is not installed: 设置 › 小工具 asks for the
//! pictures of the plugins it lists, and a thread hands each over from
//! `<config>\plugins-pictures\<sha256>.png`, downloading it first when that file is not the
//! index's (`pictures_job`).

use super::{App, HWND};
use pecofence_core::FenceId;
use pecofence_core::i18n;
use pecofence_core::plugins::{self as list, Entry, Index, Manifest, Update};
use pecofence_platform::window;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub(super) const TIMER_PLUGINS_CHECK: usize = 101;
/// A test instance's index (`http://127.0.0.1:` only); its files are on the same server. Its
/// signature is checked only when the server has one.
const URL_VAR: &str = "PECOFENCE_PLUGINS_URL";
/// A new version that stops this soon after an update goes back to the version before.
const TRIAL: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Status {
    #[default]
    Idle,
    Loading,
    Offline,
    /// The index came, but it is not signed right or older than the one kept: not used.
    Unverified,
    Ready,
}

/// An installed plugin, as read from its folder.
pub(super) struct Installed {
    /// The `plugin.json` of the version in use (it stays while the plugin is taken down).
    pub(super) manifest: Manifest,
    /// The folder of the version in use.
    pub(super) dir: PathBuf,
    /// Why the index took it down.
    pub(super) disabled: Option<String>,
    /// Its main.js (a web plugin's index.html) is there.
    pub(super) ready: bool,
    /// A version that stopped right after an update: not taken again by itself.
    failed: Option<String>,
    /// It needs a newer PecoFence than this one (`minPecoFence`, or a newer interface): it was
    /// installed by a later version, and this one was put back in its place.
    pub(super) newer: bool,
}

impl Installed {
    /// Its main file is there, the index has not taken it down and this PecoFence is new
    /// enough for it: a fence can run it.
    pub(super) fn usable(&self) -> bool {
        self.ready && self.disabled.is_none() && !self.newer
    }
}

#[derive(Default)]
pub(super) struct Plugins {
    root: PathBuf,
    index: Option<Index>,
    status: Status,
    /// The installed plugins by id: the one table the fences, the light layer and the settings
    /// page read.
    pub(super) installed: BTreeMap<String, Installed>,
    /// Downloads under way: the plugin and the download's number. A result whose number is no
    /// longer here (uninstalled or taken down meanwhile) is dropped.
    busy: HashMap<String, u64>,
    downloads: u64,
    /// Plugins updated a moment ago: the version they came from, when, and the errors of the
    /// new version that escaped a handler since.
    trial: HashMap<String, (String, Instant, u32)>,
    /// Plugins gone back to their version before: their fences start again on the next turn,
    /// after the stops of the failed version still waiting are read.
    restart: Vec<String>,
    /// The row the page opens (插件详情, 插件设置 with its fence), numbered so that the page
    /// opens it again after the user closed it.
    open: Option<(u32, String, Option<FenceId>)>,
    /// The plugin whose install warning the page shows again (the index changed what it may do
    /// while the warning was open): in the one state sent right after the refused 安装.
    ask: Option<String>,
    /// Usage statistics: the settings window was open when the index was last asked for.
    asked_open: bool,
    /// Usage statistics: `plugin_store` was recorded in this run (once is enough).
    told_unread: bool,
    done: Arc<Mutex<Vec<Done>>>,
}

enum Done {
    /// The index, and its bytes to keep; Err(true, why) when it came but was not taken (its
    /// signature, an older one), Err(false, why) when no address answered with it.
    Index(Result<(Index, Vec<u8>), (bool, String)>),
    /// A download (its plugin, number, whether the user asked for it): the version, or Err(true,
    /// why) when a file is not the reviewed one, Err(false, why) when the network or the disk
    /// failed.
    Downloaded(String, u64, bool, Result<String, (bool, String)>),
    /// A picture for the settings page (its plugin, its SHA-256 in the index): the PNG in
    /// base64, or None when it did not come or is not the index's.
    Picture(String, String, Option<String>),
}

/// What a fence's script path names when it is a plugin: `plugin:<id>`.
pub(super) fn plugin_id(path: &str) -> Option<&str> {
    path.strip_prefix("plugin:").filter(|id| list::valid_id(id))
}

/// `pf.settings` of a fence with settings `saved`: [`list::fence_settings`] and its `secret`
/// settings decrypted (one that does not decrypt, made on another computer or account, is null).
pub(super) fn plugin_settings(
    m: &Manifest,
    saved: &serde_json::Map<String, serde_json::Value>,
) -> serde_json::Value {
    let mut settings = list::fence_settings(m, saved);
    let secrets = saved.get(list::SECRETS).and_then(|s| s.as_object());
    for (key, sealed) in secrets.into_iter().flatten() {
        let hex = sealed.as_str().unwrap_or_default();
        let bytes: Option<Vec<u8>> = (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(hex.get(2 * i..2 * i + 2)?, 16).ok())
            .collect();
        let text = bytes.and_then(|b| pecofence_platform::dpapi::unprotect(&b));
        let text = text.and_then(|t| String::from_utf8(t).ok());
        let declared = m
            .settings
            .iter()
            .any(|s| s.key == *key && s.kind == "secret");
        match (settings.get_mut(key), text) {
            (Some(slot), Some(text)) if declared => *slot = text.into(),
            _ => tracing::info!(
                key,
                declared,
                "plugin secret setting not given: not declared or not decrypted here"
            ),
        }
    }
    settings
}

fn test_url(test_instance: bool) -> Option<String> {
    let url = pecofence_core::brand::var(URL_VAR).ok();
    url.filter(|u| test_instance && u.starts_with("http://127.0.0.1:"))
}

/// Why an address gave no index or file, in fixed words: an error's own text names the address,
/// which the log shared with feedback leaves out (feedback #233: six failed installs, no reason).
fn failure(error: &str) -> &'static str {
    if error.starts_with("no answer from ") || error.contains(" took longer than ") {
        "no answer in time"
    } else if error.starts_with("HTTP ") {
        "another status than 200"
    } else if error.starts_with("WinHttp") {
        "no connection"
    } else if error.contains("signature") {
        "signature"
    } else if error.starts_with("an older index") {
        "older than the one kept"
    } else {
        "not as expected"
    }
}

/// The status of an answer that was not 200 ("HTTP 404 from …").
fn status_of(error: &str) -> Option<u32> {
    error.strip_prefix("HTTP ")?.split(' ').next()?.parse().ok()
}

/// The first address that answers with at most `max` bytes (each gets `wait`).
fn get_first(urls: &[String], max: usize, wait: std::time::Duration) -> Result<Vec<u8>, String> {
    let mut errors = Vec::new();
    for (i, url) in urls.iter().enumerate() {
        match super::updates::get_within(url, "", max, wait) {
            Ok(body) => return Ok(body),
            Err(e) => {
                let (address, reason, status) = (i + 1, failure(&e), status_of(&e));
                tracing::warn!(url, address, reason, ?status, error = %e, "plugins: file not taken from this address");
                errors.push(e);
            }
        }
    }
    Err(errors.join("; "))
}

/// The index from the first address whose copy is signed by the plugin repository's key (a
/// wrong or missing signature, or a serial lower than `serial` of the index kept, counts as no
/// index there).
fn fetch_index(test: Option<String>, serial: u64) -> Result<(Index, Vec<u8>), (bool, String)> {
    let urls = test.clone().map_or_else(
        || list::index_urls().to_vec(),
        |u| list::test_index_urls(&u),
    );
    let (mut errors, mut came) = (Vec::new(), false);
    for (i, url) in urls.into_iter().enumerate() {
        let got = super::updates::get_within(&url, "", list::MAX_INDEX, super::updates::INDEX_WAIT);
        let got = got.and_then(|bytes| {
            came = true;
            let sig = super::updates::get_in_time(&format!("{url}.sig"), "");
            match sig {
                Ok(sig) if list::signed_by(&list::INDEX_KEY, &bytes, &sig) => Ok(bytes),
                Err(_) if test.is_some() => Ok(bytes),
                Ok(_) => Err("the signature does not match".to_string()),
                Err(e) => Err(format!("no signature: {e}")),
            }
        });
        let got = got.and_then(|bytes| Ok((list::parse_index(&bytes)?, bytes)));
        let got = got.and_then(|((index, dropped), bytes)| match index.serial {
            older if older < serial => Err(format!(
                "an older index (serial {older}, the one kept has {serial})"
            )),
            _ => Ok(((index, dropped), bytes)),
        });
        match got {
            Ok(((index, dropped), bytes)) => {
                for why in dropped {
                    tracing::warn!(why, "plugins: index entry left out");
                }
                return Ok((index, bytes));
            }
            Err(e) => {
                // The address by its place in the list (1 to 3 index-3.json from GitHub,
                // jsDelivr and the website, 4 to 6 index.json from the same).
                let (address, reason, status) = (i + 1, failure(&e), status_of(&e));
                tracing::warn!(url, address, reason, ?status, error = %e, "plugins: index not taken from this address");
                errors.push(e);
            }
        }
    }
    Err((came, errors.join("; ")))
}

/// Downloads `entry`'s files at the index's `commit` into `dir` (made afresh) and checks each
/// against the index (size, SHA-256) and `plugin.json` against the entry. Ok: the version.
fn download(
    entry: &Entry,
    commit: &str,
    test: Option<&str>,
    dir: &Path,
) -> Result<String, (bool, String)> {
    let io = |e: std::io::Error| (false, e.to_string());
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(io)?;
    let id = &entry.manifest.id;
    // This version shows no screenshot.
    for file in entry.files.iter().filter(|f| f.name != "screenshot.png") {
        let name = &file.name;
        let urls = match test {
            Some(index) => vec![list::test_file_url(index, commit, id, name)],
            None => list::file_urls(commit, id, name).to_vec(),
        };
        // Up to the size the index gives it (a plugin file may have 5 MB), with time for it. A
        // larger answer is not the index's file either.
        let (max, wait) = (file.size as usize, super::updates::wait_for(file.size));
        let differs = || {
            (
                true,
                format!("{name}: size or SHA-256 differs from the index"),
            )
        };
        let bytes = get_first(&urls, max, wait).map_err(|e| {
            if pecofence_platform::http::larger_than(&e, max) {
                differs()
            } else {
                (false, e)
            }
        })?;
        if bytes.len() as u64 != file.size
            || pecofence_platform::http::sha256_hex(&bytes) != file.sha256
        {
            return Err(differs());
        }
        // The index checked the name: parts of letters, digits, '.', '_' and '-'.
        let path = dir.join(name);
        let made = path.parent().map_or(Ok(()), std::fs::create_dir_all);
        made.and_then(|()| std::fs::write(&path, &bytes))
            .map_err(io)?;
    }
    let manifest = std::fs::read(dir.join("plugin.json")).map_err(|e| e.to_string());
    let manifest = manifest
        .and_then(|b| list::parse_manifest(&b))
        .map_err(|e| (true, e))?;
    if manifest != entry.manifest {
        return Err((true, "plugin.json differs from the index".into()));
    }
    Ok(manifest.version)
}

/// Hands the settings page the pictures `wanted` (plugin, the index's file, its addresses), in
/// that order, each through `done`. A picture comes from `dir` when the file there is the
/// index's; else it is downloaded, checked ([`list::picture_refused`]) and written there, in
/// place: a torn file fails the check at its next read and comes again. The address that gave
/// the picture before is asked first. When no address answers for a picture, the pictures left
/// are not downloaded (each would wait as long): they come from `dir` or not at all. Nothing is
/// handed over once `window`, the settings window, is gone. First, the files in `dir` that are
/// not in `keep` (pictures the index no longer names) are deleted.
fn pictures_job(
    wanted: Vec<(String, list::FileEntry, Vec<String>)>,
    dir: &Path,
    keep: &[String],
    window: isize,
    done: &dyn Fn(Done),
) {
    use pecofence_core::page_csp::base64;
    use pecofence_platform::http;
    let old = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let stale = |f: &std::fs::DirEntry| !keep.contains(&f.file_name().to_string_lossy().into());
    let removed = (old.filter(stale))
        .filter(|f| std::fs::remove_file(f.path()).is_ok())
        .count();
    if removed > 0 {
        tracing::info!(
            removed,
            "plugins: pictures the index no longer names removed"
        );
    }
    let (mut first, mut dead, total) = (0, false, wanted.len());
    for (n, (id, file, urls)) in wanted.into_iter().enumerate() {
        let left = total - n;
        if !pecofence_platform::desktop::is_window(HWND(window as *mut core::ffi::c_void)) {
            return tracing::info!(
                left,
                "plugins: settings window closed, pictures left unfetched"
            );
        }
        let path = dir.join(list::picture_file(&file.sha256));
        let refused = |b: &[u8]| list::picture_refused(&file, b, &http::sha256_hex(b));
        let cached = std::fs::read(&path).ok().filter(|b| match refused(b) {
            Some(reason) => {
                tracing::warn!(id, reason, "plugins: cached picture refused");
                false
            }
            None => true,
        });
        if let Some(bytes) = cached {
            let size = bytes.len();
            tracing::info!(id, size, "plugins: picture from the cache");
            done(Done::Picture(id, file.sha256, Some(base64(&bytes))));
            continue;
        }
        if dead {
            done(Done::Picture(id, file.sha256, None));
            continue;
        }
        // An answer that is no picture (another status, more bytes than the index lists) says
        // the network is there: only this picture is given up.
        let (max, wait) = (file.size as usize, super::updates::wait_for(file.size));
        let mut reached = false;
        let got = (0..urls.len()).find_map(|k| {
            let at = (first + k) % urls.len();
            let e = match super::updates::get_within(&urls[at], "", max, wait) {
                Ok(bytes) => return Some((at, bytes)),
                Err(e) => e,
            };
            let (url, address, reason, status) = (&urls[at], at + 1, failure(&e), status_of(&e));
            reached |= status.is_some() || http::larger_than(&e, max);
            tracing::warn!(url, address, reason, ?status, error = %e, "plugins: picture not taken from this address");
            None
        });
        let Some((at, bytes)) = got else {
            done(Done::Picture(id, file.sha256, None));
            if !reached {
                // No address answered: each picture left would wait as long.
                dead = true;
                let left = left - 1;
                tracing::warn!(
                    left,
                    "plugins: no address answered for a picture, those left come from the cache only"
                );
            }
            continue;
        };
        first = at;
        let picture = match refused(&bytes) {
            Some(reason) => {
                tracing::warn!(id, reason, "plugins: picture refused");
                None
            }
            None => {
                let saved =
                    std::fs::create_dir_all(dir).and_then(|()| std::fs::write(&path, &bytes));
                if let Err(e) = &saved {
                    tracing::warn!(id, error = %e, "plugins: picture not kept");
                }
                let (size, saved, address) = (bytes.len(), saved.is_ok(), at + 1);
                tracing::info!(id, size, saved, address, "plugins: picture downloaded");
                Some(base64(&bytes))
            }
        };
        done(Done::Picture(id, file.sha256, picture));
    }
}

/// Removes `dir`, trying again for a second: a script that was just stopped may still have it
/// as its current folder.
fn remove_dir(dir: &Path) -> std::io::Result<()> {
    for _ in 0..10 {
        match std::fs::remove_dir_all(dir) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                std::thread::sleep(std::time::Duration::from_millis(100))
            }
            _ => return Ok(()),
        }
    }
    std::fs::remove_dir_all(dir)
}

/// Writes `path` as `<path>.new` and renames that over it: a failure, or PecoFence ending halfway,
/// leaves the file before whole.
fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut temp = path.as_os_str().to_owned();
    temp.push(".new");
    let mut f = std::fs::File::create(&temp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&temp, path)
}

/// Names `version` the one in use (`current.txt`, written whole: a failure leaves the version
/// before in use).
fn write_current(dir: &Path, version: &str) -> std::io::Result<()> {
    write_whole(&dir.join("current.txt"), version.as_bytes())
}

fn read_text(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(text.trim().to_string())
}

/// Plugin `id` as its folder in `root` holds it (None: not installed).
fn read_installed(root: &Path, id: &str) -> Option<Installed> {
    let dir = root.join(id);
    let version = read_text(&dir.join("current.txt"))?;
    pecofence_core::updates::parse_version(&version)?;
    let vdir = dir.join(&version);
    let manifest = list::parse_manifest(&std::fs::read(vdir.join("plugin.json")).ok()?).ok();
    let manifest = manifest.filter(|m| m.id == id && m.version == version)?;
    let running = env!("CARGO_PKG_VERSION");
    let newer = list::needs_newer_app(&manifest, running);
    if newer {
        tracing::warn!(
            id,
            needs = manifest.min_pecofence,
            api = manifest.api,
            running,
            "plugins: not started, it needs a newer PecoFence"
        );
    }
    Some(Installed {
        newer,
        ready: vdir.join(manifest.main_file()).is_file(),
        dir: vdir,
        disabled: read_text(&dir.join("disabled.txt")),
        failed: read_text(&dir.join("failed.txt")),
        manifest,
    })
}

/// Takes plugin folder `dir` down: its code goes (all versions; the `plugin.json` in use stays
/// for the name and 卸载), and `disabled.txt` says why.
fn disable_files(dir: &Path, why: &str) {
    let current = read_text(&dir.join("current.txt")).unwrap_or_default();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        if entry.file_name().to_string_lossy() != current {
            let _ = std::fs::remove_dir_all(&path);
            continue;
        }
        for file in std::fs::read_dir(&path).into_iter().flatten().flatten() {
            let p = file.path();
            if file.file_name() != "plugin.json" {
                let _ = std::fs::remove_dir_all(&p).or_else(|_| std::fs::remove_file(&p));
            }
        }
    }
    if let Err(e) = std::fs::write(dir.join("disabled.txt"), why) {
        tracing::warn!(dir = %dir.display(), error = %e, "plugins: disabled.txt not written");
    }
}

impl Plugins {
    /// The installed plugins next to configuration `config`, and the last good index. A plugin
    /// that index takes down is taken down now (no fence runs yet).
    pub(super) fn load(config: &Path) -> Self {
        let root = config.parent().unwrap_or(Path::new(".")).join("plugins");
        let saved = std::fs::read(root.join("index.json")).ok();
        let index = saved
            .and_then(|b| list::parse_index(&b).ok())
            .map(|(i, _)| i);
        let mut p = Plugins {
            root,
            index,
            ..Default::default()
        };
        let dirs = std::fs::read_dir(&p.root).into_iter().flatten().flatten();
        let names: Vec<String> = dirs
            .map(|d| d.file_name().to_string_lossy().to_string())
            .collect();
        // A download that PecoFence quit during left its folder.
        for temp in names.iter().filter(|n| n.starts_with(".new-")) {
            let _ = std::fs::remove_dir_all(p.root.join(temp));
        }
        let ids = names.into_iter().filter(|id| list::valid_id(id));
        for id in ids {
            p.reload(&id);
            let why = p.index.as_ref().and_then(|i| i.get(&id)?.disabled.clone());
            if let Some(why) =
                why.filter(|_| p.installed.get(&id).is_some_and(|i| i.disabled.is_none()))
            {
                tracing::warn!(id, why, "plugins: taken down by the saved index");
                disable_files(&p.root.join(&id), &why);
                p.reload(&id);
            }
        }
        tracing::info!(
            installed = p.installed.len(),
            saved_index = p.index.is_some(),
            "plugins: read"
        );
        p
    }

    /// Reads plugin `id` from its folder again (after an install, update, take-down or
    /// uninstall).
    fn reload(&mut self, id: &str) {
        match read_installed(&self.root, id) {
            Some(p) => self.installed.insert(id.to_string(), p),
            None => self.installed.remove(id),
        };
    }
}

impl App {
    /// The `plugins` folder took the content of an earlier copy's (`found_layout.rs`): what
    /// is installed is read again. Downloads and the index check go on as they were.
    pub(super) fn reread_plugins(&mut self) {
        let read = Plugins::load(&self.state.config_path_on_disk());
        tracing::info!(installed = read.installed.len(), "plugins: read again");
        self.plugins.installed = read.installed;
        self.plugins.index = read.index;
    }

    /// `plugins-data` beside the configuration: a folder per plugin id for its data.
    pub(super) fn plugins_data(&self) -> PathBuf {
        let config = self.state.config_path_on_disk();
        config
            .parent()
            .unwrap_or(Path::new("."))
            .join("plugins-data")
    }

    /// The plain values the fences and snapshots keep under keys an installed plugin's manifest
    /// calls `secret` go (at the start, after an install or update, after an import): they never
    /// reach a plugin, the file or an export.
    pub(super) fn drop_plain_secrets(&mut self) {
        let installed = &self.plugins.installed;
        let secret = |id: &str, key: &str| {
            let m = installed.get(id).map(|p| &p.manifest.settings);
            m.is_some_and(|s| s.iter().any(|s| s.key == key && s.kind == "secret"))
        };
        let dropped = self.state.config.drop_plain_secrets(secret);
        if dropped > 0 {
            tracing::info!(dropped, "plugins: plain values of secret settings dropped");
            self.state.mark_dirty();
            self.schedule_save();
        }
    }

    /// The installed plugin `id` (the in-memory table; no file is read).
    pub(super) fn plugin(&self, id: &str) -> Option<&Installed> {
        self.plugins.installed.get(id)
    }

    /// The file a fence's script path runs: a plugin's `main.js` (a web plugin's `index.html`),
    /// or the path itself.
    pub(super) fn script_file(&self, path: &str) -> PathBuf {
        match plugin_id(path) {
            Some(id) => self
                .plugin(id)
                .map_or_else(PathBuf::new, |p| p.dir.join(p.manifest.main_file())),
            None => PathBuf::from(path),
        }
    }

    /// 网页层: the installed web plugin fence `fence` shows (none when it is taken down).
    pub(super) fn web_plugin_of(&self, fence: FenceId) -> Option<crate::web_plugin::Plugin> {
        let spec = self.state.config.scripts.get(&fence)?;
        let id = plugin_id(&spec.path)?;
        let p = self.plugin(id).filter(|p| p.manifest.layer == "web")?;
        p.usable().then(|| crate::web_plugin::Plugin {
            id: id.to_string(),
            dir: p.dir.clone(),
            // The page reaches internet hosts itself; this computer, the local network and
            // IPv6 addresses only through pf.http, which keeps their rules (interface 3).
            network: (p.manifest.permissions.network.iter())
                .filter(|h| pecofence_core::plugins::page_reaches(h))
                .cloned()
                .collect(),
            links: p.manifest.permissions.links.clone(),
            background: p.manifest.permissions.background,
            clipboard_read: p.manifest.permissions.clipboard.reads(),
            media: p.manifest.permissions.media.reads(),
            apps: !p.manifest.permissions.apps.is_empty(),
            asks: crate::web_plugin::Asks {
                camera: p.manifest.permissions.camera,
                microphone: p.manifest.permissions.microphone,
                location: p.manifest.permissions.location,
                notify: p.manifest.permissions.notify,
                screen: p.manifest.permissions.screen,
                webrtc: p.manifest.permissions.webrtc,
                streams: p.manifest.permissions.streams,
            },
            pointer: p.manifest.permissions.pointer,
            focus: p.manifest.permissions.focus,
            mediakeys: p.manifest.permissions.mediakeys,
        })
    }

    fn plugin_fences(&self, id: &str) -> Vec<FenceId> {
        let path = format!("plugin:{id}");
        let scripts = self.state.config.scripts.iter();
        let mut fences: Vec<_> = scripts
            .filter(|(fence, s)| s.path == path && self.state.fence(**fence).is_some())
            .map(|(fence, _)| *fence)
            .collect();
        fences.sort();
        fences
    }

    /// A plugin fence that cannot run: the text it shows instead.
    pub(super) fn plugin_blocked_text(&self, id: &str) -> Option<String> {
        match self.plugin(id) {
            Some(Installed {
                disabled: Some(why),
                ..
            }) => Some(i18n::format("已下架：{0}", std::slice::from_ref(why))),
            Some(p) if p.newer => Some(i18n::text("需要更新 PecoFence").to_string()),
            Some(p) if p.ready => None,
            _ => Some(
                i18n::text("这个插件还没有安装。右键这个栅栏，选“插件详情”去安装。").to_string(),
            ),
        }
    }

    /// The name a plugin fence's footer and title show.
    pub(super) fn plugin_name(&self, id: &str) -> String {
        let lang = i18n::language().tag();
        let name = self.plugin(id).map(|p| list::pick(&p.manifest.name, lang));
        name.unwrap_or(id).to_string()
    }

    /// Whether plugin `id` may start programs: it declares them in `system`, and
    /// 允许插件使用 Windows 底层功能 is on.
    pub(super) fn plugin_may_run(&self, id: &str) -> bool {
        self.state.config.settings.tools.allow_system
            && self
                .plugin(id)
                .is_some_and(|p| !p.manifest.permissions.system.is_empty())
    }

    /// At start (`first`: a minute later) and then once a day.
    pub(super) fn arm_plugins_check(&self, first: bool) {
        let ms = if first {
            60 * 1000
        } else {
            24 * 60 * 60 * 1000
        };
        window::set_timer(self.control.hwnd(), TIMER_PLUGINS_CHECK, ms);
    }

    /// `TIMER_PLUGINS_CHECK`: the daily check, while a plugin is installed (whatever the
    /// edition and 自动检查更新 say).
    pub(super) fn daily_plugins_check(&mut self) {
        self.arm_plugins_check(false);
        let installed = self.plugins.installed.len();
        tracing::info!(installed, "plugins: daily check");
        if installed > 0 {
            self.fetch_plugins();
        }
        self.migrate_tools(true);
    }

    /// Usage statistics: `name` with plugin `id` and a fixed `word` after it ("" for none).
    /// Only an id the store's index lists is recorded, its `-` written `_`; any other plugin
    /// (one put into the folder by hand) counts as `unlisted`.
    fn count_plugin(&self, name: &'static str, id: &str, word: &'static str) {
        let index = self.plugins.index.as_ref();
        let id = match index.is_some_and(|i| i.get(id).is_some()) {
            true => id.replace('-', "_"),
            false => "unlisted".to_string(),
        };
        let dot = if word.is_empty() { "" } else { "." };
        pecofence_core::usage::event_named(name, &format!("{id}{dot}{word}"));
    }

    /// Asks for the plugin index (also each time 设置 › 小工具 is shown).
    pub(super) fn fetch_plugins(&mut self) {
        self.plugins.asked_open |= self.settings.is_some();
        if self.plugins.status == Status::Loading {
            return;
        }
        self.plugins.status = Status::Loading;
        let test = test_url(self.instance.is_some());
        let serial = self.plugins.index.as_ref().map_or(0, |i| i.serial);
        self.run_plugin_job(move |done| done(Done::Index(fetch_index(test, serial))));
        self.push_settings_state();
    }

    /// Runs `job` on a thread of its own; each result it reports comes back through
    /// `drain_plugins`.
    fn run_plugin_job(&self, job: impl FnOnce(&dyn Fn(Done)) + Send + 'static) {
        let done = self.plugins.done.clone();
        let control = self.control.hwnd().0 as isize;
        let spawned = std::thread::Builder::new()
            .name("pecofence-plugins".into())
            .spawn(move || {
                job(&|result| {
                    if let Ok(mut d) = done.lock() {
                        d.push(result);
                    }
                    let control = HWND(control as *mut core::ffi::c_void);
                    window::post_message(control, super::WM_APP_COMMAND, 0, 0);
                })
            });
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "plugins: thread failed to start");
        }
    }

    pub(super) fn drain_plugins(&mut self) {
        for id in std::mem::take(&mut self.plugins.restart) {
            for fence in self.plugin_fences(&id) {
                self.stop_script(fence);
                self.restart_web_page(fence);
                self.start_script(fence);
            }
        }
        let done = match self.plugins.done.lock() {
            Ok(mut d) if !d.is_empty() => std::mem::take(&mut *d),
            _ => return,
        };
        // A picture changes nothing the state holds: it goes to the page by itself.
        let mut changed = false;
        for d in done {
            changed |= !matches!(d, Done::Picture(..));
            match d {
                Done::Picture(id, sha256, data) => {
                    if let Some(h) = &self.settings {
                        let picture = serde_json::json!({ "type": "pluginPicture", "id": id, "sha256": sha256, "data": data });
                        h.post_json(&picture.to_string());
                    }
                }
                Done::Index(Ok((index, bytes))) => {
                    tracing::info!(plugins = index.plugins.len(), serial = index.serial, commit = %index.commit, "plugins: index read");
                    // Written whole: a torn file would read as no index at the next start, and an
                    // older index served again would no longer be refused by its serial.
                    let saved = std::fs::create_dir_all(&self.plugins.root)
                        .and_then(|()| write_whole(&self.plugins.root.join("index.json"), &bytes));
                    if let Err(e) = saved {
                        tracing::warn!(error = %e, "plugins: index not saved");
                    }
                    self.plugins.index = Some(index);
                    self.plugins.status = Status::Ready;
                    self.plugins.asked_open = false;
                    self.apply_plugin_index();
                    self.migrate_tools(true);
                }
                Done::Index(Err((came, e))) => {
                    tracing::warn!(error = %e, came, "plugins: index not read");
                    self.plugins.status = if came {
                        Status::Unverified
                    } else {
                        Status::Offline
                    };
                    // Usage statistics: the user looked at the list and the store gave none.
                    if std::mem::take(&mut self.plugins.asked_open) && !self.plugins.told_unread {
                        self.plugins.told_unread = true;
                        let word = if came { "unverified" } else { "offline" };
                        pecofence_core::usage::event_with("plugin_store", word);
                    }
                }
                Done::Downloaded(id, n, by_user, result) => {
                    self.plugin_downloaded(&id, n, by_user, result);
                    self.migrate_tools(false);
                }
            }
        }
        if changed {
            self.push_settings_state();
        }
    }

    /// The page's `pluginPictures` (小工具 is shown and lists plugins whose pictures it lacks):
    /// the pictures of the plugins `ids`, in that order, each as a `pluginPicture` message.
    pub(super) fn send_plugin_pictures(&mut self, v: &serde_json::Value) {
        let (Some(index), Some(host)) = (&self.plugins.index, &self.settings) else {
            return;
        };
        let (test, lang) = (test_url(self.instance.is_some()), i18n::language().tag());
        let ids = v["ids"].as_array().map(Vec::as_slice).unwrap_or_default();
        let wanted: Vec<_> = (ids.iter().filter_map(|id| id.as_str()))
            .filter_map(|id| {
                let file = index.offer(id)?.picture(lang)?.clone();
                let urls = match &test {
                    Some(feed) => vec![list::test_file_url(feed, &index.commit, id, &file.name)],
                    None => list::file_urls(&index.commit, id, &file.name).to_vec(),
                };
                Some((id.to_string(), file, urls))
            })
            .collect();
        let (asked, listed) = (ids.len(), wanted.len());
        tracing::info!(asked, listed, "plugins: pictures asked");
        if wanted.is_empty() {
            return;
        }
        let dir = self.plugins.root.with_file_name("plugins-pictures");
        let (keep, window) = (index.picture_files(), host.hwnd().0 as isize);
        self.run_plugin_job(move |done| pictures_job(wanted, &dir, &keep, window, done));
    }

    /// Takes down what the index marks disabled and updates what may update by itself.
    fn apply_plugin_index(&mut self) {
        let app = env!("CARGO_PKG_VERSION");
        // A first install under way of a plugin taken down now: its result will be dropped.
        let index = self.plugins.index.as_ref();
        let down: Vec<String> = (self.plugins.busy.keys())
            .filter(|id| {
                index
                    .and_then(|i| i.get(id))
                    .is_some_and(|e| e.disabled.is_some())
            })
            .cloned()
            .collect();
        for id in down {
            tracing::warn!(
                id,
                "plugins: taken down by the index during its download, cancelled"
            );
            self.plugins.busy.remove(&id);
        }
        let ids: Vec<String> = self.plugins.installed.keys().cloned().collect();
        for id in ids {
            let entry = self.plugins.index.as_ref().and_then(|i| i.get(&id));
            let (Some(entry), Some(mine)) = (entry, self.plugins.installed.get(&id)) else {
                continue;
            };
            let kind = list::update_kind(&mine.manifest, &entry.manifest, app);
            let offered = entry.manifest.version.clone();
            let failed = mine.failed.as_deref() == Some(offered.as_str());
            let (why, disabled) = (entry.disabled.clone(), mine.disabled.is_some());
            // Its code is gone (a take-down took it, a download after the listing again failed):
            // it comes again whatever failed.txt says, until it is there.
            let gone = !mine.ready;
            let stand_in = entry.stand_in;
            tracing::info!(
                id,
                installed = mine.manifest.version,
                offered,
                ?kind,
                disabled,
                failed,
                gone,
                stand_in,
                "plugins: update check"
            );
            match why {
                Some(why) if !disabled => self.disable_plugin(&id, &why),
                // index.json's stand-in (no index-3.json was read): only its take-down counts.
                _ if stand_in => {}
                None if disabled => self.relist_plugin(&id, kind, failed),
                None if gone || (kind == Update::Auto && !failed) => {
                    self.start_plugin_download(&id, false)
                }
                _ => {}
            }
        }
    }

    /// Downloads plugin `id` from the index: an install (`by_user`: the page's 安装 or 更新插件;
    /// else an automatic update or a tool brought over from an older version, which adds no
    /// fence and shows no error).
    pub(super) fn start_plugin_download(&mut self, id: &str, by_user: bool) {
        let Some(index) = &self.plugins.index else {
            return;
        };
        // Never from a stand-in of index.json: its manifest and files are not the plugin's.
        let (Some(entry), commit) = (index.offer(id).cloned(), index.commit.clone()) else {
            return;
        };
        if self.plugins.busy.contains_key(id) {
            return;
        }
        let mine = self.plugin(id);
        let app = env!("CARGO_PKG_VERSION");
        // Not asked for by the user, an installed plugin changes only as an automatic update
        // does, or comes again as it was (its code gone, the same version as it was OK'd).
        let unasked = |p: &Installed| {
            let same = !p.ready && list::shown_key(&p.manifest) == list::shown_key(&entry.manifest);
            list::update_kind(&p.manifest, &entry.manifest, app) != Update::Auto && !same
        };
        let refused = if entry.disabled.is_some() || mine.is_some_and(|p| p.disabled.is_some()) {
            Some("taken down")
        } else if list::needs_newer_app(&entry.manifest, app) {
            Some("needs a newer PecoFence")
        } else if mine.is_some_and(|p| p.ready && p.manifest.version == entry.manifest.version) {
            Some("this version is installed")
        } else if !by_user && mine.is_some_and(unasked) {
            Some("not asked for, and more than an automatic update")
        } else {
            None
        };
        if let Some(why) = refused {
            let version = &entry.manifest.version;
            return tracing::warn!(id, by_user, version, why, "plugins: download refused");
        }
        self.plugins.downloads += 1;
        let n = self.plugins.downloads;
        self.plugins.busy.insert(id.to_string(), n);
        let temp = self.plugins.root.join(format!(".new-{id}-{n}"));
        let test = test_url(self.instance.is_some());
        let id = id.to_string();
        tracing::info!(
            id,
            n,
            by_user,
            version = entry.manifest.version,
            "plugins: download"
        );
        self.run_plugin_job(move |done| {
            let result = download(&entry, &commit, test.as_deref(), &temp);
            done(Done::Downloaded(id, n, by_user, result))
        });
    }

    fn plugin_downloaded(
        &mut self,
        id: &str,
        n: u64,
        by_user: bool,
        result: Result<String, (bool, String)>,
    ) {
        let temp = self.plugins.root.join(format!(".new-{id}-{n}"));
        let ours = self.plugins.busy.get(id) == Some(&n);
        if ours {
            self.plugins.busy.remove(id);
        }
        // Checked again right before the switch: a plugin the index takes down is not installed.
        let index = self.plugins.index.as_ref();
        let down = index
            .and_then(|i| i.get(id))
            .is_some_and(|e| e.disabled.is_some())
            || self.plugin(id).is_some_and(|p| p.disabled.is_some());
        if !ours || down {
            tracing::info!(
                id,
                n,
                down,
                "plugins: a cancelled download ended, its files are dropped"
            );
            let _ = std::fs::remove_dir_all(&temp);
            return;
        }
        let before = self.plugin(id).map(|p| p.manifest.version.clone());
        // The commands before: an update gives a shortcut only to a command it brings or whose
        // shortcut it changed.
        let commands_before = self
            .plugin(id)
            .map(|p| p.manifest.permissions.commands.clone());
        let result =
            result.and_then(|version| self.switch_plugin(id, &temp, &version, before.as_deref()));
        let _ = std::fs::remove_dir_all(&temp);
        let fences = self.plugin_fences(id);
        // Usage statistics: how an install the user asked for ended, and an update by itself.
        match &result {
            Ok(()) if by_user => self.count_plugin("plugin_install", id, "done"),
            Ok(()) if before.is_some() => self.count_plugin("plugin_update", id, ""),
            Err((true, _)) if by_user => self.count_plugin("plugin_install", id, "failed.check"),
            Err((_, why)) if by_user => {
                let word = match failure(why) {
                    "no answer in time" | "another status than 200" | "no connection" => {
                        "failed.network"
                    }
                    _ => "failed.other",
                };
                self.count_plugin("plugin_install", id, word);
            }
            _ => {}
        }
        match result {
            Err((refused, why)) => {
                tracing::warn!(
                    id,
                    by_user,
                    refused,
                    why,
                    "plugins: install or update failed"
                );
                // An automatic update tries again the next day.
                if by_user {
                    self.settings_error(if refused {
                        i18n::text("下载的文件和审查过的不一样，已经放弃安装。")
                    } else {
                        i18n::text("下载没有完成，检查网络后再试一次。")
                    });
                }
            }
            Ok(()) if fences.is_empty() && by_user && before.is_none() => self.add_plugin_fence(id),
            Ok(()) => {
                tracing::info!(
                    id,
                    by_user,
                    fences = fences.len(),
                    "plugins: installed, its fences start again"
                );
                // A web plugin's page, its rules and its main.js are the new version's; a
                // command the update brings with its own shortcut gets it where it has none.
                for fence in fences {
                    self.seed_plugin_keys(fence, commands_before.as_deref());
                    self.restart_web_page(fence);
                    self.start_script(fence);
                }
            }
        }
    }

    /// Moves a checked download into its version's folder and switches to it (current.txt),
    /// with the plugin's fences stopped. The version before stays to go back to; older ones go.
    fn switch_plugin(
        &mut self,
        id: &str,
        temp: &Path,
        version: &str,
        before: Option<&str>,
    ) -> Result<(), (bool, String)> {
        if before.is_some_and(|b| pecofence_core::updates::is_newer(b, version)) {
            return Err((
                true,
                format!("{version} is lower than the installed {before:?}"),
            ));
        }
        let fences = self.plugin_fences(id);
        for fence in &fences {
            self.stop_script(*fence);
        }
        let dir = self.plugins.root.join(id);
        let to = dir.join(version);
        let _ = std::fs::remove_dir_all(&to);
        let swapped = std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::rename(temp, &to))
            .and_then(|()| write_current(&dir, version));
        if let Err(e) = swapped {
            // The version before is still the one in use: its fences run it again.
            tracing::warn!(id, version, error = %e, fences = fences.len(), "plugins: switch failed, the fences start again");
            self.plugins.reload(id);
            for fence in fences {
                // A web plugin's main.js starts with its page.
                self.restart_web_page(fence);
                self.start_script(fence);
            }
            return Err((false, e.to_string()));
        }
        let _ = std::fs::remove_file(dir.join("failed.txt"));
        if before.is_none() {
            // A web plugin installed again keeps the profile its uninstall could not delete.
            crate::web_plugin::keep_profile(id);
        }
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if entry.path().is_dir() && name != version && Some(name.as_str()) != before {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
        match before.filter(|b| *b != version) {
            Some(b) => self
                .plugins
                .trial
                .insert(id.to_string(), (b.to_string(), Instant::now(), 0)),
            None => self.plugins.trial.remove(id),
        };
        let read_only = self.plugin(id).map(|p| p.manifest.permissions.folders);
        self.plugins.reload(id);
        self.drop_plain_secrets();
        // Folders picked for reading are no folders to write in: the user picks them again, in
        // every fence of the plugin (of every layout) and in the snapshots' copies.
        let writes = self
            .plugin(id)
            .is_some_and(|p| p.manifest.permissions.folders.writes());
        if writes && read_only.is_some_and(|f| !f.writes()) {
            let picked = |plugin: &str, key: &str| plugin == id && key == "__folders";
            let dropped = self.state.config.drop_plain_secrets(picked);
            self.state.mark_dirty();
            self.schedule_save();
            tracing::info!(
                id,
                dropped,
                "plugins: folders read became readwrite, the folders picked before are dropped"
            );
        }
        tracing::info!(id, version, ?before, "plugins: switched to the new version");
        Ok(())
    }

    /// A plugin fence stopped by itself (an error in main.js, too long, too much memory), or
    /// (`errored`) an error escaped a handler or its page, in a start or page made at `began`.
    /// In the first minute after an update the plugin goes back to the version before at a stop
    /// or at the third error, and that stays until a version newer than the failed one comes.
    /// What a start made before the update sends (one an open input held) does not count.
    pub(super) fn plugin_stopped(&mut self, fence: FenceId, began: Instant, errored: bool) {
        let spec = self.state.config.scripts.get(&fence);
        let Some(id) = spec.and_then(|s| plugin_id(&s.path)).map(str::to_string) else {
            return;
        };
        let Some((_, at, errors)) = self.plugins.trial.get_mut(&id) else {
            return;
        };
        if began < *at {
            return tracing::info!(id, %fence, errored, "plugins: a stop or error of a start before the update does not count");
        }
        if errored && at.elapsed() < TRIAL {
            *errors += 1;
            if *errors < pecofence_plugin_host::ERRORS_TOLD {
                let errors = *errors;
                return tracing::info!(id, %fence, errors, "plugins: an error of the new version in its first minute");
            }
        }
        let Some((before, at, _)) = self.plugins.trial.remove(&id) else {
            return;
        };
        let dir = self.plugins.root.join(&id);
        let failed = self
            .plugin(&id)
            .map(|p| p.manifest.version.clone())
            .unwrap_or_default();
        let back = at.elapsed() < TRIAL && dir.join(&before).join("plugin.json").is_file();
        tracing::warn!(
            id,
            failed,
            before,
            back,
            errored,
            "plugins: the new version stopped after its update"
        );
        if !back {
            return;
        }
        if let Err(e) = write_current(&dir, &before) {
            return tracing::warn!(id, error = %e, "plugins: could not go back");
        }
        // The version before is in use from here on: its fences start again whatever comes.
        if let Err(e) = std::fs::write(dir.join("failed.txt"), &failed) {
            tracing::warn!(id, failed, error = %e, "plugins: failed.txt not written, the next check may offer the failed version again");
        }
        let _ = std::fs::remove_dir_all(dir.join(&failed));
        self.plugins.reload(&id);
        self.plugins.restart.push(id);
        window::post_message(self.control.hwnd(), super::WM_APP_COMMAND, 0, 0);
    }

    fn disable_plugin(&mut self, id: &str, why: &str) {
        tracing::warn!(id, why, "plugins: taken down by the index");
        self.plugins.busy.remove(id);
        self.plugins.trial.remove(id);
        for fence in self.plugin_fences(id) {
            self.close_plugin_input(fence);
            self.stop_script(fence);
        }
        disable_files(&self.plugins.root.join(id), why);
        self.plugins.reload(id);
        for fence in self.plugin_fences(id) {
            self.push_tool_view(self.state.host_of(fence));
        }
    }

    /// The index lists plugin `id` again after taking it down: `disabled.txt` goes, and its code
    /// comes back as an update would (by itself unless it asks for more; its fences and their
    /// settings stayed). Its code went with the take-down: it comes again at every index read
    /// until it is there (`apply_plugin_index`), whatever failed.txt says.
    fn relist_plugin(&mut self, id: &str, kind: Update, failed: bool) {
        let removed = std::fs::remove_file(self.plugins.root.join(id).join("disabled.txt"));
        self.plugins.reload(id);
        let gone = self.plugin(id).is_some_and(|p| !p.ready);
        let again = removed.is_ok() && (gone || (kind == Update::Auto && !failed));
        tracing::info!(id, ?kind, failed, gone, again, error = ?removed.err(), "plugins: listed again after a take-down");
        if again {
            self.start_plugin_download(id, false);
        }
        for fence in self.plugin_fences(id) {
            self.push_tool_view(self.state.host_of(fence));
        }
    }

    /// A fence for installed plugin `id`, beside the settings window as the examples are.
    fn add_plugin_fence(&mut self, id: &str) {
        let at = self
            .state
            .work_areas
            .first()
            .map(|w| ((w.left + w.right) / 2, (w.top + w.bottom) / 2));
        let Some((x, y)) = at else {
            return;
        };
        self.tool_clear_of = self
            .settings
            .as_ref()
            .map(|h| window::window_rect(h.hwnd()));
        let made = self.plugin_fence_at(id, x, y);
        tracing::info!(id, made = made.is_some(), "plugins: fence added");
        self.tool_clear_of = None;
        if let Some(fence) = made {
            self.seed_plugin_keys(fence, None);
        }
    }

    /// A fence of plugin `id` titled after it, placed near (`x`, `y`).
    fn plugin_fence_at(&mut self, id: &str, x: i32, y: i32) -> Option<FenceId> {
        let rect = self.place_new_tool(280.0, 240.0, x, y);
        let title = self.plugin_name(id);
        let tool = super::tools::NewTool::Script(format!("plugin:{id}"));
        self.create_tool_fence(tool, Some(&title), Some(rect), x, y)
    }

    /// 升级为插件 (`migrate.rs`): installs plugins `ids` without a fence or a notice, from the
    /// index when it is there; else the index is asked for (its arrival calls again).
    pub(super) fn install_for_migration(&mut self, ids: &[&str]) {
        match self.plugins.status {
            Status::Ready if self.plugins.index.is_some() => {
                for id in ids {
                    self.start_plugin_download(id, false);
                }
            }
            Status::Loading => {}
            _ => self.fetch_plugins(),
        }
    }

    /// 新建便签 in the fence, desktop and tray menus (`notes`): a fence of plugin `id` near
    /// (`x`, `y`) when it is installed, else 设置 › 小工具 at its row, to install it there.
    pub(super) fn new_plugin_fence(&mut self, id: &str, x: i32, y: i32) {
        let ready = self.plugin(id).is_some_and(Installed::usable);
        tracing::info!(id, ready, "plugins: new fence from a menu");
        if !ready {
            return self.show_plugin(id, None);
        }
        self.count_plugin("plugin_fence", id, "menu");
        self.plugin_fence_at(id, x, y);
    }

    /// How many fences of plugin `id` hold a note with text (its uninstall names them).
    fn plugin_notes(&self, id: &str) -> usize {
        let fences = self.plugin_fences(id);
        let notes = self.state.config.notes.iter();
        notes
            .filter(|(f, text)| fences.contains(f) && !text.trim().is_empty())
            .count()
    }

    /// Uninstalls plugin `id`; `confirmed`: the page's dialog asked already, else a box asks.
    fn uninstall_plugin(&mut self, id: &str, confirmed: bool) {
        let owner = self
            .settings
            .as_ref()
            .map_or(self.control.hwnd(), |h| h.hwnd());
        let fences = self.plugin_fences(id);
        let notes = self.plugin_notes(id);
        let text = if notes > 0 {
            i18n::format(
                "卸载“{0}”？它的栅栏和它保存的数据都会删掉，包括 {1} 个便签里的文字。",
                &[self.plugin_name(id), notes.to_string()],
            )
        } else {
            i18n::format(
                "卸载“{0}”？它的栅栏和它保存的数据都会删掉。",
                &[self.plugin_name(id)],
            )
        };
        tracing::info!(
            id,
            fences = fences.len(),
            notes,
            confirmed,
            "plugins: uninstall asked"
        );
        if !confirmed && !window::confirm(owner, &text, i18n::text("卸载")) {
            return;
        }
        let cancelled = self.plugins.busy.remove(id);
        tracing::info!(id, fences = fences.len(), ?cancelled, "plugins: uninstall");
        self.count_plugin("plugin_uninstall", id, "");
        self.plugins.trial.remove(id);
        for fence in fences {
            self.close_plugin_input(fence);
            self.stop_script(fence);
            self.delete_fence(fence);
        }
        crate::web_plugin::delete_profile(id);
        self.forget_light(id);
        for dir in [self.plugins.root.join(id), self.plugins_data().join(id)] {
            if let Err(e) = remove_dir(&dir) {
                tracing::warn!(id, dir = %dir.display(), error = %e, "plugins: folder not removed");
            }
        }
        self.plugins.reload(id);
    }

    /// At start (`remove_left_script_data`, with its guard): deletes what is kept on disk for
    /// plugin fences that are gone for good, in neither the configuration's scripts nor a
    /// snapshot's: their cached views (`plugins-host\<fence>.view.json`, the plugin host's) and
    /// the data files their plugin named after them (`plugins-data\<id>\<fence>-*`). Until
    /// then an undo or a snapshot brings a deleted fence back with them.
    pub(super) fn drop_files_of_deleted_fences(&self) {
        let (views, data) = (self.views_dir(), self.plugins_data());
        let c = &self.state.config;
        let scripts = (c.scripts.iter()).chain(c.snapshots.iter().flat_map(|s| s.scripts.iter()));
        let keep: HashSet<String> = scripts
            .filter(|(_, s)| plugin_id(&s.path).is_some())
            .map(|(f, _)| f.to_string())
            .collect();
        let sweep = move || {
            // The files in `dir` that `fence` names a fence of, which is not kept.
            let remove_stale = |dir: &Path, fence: fn(&str) -> Option<&str>| {
                let mut gone = 0;
                for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                    let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                    let f = fence(&name).filter(|f| uuid::Uuid::try_parse(f).is_ok());
                    if f.is_some_and(|f| !keep.contains(f))
                        && std::fs::remove_file(e.path()).is_ok()
                    {
                        gone += 1;
                    }
                }
                gone
            };
            let views = remove_stale(&views, |n| n.strip_suffix(".view.json"));
            let named: fn(&str) -> Option<&str> =
                |n| n.get(..36).filter(|_| n.as_bytes().get(36) == Some(&b'-'));
            let plugins = std::fs::read_dir(&data).into_iter().flatten().flatten();
            let data: usize = plugins.map(|p| remove_stale(&p.path(), named)).sum();
            tracing::info!(
                views,
                data,
                kept = keep.len(),
                "plugins: cached views and data files of fences that went deleted, deleted"
            );
        };
        let spawned = std::thread::Builder::new()
            .name("pecofence-plugin-views".into())
            .spawn(sweep);
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "plugins: view sweep did not start");
        }
    }

    /// `plugins-host` beside the configuration, where the plugin host caches each fence's view.
    fn views_dir(&self) -> PathBuf {
        let config = self.state.config_path_on_disk();
        let dir = config.parent().unwrap_or(Path::new("."));
        dir.join("plugins-host")
    }

    /// 插件详情 and 插件设置 in a plugin fence's menu: the plugin's row on the settings page,
    /// open, at `fence`'s settings for 插件设置.
    pub(super) fn show_plugin(&mut self, id: &str, fence: Option<FenceId>) {
        let seq = self.plugins.open.as_ref().map_or(1, |(n, ..)| n + 1);
        self.plugins.open = Some((seq, id.to_string(), fence));
        self.open_settings_page("tools", Some("plugins"));
        self.push_settings_state();
    }

    /// A setting of a plugin fence changed on the page: saved with the fence, and its plugin
    /// gets `settings`.
    fn set_plugin_setting(&mut self, v: &serde_json::Value) {
        let fence = v.get("fence").and_then(|f| f.as_str());
        let fence = fence.and_then(|f| uuid::Uuid::parse_str(f).ok());
        let (key, value) = (v.get("key").and_then(|k| k.as_str()), v.get("value"));
        let spec = fence.and_then(|f| self.state.config.scripts.get(&f));
        let m = spec.and_then(|s| self.plugin(plugin_id(&s.path)?));
        let (Some(fence), Some(m), Some(key), Some(value)) = (fence, m, key, value) else {
            return tracing::warn!(?fence, key, "plugins: setting for no plugin fence");
        };
        let fits = m.manifest.settings.iter().find(|s| s.key == key);
        if !fits.is_some_and(|s| list::fits(s, value)) {
            return tracing::warn!(%fence, key, "plugins: setting refused, not of its kind");
        }
        let secret = fits.is_some_and(|s| s.kind == "secret");
        let device = fits.is_some_and(|s| s.kind == "device");
        let typed = value.as_str().unwrap_or_default();
        let host = list::device_host(typed);
        if device && host.is_none() && !typed.trim().is_empty() {
            tracing::info!(%fence, key, "plugins: device address refused, not a host name or address");
            self.settings_error(pecofence_core::i18n::text(
                "请填写设备的地址，例如 192.168.1.20 或 homeassistant.local",
            ));
            return self.push_settings_state();
        }
        let m = m.manifest.clone();
        let Some(spec) = self.state.config.scripts.get_mut(&fence) else {
            return;
        };
        if device {
            // Under `__devices`, which an import drops: what a `lan` request may reach is only
            // what the user typed on this computer. An empty box removes it.
            let devices =
                (spec.settings.entry(list::DEVICES)).or_insert_with(|| serde_json::json!({}));
            if let Some(map) = devices.as_object_mut() {
                map.remove(key);
                if let Some(host) = &host {
                    map.insert(key.to_string(), host.clone().into());
                }
            }
            spec.settings.remove(key);
            tracing::info!(%fence, key, host, "plugins: device address set");
        } else if secret {
            // Encrypted for this Windows account, under `__secrets`; an empty one is removed.
            // A plain value an older version kept under the key goes.
            spec.settings.remove(key);
            let text = value.as_str().unwrap_or_default();
            let sealed = pecofence_platform::dpapi::protect(text.as_bytes());
            let secrets =
                (spec.settings.entry(list::SECRETS)).or_insert_with(|| serde_json::json!({}));
            if let (Some(sealed), Some(map)) = (sealed, secrets.as_object_mut()) {
                map.remove(key);
                if !text.is_empty() {
                    let hex: String = sealed.iter().map(|b| format!("{b:02x}")).collect();
                    map.insert(key.to_string(), hex.into());
                }
            } else {
                return tracing::warn!(%fence, key, "plugins: secret setting not saved, it could not be encrypted");
            }
        } else {
            spec.settings.insert(key.to_string(), value.clone());
        }
        let settings = plugin_settings(&m, &spec.settings);
        tracing::info!(%fence, id = m.id, key, secret, "plugins: fence setting changed");
        self.state.mark_dirty();
        self.schedule_save();
        self.plugin_event(fence, "settings", settings);
        if device {
            // The box shows the address as it was kept (`http://…:8123/` becomes the host).
            self.push_settings_state();
        }
    }

    /// The page's actions on the plugin rows.
    pub(super) fn on_plugin_action(&mut self, name: &str, v: &serde_json::Value) {
        let id = v
            .get("id")
            .and_then(|i| i.as_str())
            .filter(|i| list::valid_id(i));
        tracing::info!(action = name, id, "plugins: page action");
        // Usage statistics: 安装 or 更新插件 was clicked (its warning opens), and the warning was
        // closed without its OK.
        if let ("pluginAsked" | "pluginDeclined", Some(id)) = (name, id) {
            let word = match name {
                "pluginAsked" => "started",
                _ => "failed.refused",
            };
            return self.count_plugin("plugin_install", id, word);
        }
        match (name, id) {
            ("pluginsRefresh", _) => self.fetch_plugins(),
            ("pluginInstall", Some(_)) if self.held_scripts_wait() => {
                self.settings_error(super::settings::scripts_held_text())
            }
            ("pluginInstall", Some(id)) => {
                // The warning showed this version and these permissions; when the index has
                // changed them since, the warning is shown again.
                let shown = v.get("shown").and_then(|s| s.as_str());
                let now = self.plugins.index.as_ref().and_then(|i| i.offer(id));
                let now = now.map(|e| list::shown_key(&e.manifest));
                if shown.is_none() || shown != now.as_deref() {
                    tracing::warn!(
                        id,
                        shown,
                        now,
                        "plugins: install refused, the warning showed another entry; shown again"
                    );
                    self.plugins.ask = Some(id.to_string());
                } else {
                    // Like the built-in examples, an install switches 小工具 on.
                    self.ensure_tool_on(pecofence_core::FenceTool::Script);
                    self.start_plugin_download(id, true);
                }
            }
            ("pluginAdd", Some(id)) if self.plugin(id).is_some() => {
                self.count_plugin("plugin_fence", id, "page");
                self.add_plugin_fence(id)
            }
            ("pluginUninstall", Some(id)) => {
                // The page's dialog asked, unless it named fewer notes than there are now.
                let shown = v["notes"].as_u64().unwrap_or(0) as usize;
                let asked = v["confirmed"] == true && shown >= self.plugin_notes(id);
                self.uninstall_plugin(id, asked)
            }
            ("pluginSetting", _) => self.set_plugin_setting(v),
            ("pluginKey" | "pluginItemRemove", _) => self.launch_page_action(name, v),
            ("pluginPage", Some(id)) => {
                if let Some(index) = &self.plugins.index {
                    let url = list::page_url(&index.commit, id);
                    let _ = pecofence_platform::shell::shell_execute(Path::new(&url), None, None);
                }
            }
            _ => {}
        }
        self.push_settings_state();
        // Asked once: a page opened later shows no warning by itself.
        self.plugins.ask = None;
    }

    /// 设置 › 小工具's plugin list: the installed plugins, then the others of the index (those
    /// taken down left out), each with what it may do and, when installed, its fences'
    /// settings.
    pub(super) fn plugins_json(&self) -> serde_json::Value {
        let (lang, app) = (i18n::language().tag(), env!("CARGO_PKG_VERSION"));
        let index = self.plugins.index.as_ref();
        let installed = &self.plugins.installed;
        let offered = index.map(|i| i.plugins.as_slice()).unwrap_or_default();
        let others = offered
            .iter()
            .filter(|e| {
                e.disabled.is_none() && !e.stand_in && !installed.contains_key(&e.manifest.id)
            })
            .map(|e| (None, Some(&e.manifest)));
        let rows = installed.values().map(|p| {
            let offered = index.and_then(|i| i.offer(&p.manifest.id));
            (Some(p), offered.map(|e| &e.manifest))
        });
        let texts = |t: &BTreeMap<String, String>| list::pick(t, lang).to_string();
        let rows: Vec<serde_json::Value> = rows
            .chain(others)
            .filter_map(|(mine, offered)| {
                let id = mine.map(|p| &p.manifest).or(offered)?.id.as_str();
                let reason = mine.and_then(|p| p.disabled.clone());
                let state = match (mine, offered) {
                    _ if self.plugins.busy.contains_key(id) => "busy",
                    (Some(_), _) if reason.is_some() => "disabled",
                    (Some(p), _) if p.newer => "newer",
                    (Some(p), Some(o)) if list::update_kind(&p.manifest, o, app) == Update::Confirm => "confirm",
                    (Some(_), _) if self.plugin_fences(id).is_empty() => "add",
                    (Some(_), _) => "installed",
                    (None, Some(o)) if list::needs_newer_app(o, app) => "newer",
                    (None, _) => "install",
                };
                // A row offering an update describes what it brings.
                let m = if state == "confirm" { offered? } else { mine.map(|p| &p.manifest).or(offered)? };
                // The warning of an update by another author names the one before.
                let before = mine.map(|p| &p.manifest.author).filter(|a| state == "confirm" && **a != m.author);
                let p = &m.permissions;
                // The settings form of each fence of the installed plugin.
                let form = mine.map(|mine| {
                    let settings: Vec<_> = mine.manifest.settings.iter().map(|s| serde_json::json!({
                        "key": s.key, "type": s.kind, "label": texts(&s.label),
                        "options": s.options.iter().map(|o| serde_json::json!({ "value": o.value, "label": texts(&o.label) })).collect::<Vec<_>>(),
                    })).collect();
                    let fences: Vec<_> = self.plugin_fences(id).into_iter().map(|f| {
                        let saved = self.state.config.scripts.get(&f).map(|s| s.settings.clone()).unwrap_or_default();
                        let title = self.state.fence(f).map(|f| f.title.clone()).unwrap_or_default();
                        let (items, keys) = self.launch_json(f, &mine.manifest);
                        serde_json::json!({ "id": f, "title": title, "values": plugin_settings(&mine.manifest, &saved), "items": items, "keys": keys })
                    }).collect();
                    (settings, fences)
                });
                let (settings, fences) = form.unwrap_or_default();
                Some(serde_json::json!({
                    "id": id, "name": texts(&m.name), "description": texts(&m.description),
                    "author": m.author, "authorBefore": before, "version": m.version, "installed": mine.is_some(), "layer": m.layer,
                    "network": p.network, "links": p.links, "system": p.system, "background": p.background,
                    "folders": format!("{:?}", p.folders).to_lowercase(), "notify": p.notify, "launch": p.launch, "drop": p.drop,
                    "commands": p.commands.iter().map(|c| list::pick(&c.title, lang)).collect::<Vec<_>>(),
                    "media": format!("{:?}", p.media).to_lowercase(), "apps": p.apps, "local": p.local,
                    "clipboard": format!("{:?}", p.clipboard).to_lowercase(),
                    // Interface 3: what the warning names besides.
                    "screen": p.screen, "pointer": p.pointer, "focus": p.focus, "camera": p.camera,
                    "microphone": p.microphone, "location": p.location, "webrtc": p.webrtc, "streams": p.streams, "mediakeys": p.mediakeys,
                    "commandKeys": p.commands.iter().filter_map(|c| Some([c.key.clone()?, list::pick(&c.title, lang).to_string()])).collect::<Vec<_>>(),
                    "state": state, "reason": reason, "page": index.is_some(),
                    // The SHA-256 of its picture in the index; the page asks for the picture.
                    "picture": index.and_then(|i| i.offer(id)?.picture(lang)).map(|f| &f.sha256),
                    "notes": mine.map(|_| self.plugin_notes(id)),
                    "settings": settings, "fences": fences, "shown": list::shown_key(m),
                }))
            })
            .collect();
        let status = match self.plugins.status {
            Status::Idle | Status::Loading => "loading",
            Status::Offline => "offline",
            Status::Unverified => "unverified",
            Status::Ready => "ready",
        };
        serde_json::json!({ "status": status, "held": self.held_scripts_wait(), "open": self.plugins.open, "ask": self.plugins.ask, "list": rows })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_failed_address_is_logged_with_a_reason_in_fixed_words() {
        use super::{failure, status_of};
        let cases = [
            (
                "no answer from https://a/b within 8 s",
                "no answer in time",
                None,
            ),
            (
                "https://a/b took longer than 120 s",
                "no answer in time",
                None,
            ),
            (
                "HTTP 404 from https://a/b",
                "another status than 200",
                Some(404),
            ),
            ("WinHttpSendRequest: 0x80072EFE", "no connection", None),
            (
                "no signature: HTTP 404 from https://a/b.sig",
                "signature",
                None,
            ),
            ("the signature does not match", "signature", None),
            (
                "an older index (serial 3, the one kept has 5)",
                "older than the one kept",
                None,
            ),
            (
                "https://a/b is larger than 10 bytes",
                "not as expected",
                None,
            ),
            ("expected value at line 1 column 1", "not as expected", None),
        ];
        for (error, reason, status) in cases {
            assert_eq!(
                (failure(error), status_of(error)),
                (reason, status),
                "{error}"
            );
        }
    }

    #[test]
    fn an_installed_plugin_that_needs_a_newer_pecofence_is_not_usable() {
        use super::read_installed;
        let root = std::env::temp_dir().join(format!("pecofence-min-{}", std::process::id()));
        let place = |id: &str, min: &str, api: u32| {
            let dir = root.join(id).join("1.0.0");
            std::fs::create_dir_all(&dir).unwrap();
            let manifest = serde_json::json!({
                "id": id, "version": "1.0.0", "api": api, "name": { "en": "Test" },
                "description": { "en": "A test plugin." }, "author": "tester", "minPecoFence": min,
            });
            std::fs::write(dir.join("plugin.json"), manifest.to_string()).unwrap();
            std::fs::write(dir.join("main.js"), "pf.show({ rows: [] });").unwrap();
            std::fs::write(root.join(id).join("current.txt"), "1.0.0").unwrap();
        };
        place("old-enough", "0.5.0", 1);
        place("this-version", env!("CARGO_PKG_VERSION"), 1);
        place("needs-newer", "99.0.0", 1);
        place("newer-interface", "0.5.0", 99);
        for (id, usable) in [
            ("old-enough", true),
            ("this-version", true),
            ("needs-newer", false),
            ("newer-interface", false),
        ] {
            let p = read_installed(&root, id).expect(id);
            // Its code is there either way: only the version keeps it from running.
            assert!(p.ready, "{id}");
            assert_eq!((p.usable(), p.newer), (usable, !usable), "{id}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_file_written_whole_replaces_the_one_before_and_leaves_no_temporary_file() {
        let dir = std::env::temp_dir().join(format!("pf-whole-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("index.json");
        super::write_whole(&path, b"first").unwrap();
        // A second name of the file before: written in place, it would read "second" too.
        let before = dir.join("before.json");
        std::fs::hard_link(&path, &before).unwrap();
        super::write_whole(&path, b"second").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
        assert_eq!(std::fs::read_to_string(&before).unwrap(), "first");
        assert!(!dir.join("index.json.new").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
