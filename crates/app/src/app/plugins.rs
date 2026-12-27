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

use super::local_plugin;
use super::{App, HWND};
use pecofence_core::i18n;
use pecofence_core::plugins::{self as list, Entry, Index, Manifest, Update};
use pecofence_core::{FenceId, LocalRegistration, PluginInventory};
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
    pub(super) local_source: bool,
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

/// Manifest fields shared by a store card and the local installation permission dialog.
fn manifest_details(m: &Manifest) -> serde_json::Value {
    let lang = i18n::language().tag();
    let texts = |t: &BTreeMap<String, String>| list::pick(t, lang).to_string();
    let p = &m.permissions;
    serde_json::json!({
        "id": m.id, "name": texts(&m.name), "description": texts(&m.description),
        "author": m.author, "version": m.version, "layer": m.layer,
        "network": p.network, "links": p.links, "system": p.system, "background": p.background,
        "folders": format!("{:?}", p.folders).to_lowercase(), "notify": p.notify, "launch": p.launch, "drop": p.drop,
        "commands": p.commands.iter().map(|c| list::pick(&c.title, lang)).collect::<Vec<_>>(),
        "media": format!("{:?}", p.media).to_lowercase(), "apps": p.apps, "local": p.local,
        "clipboard": format!("{:?}", p.clipboard).to_lowercase(),
        // Interface 3: what the warning names besides.
        "screen": p.screen, "pointer": p.pointer, "focus": p.focus, "camera": p.camera,
        "microphone": p.microphone, "location": p.location, "webrtc": p.webrtc,
        "streams": p.streams, "mediakeys": p.mediakeys,
        "fileManager": p.file_manager.as_ref().map(|f| &f.programs),
        "fileManagerAsk": p.file_manager.as_ref().map(|f| &f.ask),
        "commandKeys": p.commands.iter().filter_map(|c| Some([c.key.clone()?, list::pick(&c.title, lang).to_string()])).collect::<Vec<_>>(),
    })
}

impl Installed {
    fn granted_folder_writes_at(&self, path: &Path) -> bool {
        self.local_source && self.dir == path && self.manifest.permissions.folders.writes()
    }

    /// Its main file is there, the index has not taken it down and this PecoFence is new
    /// enough for it: a fence can run it.
    pub(super) fn usable(&self) -> bool {
        self.ready && self.disabled.is_none() && !self.newer
    }

    /// It brings a file manager to 对话框跳转 and has no fence.
    pub(super) fn has_no_fence(&self) -> bool {
        self.manifest.permissions.file_manager.is_some()
    }
}

#[derive(Default)]
pub(super) struct Plugins {
    root: PathBuf,
    pub(super) managing: HashSet<String>,
    pending_retained: HashSet<String>,
    index: Option<Index>,
    status: Status,
    /// The installed plugins by id: the one table the fences, the light layer and the settings
    /// page read.
    pub(super) installed: BTreeMap<String, Installed>,
    /// Downloads under way: the plugin and the download's number. A result whose number is no
    /// longer here (uninstalled or taken down meanwhile) is dropped.
    busy: HashMap<String, u64>,
    downloads: u64,
    local_request: Option<uuid::Uuid>,
    restoring: HashMap<String, uuid::Uuid>,
    local_preview: Option<(local_plugin::Prepared, Option<String>)>,
    /// The watched folders of the local light plugins, by plugin (`sync_local_watches`).
    watches: HashMap<String, (PathBuf, pecofence_platform::watcher::DirWatcher)>,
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
    Local(
        uuid::Uuid,
        Result<Box<local_plugin::Prepared>, local_plugin::Refused>,
    ),
    Restored(LocalRestore, Option<Box<Manifest>>),
    /// A local light plugin's main.js or plugin.json was saved: its folder as read again.
    Changed(String, Result<Box<Manifest>, local_plugin::Refused>),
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

struct LocalRestore {
    id: String,
    path: PathBuf,
    key: String,
    request: uuid::Uuid,
}

fn clear_unconfirmed_folders(
    config: &mut pecofence_core::Config,
    id: &str,
    previously_writable: bool,
    writes: bool,
) -> bool {
    if !writes || previously_writable {
        return false;
    }
    let dropped = config.drop_plain_secrets(|plugin, key| plugin == id && key == "__folders");
    if dropped > 0 {
        tracing::info!(
            id,
            dropped,
            "plugins: folders read became readwrite, the folders picked before are dropped"
        );
    }
    dropped > 0
}

impl LocalRestore {
    fn verify(&self) -> Option<Box<Manifest>> {
        let m = match local_plugin::from_dir(&self.path) {
            Ok(m) => m,
            Err((reason, _)) => {
                tracing::info!(reason, "plugins: a local plugin's folder no longer loads");
                return None;
            }
        };
        let same = m.id == self.id && list::shown_key(&m) == self.key;
        if !same {
            let reason = "its plugin.json is not the approved one any more";
            tracing::info!(reason, "plugins: a local plugin's folder no longer loads");
        }
        same.then(|| Box::new(m))
    }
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

fn activate_files(temp: &Path, dir: &Path, version: &str) -> std::io::Result<()> {
    let to = dir.join(version);
    let _ = std::fs::remove_dir_all(&to);
    std::fs::create_dir_all(dir)?;
    std::fs::rename(temp, &to)?;
    write_current(dir, version)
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
    let running = list::running_version();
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
        local_source: false,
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
    /// Recheck immediately before activation: the store index or the installed version
    /// can change while a local confirmation is open.
    fn local_before(
        &self,
        manifest: &Manifest,
        registered: bool,
    ) -> Result<Option<String>, local_plugin::Refused> {
        let id = manifest.id.as_str();
        if self.busy.contains_key(id) || self.managing.contains(id) {
            return Err((
                "another install of this id is under way",
                i18n::format("{0}：另一次安装正在进行。", &[id.to_string()]),
            ));
        }
        if let Some(mine) = self.installed.get(id) {
            if !mine.local_source {
                return Err((
                    "a store plugin of this id is installed",
                    i18n::format(
                        "插件商店的“{0}”已经装在这台电脑上。请先卸载它，或者给本地插件换一个 id。",
                        &[id.to_string()],
                    ),
                ));
            }
            return Ok(Some(mine.manifest.version.clone()));
        }
        if registered {
            return Ok(None);
        }
        if matches!(id, "clock" | "notes" | "pc-status" | "weather" | "github")
            || self.index.as_ref().is_some_and(|i| i.get(id).is_some())
            || self.root.join(id).exists()
        {
            return Err((
                "the id belongs to a plugin of the store",
                i18n::format(
                    "“{0}”这个 id 已经被插件商店里的插件占用，请给本地插件换一个 id。",
                    &[id.to_string()],
                ),
            ));
        }
        Ok(None)
    }

    /// The installed plugins next to configuration `config`, and the last good index. A plugin
    /// that index takes down is taken down now (no fence runs yet).
    pub(super) fn load(config: &Path) -> Self {
        let root = config.parent().unwrap_or(Path::new(".")).join("plugins");
        let saved = std::fs::read(root.join("index.json")).ok();
        let index = saved
            .and_then(|b| list::parse_index(&b).ok())
            .map(|(i, _)| i);
        let mut p = Plugins {
            pending_retained: std::fs::read_dir(root.with_file_name("plugins-retained"))
                .into_iter()
                .flatten()
                .flatten()
                .filter(|d| {
                    std::fs::read_dir(d.path())
                        .into_iter()
                        .flatten()
                        .flatten()
                        .any(|source| source.path().join("metadata.json").is_file())
                })
                .filter_map(|d| d.file_name().into_string().ok())
                .collect(),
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
            if let Some(why) = why.filter(|_| {
                p.installed
                    .get(&id)
                    .is_some_and(|i| !i.local_source && i.disabled.is_none())
            }) {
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

    /// The log file of local plugin `id`, for its author (`light_host::dev_log`).
    pub(super) fn local_log(&self, id: &str) -> PathBuf {
        let logs = self.root.with_file_name("local-plugin-logs");
        logs.join(format!("{id}.log"))
    }

    fn approval(&self, id: &str) -> PathBuf {
        self.root
            .with_file_name("local-plugin-approvals")
            .join(format!("{id}.json"))
    }

    fn record_approval(&self, reg: &LocalRegistration, m: &Manifest) -> Result<(), String> {
        let file = self.approval(&m.id);
        let bytes =
            serde_json::to_vec(&(&reg.path, list::shown_key(m))).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(file.parent().unwrap())
            .and_then(|()| write_whole(&file, &bytes))
            .map_err(|e| e.to_string())
    }

    /// A registration from another computer describes a path; only a locally confirmed
    /// path and manifest can run. Keep missing registrations for relinking.
    fn begin_restores(&mut self, inventory: &mut PluginInventory) -> Vec<LocalRestore> {
        self.restoring.clear();
        let mut jobs = Vec::new();
        // A plugin in the plugins folder keeps its id: a registration of the same id (an edited
        // or imported configuration) is dropped.
        let store = |id: &String| self.installed.get(id).is_some_and(|p| !p.local_source);
        inventory.local.retain(|id, _| !store(id));
        for (id, reg) in &inventory.local {
            // Read again below: what runs is what was approved and is still there.
            self.installed.remove(id);
            if !list::valid_id(id) || !list::valid_plain_name(id) || !reg.path.is_absolute() {
                continue;
            }
            let Ok(bytes) = std::fs::read(self.approval(id)) else {
                tracing::info!(
                    id,
                    "plugins: local plugin listed without an approval, not run"
                );
                continue;
            };
            let Ok((approved_path, key)) = serde_json::from_slice::<(PathBuf, String)>(&bytes)
            else {
                continue;
            };
            if reg.path != approved_path {
                tracing::info!(
                    id,
                    "plugins: local plugin approved at another path, not run"
                );
                continue;
            }
            let request = uuid::Uuid::new_v4();
            self.restoring.insert(id.clone(), request);
            jobs.push(LocalRestore {
                id: id.clone(),
                path: approved_path,
                key,
                request,
            });
        }
        jobs
    }

    fn finish_restore(&mut self, job: LocalRestore, manifest: Option<Box<Manifest>>) -> bool {
        if self.restoring.get(&job.id) != Some(&job.request) {
            return false;
        }
        self.restoring.remove(&job.id);
        let Some(m) = manifest else { return false };
        self.register_local(job.path, *m);
        true
    }

    fn register_local(&mut self, dir: PathBuf, manifest: Manifest) {
        self.restoring.remove(&manifest.id);
        self.installed.insert(
            manifest.id.clone(),
            Installed {
                manifest,
                dir,
                local_source: true,
                ready: true,
                disabled: None,
                failed: None,
                // One that needs a newer PecoFence is refused before it is registered
                // (`local_plugin::local_manifest`).
                newer: false,
            },
        );
    }

    fn remove_local_registration(
        &mut self,
        inventory: &mut PluginInventory,
        id: &str,
    ) -> std::io::Result<()> {
        if let Err(e) = std::fs::remove_file(self.approval(id))
            && e.kind() != std::io::ErrorKind::NotFound
        {
            return Err(e);
        }
        self.restoring.remove(id);
        inventory.local.remove(id);
        self.installed.remove(id);
        Ok(())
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
        self.plugins.pending_retained = read.pending_retained;
        self.sync_file_managers();
    }

    /// 对话框跳转 knows the file managers of the plugins that are installed now, a local
    /// plugin's before one of the store.
    pub(super) fn sync_file_managers(&self) {
        let of = |local: bool| {
            let mine = move |p: &&Installed| p.usable() && p.local_source == local;
            (self.plugins.installed.values().filter(mine)).filter_map(move |p| {
                let id = &p.manifest.id;
                Some(crate::file_managers::Manager {
                    plugin: id.clone(),
                    about: p.manifest.permissions.file_manager.clone()?,
                    dir: p.dir.clone(),
                    log: local.then(|| self.plugins.local_log(id)),
                })
            })
        };
        crate::file_managers::set(of(true).chain(of(false)).collect());
    }

    pub(super) fn drop_external_registrations(&mut self) {
        let local: Vec<_> = self
            .plugins
            .installed
            .iter()
            .filter(|(_, p)| p.local_source)
            .map(|(id, _)| id.clone())
            .collect();
        for id in local {
            for fence in self.plugin_fences(&id) {
                self.stop_script(fence);
                // Its page, shown or kept for its hidden tab.
                if let Some(w) = self.window_for(fence) {
                    w.drop_web(fence);
                }
            }
            self.plugins.reload(&id);
        }
        self.sync_local_watches();
    }

    pub(super) fn restore_plugin_inventory(&mut self) {
        let pending: Vec<_> = self
            .plugins
            .pending_retained
            .iter()
            .filter(|id| {
                // A hand-placed folder with a matching manifest is not a store install.
                self.plugin(id).is_some_and(|p| {
                    !p.local_source
                        && self
                            .state
                            .config
                            .plugins
                            .retained
                            .get(*id)
                            .is_some_and(|i| p.retention_key().as_ref() == Some(&i.owner))
                })
            })
            .cloned()
            .collect();
        for id in pending {
            self.plugins.pending_retained.remove(&id);
            self.restore_retention(&id, false);
        }
        let before = self.state.config.plugins.clone();
        for job in self.plugins.begin_restores(&mut self.state.config.plugins) {
            let id = job.id.clone();
            if !self.run_plugin_job(move |done| {
                let manifest = job.verify();
                done(Done::Restored(job, manifest));
            }) {
                self.plugins.restoring.remove(&id);
            }
        }
        if before != self.state.config.plugins {
            self.state.mark_dirty();
            self.schedule_save();
        }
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
        if self.plugins.managing.contains(id) {
            return None;
        }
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
        if spec.held || !self.state.config.settings.tools.enabled {
            return None;
        }
        let id = plugin_id(&spec.path)?;
        let p = self.plugin(id).filter(|p| p.manifest.layer == "web")?;
        p.usable().then(|| crate::web_plugin::Plugin {
            id: id.to_string(),
            profile: self.plugin_profile(id),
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

    pub(super) fn plugin_fences(&self, id: &str) -> Vec<FenceId> {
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
            Some(p) if p.has_no_fence() => Some(i18n::text("这个插件没有内容可以显示：它让“打开”和“保存”对话框跳到另一个文件管理器里打开的文件夹。").to_string()),
            Some(p) if p.ready => None,
            // A local plugin that is listed and does not run (checked at the start, or after
            // a saved plugin.json): why, and where it is loaded again.
            None if self.state.config.plugins.local.contains_key(id)
                && !self.plugins.restoring.contains_key(id) =>
            {
                let text = i18n::text(
                    "这个本地插件没有运行：文件夹不在了，或者 plugin.json 要的权限变了。请在 设置 › 小工具 里用“加载本地插件…”再加载一次。",
                );
                Some(text.to_string())
            }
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
        let installed = self
            .plugins
            .installed
            .values()
            .filter(|p| !p.local_source)
            .count();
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
        let store_id = !self.plugin(id).is_some_and(|p| p.local_source)
            && index.is_some_and(|i| i.get(id).is_some());
        let id = match store_id {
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
    fn run_plugin_job(&self, job: impl FnOnce(&dyn Fn(Done)) + Send + 'static) -> bool {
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
            return false;
        }
        true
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
                Done::Local(request, result) => self.preview_local(request, result),
                Done::Restored(job, manifest) => {
                    let id = job.id.clone();
                    // Not as approved: its folder is gone, or its plugin.json is another one.
                    let as_approved = manifest.is_some();
                    let runs = self.plugins.finish_restore(job, manifest);
                    tracing::info!(id, as_approved, runs, "plugins: local plugin checked");
                    if runs {
                        self.drop_plain_secrets();
                        if self.plugins.pending_retained.remove(&id)
                            && self.retention_choice(&id).is_some()
                        {
                            self.restore_retention(&id, false);
                            self.sync_local_watches();
                            continue;
                        }
                        self.sync_plugin_keys();
                        self.sync_local_watches();
                        // A light plugin's fence starts its main.js now (the start of every
                        // script came before the folder was checked); a web plugin's page
                        // starts with its view.
                        for fence in self.plugin_fences(&id) {
                            self.start_script(fence);
                            self.push_tool_view(self.state.host_of(fence));
                        }
                    }
                }
                Done::Changed(id, read) => self.local_changed(&id, read.map(|m| *m)),
                Done::Downloaded(id, n, by_user, result) => {
                    self.plugin_downloaded(&id, n, by_user, result);
                    self.migrate_tools(false);
                }
            }
        }
        if changed {
            self.sync_file_managers();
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
        let app = list::running_version();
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
            if mine.local_source {
                continue;
            }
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
        if self.plugins.busy.contains_key(id)
            || self.plugins.managing.contains(id)
            || self.state.config.plugins.local.contains_key(id)
            || self.plugin(id).is_some_and(|p| p.local_source)
        {
            return;
        }
        let mine = self.plugin(id);
        if self.state.config.plugins.retained.get(id).is_some_and(|i| {
            entry.manifest.data_retention.is_none()
                || i.owner
                    != super::plugin_retention::key(&pecofence_core::plugin_retention::Source {
                        id: id.into(),
                        author: entry.manifest.author.clone(),
                        local: None,
                    })
        }) || mine.is_some_and(|p| {
            p.manifest.data_retention.is_some()
                && (p.manifest.author != entry.manifest.author
                    || entry.manifest.data_retention.is_none())
        }) {
            return self
                .settings_error(i18n::text("请先移除原插件，以免将保留的数据交给其他来源。"));
        }
        let app = list::running_version();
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
            || self
                .plugin(id)
                .is_some_and(|p| p.local_source || p.disabled.is_some())
            || self.state.config.plugins.local.contains_key(id);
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
            Ok(()) => self.start_installed_plugin(
                id,
                &fences,
                by_user,
                before.is_none(),
                commands_before.as_deref(),
            ),
        }
    }

    fn start_installed_plugin(
        &mut self,
        id: &str,
        fences: &[FenceId],
        by_user: bool,
        first: bool,
        commands_before: Option<&[list::Command]>,
    ) {
        if self.plugin(id).is_some_and(Installed::has_no_fence) {
            tracing::info!(
                id,
                by_user,
                "plugins: installed, a file manager without a fence"
            );
            return;
        }
        if !first
            && let Some((owner, _)) = self.retention_choice(id)
            && !self.state.config.plugins.retained.contains_key(id)
        {
            // An upgrade of an existing install keeps its browser profile.
            self.state.config.plugins.retained.insert(
                id.into(),
                pecofence_core::RetainedInstall {
                    owner,
                    profile: None,
                },
            );
            self.state.mark_dirty();
            self.schedule_save();
        }
        if first && self.retention_choice(id).is_some() {
            self.restore_retention(id, by_user);
        } else if fences.is_empty() && by_user && first {
            self.add_plugin_fence(id);
        } else {
            tracing::info!(
                id,
                by_user,
                fences = fences.len(),
                "plugins: installed, its fences start again"
            );
            // A web plugin's page, its rules and its main.js are the new version's; a command
            // the update brings with its own shortcut gets it where it has none.
            for &fence in fences {
                self.seed_plugin_keys(fence, commands_before);
                self.restart_web_page(fence);
                self.start_script(fence);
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
        if let Err(e) = activate_files(temp, &dir, version) {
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
        let previously_writable = self
            .plugin(id)
            .is_some_and(|p| p.manifest.permissions.folders.writes());
        self.plugins.reload(id);
        if before.is_none() && self.retention_choice(id).is_none() {
            // An opt-in reinstall always has a fresh profile.
            crate::web_plugin::keep_profile(id);
        }
        self.drop_plain_secrets();
        // Folders picked for reading are no folders to write in: the user picks them again, in
        // every fence of the plugin (of every layout) and in the snapshots' copies.
        let writes = self
            .plugin(id)
            .is_some_and(|p| p.manifest.permissions.folders.writes());
        if clear_unconfirmed_folders(&mut self.state.config, id, previously_writable, writes) {
            self.state.mark_dirty();
            self.schedule_save();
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
        // An update can be the first opt-in. Rolling back also rolls back its inventory
        // marker, otherwise the old version could never be uninstalled.
        if self
            .plugin(&id)
            .is_some_and(|p| p.manifest.data_retention.is_none())
            && let Some(install) = self.state.config.plugins.retained.remove(&id)
        {
            self.state
                .config
                .plugins
                .delete_on_uninstall
                .remove(&install.owner);
            self.state.mark_dirty();
            self.schedule_save();
        }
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
    pub(super) fn add_plugin_fence(&mut self, id: &str) {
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

    /// A fence of plugin `id` titled after it, placed near (`x`, `y`). It is made 280 by
    /// 240 DIPs, before its plugin has shown anything; once its first rows are drawn it
    /// becomes as tall as they are and 16 DIPs more ([`Self::fit_first_rows`]).
    fn plugin_fence_at(&mut self, id: &str, x: i32, y: i32) -> Option<FenceId> {
        let rect = self.place_new_tool(280.0, 240.0, x, y);
        let title = self.plugin_name(id);
        let tool = super::tools::NewTool::Script(format!("plugin:{id}"));
        let made = self.create_tool_fence(tool, Some(&title), Some(rect), x, y);
        if let Some(w) = made.and_then(|fence| self.fences.get(&fence)) {
            w.fit_first_rows();
        }
        made
    }

    /// A new plugin fence drew its first rows (`FirstRowsDrawn`): it takes the height they
    /// need, `height` px, at most down to its work area's bottom. Not when it was rolled up
    /// meanwhile. (Also a fence that is too short for a message of PecoFence's own.) `fence`
    /// is the fence its window shows. A window with several tabs has one size for all of
    /// them and keeps it: a plugin's wish for a height counts only in a window of its own.
    pub(super) fn fit_first_rows(&mut self, fence: FenceId, height: i32) {
        let tabs = self.state.tabs_of(self.state.host_of(fence)).len();
        if tabs > 1 {
            tracing::info!(%fence, tabs, height, "plugins: a fence's first rows ask for a height, its window has other tabs and keeps its height");
            return;
        }
        let Some(w) = self.fences.get(&fence) else {
            return;
        };
        let r = w.rect();
        let work = (self.state.work_areas.iter())
            .find(|a| r.left >= a.left && r.left < a.right && r.top >= a.top && r.top < a.bottom);
        let to_h = work.map_or(height, |a| height.min(a.bottom - r.top));
        let from_h = r.bottom - r.top;
        let rolled = w.is_rolled();
        tracing::info!(%fence, from_h, to_h, rolled, "plugins: a new fence takes the height of its first rows");
        if rolled || to_h == from_h || to_h <= 0 {
            return;
        }
        let rect = w.apply_height(to_h, !self.fits_at_once);
        self.record_bounds(fence, rect, false, to_h, "first rows");
        self.schedule_save();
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
        let fences: HashSet<_> = if self.state.config.plugins.local.contains_key(id) {
            self.state
                .local_plugin_fences(id)
                .into_iter()
                .map(|(_, fence)| fence)
                .collect()
        } else {
            self.plugin_fences(id).into_iter().collect()
        };
        let notes = self.state.config.notes.iter();
        notes
            .filter(|(f, text)| fences.contains(f) && !text.trim().is_empty())
            .count()
    }

    fn plugin_removal_prompt(&self, id: &str, local: bool, notes: usize) -> String {
        if let Some((_, erase)) = self.retention_choice(id) {
            let question = if erase {
                "移除“{0}”？将永久删除所有栅栏的私有数据和以前保留的数据，包括笔记、图片、草稿和路径记录。外部文件夹、项目文件和导出的备份不会删除。"
            } else {
                "移除“{0}”的所有栅栏？将保留私有数据以供重新安装时恢复。文件夹授权、凭据和浏览器数据会清除。"
            };
            return i18n::format(question, &[self.plugin_name(id)]);
        }
        if self.plugin(id).is_some_and(Installed::has_no_fence) {
            let text = "移除“{0}”？以后对话框不能再跳到这个文件管理器里打开的文件夹。";
            return i18n::format(text, &[self.plugin_name(id)]);
        }
        let message = match (local, notes > 0) {
            (true, false) => {
                "从 PecoFence 移除“{0}”？它的栅栏和保存的数据会被删除，源文件夹会保留。"
            }
            (true, true) => {
                "从 PecoFence 移除“{0}”？它的栅栏和保存的数据会被删除，包括 {1} 个便签里的文字。源文件夹会保留。"
            }
            (false, false) => "卸载“{0}”？它的栅栏和它保存的数据都会删掉。",
            (false, true) => "卸载“{0}”？它的栅栏和它保存的数据都会删掉，包括 {1} 个便签里的文字。",
        };
        i18n::format(message, &[self.plugin_name(id), notes.to_string()])
    }

    /// Uninstalls plugin `id`; `confirmed`: the page's dialog asked already, else a box asks.
    fn uninstall_plugin(&mut self, id: &str, confirmed: bool) {
        if self.plugins.managing.contains(id) {
            return;
        }
        if self.state.config.plugins.retained.contains_key(id)
            && self.retention_choice(id).is_none()
        {
            return self.settings_error(i18n::text("请重新加载原插件后再管理它的数据。"));
        }
        let owner = self
            .settings
            .as_ref()
            .map_or(self.control.hwnd(), |h| h.hwnd());
        let local = self.state.config.plugins.local.contains_key(id);
        let fences = if local {
            self.state.local_plugin_fences(id)
        } else {
            self.plugin_fences(id)
                .into_iter()
                .map(|f| (self.state.layout, f))
                .collect()
        };
        let notes = self.plugin_notes(id);
        tracing::info!(
            id,
            fences = fences.len(),
            notes,
            confirmed,
            "plugins: uninstall asked"
        );
        if !confirmed
            && !window::confirm(
                owner,
                &self.plugin_removal_prompt(id, local, notes),
                i18n::text(if local { "移除" } else { "卸载" }),
            )
        {
            return;
        }
        let cancelled = self.plugins.busy.remove(id);
        tracing::info!(id, fences = fences.len(), ?cancelled, "plugins: uninstall");
        if let Some((_, erase)) = self.retention_choice(id) {
            return self.begin_retention(id, erase);
        }
        self.finish_uninstall(id, false);
    }

    pub(super) fn finish_uninstall(&mut self, id: &str, managed: bool) {
        let local = self.state.config.plugins.local.contains_key(id);
        let fences = if local || managed {
            self.state.local_plugin_fences(id)
        } else {
            self.plugin_fences(id)
                .into_iter()
                .map(|f| (self.state.layout, f))
                .collect()
        };
        let profile = self.plugin_profile(id);
        let choice = self.retention_choice(id);
        self.count_plugin("plugin_uninstall", id, "");
        if local
            && let Err(e) = self
                .plugins
                .remove_local_registration(&mut self.state.config.plugins, id)
        {
            // The installation is still approved. Bring its parked files back before
            // restarting the stopped fences so a retry cannot collide with the archive.
            if managed {
                self.restore_retention(id, false);
            }
            return self.settings_error(&e.to_string());
        }
        self.plugins.trial.remove(id);
        for (layout, fence) in fences {
            if layout != self.state.layout {
                self.state.delete_fence_in_layout(layout, fence);
                continue;
            }
            self.close_plugin_input(fence);
            self.stop_script(fence);
            self.delete_fence(fence);
        }
        crate::web_plugin::delete_profile(&profile);
        self.state.config.plugins.retained.remove(id);
        if let Some((key, _)) = choice {
            // A previously deleted fence's undo step also carries its old folder grants.
            use super::undo::{UndoNotice, UndoStep};
            let belongs = |fence: &FenceId| {
                self.state
                    .config
                    .scripts
                    .get(fence)
                    .is_some_and(|spec| plugin_id(&spec.path) == Some(id))
            };
            self.undo.retain(|step| match step {
                UndoStep::Deleted(d) => !belongs(&d.fence.id),
                UndoStep::NoteLine { fence, .. } => !belongs(fence),
                _ => true,
            });
            if matches!(&self.undo_notice, Some((_, UndoNotice::Deleted(f))) if belongs(f))
                && let Some((notice, _)) = self.undo_notice.take()
            {
                notice.leave();
            }
            self.state.config.plugins.delete_on_uninstall.remove(&key);
            pecofence_core::plugin_retention::purge(&mut self.state.config, id);
        }
        self.forget_light(id);
        let _ = std::fs::remove_file(self.plugins.local_log(id));
        self.sync_local_watches();
        let mut dirs = Vec::new();
        if !managed {
            dirs.push(self.plugins_data().join(id));
        }
        if !local {
            dirs.push(self.plugins.root.join(id));
        }
        for dir in dirs {
            if let Err(e) = remove_dir(&dir) {
                tracing::warn!(id, dir = %dir.display(), error = %e, "plugins: folder not removed");
            }
        }
        if !local {
            self.plugins.reload(id);
        }
        self.sync_file_managers();
        self.state.mark_dirty();
        self.schedule_save();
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
            .flat_map(|(f, s)| {
                [
                    f.to_string(),
                    pecofence_core::plugin_retention::data_id(*f, s).to_string(),
                ]
            })
            .collect();
        let mut pending = self.plugins.managing.clone();
        pending.extend(self.plugins.pending_retained.iter().cloned());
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
            let data: usize = plugins
                .filter(|p| !pending.contains(p.file_name().to_string_lossy().as_ref()))
                .filter_map(|p| {
                    let _held = super::local_plugin::pin_dirs(&p.path()).ok()?;
                    Some(remove_stale(&p.path(), named))
                })
                .sum();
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

    pub(super) fn clear_local_preview(&mut self) {
        self.plugins.local_request = None;
        self.plugins.local_preview = None;
    }

    /// 加载本地插件…: the user picks the folder of a web plugin; it is read off the UI thread and
    /// the question comes with what its plugin.json declares (`preview_local`).
    fn pick_local(&mut self) {
        if self.held_scripts_wait() {
            return self.settings_error(super::settings::scripts_held_text());
        }
        self.clear_local_preview();
        let owner = self.settings.as_ref().map(|h| h.hwnd());
        let title = i18n::text("选择插件所在的文件夹");
        match pecofence_platform::filedialog::pick_folder(owner, title) {
            Ok(Some(source)) => {
                tracing::info!("plugins: local source picked");
                let request = uuid::Uuid::new_v4();
                self.plugins.local_request = Some(request);
                self.run_plugin_job(move |done| {
                    done(Done::Local(
                        request,
                        local_plugin::prepare(source).map(Box::new),
                    ));
                });
            }
            Ok(None) => tracing::info!("plugins: local source not picked"),
            Err(e) => self.local_error(("the folder dialog failed", e.to_string())),
        }
    }

    /// A folder is not loaded as a local plugin: `reason` goes to the log (a fixed sentence,
    /// which the shareable log keeps), the text to Settings.
    fn local_error(&self, (reason, why): local_plugin::Refused) {
        tracing::info!(reason, why, "plugins: local plugin not loaded");
        self.settings_error(&i18n::format("无法加载本地插件：{0}", &[why]));
    }

    fn preview_local(
        &mut self,
        request: uuid::Uuid,
        result: Result<Box<local_plugin::Prepared>, local_plugin::Refused>,
    ) {
        if self.plugins.local_request != Some(request) {
            return;
        }
        let Some(host) = &self.settings else { return };
        let preview = match result {
            Ok(p) => *p,
            Err(why) => return self.local_error(why),
        };
        let before = match self.plugins.local_before(
            &preview.manifest,
            self.state
                .config
                .plugins
                .local
                .contains_key(&preview.manifest.id),
        ) {
            Ok(before) => before,
            Err(why) => return self.local_error(why),
        };
        let mut p = manifest_details(&preview.manifest);
        p["token"] = serde_json::json!(request);
        p["sourcePath"] = serde_json::json!(preview.source);
        p["authorBefore"] = serde_json::json!(
            self.plugin(&preview.manifest.id)
                .map(|p| &p.manifest.author)
                .filter(|a| **a != preview.manifest.author)
        );
        p["state"] = serde_json::json!(if before.is_some() {
            "confirm"
        } else {
            "install"
        });
        host.post_json(&serde_json::json!({"type": "localPluginPreview", "plugin": p}).to_string());
        tracing::info!(
            id = preview.manifest.id,
            again = before.is_some(),
            "plugins: local plugin read, the question shows"
        );
        self.plugins.local_preview = Some((preview, before));
    }

    fn confirm_local(&mut self) {
        if let Some((preview, expected)) = self.plugins.local_preview.take() {
            self.load_local(preview, expected, false);
        }
    }

    /// Loads the local plugin the question showed. `folders_saved`: the configuration without
    /// its old folder grants is in its file (the second call, from `after_save`).
    fn load_local(
        &mut self,
        preview: local_plugin::Prepared,
        expected: Option<String>,
        folders_saved: bool,
    ) {
        if self.held_scripts_wait() {
            return self.settings_error(super::settings::scripts_held_text());
        }
        match self.plugins.local_before(
            &preview.manifest,
            self.state
                .config
                .plugins
                .local
                .contains_key(&preview.manifest.id),
        ) {
            Err(why) => return self.local_error(why),
            Ok(now) if now != expected => {
                return self.local_error((
                    "the installed version changed since the question",
                    i18n::text("已安装的版本在确认之后变了，请重新加载。").into(),
                ));
            }
            Ok(_) => {}
        }
        let id = &preview.manifest.id;
        let commands = self
            .plugin(id)
            .map(|p| p.manifest.permissions.commands.clone());
        let target = preview.source.clone();
        if let Some(kept) = self.state.config.plugins.retained.get(id) {
            let source = pecofence_core::plugin_retention::Source {
                id: id.clone(),
                author: preview.manifest.author.clone(),
                local: Some(target.clone()),
            };
            if preview.manifest.data_retention.is_none()
                || super::plugin_retention::key(&source) != kept.owner
            {
                return self
                    .settings_error(i18n::text("请先移除原插件，以免将保留的数据交给其他来源。"));
            }
        }
        // Store-owned trees may be replaced or removed by a store update/uninstall.
        let reserved = [
            "plugins",
            "plugins-data",
            "plugins-host",
            "plugins-retained",
            "local-plugin-approvals",
            "local-plugin-logs",
        ];
        let target_real = crate::state::canonical_path(target.clone());
        if reserved.iter().any(|n| {
            target_real.starts_with(crate::state::canonical_path(
                self.plugins.root.with_file_name(n),
            ))
        }) {
            return self.local_error((
                "the folder is inside PecoFence's own plugin folders",
                i18n::text("请选 PecoFence 自己的插件文件夹之外的文件夹。").into(),
            ));
        }
        let reg = LocalRegistration { path: target };
        let previously_writable = self
            .plugin(id)
            .is_some_and(|p| p.granted_folder_writes_at(&reg.path));
        let writes = preview.manifest.permissions.folders.writes();
        if writes && !previously_writable && !folders_saved {
            // Nothing changes when its plugin.json is no longer the one the question showed.
            if let Err(e) = preview.load(|| Ok(())) {
                return self.local_error(e);
            }
            if clear_unconfirmed_folders(&mut self.state.config, id, previously_writable, writes) {
                self.state.mark_dirty();
            }
            // A restart must not pair the new durable approval with stale folder grants: the
            // approval is written, and the plugin listed, once the configuration without them
            // is in its file. A thread of its own waits for that; this one goes on.
            self.after_save(
                "local plugin folder permissions",
                |written| written,
                move |app, written| {
                    if written {
                        app.load_local(preview, expected, true);
                    } else {
                        app.local_error((
                            "the configuration could not be saved",
                            i18n::text("文件夹的访问权限没能保存，请再试一次。").into(),
                        ));
                    }
                },
            );
            return;
        }
        let dir = match preview.load(|| self.plugins.record_approval(&reg, &preview.manifest)) {
            Ok(dir) => dir,
            Err(e) => return self.local_error(e),
        };
        let id = id.clone();
        let fences = self.plugin_fences(&id);
        for &fence in &fences {
            self.stop_script(fence);
        }
        let first = expected.is_none() && !self.state.config.plugins.retained.contains_key(&id);
        self.plugins.register_local(dir, preview.manifest);
        self.state.config.plugins.local.insert(id.clone(), reg);
        self.state.mark_dirty();
        self.schedule_save();
        self.drop_plain_secrets();
        if self.retention_choice(&id).is_none() {
            crate::web_plugin::keep_profile(&id);
        }
        if !self.plugin(&id).is_some_and(Installed::has_no_fence) {
            self.ensure_tool_on(pecofence_core::FenceTool::Script);
        }
        self.start_installed_plugin(&id, &fences, true, first, commands.as_deref());
        // A fence whose plugin did not run (its folder had moved, or its plugin.json asked for
        // more than was approved) shows no page that could start again: it gets its page now.
        for &fence in &fences {
            self.push_tool_view(self.state.host_of(fence));
        }
        self.sync_local_watches();
        tracing::info!(id, fences = fences.len(), "plugins: local plugin loaded");
    }

    /// The folder of every local light plugin is watched, and no other: a saved main.js or
    /// plugin.json starts the plugin again (`local_changed`), as a develop mode does. An
    /// editor saves in several steps, so the folder is read 0.3 s after the last of them, on
    /// a thread of its own. Called whenever the local plugins that run may have changed.
    pub(super) fn sync_local_watches(&mut self) {
        self.sync_file_managers();
        use pecofence_platform::watcher::{DirWatcher, FsEvent};
        use std::sync::atomic::{AtomicU64, Ordering};
        let local = (self.plugins.installed.iter())
            .filter(|(_, p)| p.local_source && p.manifest.layer == "light");
        let want: Vec<(String, PathBuf)> =
            local.map(|(id, p)| (id.clone(), p.dir.clone())).collect();
        let stays = |id: &String, dir: &PathBuf| want.iter().any(|(i, d)| i == id && d == dir);
        self.plugins.watches.retain(|id, (dir, _)| stays(id, dir));
        for (id, dir) in want {
            if self.plugins.watches.contains_key(&id) {
                continue;
            }
            let (done, control) = (self.plugins.done.clone(), self.control.hwnd().0 as isize);
            let (last, of, at) = (Arc::new(AtomicU64::new(0)), id.clone(), dir.clone());
            let watch = DirWatcher::start(&dir, move |events| {
                let ours = |p: &PathBuf| {
                    let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase());
                    matches!(name.as_deref(), Some("main.js" | "plugin.json"))
                };
                let saved = events.iter().any(|e| match e {
                    FsEvent::Overflow => true,
                    FsEvent::Added(p) | FsEvent::Removed(p) | FsEvent::Modified(p) => ours(p),
                    FsEvent::RenamedOld(p) | FsEvent::RenamedNew(p) => ours(p),
                });
                if !saved {
                    return;
                }
                let mine = last.fetch_add(1, Ordering::SeqCst) + 1;
                let (last, done, id, dir) = (last.clone(), done.clone(), of.clone(), at.clone());
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(300));
                    if last.load(Ordering::SeqCst) != mine {
                        return;
                    }
                    let read = local_plugin::from_dir(&dir).map(Box::new);
                    if let Ok(mut d) = done.lock() {
                        d.push(Done::Changed(id, read));
                    }
                    let control = HWND(control as *mut core::ffi::c_void);
                    window::post_message(control, super::WM_APP_COMMAND, 0, 0);
                });
            });
            match watch {
                Ok(watch) => drop(self.plugins.watches.insert(id, (dir, watch))),
                Err(e) => {
                    tracing::warn!(id, error = %e, "plugins: a local plugin's folder is not watched")
                }
            }
        }
    }

    /// The folder of local light plugin `id` was saved and read again (`read`). main.js alone:
    /// its fences start again. A plugin.json that asks for no more (another version, name,
    /// settings): taken at once with its approval, as a store update that asks for no more.
    /// One that asks for more, or names another author or layer: the plugin stops until 加载本地插件…
    /// has asked again, as at the start of PecoFence. A folder that does not load (a file
    /// half saved, a plugin.json that is none): what runs goes on, and the log says why.
    fn local_changed(&mut self, id: &str, read: Result<Manifest, local_plugin::Refused>) {
        let Some(mine) = self.plugin(id).filter(|p| p.local_source) else {
            return;
        };
        let (dir, old, log) = (
            mine.dir.clone(),
            mine.manifest.clone(),
            self.plugins.local_log(id),
        );
        let say = move |level: &'static str, text: String| {
            std::thread::spawn(move || super::light_host::dev_log(&log, level, &text));
        };
        let new = match read {
            Ok(new) => new,
            Err((reason, why)) => {
                tracing::info!(
                    id,
                    reason,
                    "plugins: a local plugin's folder was saved and does not load, the plugin runs on"
                );
                return say(
                    "error",
                    format!("saved, and the folder does not load: {why}. What ran goes on."),
                );
            }
        };
        let fences = self.plugin_fences(id);
        let more = list::more_permissions(&old.permissions, &new.permissions);
        let other = new.id != old.id || new.author != old.author || new.layer != old.layer;
        let asks = other || !more.is_empty() || old.data_retention != new.data_retention;
        tracing::info!(
            id,
            fences = fences.len(),
            manifest = new != old,
            asks,
            "plugins: a local plugin's folder was saved"
        );
        for &fence in &fences {
            self.stop_script(fence);
        }
        if asks {
            self.plugins.installed.remove(id);
            say(
                "error",
                format!(
                    "plugin.json asks for more than was approved ({}): the plugin is stopped. Load it again with 加载本地插件… in Settings.",
                    match more.is_empty() {
                        true => "another author, layer or id".to_string(),
                        false => more.join(", "),
                    }
                ),
            );
        } else if new != old {
            let reg = LocalRegistration { path: dir.clone() };
            if let Err(e) = self.plugins.record_approval(&reg, &new) {
                tracing::warn!(id, error = %e, "plugins: a local plugin's approval is not written");
            }
            self.plugins.register_local(dir, new);
            self.drop_plain_secrets();
            say(
                "info",
                "plugin.json was saved and asks for no more: taken, the plugin starts again".into(),
            );
        } else {
            say("info", "main.js was saved: the plugin starts again".into());
        }
        self.sync_local_watches();
        self.sync_plugin_keys();
        for &fence in &fences {
            self.start_script(fence);
            self.push_tool_view(self.state.host_of(fence));
        }
        self.push_settings_state();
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
            ("pluginLocalFolder", _) => self.pick_local(),
            ("pluginLocalInstall" | "pluginLocalCancel", _) => {
                let token = v["token"]
                    .as_str()
                    .and_then(|s| uuid::Uuid::parse_str(s).ok());
                if token.is_some() && token == self.plugins.local_request {
                    if name == "pluginLocalInstall" {
                        self.confirm_local();
                    }
                    self.clear_local_preview();
                }
            }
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
                    let entry = self.plugins.index.as_ref().and_then(|i| i.offer(id));
                    if entry.is_some_and(|e| e.manifest.permissions.file_manager.is_none()) {
                        self.ensure_tool_on(pecofence_core::FenceTool::Script);
                    }
                    self.start_plugin_download(id, true);
                }
            }
            ("pluginAdd", Some(id)) if self.plugin(id).is_some_and(|p| !p.has_no_fence()) => {
                self.count_plugin("plugin_fence", id, "page");
                self.add_plugin_fence(id)
            }
            ("pluginUninstall", Some(id)) => {
                // A dialog may outlive a relink, removal, or import of the configuration.
                let current = self.state.config.plugins.local.get(id);
                if current.map(|r| r.path.as_path()) != v["localPath"].as_str().map(Path::new)
                    || (current.is_none() && self.plugin(id).is_none())
                {
                    return self.push_settings_state();
                }
                // The page's dialog asked, unless it named fewer notes than there are now.
                let shown = v["notes"].as_u64().unwrap_or(0) as usize;
                let asked = v["confirmed"] == true
                    && shown >= self.plugin_notes(id)
                    && self.retention_choice(id).map_or_else(
                        || v["retentionKey"].is_null(),
                        |(key, erase)| v["retentionKey"] == key && v["erase"] == erase,
                    );
                self.uninstall_plugin(id, asked)
            }
            ("pluginRetention", Some(id)) => {
                if let Some((key, _)) = self.retention_choice(id)
                    && v["retentionKey"] == key
                    && let Some(erase) = v["erase"].as_bool()
                {
                    self.state
                        .config
                        .plugins
                        .delete_on_uninstall
                        .insert(key, erase);
                    self.state.mark_dirty();
                    self.schedule_save();
                }
            }
            ("pluginSetting", _) => self.set_plugin_setting(v),
            ("pluginKey" | "pluginItemRemove", _) => self.launch_page_action(name, v),
            ("pluginPage", Some(id)) => {
                if let Some(index) = self.plugins.index.as_ref().filter(|i| {
                    i.offer(id).is_some() && !self.plugin(id).is_some_and(|p| p.local_source)
                }) {
                    let url = list::page_url(&index.commit, id);
                    super::items::open_detached(url, None, "plugin page", |_| ());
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
        let (lang, app) = (i18n::language().tag(), list::running_version());
        let index = self.plugins.index.as_ref();
        let installed = &self.plugins.installed;
        let offered = index.map(|i| i.plugins.as_slice()).unwrap_or_default();
        let others = offered
            .iter()
            .filter(|e| {
                e.disabled.is_none()
                    && !e.stand_in
                    && !installed.contains_key(&e.manifest.id)
                    && !self.state.config.plugins.local.contains_key(&e.manifest.id)
            })
            .map(|e| (None, Some(&e.manifest)));
        let rows = installed.values().map(|p| {
            let offered = index
                .filter(|_| !p.local_source)
                .and_then(|i| i.offer(&p.manifest.id));
            (Some(p), offered.map(|e| &e.manifest))
        });
        let texts = |t: &BTreeMap<String, String>| list::pick(t, lang).to_string();
        let rows: Vec<serde_json::Value> = rows
            .chain(others)
            .filter_map(|(mine, offered)| {
                let id = mine.map(|p| &p.manifest).or(offered)?.id.as_str();
                let reason = mine.and_then(|p| p.disabled.clone());
                let state = match (mine, offered) {
                    _ if self.plugins.busy.contains_key(id) || self.plugins.managing.contains(id) => "busy",
                    (Some(_), _) if reason.is_some() => "disabled",
                    (Some(p), _) if p.newer => "newer",
                    (Some(p), Some(o)) if list::update_kind(&p.manifest, o, app) == Update::Confirm => "confirm",
                    (Some(p), _) if p.has_no_fence() => "noFence",
                    (Some(_), _) if self.plugin_fences(id).is_empty() => "add",
                    (Some(_), _) => "installed",
                    (None, Some(o)) if list::needs_newer_app(o, app) => "newer",
                    (None, _) => "install",
                };
                // A row offering an update describes what it brings.
                let m = if state == "confirm" { offered? } else { mine.map(|p| &p.manifest).or(offered)? };
                // The warning of an update by another author names the one before.
                let before = mine.map(|p| &p.manifest.author).filter(|a| state == "confirm" && **a != m.author);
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
                let local = mine.is_some_and(|p| p.local_source);
                let notes = mine.map(|_| self.plugin_notes(id));
                let mut row = manifest_details(m);
                let choice = self.retention_choice(id);
                let extra = serde_json::json!({
                    "installedVersion": mine.map(|p| &p.manifest.version),
                    "retentionLabel": mine.and_then(|p|p.manifest.data_retention.as_ref()).map(|r|texts(&r.delete_on_uninstall_label)),
                    "retentionKey": choice.as_ref().map(|c| &c.0),
                    "erase": choice.is_some_and(|c| c.1),
                    "authorBefore": before, "installed": mine.is_some(), "localSource": local,
                    "localPath": self.state.config.plugins.local.get(id).map(|r| &r.path),
                    "state": state, "reason": reason, "page": !local && index.is_some(),
                    "picture": index.filter(|_| !local).and_then(|i| i.offer(id)?.picture(lang)).map(|f| &f.sha256),
                    "notes": notes, "removalPrompt": notes.map(|n| self.plugin_removal_prompt(id, local, n)),
                    "settings": settings, "fences": fences, "shown": list::shown_key(m),
                });
                if let serde_json::Value::Object(fields) = extra { row.as_object_mut().unwrap().extend(fields); }
                Some(row)
            })
            .collect();
        let status = match self.plugins.status {
            Status::Idle | Status::Loading => "loading",
            Status::Offline => "offline",
            Status::Unverified => "unverified",
            Status::Ready => "ready",
        };
        let missing_local: Vec<_> = self
            .state
            .config
            .plugins
            .local
            .iter()
            .filter(|(id, _)| !installed.contains_key(*id))
            .map(|(id, reg)| {
                let notes = self.plugin_notes(id);
                serde_json::json!({ "id": id, "localSource": true, "localPath": reg.path, "checking": self.plugins.restoring.contains_key(id),
                    "notes": notes, "removalPrompt": self.plugin_removal_prompt(id, true, notes) })
            })
            .collect();
        serde_json::json!({ "missingLocal": missing_local, "status": status, "held": self.held_scripts_wait(), "open": self.plugins.open, "ask": self.plugins.ask, "list": rows })
    }
}

#[cfg(test)]
mod tests {
    fn restore_all(plugins: &mut super::Plugins, inventory: &mut super::PluginInventory) {
        for job in plugins.begin_restores(inventory) {
            let manifest = job.verify();
            plugins.finish_restore(job, manifest);
        }
    }
    #[test]
    fn local_registrations_survive_restart_and_config_only_grants_no_permissions() {
        use super::*;
        use std::fs;
        let tmp = local_plugin::tests::tree();
        let config = tmp.0.join("config.json");
        let mut inventory = PluginInventory::default();
        let mut raw: serde_json::Value = serde_json::from_slice(include_bytes!(
            "../../../../scripts/wintest/assets/webdemo/plugin.json"
        ))
        .unwrap();
        let plugins = Plugins::load(&config);
        for id in ["todos", "weather-team"] {
            let path = tmp.0.join(id);
            fs::create_dir(&path).unwrap();
            raw["id"] = id.into();
            fs::write(path.join("plugin.json"), serde_json::to_vec(&raw).unwrap()).unwrap();
            fs::write(path.join("index.html"), id).unwrap();
            fs::write(path.join("README.md"), id).unwrap();
            let preview = local_plugin::prepare(path.clone()).unwrap();
            let reg = LocalRegistration { path };
            plugins.record_approval(&reg, &preview.manifest).unwrap();
            inventory.local.insert(id.to_string(), reg);
        }
        let mut restarted = Plugins::load(&config);
        // Complete the second source while the first worker is still pending.
        let mut jobs = restarted.begin_restores(&mut inventory);
        let fast = jobs.pop().unwrap();
        let fast_manifest = fast.verify();
        assert!(restarted.finish_restore(fast, fast_manifest));
        assert!(restarted.installed["weather-team"].usable());
        let slow = jobs.pop().unwrap();
        let result = slow.verify();
        assert!(restarted.finish_restore(slow, result));
        assert_eq!(restarted.installed.len(), 2);
        let path = &inventory.local["todos"].path;
        fs::write(path.join("index.html"), "edited").unwrap();
        assert_eq!(
            local_plugin::read_asset(&restarted.installed["todos"].dir, "index.html").unwrap(),
            b"edited"
        );
        raw["id"] = "todos".into();
        raw["permissions"]["clipboard"] = "read".into();
        fs::write(path.join("plugin.json"), serde_json::to_vec(&raw).unwrap()).unwrap();
        let mut reopened = Plugins::load(&config);
        restore_all(&mut reopened, &mut inventory);
        assert!(!reopened.installed.contains_key("todos"));
        assert!(reopened.installed["weather-team"].usable());
        assert_eq!(inventory.local.len(), 2);

        // An import invalidates a prior job even for an identical ID and path.
        let mut pending = Plugins::load(&config);
        let old = pending.begin_restores(&mut inventory).pop().unwrap();
        let current = pending.begin_restores(&mut inventory).pop().unwrap();
        let result = old.verify();
        assert!(!pending.finish_restore(old, result));
        let result = current.verify();
        let dir = current.path.clone();
        let id = current.id.clone();
        // Relinking the same ID before an old probe completes also invalidates it.
        let mut relinked = Plugins::load(&config);
        let stale = relinked.begin_restores(&mut inventory).pop().unwrap();
        let original = stale.verify().unwrap();
        let replacement = tmp.0.join("replacement");
        relinked.register_local(replacement.clone(), (*original).clone());
        assert!(!relinked.finish_restore(stale, Some(original)));
        assert_eq!(relinked.installed[&id].dir, replacement);

        let moved = tmp.0.join("moved-source");
        fs::rename(&dir, &moved).unwrap();
        // A failed uninstall must leave the registration available for recovery and retry.
        let locked = local_plugin::private_file(&pending.approval(&id)).unwrap();
        assert!(
            pending
                .remove_local_registration(&mut inventory, &id)
                .is_err()
        );
        assert_eq!(inventory.local[&id].path, dir);
        drop(locked);
        pending
            .remove_local_registration(&mut inventory, &id)
            .unwrap();
        assert!(!pending.finish_restore(current, result));
        assert!(!pending.installed.contains_key(&id));
        assert!(moved.join("index.html").is_file());
        let mut next = Plugins::load(&config);
        restore_all(&mut next, &mut inventory);
        assert!(!next.installed.contains_key(&id));
    }

    #[test]
    fn write_access_requires_folder_selection_after_a_relink_or_permission_change() {
        use super::*;
        use pecofence_core::{Config, ScriptSpec, Snapshot};
        let mut m = list::parse_manifest(include_bytes!(
            "../../../../scripts/wintest/assets/webdemo/plugin.json"
        ))
        .unwrap();
        m.permissions.folders = list::Folders::Readwrite;
        let path = PathBuf::from(r"C:\plugins\webdemo");
        let id = m.id.clone();
        let mut plugins = Plugins::default();
        plugins.register_local(path.clone(), m);
        let approved = &plugins.installed[&id];
        let mut config = Config::default();
        let fence = uuid::Uuid::new_v4();
        let other = uuid::Uuid::new_v4();
        let mut spec = ScriptSpec::new(&format!("plugin:{id}"));
        spec.settings
            .insert("__folders".into(), serde_json::json!(["C:/picked"]));
        config.scripts.insert(fence, spec.clone());
        spec.path = "plugin:other".into();
        config.scripts.insert(other, spec);
        config.snapshots.push(Snapshot {
            id: uuid::Uuid::new_v4(),
            name: "before".into(),
            ts: 0,
            layouts: vec![],
            notes: Default::default(),
            scripts: config.scripts.clone(),
        });
        assert!(!clear_unconfirmed_folders(
            &mut config,
            &id,
            approved.granted_folder_writes_at(&path),
            true
        ));
        let relinked = approved.granted_folder_writes_at(Path::new(r"D:\replacement"));
        plugins
            .installed
            .get_mut(&id)
            .unwrap()
            .manifest
            .permissions
            .folders = list::Folders::Read;
        let read_only = plugins.installed[&id].granted_folder_writes_at(&path);
        for old in [Some(relinked), Some(read_only), None] {
            let mut changed = config.clone();
            assert!(clear_unconfirmed_folders(
                &mut changed,
                &id,
                old.unwrap_or(false),
                true
            ));
            for scripts in [&changed.scripts, &changed.snapshots[0].scripts] {
                assert!(!scripts[&fence].settings.contains_key("__folders"));
                assert!(scripts[&other].settings.contains_key("__folders"));
            }
        }
    }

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
