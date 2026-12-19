//! Settings → 关于 → 「检查更新」 for the installer and ZIP editions; the Store updates the app
//! itself. Checking and downloading run on a worker thread. An installed copy then starts the
//! new setup and exits; setup waits for it, installs and starts PecoFence again. A ZIP copy
//! downloads the release's portable zip, puts its files in place of its own
//! (`pecofence_core::zip_update`) and starts the new exe as it exits; when a step fails
//! nothing is replaced, the release page opens and a card says so.
//!
//! A check asks GitHub's API first. Without a good answer within `ANSWER_WAIT` (a network that
//! cannot reach GitHub, an error, a rate limit) it asks the project's website for its copy of
//! the latest release (`update.json`); a release read there opens the site's download section
//! as its page. When both fail, the page names the site's address and offers 「打开下载页」.
//!
//! 自动检查更新 (Settings → 关于, on by default; the installer and ZIP editions, never the Store
//! edition, a named test instance only with the test feed): about a minute after start and then
//! once a day the same request runs by itself. Offline, an error or a rate limit only logs a line
//! and tries once more an hour later, then the next day; after a resume from sleep it checks
//! when the last good check is over a day old. A newer version gets a card in the corner once
//! per version (`notices.json`; a card nobody was there for is offered once more a day later),
//! never over a full-screen app or presentation, during the Peek or with another card (it waits
//! and tries again), and stays at the top of the tray menu until it is installed.

use super::*;
use pecofence_core::updates::{self, Release};
use pecofence_core::zip_update;

/// A named test instance's release API (`http://127.0.0.1:` only, and only with
/// `PECOFENCE_INSTANCE`): the updater's end-to-end test serves a release from a local server.
const URL_VAR: &str = "PECOFENCE_UPDATE_URL";
/// The test feed's stand-in for the site's `update.json` (`http://127.0.0.1:` only; without it
/// the file is asked for at the test feed's own origin).
const SITE_URL_VAR: &str = "PECOFENCE_UPDATE_SITE_URL";
const MAX_RELEASE_JSON: usize = 1024 * 1024;
/// How long each request of a check may take. WinHTTP's own timeouts let a network that cannot
/// reach GitHub hang for up to a minute; after this long the check goes on to the site's file.
const ANSWER_WAIT: std::time::Duration = std::time::Duration::from_secs(8);
/// The automatic check, a card that waits, the check after a resume (`TIMER_UPDATE_CHECK`,
/// `TIMER_UPDATE_CARD`, `TIMER_UPDATE_RESUME`); retried while the App is borrowed.
pub(super) const TIMER_UPDATE_CHECK: usize = 97;
pub(super) const TIMER_UPDATE_CARD: usize = 98;
pub(super) const TIMER_UPDATE_RESUME: usize = 99;
const FIRST_CHECK_MS: u32 = 60_000;
const DAILY_CHECK_MS: u32 = 24 * 60 * 60 * 1000;
/// A failed automatic check tries once more this much later.
const RETRY_CHECK_MS: u32 = 60 * 60 * 1000;
/// After a resume, the network comes back first.
const RESUME_CHECK_MS: u32 = 30_000;
/// The ZIP edition keeps the old version's files until the new one has run this long.
const CONFIRM_MS: u32 = 60_000;
/// A resume checks when the last good check is older than this (seconds).
const RESUME_CHECK_AFTER_S: i64 = 24 * 60 * 60;
/// A card nobody was there for is offered once more after this (seconds; the next daily check).
const UNSEEN_AGAIN_AFTER_S: i64 = 20 * 60 * 60;
/// A card that may not show yet tries again this much later.
const CARD_RETRY_MS: u32 = 10_000;
/// The card's line from the notes stops about here (three lines of the card).
const CARD_LINE_CHARS: usize = 110;

/// The automatic check's delays: after start, between checks, the retry after a failure, the
/// check after a resume; and how long a new version of the ZIP edition runs before the old
/// one's files go. Debug builds take
/// `PECOFENCE_TEST_UPDATE_MS=<after start>[,<between>[,<retry>[,<after a resume>[,<confirm>]]]]`.
fn check_delays() -> [u32; 5] {
    let delays = [
        FIRST_CHECK_MS,
        DAILY_CHECK_MS,
        RETRY_CHECK_MS,
        RESUME_CHECK_MS,
        CONFIRM_MS,
    ];
    #[cfg(debug_assertions)]
    if let Ok(v) = pecofence_core::brand::var("PECOFENCE_TEST_UPDATE_MS") {
        let mut test = delays;
        for (slot, part) in test.iter_mut().zip(v.split(',')) {
            if let Ok(ms) = part.trim().parse() {
                *slot = ms;
            }
        }
        return test;
    }
    delays
}

/// After a resume, the check waits this long for the network (`TIMER_UPDATE_RESUME`).
pub(super) fn resume_check_ms() -> u32 {
    check_delays()[3]
}

pub(super) fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// The test feed is set (`PECOFENCE_UPDATE_URL`, `http://127.0.0.1:` only).
fn test_feed() -> bool {
    pecofence_core::brand::var(URL_VAR).is_ok_and(|u| u.starts_with("http://127.0.0.1:"))
}

/// The release page in the browser (the ZIP edition's download, 「查看新功能」).
fn open_release_page(page: &str) {
    let shown = page.to_string();
    super::items::open_detached(page, None, "release page", move |opened| match opened {
        Ok(_) => tracing::info!(page = shown, "update: release page opened"),
        Err(e) => tracing::warn!(error = %e, "opening the release page failed"),
    });
}
const MAX_SETUP_BYTES: usize = 64 * 1024 * 1024;
/// How long the new exe of a zip may take to start once and end (antivirus reads it first).
const PROBE_WAIT: std::time::Duration = std::time::Duration::from_secs(15);

/// The folder of the running exe: the ZIP edition's program folder.
fn program_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()?
        .parent()
        .map(Path::to_path_buf)
}

#[derive(Default)]
enum Status {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Downloading(Release),
    CheckFailed,
    DownloadFailed,
}

enum Done {
    Checked(Option<Release>),
    Downloaded(PathBuf),
    /// The ZIP edition's files are replaced.
    Replaced,
}

#[derive(Default)]
pub(super) struct Updates {
    status: Status,
    /// The check running now started by itself (quiet; it shows a card for what it finds).
    auto: bool,
    /// The newer version the last check found: the tray item and the card offer it, and a
    /// failed later check keeps it.
    found: Option<Release>,
    /// The automatic check found a version whose card has not shown yet.
    card_waiting: bool,
    /// Why the card is waiting and since when (the first wait and its end are logged).
    card_wait: Option<(&'static str, Instant)>,
    notice: Option<crate::notice::Notice>,
    /// The card on screen: its version, the last input when it appeared, and whether this
    /// is its last offer.
    card_shown: Option<(String, Option<u32>, bool)>,
    /// The card on screen says that the ZIP edition could not update itself.
    failure_card: bool,
    /// What the card did for which version; read from `notices.json` once, kept here.
    record: Option<super::welcome::UpdateCardRecord>,
    /// The last automatic check failed and its one retry is armed.
    retrying: bool,
    /// When a check last got an answer (unix seconds).
    last_success: Option<i64>,
    /// Finished jobs; the error text goes to the log, the page only says which step failed.
    done: Arc<Mutex<Vec<std::result::Result<Done, String>>>>,
}

/// Where downloaded setups wait to run (our own local data folder, never a shared temp
/// directory); emptied on the next start.
fn download_dir() -> PathBuf {
    crate::log_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("update")
}

pub(super) fn user_agent() -> String {
    format!("PecoFence/{}", env!("CARGO_PKG_VERSION"))
}

/// The release API, the prefix its files must be downloaded from, and the site's copy of the
/// latest release.
fn source(test_instance: bool) -> (String, String, String) {
    match pecofence_core::brand::var(URL_VAR) {
        Ok(url) if test_instance && url.starts_with("http://127.0.0.1:") => {
            let origin = url.split('/').take(3).collect::<Vec<_>>().join("/") + "/";
            let site = pecofence_core::brand::var(SITE_URL_VAR)
                .ok()
                .filter(|u| u.starts_with("http://127.0.0.1:"))
                .unwrap_or_else(|| format!("{origin}update.json"));
            (url, origin, site)
        }
        _ => (
            updates::latest_release_url(),
            updates::download_base(),
            updates::site_update_url(),
        ),
    }
}

/// `http::get` of one of a check's small files, waited for at most `ANSWER_WAIT`.
pub(super) fn get_in_time(
    url: &str,
    headers: &'static str,
) -> std::result::Result<Vec<u8>, String> {
    get_within(url, headers, MAX_RELEASE_JSON, ANSWER_WAIT)
}

/// How long a download of `bytes` may take: `ANSWER_WAIT`, and a second more for each 128 KB
/// (a 5 MB plugin file on a slow line). A plugin index may have up to `MAX_INDEX` bytes and
/// waits 15 s.
pub(super) fn wait_for(bytes: u64) -> std::time::Duration {
    ANSWER_WAIT + std::time::Duration::from_secs(bytes / (128 * 1024))
}
pub(super) const INDEX_WAIT: std::time::Duration = std::time::Duration::from_secs(15);

/// `http::get` of at most `max` bytes, waited for at most `wait`: the request runs on a thread
/// of its own, and one that got no answer in time ends by itself later.
pub(super) fn get_within(
    url: &str,
    headers: &'static str,
    max: usize,
    wait: std::time::Duration,
) -> std::result::Result<Vec<u8>, String> {
    let (answer, waiting) = std::sync::mpsc::channel();
    let address = url.to_string();
    std::thread::Builder::new()
        .name("pecofence-update-get".into())
        .spawn(move || {
            let _ = answer.send(pecofence_platform::http::get(
                &address,
                &user_agent(),
                headers,
                max,
            ));
        })
        .map_err(|e| e.to_string())?;
    waiting
        .recv_timeout(wait)
        .unwrap_or_else(|_| Err(format!("no answer from {url} within {} s", wait.as_secs())))
}

/// The site's copy of the latest release (`update.json` at `site`), with the card's line in the
/// UI language `ui_language`.
fn site_copy(site: &str, base: &str, ui_language: &str) -> std::result::Result<Release, String> {
    let body = get_in_time(site, "")?;
    updates::parse_site_update(&String::from_utf8_lossy(&body), base, ui_language)
}

/// The latest release: from GitHub's API, or from the site's copy when the API gives no good
/// answer in time. For a newer one from GitHub also the first point of its Store notes in the
/// UI language `ui_language` (one more request, only then: GitHub's raw file, or the site's
/// copy of the same version when that file cannot be read; a failure only loses that line).
fn check(test_instance: bool, ui_language: &str) -> std::result::Result<Done, String> {
    let (url, base, site) = source(test_instance);
    let started = Instant::now();
    let github = get_in_time(&url, "Accept: application/vnd.github+json")
        .and_then(|body| updates::parse_release(&String::from_utf8_lossy(&body), &base));
    let mut release = match github {
        Ok(release) => release,
        Err(first) => {
            tracing::info!(
                error = %first,
                waited_ms = started.elapsed().as_millis() as u64,
                "update: no answer from GitHub; asking the site"
            );
            let release = site_copy(&site, &base, ui_language)
                .map_err(|second| format!("GitHub: {first}; the site: {second}"))?;
            tracing::info!(
                version = %release.version,
                line = release.store_line.is_some(),
                waited_ms = started.elapsed().as_millis() as u64,
                "update: answer from the site"
            );
            let newer = updates::is_newer(&release.version, env!("CARGO_PKG_VERSION"));
            return Ok(Done::Checked(newer.then_some(release)));
        }
    };
    if !updates::is_newer(&release.version, env!("CARGO_PKG_VERSION")) {
        return Ok(Done::Checked(None));
    }
    // The test feed serves the notes too; GitHub's raw files otherwise.
    let raw_base = if base.starts_with("http://127.0.0.1:") {
        base.clone()
    } else {
        updates::RAW_BASE.to_string()
    };
    match updates::store_notes_url(&raw_base, &release.version, ui_language) {
        None => tracing::info!(ui_language, "update: no Store notes for this language"),
        Some(notes) => match get_in_time(&notes, "") {
            Ok(bytes) => {
                release.store_line = updates::store_notes_line(&String::from_utf8_lossy(&bytes));
                tracing::info!(
                    found = release.store_line.is_some(),
                    "update: Store notes read"
                );
            }
            // GitHub's raw files are out of reach on many networks that reach its API: the
            // site's copy holds the same line while it is of the same version.
            Err(e) => match site_copy(&site, &base, ui_language) {
                Ok(copy) if copy.version == release.version => {
                    release.store_line = copy.store_line;
                    tracing::info!(
                        error = %e,
                        found = release.store_line.is_some(),
                        "update: Store notes not read from GitHub; the line of the site's copy"
                    );
                }
                Ok(copy) => {
                    tracing::info!(error = %e, site_version = %copy.version, "update: Store notes not read, the site's copy is of another version; the card says something general")
                }
                Err(second) => {
                    tracing::info!(error = %e, site = %second, "update: Store notes not read; the card says something general")
                }
            },
        },
    }
    Ok(Done::Checked(Some(release)))
}

/// No checksum of our own: HTTPS covers the transfer, and setup checks its own data before
/// installing (a damaged one fails, and the old copy is started again).
fn download(release: &Release) -> std::result::Result<Done, String> {
    let setup = release.setup.as_ref().ok_or("the release has no setup")?;
    let bytes = pecofence_platform::http::get(&setup.url, &user_agent(), "", MAX_SETUP_BYTES)
        .inspect_err(|e| {
            tracing::warn!(error = %e, http_status = ?updates::http_status(e), "update: the setup was not downloaded");
        })?;
    let dir = download_dir();
    let path = dir.join(&setup.name);
    std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(&path, &bytes))
        .map_err(|e| {
            tracing::warn!(error = %e, "update: the downloaded setup was not written");
            format!("{}: {e}", path.display())
        })?;
    Ok(Done::Downloaded(path))
}

/// The ZIP edition's update, on the worker, which holds the folder's lock: the zip is
/// downloaded, unpacked beside the program and checked, then its files take the place of the
/// program's. Before the swap nothing of the program is touched, and a swap that fails is
/// undone; what was unpacked goes then. Files that could not be put back keep their backups:
/// the update's folders stay, and the next start tries again.
fn install_zip(
    release: &Release,
    dir: &Path,
    mut lock: std::fs::File,
) -> std::result::Result<Done, String> {
    let started = Instant::now();
    let replaced = unpack(release, dir).map_err(|e| (e, 0)).and_then(|()| {
        zip_update::apply(dir, &mut lock).inspect_err(|(e, not_back)| {
            tracing::warn!(error = %e, not_back, "update: the new files did not take the place of the old ones");
        })
    });
    match &replaced {
        Ok(files) => tracing::info!(files, "update: the new files are in place"),
        Err((_, 0)) => {
            zip_update::remove_leftovers(dir);
        }
        Err((_, not_back)) => {
            tracing::warn!(
                not_back,
                "update: files of the old version could not be put back; their backups stay and the next start tries again"
            );
            pecofence_core::usage::event_with("update", "not_undone");
        }
    }
    if replaced.is_err() {
        // Windows needs a moment to show 「正在下载新版本…」; a failure reported before that
        // could not take it away again, and it would cover the card that says what happened.
        let shown = std::time::Duration::from_millis(1500);
        std::thread::sleep(shown.saturating_sub(started.elapsed()));
    }
    replaced.map(|_| Done::Replaced).map_err(|(what, _)| what)
}

/// Downloads the release's zip, unpacks it into the folder's `TMP`, checks it and starts the
/// new exe once. Each step that fails writes its own line with the numbers Windows gave (feedback
/// #303, a work laptop: "update failed error=<omitted>" would not say whether the download, the
/// unpacking or the start of the new exe was refused).
fn unpack(release: &Release, dir: &Path) -> std::result::Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let zip = release.zip.as_ref().ok_or("the release has no zip")?;
    let tmp = dir.join(zip_update::TMP);
    let bytes = pecofence_platform::http::get(&zip.url, &user_agent(), "", MAX_SETUP_BYTES)
        .inspect_err(|e| {
            tracing::warn!(error = %e, http_status = ?updates::http_status(e), "update: the zip was not downloaded");
        })?;
    if bytes.len() as u64 != zip.size {
        // A page of a proxy or a filter in the zip's place does not begin as a zip does.
        tracing::warn!(
            bytes = bytes.len(),
            listed = zip.size,
            zip = bytes.starts_with(b"PK"),
            "update: the download is not the size the release lists"
        );
        return Err(format!(
            "the zip has {} bytes, the release lists {}",
            bytes.len(),
            zip.size
        ));
    }
    std::fs::write(tmp.join("new.zip"), &bytes).map_err(|e| {
        tracing::warn!(error = %e, "update: the downloaded zip was not written");
        format!("writing the zip: {e}")
    })?;
    // Windows' own tar reads zip files and checks every file's CRC. It runs in the folder and
    // is given no path: its arguments go through the ANSI code page.
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let tar = std::process::Command::new(Path::new(&windows).join("System32\\tar.exe"))
        .args(["-xf", "new.zip"])
        .current_dir(&tmp)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| {
            tracing::warn!(error = %e, "update: tar did not start");
            format!("tar: {e}")
        })?;
    if !tar.status.success() {
        tracing::warn!(code = ?tar.status.code(), "update: tar did not unpack the zip");
        let said = String::from_utf8_lossy(&tar.stderr);
        return Err(format!("tar: {}", said.lines().next().unwrap_or_default()));
    }
    std::fs::remove_file(tmp.join("new.zip")).map_err(|e| format!("removing the zip: {e}"))?;
    zip_update::stage(dir).inspect_err(|e| {
        // tar unpacked the exe a moment ago: gone now, something removed it (an antivirus).
        let exe = tmp.join(zip_update::EXE).is_file();
        tracing::warn!(error = %e, exe, "update: the unpacked files were not taken");
    })?;
    tracing::info!(bytes = bytes.len(), "update: the zip is unpacked");
    probe(&dir.join(zip_update::NEW).join(zip_update::EXE))
}

/// Starts the new exe once before anything is replaced: as a second instance with an argument
/// every version ends at once with exit code 0. Antivirus that still reads the file is waited
/// for; one that blocks or removes it stops the update here.
fn probe(exe: &Path) -> std::result::Result<(), String> {
    let started = Instant::now();
    let mut tries = 0u32;
    let mut child = loop {
        tries += 1;
        match std::process::Command::new(exe)
            .arg("--update-probe")
            .spawn()
        {
            Ok(child) => break child,
            Err(e) if started.elapsed() > PROBE_WAIT => {
                // Windows' reason as a number: 5 access denied, 225 a virus or unwanted
                // software, 1260 blocked by group policy, 4551 blocked by an application
                // control policy.
                tracing::warn!(error = %e, code = ?e.raw_os_error(), tries, "update: Windows did not start the new exe");
                return Err(format!("the new exe does not start: {e}"));
            }
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(500)),
        }
    };
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => {
                tracing::info!(
                    waited_ms = started.elapsed().as_millis() as u64,
                    "update: the new exe starts"
                );
                return Ok(());
            }
            Ok(None) if started.elapsed() < PROBE_WAIT => {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            other => {
                let _ = child.kill();
                let code = other.as_ref().ok().and_then(|ended| ended.as_ref()?.code());
                tracing::warn!(
                    code = ?code,
                    in_time = !matches!(other, Ok(None)),
                    waited_ms = started.elapsed().as_millis() as u64,
                    tries,
                    "update: the new exe started and did not end as it should"
                );
                return Err(format!("the new exe did not end well: {other:?}"));
            }
        }
    }
}

/// What a start found of the last update, for the usage statistics and the card once the App
/// is there: 1 the new version was undone, 2 files could not be put back.
static START_FOUND: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// At a start, before the program's files are used, when an update left its folders and no
/// other process is at them. A swap that stopped half-way (a power cut) is undone; files that
/// cannot be put back keep their backups for the next start. A finished swap stays as it is
/// until this version is confirmed (`confirm_zip_update`); a second start before that means
/// the new version does not get through its first minute, and the old one is put back.
/// Anything else an update left is removed.
pub(crate) fn finish_zip_update() {
    use std::sync::atomic::Ordering::Relaxed;
    let Some(dir) = program_dir() else {
        return;
    };
    let folders = [zip_update::TMP, zip_update::NEW, zip_update::OLD];
    if !folders.iter().any(|name| dir.join(name).exists()) {
        return;
    }
    let Ok(mut lock) = zip_update::lock(&dir) else {
        tracing::info!("update: another PecoFence is at this folder's update; left alone");
        return;
    };
    if zip_update::unfinished(&dir, &mut lock) {
        let (back, failed) = zip_update::roll_back(&dir, &mut lock);
        tracing::warn!(
            back,
            failed,
            "update: the last update stopped half-way; the old files are back"
        );
        if failed > 0 {
            tracing::warn!("update: the backups of the files not put back stay; next start");
            START_FOUND.store(2, Relaxed);
            return;
        }
    } else if zip_update::unconfirmed(&dir, &mut lock) {
        let starts = zip_update::note_start(&mut lock).unwrap_or(1);
        if starts < 2 {
            tracing::info!("update: the old version's files stay until this one is confirmed");
            return;
        }
        // The new exe goes back to its folder while it runs; the next start tidies.
        let (back, failed) = zip_update::roll_back(&dir, &mut lock);
        tracing::warn!(
            back,
            failed,
            "update: the new version did not get through its first minute twice; the old version is back"
        );
        START_FOUND.store(1, Relaxed);
        return;
    } else {
        tracing::info!("update: removing what the last update left");
    }
    // The old version's files are in use until its process is gone.
    let _ = std::thread::Builder::new()
        .name("pecofence-update-tidy".into())
        .spawn(move || {
            let _lock = lock;
            for _ in 0..20 {
                if zip_update::remove_leftovers(&dir) {
                    return tracing::info!("update: the last update's folders are removed");
                }
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
            tracing::info!("update: the last update's folders are still in use; next start");
        });
}

/// The new version of the ZIP edition has run for a minute, or ends as it should: it is
/// confirmed, and the old version's files go.
pub(crate) fn confirm_zip_update() {
    let Some(dir) = program_dir() else {
        return;
    };
    if !dir.join(zip_update::OLD).exists() {
        return;
    }
    if let Ok(mut lock) = zip_update::lock(&dir)
        && zip_update::unconfirmed(&dir, &mut lock)
    {
        let removed = zip_update::remove_leftovers(&dir);
        tracing::info!(
            removed,
            "update: this version is confirmed; the old version's files go"
        );
    }
}

impl App {
    /// `None` for the Store edition, which shows no update controls.
    fn update_edition(&self) -> Option<&'static str> {
        if pecofence_platform::process::is_packaged() {
            return None;
        }
        let installed = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("unins000.exe").is_file()))
            .unwrap_or(false);
        Some(if installed { "installer" } else { "zip" })
    }

    /// Whether 「更新」 installs `release` by itself: the installer edition with the release's
    /// setup, the ZIP edition with its zip. A winget copy is winget's to upgrade.
    fn installs(&self, release: &Release) -> bool {
        match self.update_edition() {
            Some("installer") => release.setup.is_some(),
            Some(_) => {
                release.zip.is_some()
                    && program_dir().is_some_and(|dir| {
                        let local = shell::local_app_data()
                            .map(|(dir, _)| dir)
                            .unwrap_or_default();
                        !zip_update::winget_copy(&dir, &local)
                    })
            }
            None => false,
        }
    }

    /// At startup: deletes setups a previous update downloaded (best effort: one still running
    /// goes next time). `setup.log` stays for diagnosing a failed update.
    pub(super) fn remove_old_update_downloads(&self) {
        let Ok(entries) = std::fs::read_dir(download_dir()) else {
            return;
        };
        for entry in entries.flatten() {
            if entry.path().extension().is_some_and(|e| e == "exe") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    /// The page's update card; `null` hides it (Store edition).
    pub(super) fn update_json(&self) -> serde_json::Value {
        let Some(edition) = self.update_edition() else {
            return serde_json::Value::Null;
        };
        let (state, release) = match &self.updates.status {
            Status::Idle => ("idle", None),
            Status::Checking => ("checking", None),
            Status::UpToDate => ("upToDate", None),
            Status::Available(r) => ("available", Some(r)),
            Status::Downloading(r) => ("downloading", Some(r)),
            Status::CheckFailed => ("checkFailed", None),
            Status::DownloadFailed => ("downloadFailed", None),
        };
        serde_json::json!({
            "edition": edition,
            "state": state,
            "version": release.map(|r| r.version.as_str()),
            "installs": release.is_some_and(|r| self.installs(r)),
        })
    }

    fn post_update(&self) {
        if let Some(h) = &self.settings {
            h.post_json(
                &serde_json::json!({ "type": "update", "update": self.update_json() }).to_string(),
            );
        }
    }

    fn run_update_job(
        &mut self,
        status: Status,
        job: impl FnOnce() -> std::result::Result<Done, String> + Send + 'static,
    ) {
        let done = self.updates.done.clone();
        let control = self.control.hwnd().0 as isize;
        let spawned = std::thread::Builder::new()
            .name("pecofence-update".into())
            .spawn(move || {
                let result = job();
                if let Ok(mut d) = done.lock() {
                    d.push(result);
                }
                window::post_message(
                    HWND(control as *mut core::ffi::c_void),
                    WM_APP_COMMAND,
                    0,
                    0,
                );
            });
        self.updates.status = match spawned {
            Ok(_) => status,
            Err(e) => {
                tracing::warn!(error = %e, "update thread failed to start");
                Status::CheckFailed
            }
        };
        self.post_update();
    }

    /// `{"type": "action", "name": "…Update…"}` messages from the page.
    pub(super) fn on_update_action(&mut self, name: &str) {
        let Some(edition) = self.update_edition() else {
            return;
        };
        match (name, &self.updates.status) {
            (_, Status::Checking | Status::Downloading(_)) => {}
            ("checkUpdate", _) => {
                let test_instance = self.instance.is_some();
                let lang = pecofence_core::i18n::language().tag();
                self.run_update_job(Status::Checking, move || check(test_instance, lang));
            }
            ("installUpdate", Status::Available(release)) if self.installs(release) => {
                let release = release.clone();
                let job_release = release.clone();
                if edition == "installer" {
                    tracing::info!(version = %release.version, "downloading update");
                    self.run_update_job(Status::Downloading(release), move || {
                        download(&job_release)
                    });
                    return;
                }
                // The ZIP edition: a program folder that cannot be written (under Program
                // Files, say), one on a drive where the exe cannot be replaced in one step
                // (FAT, exFAT), one that another process is updating or whose last update is
                // not undone yet gets the release page, as before.
                let Some(dir) = program_dir() else {
                    return;
                };
                match zip_update::prepare(&dir) {
                    Ok(lock) => {
                        tracing::info!(version = %release.version, "update: downloading the zip");
                        self.run_update_job(Status::Downloading(release), move || {
                            install_zip(&job_release, &dir, lock)
                        });
                    }
                    Err(e) => {
                        tracing::info!(error = %e, "update: this folder does not update itself; the release page instead");
                        open_release_page(&release.page);
                    }
                }
            }
            ("openReleasePage", Status::Available(release)) => open_release_page(&release.page),
            // 「打开下载页」 beside a failed check or download: the site's download section.
            ("openDownloadPage", _) => open_release_page(&updates::site_download_page(
                pecofence_core::i18n::language().tag(),
            )),
            _ => {}
        }
    }

    /// Applies finished checks and downloads (called from the command pump).
    pub(super) fn drain_updates(&mut self) {
        let done: Vec<_> = self
            .updates
            .done
            .lock()
            .map(|mut d| d.drain(..).collect())
            .unwrap_or_default();
        for result in done {
            let checking = matches!(self.updates.status, Status::Checking);
            let auto = checking && std::mem::take(&mut self.updates.auto);
            let outcome = match result {
                Ok(Done::Downloaded(setup)) => self.start_setup(&setup).map(|()| None),
                Ok(Done::Replaced) => {
                    tracing::info!("update: exiting; the new version starts then");
                    crate::START_NEW_VERSION.store(true, std::sync::atomic::Ordering::Relaxed);
                    self.queue.push(Command::Quit("update"));
                    Ok(None)
                }
                Ok(Done::Checked(release)) => Ok(Some(release)),
                Err(e) => Err(e),
            };
            self.updates.status = match outcome {
                // Setup is running and PecoFence is quitting.
                Ok(None) => return,
                Ok(Some(None)) => {
                    tracing::info!(auto, "update: up to date");
                    self.updates.found = None;
                    self.updates.retrying = false;
                    self.updates.last_success = Some(unix_now());
                    Status::UpToDate
                }
                Ok(Some(Some(release))) => {
                    tracing::info!(version = %release.version, auto, "update available");
                    self.updates.found = Some(release.clone());
                    self.updates.retrying = false;
                    self.updates.last_success = Some(unix_now());
                    if auto {
                        self.updates.card_waiting = true;
                    }
                    Status::Available(release)
                }
                // Offline, an error or a rate limit: nothing shown, a version found before stays
                // offered; one more try an hour later, then the next day.
                Err(e) if auto => {
                    if self.updates.retrying {
                        self.updates.retrying = false;
                        tracing::info!(error = %e, "update: the automatic check failed again; next try tomorrow");
                    } else {
                        self.updates.retrying = true;
                        window::set_timer(
                            self.control.hwnd(),
                            TIMER_UPDATE_CHECK,
                            check_delays()[2],
                        );
                        tracing::info!(error = %e, "update: the automatic check failed; one more try in an hour");
                    }
                    match &self.updates.found {
                        Some(r) => Status::Available(r.clone()),
                        None => Status::Idle,
                    }
                }
                Err(e) => {
                    tracing::warn!(error = %e, checking, "update failed");
                    let offered = self.updates.found.clone();
                    if checking {
                        Status::CheckFailed
                    } else if let (Some("zip"), Some(release)) = (self.update_edition(), offered) {
                        // Nothing was replaced: the release page, as before, and a card.
                        self.zip_update_failed(Some(&release));
                        Status::Available(release)
                    } else {
                        Status::DownloadFailed
                    }
                }
            };
            self.post_update();
            // 「更新」 on the card or in the tray menu runs with Settings closed: when the
            // download failed, the About page opens, says so and offers the site's download page.
            if matches!(self.updates.status, Status::DownloadFailed) {
                tracing::info!("update: the download failed; opening the About page");
                self.open_settings_page("about", Some("updateCard"));
            }
        }
        self.show_update_card();
    }

    /// Arms the automatic check: the first about a minute after start, then once a day.
    pub(super) fn arm_update_check(&self, first: bool) {
        let [after_start, every, ..] = check_delays();
        let ms = if first { after_start } else { every };
        window::set_timer(self.control.hwnd(), TIMER_UPDATE_CHECK, ms);
    }

    /// `TIMER_UPDATE_RESUME`: checks when the last good check is over a day old (or there was
    /// none).
    pub(super) fn update_check_after_resume(&mut self) {
        let age = self.updates.last_success.map(|t| unix_now() - t);
        if age.is_some_and(|a| a < RESUME_CHECK_AFTER_S) {
            tracing::info!(
                age_s = age.unwrap_or(0),
                "update: no check after the resume; the last one is recent"
            );
            return;
        }
        tracing::info!(age_s = age.unwrap_or(-1), "update: check after the resume");
        self.auto_check_updates();
    }

    /// `TIMER_UPDATE_CHECK`: the automatic check, when 自动检查更新 is on and this edition
    /// checks (the installer and ZIP editions; a named test instance only with the test feed).
    pub(super) fn auto_check_updates(&mut self) {
        self.arm_update_check(false);
        let why = if !self.state.config.settings.auto_check_updates {
            Some("switched off")
        } else if self.update_edition().is_none() {
            Some("Store edition")
        } else if self.instance.is_some() && !test_feed() {
            Some("test instance")
        } else if matches!(
            self.updates.status,
            Status::Checking | Status::Downloading(_)
        ) {
            Some("a check or download is running")
        } else {
            None
        };
        if let Some(why) = why {
            tracing::info!(why, "update: automatic check skipped");
            return;
        }
        tracing::info!("update: automatic check");
        self.updates.auto = true;
        let test_instance = self.instance.is_some();
        let lang = pecofence_core::i18n::language().tag();
        self.run_update_job(Status::Checking, move || check(test_instance, lang));
    }

    /// The newer version the tray menu offers at its top (「更新到 0.3.3」) until it is installed.
    pub(super) fn update_offered(&self) -> Option<String> {
        self.updates.found.as_ref().map(|r| r.version.clone())
    }

    /// The new setup is downloading (the tray item says so meanwhile).
    pub(super) fn update_downloading(&self) -> bool {
        matches!(self.updates.status, Status::Downloading(_))
    }

    /// 「更新」 (the tray item, the card): the installer edition downloads and installs, the ZIP
    /// edition replaces its files with the release's zip; a release without the file, or a
    /// winget copy, opens the download page.
    pub(super) fn update_now(&mut self, by: &'static str) {
        let Some(release) = self.updates.found.clone() else {
            return;
        };
        match self.updates.status {
            Status::Checking | Status::Downloading(_) => {
                tracing::info!(
                    by,
                    "update: update now waits for the check or download running"
                );
                return;
            }
            Status::Available(_) => {}
            // A later check failed: the version found before is still the one offered.
            _ => self.updates.status = Status::Available(release.clone()),
        }
        let install = self.installs(&release);
        tracing::info!(by, installs = install, version = %release.version, "update: update now");
        self.on_update_action(if install {
            "installUpdate"
        } else {
            "openReleasePage"
        });
        // Nothing else shows until setup or the new version starts, and on a slow line that
        // takes minutes.
        if self.update_downloading()
            && let Some(tray) = &self.tray
        {
            tray.show_info(
                "PecoFence",
                pecofence_core::i18n::text("正在下载新版本…"),
                false,
            );
        }
    }

    /// What the card did for which version: `notices.json` read once, then the copy here.
    fn card_record(&mut self) -> super::welcome::UpdateCardRecord {
        if self.updates.record.is_none() {
            self.updates.record = Some(self.load_update_card_record());
        }
        self.updates.record.clone().unwrap_or_default()
    }

    fn set_card_record(&mut self, record: super::welcome::UpdateCardRecord) {
        self.save_update_card_record(&record);
        self.updates.record = Some(record);
    }

    /// After the automatic check found a newer version, and on `TIMER_UPDATE_CARD`: its card,
    /// once per version, when it may show. A full-screen app or presentation, the Peek or
    /// another card make it wait and try again.
    pub(super) fn show_update_card(&mut self) {
        if !self.updates.card_waiting {
            return;
        }
        let Some(release) = self.updates.found.clone() else {
            self.updates.card_waiting = false;
            tracing::info!("update card: no newer version any more");
            return;
        };
        if !self.state.config.settings.auto_check_updates {
            self.updates.card_waiting = false;
            tracing::info!("update card: the automatic check was switched off");
            return;
        }
        let record = self.card_record();
        if record.seen == release.version {
            self.updates.card_waiting = false;
            tracing::info!(version = %release.version, "update card: already shown for this version");
            return;
        }
        let offered_before = record.unseen == release.version;
        if offered_before && unix_now() - record.unseen_at < UNSEEN_AGAIN_AFTER_S {
            self.updates.card_waiting = false;
            tracing::info!(version = %release.version, "update card: shown while nobody was there; once more tomorrow");
            return;
        }
        let busy = if !pecofence_platform::store::user_accepts_notifications() {
            Some("full screen or presentation")
        } else if self.peek.is_some() {
            Some("Peek")
        } else if self.notice_showing() {
            Some("another card")
        } else {
            None
        };
        if let Some(why) = busy {
            // The first wait (or a new reason) is logged; the retries every 10 s are not.
            if self.updates.card_wait.is_none_or(|(w, _)| w != why) {
                tracing::info!(why, "update card waits");
                self.updates.card_wait = Some((why, Instant::now()));
            }
            window::set_timer(self.control.hwnd(), TIMER_UPDATE_CARD, CARD_RETRY_MS);
            return;
        }
        if let Some((why, since)) = self.updates.card_wait.take() {
            tracing::info!(
                why,
                waited_s = since.elapsed().as_secs(),
                "update card: the wait is over"
            );
        }
        self.updates.card_waiting = false;
        let install = self.installs(&release);
        let title = pecofence_core::i18n::format(
            "PecoFence {0} 已发布",
            std::slice::from_ref(&release.version),
        );
        // The Store notes' first point in the UI language; else the release notes' first
        // sentence when it is in the UI language (they are English); else a general line.
        let (body, line_from) = match &release.store_line {
            Some(line) => (updates::shorten(line, CARD_LINE_CHARS), "Store notes"),
            None => match updates::card_line(
                &release.summary,
                pecofence_core::i18n::language().tag(),
                CARD_LINE_CHARS,
            ) {
                Some(line) => (line, "release notes"),
                None => (
                    pecofence_core::i18n::text("看看这次更新了什么。").to_string(),
                    "general",
                ),
            },
        };
        tracing::info!(line_from, "update card: its line");
        let action = if install {
            pecofence_core::i18n::text("按钮\x04更新")
        } else {
            pecofence_core::i18n::text("去下载")
        };
        // A copy that does not install by itself downloads on the release page: one button.
        let whats_new = install.then(|| pecofence_core::i18n::text("查看新功能"));
        match crate::notice::Notice::show_with(
            &self.ctx,
            &title,
            &body,
            action,
            whats_new,
            crate::notice::locale(),
            &self.notice_avoid_rects(),
        ) {
            Ok(n) => {
                self.updates.notice = Some(n);
                self.updates.card_shown = Some((
                    release.version.clone(),
                    pecofence_platform::sysparams::last_input_tick(),
                    offered_before,
                ));
                tracing::info!(version = %release.version, installs = install, again = offered_before, "update card shown");
            }
            Err(e) => tracing::warn!(error = %e, "update card not shown"),
        }
    }

    /// The card went: its version counts as seen when the user was there (a click, or any
    /// input while it showed) or this was its last offer; else it is offered once more a day
    /// later.
    fn record_update_card(&mut self, clicked: bool) {
        let Some((version, input_then, last_offer)) = self.updates.card_shown.take() else {
            return;
        };
        let input_now = pecofence_platform::sysparams::last_input_tick();
        let there = clicked || input_now != input_then;
        let mut record = self.card_record();
        if there || last_offer {
            record.seen = version.clone();
        } else {
            record.unseen = version.clone();
            record.unseen_at = unix_now();
        }
        tracing::info!(%version, there, last_offer, "update card: recorded");
        self.set_card_record(record);
    }

    pub(super) fn update_notice_open(&self) -> bool {
        self.updates.notice.is_some()
    }

    pub(super) fn update_notice(&self) -> Option<&crate::notice::Notice> {
        self.updates.notice.as_ref()
    }

    /// The update card on screen is the one that says the ZIP edition could not update itself.
    pub(super) fn update_failure_card(&self) -> bool {
        self.updates.failure_card
    }

    /// The card's buttons: 「更新」 / 「去下载」, 「查看新功能」 (the release page); × or the
    /// timeout leave it for later (the tray item stays).
    pub(super) fn on_update_notice(&mut self, event: crate::notice::NoticeEvent) {
        if let Some(notice) = self.updates.notice.take() {
            notice.leave();
        }
        if std::mem::take(&mut self.updates.failure_card) {
            tracing::info!("update: the card about the failed update closed");
            return;
        }
        self.record_update_card(event != crate::notice::NoticeEvent::Dismissed);
        match event {
            crate::notice::NoticeEvent::Action => self.update_now("update card"),
            crate::notice::NoticeEvent::Declined => {
                tracing::info!("update card: what's new");
                if let Some(r) = &self.updates.found {
                    open_release_page(&r.page);
                }
            }
            crate::notice::NoticeEvent::Dismissed => {
                tracing::info!("update card: later (closed or timed out)")
            }
        }
    }

    /// Startup is done: a new version the ZIP edition just put in place is confirmed once it
    /// has run for a minute, and what the start found of the last update is said.
    pub(super) fn after_zip_update_start(&mut self) {
        if program_dir().is_some_and(|dir| dir.join(zip_update::OLD).exists()) {
            let wait = std::time::Duration::from_millis(u64::from(check_delays()[4]));
            let _ = std::thread::Builder::new()
                .name("pecofence-update-confirm".into())
                .spawn(move || {
                    std::thread::sleep(wait);
                    confirm_zip_update();
                });
        }
        match START_FOUND.swap(0, std::sync::atomic::Ordering::Relaxed) {
            1 => {
                pecofence_core::usage::event_with("update", "stepped_back");
                if !self.notice_showing() {
                    self.zip_update_failed(None);
                }
            }
            2 => pecofence_core::usage::event_with("update", "not_undone"),
            _ => {}
        }
    }

    /// The ZIP edition could not replace its files, or put the old version back after the new
    /// one did not run (no `release` then; the log has the step and the reason): the release
    /// page opens, as before this edition updated itself, and a card says why.
    fn zip_update_failed(&mut self, release: Option<&Release>) {
        let (title, page) = match release {
            Some(release) => (
                pecofence_core::i18n::format(
                    "PecoFence {0} 已发布",
                    std::slice::from_ref(&release.version),
                ),
                release.page.clone(),
            ),
            None => (
                "PecoFence".to_string(),
                updates::site_download_page(pecofence_core::i18n::language().tag()),
            ),
        };
        open_release_page(&page);
        if let Some(notice) = self.updates.notice.take() {
            notice.leave();
        }
        // 「正在下载新版本…」 sits in the card's corner and is no longer true.
        if let Some(tray) = &self.tray {
            tray.show_info("", "", false);
        }
        match crate::notice::Notice::show(
            &self.ctx,
            &title,
            pecofence_core::i18n::text("没能自动更新，请在打开的页面下载新版本。"),
            pecofence_core::i18n::text("知道了"),
            crate::notice::locale(),
            &self.notice_avoid_rects(),
        ) {
            Ok(notice) => {
                self.updates.notice = Some(notice);
                self.updates.failure_card = true;
                tracing::info!("update: the card about the failed update shown");
            }
            Err(e) => tracing::warn!(error = %e, "the card about the failed update not shown"),
        }
    }

    /// Hands over to setup and exits. `/UPDATE=` lists this process, its watchdogs and the
    /// processes of the shell helper (the menu helper, an open 属性 window: they end when this
    /// process has, and hold `pecofence-shell.exe` until then): setup waits for them before
    /// its running-app check and starts PecoFence again when done.
    fn start_setup(&mut self, setup: &Path) -> std::result::Result<(), String> {
        let mut wait = vec![pecofence_platform::process::current_pid()];
        if let Some(a) = self.anchor.borrow_mut().as_mut() {
            a.settle_watchdog(true);
            wait.extend_from_slice(a.watchdog_pids());
        }
        let helpers = self.shell_host.borrow().process_ids();
        tracing::info!(
            helpers = helpers.len(),
            "update: setup also waits for the shell helper's processes"
        );
        wait.extend(helpers);
        let wait: Vec<String> = wait.iter().map(u32::to_string).collect();
        std::process::Command::new(setup)
            .args(["/SP-", "/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART"])
            .arg(format!("/UPDATE={}", wait.join(",")))
            .arg(format!(
                "/LOG={}",
                download_dir().join("setup.log").display()
            ))
            .spawn()
            .map_err(|e| {
                tracing::warn!(error = %e, code = ?e.raw_os_error(), "update: Windows did not start the downloaded setup");
                format!("{}: {e}", setup.display())
            })?;
        tracing::info!(setup = %setup.display(), "update setup started; exiting");
        self.queue.push(Command::Quit("update"));
        Ok(())
    }
}
